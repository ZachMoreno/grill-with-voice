use grill_with_voice_protocol::{
    ActiveRoundView, BINARY_FRAME_PCM_F32, DaemonSnapshot, EarconKind, GrillAnswer,
    GrillQuestion, GrillRoundRequest, GrillRoundResponse, PlaybackState, RoundStatus, RuntimeInfo,
    ServerMessage,
};
use grill_with_voice_speech::SpeechRuntime;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{RwLock, broadcast, mpsc, oneshot};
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
            }),
            tx,
        })
    }

    pub fn runtime_info(&self) -> RuntimeInfo {
        RuntimeInfo {
            stt_model: self.speech.stt.model_id().to_string(),
            stt_streaming: self.speech.stt.supports_streaming(),
            tts_model: self.speech.tts.model_id().to_string(),
            tts_voice: self.speech.tts.voice_name().to_string(),
            tts_sample_rate: self.speech.tts.sample_rate(),
            mock_mode: self.speech.mock_mode,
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
            runtime: self.runtime_info(),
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
            let sample_rate = state.speech.tts.sample_rate();
            state.broadcast_json(ServerMessage::TtsStreamStart {
                sample_rate,
                utterance_id: utterance_id.clone(),
            });

            let (pcm_tx, mut pcm_rx) = mpsc::channel::<Vec<f32>>(16);
            let tts = Arc::clone(&state.speech.tts);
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
            if guard.playback_state == PlaybackState::Speaking {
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
