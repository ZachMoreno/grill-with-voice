pub mod config;
pub mod mock_backend;
pub mod registry;
pub mod sentence;
#[cfg(feature = "sherpa")]
pub mod sherpa_backend;
pub mod traits;

use config::VoiceConfig;
use std::sync::{Arc, RwLock};
use traits::{SttEngine, TtsEngine};

/// The loaded speech engines. Both can be swapped while the daemon runs; work already
/// in progress keeps the engine it started with.
pub struct SpeechRuntime {
    stt: RwLock<Arc<dyn SttEngine>>,
    tts: RwLock<Arc<dyn TtsEngine>>,
    cfg: VoiceConfig,
    pub mock_mode: bool,
}

impl SpeechRuntime {
    pub fn initialize(cfg: &VoiceConfig, force_mock: bool) -> anyhow::Result<Self> {
        let mock_mode = force_mock || !cfg!(feature = "sherpa");
        if force_mock {
            tracing::info!("initializing mock speech backend (--mock)");
        } else if mock_mode {
            tracing::warn!("built without `sherpa` feature; falling back to mock speech backend");
        }
        Ok(Self {
            stt: RwLock::new(load_stt(cfg, mock_mode)?),
            tts: RwLock::new(load_tts(cfg, mock_mode)?),
            cfg: cfg.clone(),
            mock_mode,
        })
    }

    pub fn stt(&self) -> Arc<dyn SttEngine> {
        Arc::clone(&self.stt.read().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn tts(&self) -> Arc<dyn TtsEngine> {
        Arc::clone(&self.tts.read().unwrap_or_else(|e| e.into_inner()))
    }

    /// Loads an installed STT model and makes it current. Blocks for seconds: call it
    /// from a blocking thread. On failure the previous model stays current.
    pub fn switch_stt(&self, model_id: &str) -> anyhow::Result<()> {
        let cfg = VoiceConfig {
            stt_model: model_id.to_string(),
            ..self.cfg.clone()
        };
        let engine = load_stt(&cfg, self.mock_mode)?;
        *self.stt.write().unwrap_or_else(|e| e.into_inner()) = engine;
        release_freed_memory();
        Ok(())
    }

    /// Changes the speaking voice. The TTS model itself is not reloaded.
    pub fn switch_voice(&self, voice: &str) {
        let mut tts = self.tts.write().unwrap_or_else(|e| e.into_inner());
        *tts = tts.with_voice(voice);
    }
}

/// glibc keeps a dropped model's memory (over 1 GB) for itself unless told to return it.
fn release_freed_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim is thread-safe and only returns memory that is already free.
    unsafe {
        libc::malloc_trim(0);
    }
}

fn load_stt(cfg: &VoiceConfig, mock: bool) -> anyhow::Result<Arc<dyn SttEngine>> {
    #[cfg(feature = "sherpa")]
    if !mock {
        return sherpa_backend::load_stt_engine(&VoiceConfig::models_dir()?, cfg);
    }
    let _ = mock;
    Ok(Arc::new(mock_backend::MockSttEngine {
        model_id: cfg.stt_model.clone(),
    }))
}

fn load_tts(cfg: &VoiceConfig, mock: bool) -> anyhow::Result<Arc<dyn TtsEngine>> {
    #[cfg(feature = "sherpa")]
    if !mock {
        return sherpa_backend::load_tts_engine(&VoiceConfig::models_dir()?, cfg);
    }
    let _ = mock;
    Ok(Arc::new(mock_backend::MockTtsEngine {
        model_id: cfg.tts_model.clone(),
        voice_name: cfg.tts_voice.clone(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_model_and_voice_while_running() {
        let speech = SpeechRuntime::initialize(&VoiceConfig::default(), true).unwrap();
        let in_progress = speech.tts();

        speech.switch_stt("parakeet-tdt-0.6b-v3").unwrap();
        speech.switch_voice("bm_george");

        assert_eq!(speech.stt().model_id(), "parakeet-tdt-0.6b-v3");
        assert_eq!(speech.tts().voice_name(), "bm_george");
        assert_eq!(in_progress.voice_name(), "af_bella");
    }
}
