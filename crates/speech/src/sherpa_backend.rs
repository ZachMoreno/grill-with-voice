use crate::config::VoiceConfig;
use crate::registry::{ModelKind, find_model, kokoro_speaker_id, model_path};
use crate::sentence::split_sentences;
use crate::traits::{SttEngine, TranscriptEvent, TtsEngine};
use anyhow::{Context, bail};
use async_trait::async_trait;
use sherpa_onnx::{
    OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig, OfflineTts,
    OfflineTtsConfig, OfflineTtsKokoroModelConfig, OfflineTtsModelConfig, OnlineRecognizer,
    OnlineRecognizerConfig, OnlineTransducerModelConfig, SileroVadModelConfig,
    VadModelConfig, VoiceActivityDetector,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Max utterance chunk fed to Parakeet TDT to prevent RAM spikes and accuracy drift.
const PARAKEET_MAX_CHUNK_SAMPLES: usize = 16_000 * 18;

fn resolve_file(dir: &Path, candidates: &[&str]) -> anyhow::Result<String> {
    for name in candidates {
        let p = dir.join(name);
        if p.exists() {
            return Ok(p.to_string_lossy().into_owned());
        }
    }
    bail!(
        "none of {:?} found inside model directory {}",
        candidates,
        dir.display()
    );
}

/// Offline NeMo Transducer STT (NVIDIA Parakeet TDT v2 / v3) paired with optional Silero VAD segmentation.
pub struct ParakeetSttEngine {
    model_id: String,
    recognizer: Arc<OfflineRecognizer>,
    vad_model_path: Option<PathBuf>,
    vad_threshold: f32,
}

impl ParakeetSttEngine {
    pub fn load(models_dir: &Path, cfg: &VoiceConfig) -> anyhow::Result<Self> {
        let spec = find_model(&cfg.stt_model)
            .with_context(|| format!("unknown STT model '{}'", cfg.stt_model))?;
        let dir = model_path(models_dir, spec);
        if !dir.exists() {
            bail!(
                "STT model '{}' is not installed. Run `grill-with-voice models pull {}`",
                cfg.stt_model,
                cfg.stt_model
            );
        }

        let mut rec_cfg = OfflineRecognizerConfig::default();
        rec_cfg.model_config.transducer = OfflineTransducerModelConfig {
            encoder: Some(resolve_file(&dir, &["encoder.int8.onnx", "encoder.onnx"])?),
            decoder: Some(resolve_file(&dir, &["decoder.int8.onnx", "decoder.onnx"])?),
            joiner: Some(resolve_file(&dir, &["joiner.int8.onnx", "joiner.onnx"])?),
        };
        rec_cfg.model_config.tokens = Some(resolve_file(&dir, &["tokens.txt"])?);
        rec_cfg.model_config.model_type = Some("nemo_transducer".to_string());
        rec_cfg.model_config.num_threads = cfg.num_threads;
        rec_cfg.model_config.provider = Some(cfg.provider.clone());
        rec_cfg.decoding_method = Some("greedy_search".to_string());

        let recognizer = OfflineRecognizer::create(&rec_cfg)
            .context("failed to initialize sherpa-onnx OfflineRecognizer (Parakeet TDT)")?;

        let vad_path = find_model("silero-vad")
            .map(|s| model_path(models_dir, s))
            .filter(|p| p.exists());

        Ok(Self {
            model_id: cfg.stt_model.clone(),
            recognizer: Arc::new(recognizer),
            vad_model_path: vad_path,
            vad_threshold: cfg.vad_threshold,
        })
    }

    fn decode_segment(recognizer: &OfflineRecognizer, samples: &[f32]) -> String {
        if samples.len() < 1_600 {
            return String::new();
        }
        let stream = recognizer.create_stream();
        stream.accept_waveform(16_000, samples);
        recognizer.decode(&stream);
        stream
            .get_result()
            .map(|r| r.text.trim().to_string())
            .unwrap_or_default()
    }
}

#[async_trait]
impl SttEngine for ParakeetSttEngine {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn supports_streaming(&self) -> bool {
        false
    }

    async fn transcribe_stream(
        &self,
        mut pcm_rx: mpsc::Receiver<Vec<f32>>,
        events_tx: mpsc::Sender<TranscriptEvent>,
    ) -> anyhow::Result<()> {
        let mut full_audio = Vec::new();
        while let Some(chunk) = pcm_rx.recv().await {
            full_audio.extend_from_slice(&chunk);
        }

        let recognizer = Arc::clone(&self.recognizer);
        let vad_path = self.vad_model_path.clone();
        let vad_threshold = self.vad_threshold;

        let transcript = tokio::task::spawn_blocking(move || -> String {
            if full_audio.is_empty() {
                return String::new();
            }

            if let Some(vad_file) = vad_path {
                let mut vad_cfg = VadModelConfig::default();
                vad_cfg.silero_vad = SileroVadModelConfig {
                    model: Some(vad_file.to_string_lossy().into_owned()),
                    threshold: vad_threshold,
                    min_silence_duration: 0.45,
                    min_speech_duration: 0.2,
                    max_speech_duration: 18.0,
                    window_size: 512,
                };
                vad_cfg.sample_rate = 16_000;
                vad_cfg.num_threads = 1;

                if let Some(vad) = VoiceActivityDetector::create(&vad_cfg, 30.0) {
                    for win in full_audio.chunks(512) {
                        vad.accept_waveform(win);
                    }
                    vad.flush();

                    let mut pieces = Vec::new();
                    while !vad.is_empty() {
                        if let Some(seg) = vad.front() {
                            let text = Self::decode_segment(&recognizer, seg.samples());
                            if !text.is_empty() {
                                pieces.push(text);
                            }
                        }
                        vad.pop();
                    }
                    if !pieces.is_empty() {
                        return pieces.join(" ");
                    }
                }
            }

            full_audio
                .chunks(PARAKEET_MAX_CHUNK_SAMPLES)
                .map(|slice| Self::decode_segment(&recognizer, slice))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .await?;

        let _ = events_tx.send(TranscriptEvent::Final(transcript)).await;
        Ok(())
    }
}

/// True Streaming NeMo Transducer STT (NVIDIA Nemotron Speech Streaming 0.6B).
pub struct NemotronStreamingSttEngine {
    model_id: String,
    recognizer: Arc<OnlineRecognizer>,
}

impl NemotronStreamingSttEngine {
    pub fn load(models_dir: &Path, cfg: &VoiceConfig) -> anyhow::Result<Self> {
        let spec = find_model(&cfg.stt_model)
            .with_context(|| format!("unknown STT model '{}'", cfg.stt_model))?;
        let dir = model_path(models_dir, spec);
        if !dir.exists() {
            bail!(
                "STT model '{}' is not installed. Run `grill-with-voice models pull {}`",
                cfg.stt_model,
                cfg.stt_model
            );
        }

        let mut rec_cfg = OnlineRecognizerConfig::default();
        rec_cfg.model_config.transducer = OnlineTransducerModelConfig {
            encoder: Some(resolve_file(&dir, &["encoder.int8.onnx", "encoder.onnx"])?),
            decoder: Some(resolve_file(&dir, &["decoder.int8.onnx", "decoder.onnx"])?),
            joiner: Some(resolve_file(&dir, &["joiner.int8.onnx", "joiner.onnx"])?),
        };
        rec_cfg.model_config.tokens = Some(resolve_file(&dir, &["tokens.txt"])?);
        rec_cfg.model_config.num_threads = cfg.num_threads;
        rec_cfg.model_config.provider = Some(cfg.provider.clone());
        rec_cfg.decoding_method = Some("greedy_search".to_string());
        rec_cfg.enable_endpoint = true;

        let recognizer = OnlineRecognizer::create(&rec_cfg)
            .context("failed to initialize sherpa-onnx OnlineRecognizer (Nemotron Streaming)")?;

        Ok(Self {
            model_id: cfg.stt_model.clone(),
            recognizer: Arc::new(recognizer),
        })
    }
}

#[async_trait]
impl SttEngine for NemotronStreamingSttEngine {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn supports_streaming(&self) -> bool {
        true
    }

    async fn transcribe_stream(
        &self,
        mut pcm_rx: mpsc::Receiver<Vec<f32>>,
        events_tx: mpsc::Sender<TranscriptEvent>,
    ) -> anyhow::Result<()> {
        let recognizer = Arc::clone(&self.recognizer);
        let (sync_tx, sync_rx) = std::sync::mpsc::channel::<Vec<f32>>();
        let events_tx_clone = events_tx.clone();

        let decode_handle = tokio::task::spawn_blocking(move || {
            let stream = recognizer.create_stream();
            let mut committed_segments: Vec<String> = Vec::new();
            let mut last_partial = String::new();

            while let Ok(chunk) = sync_rx.recv() {
                stream.accept_waveform(16_000, &chunk);
                while recognizer.is_ready(&stream) {
                    recognizer.decode(&stream);
                }
                if let Some(res) = recognizer.get_result(&stream) {
                    let live = res.text.trim();
                    let combined = if committed_segments.is_empty() {
                        live.to_string()
                    } else if live.is_empty() {
                        committed_segments.join(" ")
                    } else {
                        format!("{} {}", committed_segments.join(" "), live)
                    };
                    if combined != last_partial && !combined.is_empty() {
                        last_partial = combined.clone();
                        let _ = events_tx_clone.blocking_send(TranscriptEvent::Partial(combined));
                    }
                    if recognizer.is_endpoint(&stream) {
                        if !live.is_empty() {
                            committed_segments.push(live.to_string());
                        }
                        recognizer.reset(&stream);
                    }
                }
            }

            stream.accept_waveform(16_000, &vec![0.0f32; 6_400]);
            stream.input_finished();
            while recognizer.is_ready(&stream) {
                recognizer.decode(&stream);
            }
            if let Some(res) = recognizer.get_result(&stream) {
                let tail = res.text.trim();
                if !tail.is_empty() {
                    committed_segments.push(tail.to_string());
                }
            }

            committed_segments.join(" ")
        });

        while let Some(chunk) = pcm_rx.recv().await {
            if sync_tx.send(chunk).is_err() {
                break;
            }
        }
        drop(sync_tx);

        let final_text = decode_handle.await?;
        let _ = events_tx.send(TranscriptEvent::Final(final_text)).await;
        Ok(())
    }
}

/// Sentence-streamed Kokoro TTS backed by `sherpa-onnx::OfflineTts`.
pub struct KokoroTtsEngine {
    model_id: String,
    voice_name: String,
    speaker_id: i32,
    speed: f32,
    sample_rate: u32,
    tts: Arc<Mutex<OfflineTts>>,
}

impl KokoroTtsEngine {
    pub fn load(models_dir: &Path, cfg: &VoiceConfig) -> anyhow::Result<Self> {
        let spec = find_model(&cfg.tts_model)
            .with_context(|| format!("unknown TTS model '{}'", cfg.tts_model))?;
        let dir = model_path(models_dir, spec);
        if !dir.exists() {
            bail!(
                "TTS model '{}' is not installed. Run `grill-with-voice models pull {}`",
                cfg.tts_model,
                cfg.tts_model
            );
        }

        let mut tts_cfg = OfflineTtsConfig::default();
        tts_cfg.model = OfflineTtsModelConfig {
            kokoro: OfflineTtsKokoroModelConfig {
                model: Some(resolve_file(&dir, &["model.onnx", "model.int8.onnx"])?),
                voices: Some(resolve_file(&dir, &["voices.bin"])?),
                tokens: Some(resolve_file(&dir, &["tokens.txt"])?),
                lexicon: Some(resolve_file(&dir, &["lexicon-en-us.txt"]).context(
                    "Kokoro lexicon missing. Run `grill-with-voice models pull kokoro-en-v0_19`",
                )?),
                length_scale: 1.0,
                ..Default::default()
            },
            num_threads: cfg.num_threads,
            provider: Some(cfg.provider.clone()),
            ..Default::default()
        };

        let tts = OfflineTts::create(&tts_cfg)
            .context("failed to initialize sherpa-onnx OfflineTts (Kokoro)")?;
        let sample_rate = tts.sample_rate().max(16_000) as u32;

        Ok(Self {
            model_id: cfg.tts_model.clone(),
            voice_name: cfg.tts_voice.clone(),
            speaker_id: kokoro_speaker_id(&cfg.tts_voice),
            speed: cfg.tts_speed,
            sample_rate,
            tts: Arc::new(Mutex::new(tts)),
        })
    }
}

#[async_trait]
impl TtsEngine for KokoroTtsEngine {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn voice_name(&self) -> &str {
        &self.voice_name
    }

    fn with_voice(&self, voice: &str) -> Arc<dyn TtsEngine> {
        Arc::new(Self {
            model_id: self.model_id.clone(),
            voice_name: voice.to_string(),
            speaker_id: kokoro_speaker_id(voice),
            speed: self.speed,
            sample_rate: self.sample_rate,
            tts: Arc::clone(&self.tts),
        })
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    async fn synthesize_stream(
        &self,
        text: &str,
        pcm_tx: mpsc::Sender<Vec<f32>>,
        cancel: CancellationToken,
    ) -> anyhow::Result<()> {
        let sentences = split_sentences(text);
        let speaker_id = self.speaker_id;
        let speed = self.speed;

        for sentence in sentences {
            if cancel.is_cancelled() {
                break;
            }
            let tts = Arc::clone(&self.tts);
            let samples = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<f32>> {
                let guard = tts.lock().map_err(|_| anyhow::anyhow!("TTS mutex poisoned"))?;
                let gen_cfg = sherpa_onnx::GenerationConfig {
                    sid: speaker_id,
                    speed,
                    ..Default::default()
                };
                let audio = guard
                    .generate_with_config(
                        &sentence,
                        &gen_cfg,
                        None::<fn(&[f32], f32) -> bool>,
                    )
                    .context("Kokoro TTS generation failed")?;
                Ok(audio.samples().to_vec())
            })
            .await??;

            if cancel.is_cancelled() {
                break;
            }
            if !samples.is_empty() && pcm_tx.send(samples).await.is_err() {
                break;
            }
        }
        Ok(())
    }
}

pub fn load_stt_engine(models_dir: &Path, cfg: &VoiceConfig) -> anyhow::Result<Arc<dyn SttEngine>> {
    let spec = find_model(&cfg.stt_model)
        .with_context(|| format!("unknown STT model '{}'", cfg.stt_model))?;
    match spec.kind {
        ModelKind::SttOffline => Ok(Arc::new(ParakeetSttEngine::load(models_dir, cfg)?)),
        ModelKind::SttStreaming => Ok(Arc::new(NemotronStreamingSttEngine::load(models_dir, cfg)?)),
        other => bail!("model '{}' has kind {:?}, expected an STT model", cfg.stt_model, other),
    }
}

pub fn load_tts_engine(models_dir: &Path, cfg: &VoiceConfig) -> anyhow::Result<Arc<dyn TtsEngine>> {
    let spec = find_model(&cfg.tts_model)
        .with_context(|| format!("unknown TTS model '{}'", cfg.tts_model))?;
    if spec.kind != ModelKind::Tts {
        bail!("model '{}' is not a TTS model", cfg.tts_model);
    }
    Ok(Arc::new(KokoroTtsEngine::load(models_dir, cfg)?))
}
