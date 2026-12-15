use grill_with_voice_protocol::{
    ActiveRoundView, BINARY_FRAME_PCM_F32, DaemonSnapshot, EarconKind, GrillAnswer,
    GrillQuestion, GrillRoundRequest, GrillRoundResponse, PlaybackState, RoundStatus, RuntimeInfo,
    ServerMessage, SttChange, SttModelOption, VoiceOption,
};
use grill_with_voice_speech::SpeechRuntime;
use grill_with_voice_speech::config::VoiceConfig;
use grill_with_voice_speech::registry::{
    KOKORO_VOICES, download_model, find_model, is_installed, stt_models,
};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{RwLock, broadcast, mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub enum OutboundFrame {
    Json(ServerMessage),
    Binary(Vec<u8>),
}

pub struct PendingRound {
    pub round_id: String,
    pub request: GrillRoundRequest,
    pub current_index: usize,
    pub answers: HashMap<String, GrillAnswer>,
    pub responder: Option<oneshot::Sender<GrillRoundResponse>>,
}

impl PendingRound {
    pub fn to_view(&self) -> ActiveRoundView {
        let ordered_answers = self
            .request
            .questions
            .iter()
            .filter_map(|q| self.answers.get(&q.id).cloned())
            .collect();
        ActiveRoundView {
            round_id: self.round_id.clone(),
            request: self.request.clone(),
            current_index: self.current_index,
            answers: ordered_answers,
        }
    }

    pub fn current_question(&self) -> Option<&GrillQuestion> {
        self.request.questions.get(self.current_index)
    }
}

pub struct InnerState {
    pub voice_enabled: bool,
    pub connected_clients: usize,
    pub playback_state: PlaybackState,
    pub status_banner: Option<String>,
    pub active_round: Option<PendingRound>,
    pub tts_cancel: Option<CancellationToken>,
    pub stt_change: Option<SttChange>,
}

pub struct DaemonState {
    pub speech: Arc<SpeechRuntime>,
    pub inner: RwLock<InnerState>,
    pub tx: broadcast::Sender<OutboundFrame>,
}

impl DaemonState {
    pub fn new(speech: Arc<SpeechRuntime>) -> Arc<Self> {
        let (tx, _) = broadcast::channel(256);
        Arc::new(Self {
            speech,
            inner: RwLock::new(InnerState {
                voice_enabled: true,
                connected_clients: 0,
                playback_state: PlaybackState::Idle,
                status_banner: None,
                active_round: None,
                tts_cancel: None,
                stt_change: None,
            }),
            tx,
        })
    }

    pub fn runtime_info(&self, stt_change: Option<SttChange>) -> RuntimeInfo {
        let stt = self.speech.stt();
        let tts = self.speech.tts();
        let models_dir = VoiceConfig::models_dir().ok();
        RuntimeInfo {
            stt_model: stt.model_id().to_string(),
            stt_streaming: stt.supports_streaming(),
            tts_model: tts.model_id().to_string(),
            tts_voice: tts.voice_name().to_string(),
            tts_sample_rate: tts.sample_rate(),
            mock_mode: self.speech.mock_mode,
            stt_options: stt_models()
                .map(|m| SttModelOption {
                    id: m.id.to_string(),
                    label: m.label.to_string(),
                    installed: self.speech.mock_mode
                        || models_dir.as_deref().is_some_and(|dir| is_installed(dir, m)),
                    download_mb: m.approx_size_mb,
                })
                .collect(),
            voice_options: KOKORO_VOICES
                .iter()
                .map(|v| VoiceOption {
                    id: v.id.to_string(),
                    label: v.label.to_string(),
                    group: v.group.to_string(),
                })
                .collect(),
            stt_change,
        }
    }

    pub async fn snapshot(&self) -> DaemonSnapshot {
        let guard = self.inner.read().await;
        DaemonSnapshot {
            voice_enabled: guard.voice_enabled,
            connected_clients: guard.connected_clients,
            playback_state: guard.playback_state,
            status_banner: guard.status_banner.clone(),
            active_round: guard.active_round.as_ref().map(PendingRound::to_view),
            runtime: self.runtime_info(guard.stt_change.clone()),
        }
    }

    pub async fn broadcast_snapshot(&self) {
        let snap = self.snapshot().await;
        let _ = self
            .tx
            .send(OutboundFrame::Json(ServerMessage::Snapshot { snapshot: snap }));
    }

    pub fn broadcast_json(&self, msg: ServerMessage) {
        let _ = self.tx.send(OutboundFrame::Json(msg));
    }

    pub fn broadcast_earcon(&self, kind: EarconKind) {
        self.broadcast_json(ServerMessage::Earcon { kind });
    }

    pub async fn cancel_tts(&self) {
        let mut guard = self.inner.write().await;
        if let Some(token) = guard.tts_cancel.take() {
            token.cancel();
        }
        if guard.playback_state == PlaybackState::Speaking {
            guard.playback_state = PlaybackState::Idle;
        }
    }

    /// Switches the speech-to-text model in the background, downloading it first if it is
    /// not installed. The current model keeps answering until the new one is ready.
    pub async fn change_stt_model(self: &Arc<Self>, model_id: String) {
        if !stt_models().any(|m| m.id == model_id) {
            self.broadcast_error(format!("Unknown speech model '{model_id}'."));
            return;
        }
        {
            let mut guard = self.inner.write().await;
            if guard.stt_change.is_some() || self.speech.stt().model_id() == model_id {
                return;
            }
            guard.stt_change = Some(SttChange {
                model_id: model_id.clone(),
                download_percent: None,
            });
        }
        self.broadcast_snapshot().await;

        let state = Arc::clone(self);
        tokio::spawn(async move {
            let result = state.install_and_load_stt(&model_id).await;
            state.inner.write().await.stt_change = None;
            state.broadcast_snapshot().await;
            match result {
                Ok(()) => state.remember("stt_model", &model_id),
                Err(err) => {
                    tracing::error!(?err, model_id, "could not switch STT model");
                    state.broadcast_error(format!("Could not switch to {model_id}: {err:#}"));
                }
            }
        });
    }

    async fn install_and_load_stt(self: &Arc<Self>, model_id: &str) -> anyhow::Result<()> {
        let models_dir = VoiceConfig::models_dir()?;
        let installed = find_model(model_id).is_some_and(|m| is_installed(&models_dir, m));
        if !self.speech.mock_mode && !installed {
            self.set_stt_progress(Some(0)).await;
            let (percent_tx, mut percent_rx) = watch::channel(0u8);
            let download = download_model(&models_dir, model_id, move |p| {
                percent_tx.send_replace(p);
            });
            tokio::pin!(download);
            loop {
                tokio::select! {
                    done = &mut download => {
                        done?;
                        break;
                    }
                    Ok(()) = percent_rx.changed() => {
                        let percent = *percent_rx.borrow_and_update();
                        self.set_stt_progress(Some(percent)).await;
                    }
                }
            }
            self.set_stt_progress(None).await;
        }

        let speech = Arc::clone(&self.speech);
        let id = model_id.to_string();
        tokio::task::spawn_blocking(move || speech.switch_stt(&id)).await?
    }

    async fn set_stt_progress(&self, percent: Option<u8>) {
        if let Some(change) = self.inner.write().await.stt_change.as_mut() {
            change.download_percent = percent;
        }
        self.broadcast_snapshot().await;
    }

    /// Switches the speaking voice and lets the user hear it: re-reads the question being
    /// read, or says hello. Stays quiet while the user is answering.
    pub async fn change_voice(self: &Arc<Self>, voice: &str) {
        let Some(spec) = KOKORO_VOICES.iter().find(|v| v.id == voice) else {
            self.broadcast_error(format!("Unknown voice '{voice}'."));
            return;
        };
        self.speech.switch_voice(spec.id);
        self.broadcast_snapshot().await;
        self.remember("tts_voice", spec.id);

        let (enabled, playback, in_round) = {
            let guard = self.inner.read().await;
            (
                guard.voice_enabled,
                guard.playback_state,
                guard.active_round.is_some(),
            )
        };
        match playback {
            _ if !enabled => {}
            PlaybackState::Speaking if in_round => self.speak_current_question(false).await,
            PlaybackState::Speaking | PlaybackState::Idle => {
                self.speak_text("Hello. This is how I will read your questions.".to_string())
                    .await;
            }
            PlaybackState::Listening | PlaybackState::Transcribing => {}
        }
    }

    /// Saves a pick to config.toml so it survives a restart.
    fn remember(&self, key: &str, value: &str) {
        if self.speech.mock_mode {
            return;
        }
        if let Err(err) = VoiceConfig::persist(key, value) {
            tracing::error!(?err, key, "could not save setting");
            self.broadcast_error(format!("Switched, but could not save it: {err:#}"));
        }
    }

    fn broadcast_error(&self, message: String) {
        self.broadcast_json(ServerMessage::Error { message });
    }

    /// Streams spoken text over the broadcast channel as binary f32 PCM frames.
    pub async fn speak_text(self: &Arc<Self>, script: String) {
        self.cancel_tts().await;
        let token = CancellationToken::new();
        {
            let mut guard = self.inner.write().await;
            guard.tts_cancel = Some(token.clone());
            guard.playback_state = PlaybackState::Speaking;
        }
        self.broadcast_snapshot().await;

        let state = Arc::clone(self);
        tokio::spawn(async move {
            let utterance_id = Uuid::new_v4().to_string();
            let tts = state.speech.tts();
            let sample_rate = tts.sample_rate();
            state.broadcast_json(ServerMessage::TtsStreamStart {
                sample_rate,
                utterance_id: utterance_id.clone(),
            });

            let (pcm_tx, mut pcm_rx) = mpsc::channel::<Vec<f32>>(16);
            let synth_cancel = token.clone();
            let synth_task = tokio::spawn(async move {
                if let Err(err) = tts.synthesize_stream(&script, pcm_tx, synth_cancel).await {
                    tracing::error!(?err, "TTS synthesis error");
                }
            });

            while let Some(chunk) = pcm_rx.recv().await {
                if token.is_cancelled() {
                    break;
                }
                let mut frame = Vec::with_capacity(1 + chunk.len() * 4);
                frame.push(BINARY_FRAME_PCM_F32);
                for sample in chunk {
                    frame.extend_from_slice(&sample.to_le_bytes());
                }
                let _ = state.tx.send(OutboundFrame::Binary(frame));
            }

            let _ = synth_task.await;
            let was_cancelled = token.is_cancelled();
            state.broadcast_json(ServerMessage::TtsStreamEnd {
                utterance_id,
                cancelled: was_cancelled,
            });

            let mut guard = state.inner.write().await;
            // A cancelled readout may already have been replaced by a newer one.
            if !was_cancelled && guard.playback_state == PlaybackState::Speaking {
                guard.playback_state = PlaybackState::Idle;
            }
            drop(guard);
            state.broadcast_snapshot().await;
        });
    }

    pub fn build_question_script(
        req: &GrillRoundRequest,
        index: usize,
        include_intro: bool,
        options_only: bool,
    ) -> String {
        let Some(q) = req.questions.get(index) else {
            return String::new();
        };
        let mut parts = Vec::new();
        if include_intro {
            if let Some(intro) = &req.round_intro_spoken {
                parts.push(intro.trim().to_string());
            } else {
                parts.push(format!(
                    "Round {}. {} {}.",
                    req.round_number,
                    req.questions.len(),
                    if req.questions.len() == 1 {
                        "question"
                    } else {
                        "questions"
                    }
                ));
            }
        }
        if !options_only {
            parts.push(format!(
                "Question {} of {}: {}.",
                index + 1,
                req.questions.len(),
                q.title
            ));
            parts.push(q.body_spoken.trim().to_string());
        }
        if !q.options.is_empty() {
            for opt in &q.options {
                parts.push(format!("Option {}: {}.", opt.id, opt.spoken.trim()));
            }
        }
        if let Some(rec) = &q.recommendation {
            parts.push(format!("Recommendation: {}.", rec.summary_spoken.trim()));
        }
        parts.join(" ")
    }

    pub async fn enqueue_round(
        self: &Arc<Self>,
        req: GrillRoundRequest,
        responder: Option<oneshot::Sender<GrillRoundResponse>>,
    ) -> Result<(), GrillRoundResponse> {
        let mut guard = self.inner.write().await;
        if !guard.voice_enabled || (responder.is_some() && guard.connected_clients == 0) {
            return Err(GrillRoundResponse {
                status: RoundStatus::FallbackToText,
                answers: vec![],
            });
        }

        if let Some(mut old) = guard.active_round.take() {
            if let Some(tx) = old.responder.take() {
                let _ = tx.send(GrillRoundResponse {
                    status: RoundStatus::Cancelled,
                    answers: vec![],
                });
            }
        }

        let script = Self::build_question_script(&req, 0, true, false);
        guard.status_banner = None;
        guard.active_round = Some(PendingRound {
            round_id: Uuid::new_v4().to_string(),
            request: req,
            current_index: 0,
            answers: HashMap::new(),
            responder,
        });
        drop(guard);

        self.broadcast_earcon(EarconKind::NewRound);
        self.broadcast_snapshot().await;
        if !script.is_empty() {
            self.speak_text(script).await;
        }
        Ok(())
    }

    pub async fn finish_round(self: &Arc<Self>, status: RoundStatus) {
        self.cancel_tts().await;
        let mut guard = self.inner.write().await;
        if let Some(mut pending) = guard.active_round.take() {
            let answers = pending
                .request
                .questions
                .iter()
                .filter_map(|q| pending.answers.remove(&q.id))
                .collect();
            if let Some(tx) = pending.responder.take() {
                let _ = tx.send(GrillRoundResponse { status, answers });
            }
            guard.status_banner = Some(match status {
                RoundStatus::Completed => "Round submitted — waiting for agent...".to_string(),
                RoundStatus::Cancelled => "Round cancelled.".to_string(),
                RoundStatus::FallbackToText => "Switched to keyboard mode.".to_string(),
            });
        }
        drop(guard);
        if status == RoundStatus::Completed {
            self.broadcast_earcon(EarconKind::RoundSubmitted);
        }
        self.broadcast_snapshot().await;
    }

    pub async fn speak_current_question(self: &Arc<Self>, options_only: bool) {
        let script = {
            let guard = self.inner.read().await;
            guard.active_round.as_ref().map(|r| {
                Self::build_question_script(&r.request, r.current_index, false, options_only)
            })
        };
        if let Some(text) = script {
            if !text.is_empty() {
                self.speak_text(text).await;
            }
        }
    }
}
