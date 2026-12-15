pub mod config;
pub mod mock_backend;
pub mod registry;
pub mod sentence;
#[cfg(feature = "sherpa")]
pub mod sherpa_backend;
pub mod traits;

use std::sync::Arc;

pub struct SpeechRuntime {
    pub stt: Arc<dyn traits::SttEngine>,
    pub tts: Arc<dyn traits::TtsEngine>,
    pub mock_mode: bool,
}

impl SpeechRuntime {
    pub fn initialize(cfg: &config::VoiceConfig, force_mock: bool) -> anyhow::Result<Self> {
        if force_mock {
            tracing::info!("initializing mock speech backend (--mock)");
            return Ok(Self {
                stt: Arc::new(mock_backend::MockSttEngine),
                tts: Arc::new(mock_backend::MockTtsEngine),
                mock_mode: true,
            });
        }

        #[cfg(feature = "sherpa")]
        {
            let models_dir = config::VoiceConfig::models_dir()?;
            let stt = sherpa_backend::load_stt_engine(&models_dir, cfg)?;
            let tts = sherpa_backend::load_tts_engine(&models_dir, cfg)?;
            return Ok(Self {
                stt,
                tts,
                mock_mode: false,
            });
        }

        #[cfg(not(feature = "sherpa"))]
        {
            let _ = cfg;
            tracing::warn!(
                "built without `sherpa` feature; falling back to mock speech backend"
            );
            Ok(Self {
                stt: Arc::new(mock_backend::MockSttEngine),
                tts: Arc::new(mock_backend::MockTtsEngine),
                mock_mode: true,
            })
        }
    }
}
