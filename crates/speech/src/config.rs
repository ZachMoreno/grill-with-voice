use anyhow::Context;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConfig {
    /// Default bind address for the local daemon
    #[serde(default = "default_bind_addr")]
    pub bind_addr: String,
    /// STT model ID from the model registry
    #[serde(default = "default_stt_model")]
    pub stt_model: String,
    /// TTS model ID from the model registry
    #[serde(default = "default_tts_model")]
    pub tts_model: String,
    /// Kokoro voice name (e.g. af_bella, am_michael, bf_emma)
    #[serde(default = "default_tts_voice")]
    pub tts_voice: String,
    /// TTS speaking rate multiplier (0.5 .. 2.0)
    #[serde(default = "default_tts_speed")]
    pub tts_speed: f32,
    /// Execution provider passed to ONNX Runtime ("cpu", "coreml", "cuda")
    #[serde(default = "default_provider")]
    pub provider: String,
    /// Inference threads (0 = auto)
    #[serde(default = "default_num_threads")]
    pub num_threads: i32,
    /// Silero VAD speech threshold (0.0 .. 1.0)
    #[serde(default = "default_vad_threshold")]
    pub vad_threshold: f32,
    /// Extra hostnames the daemon answers to besides loopback names, such as a
    /// Tailscale Serve name or a local HTTPS proxy's name. Requests carrying any
    /// other `Host` are refused, which stops DNS rebinding.
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
}

fn default_bind_addr() -> String {
    "127.0.0.1:4190".to_string()
}
fn default_stt_model() -> String {
    "parakeet-tdt-0.6b-v2".to_string()
}
fn default_tts_model() -> String {
    "kokoro-en-v0_19".to_string()
}
fn default_tts_voice() -> String {
    "af_bella".to_string()
}
fn default_tts_speed() -> f32 {
    1.05
}
fn default_provider() -> String {
    "cpu".to_string()
}
fn default_num_threads() -> i32 {
    4
}
fn default_vad_threshold() -> f32 {
    0.5
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            bind_addr: default_bind_addr(),
            stt_model: default_stt_model(),
            tts_model: default_tts_model(),
            tts_voice: default_tts_voice(),
            tts_speed: default_tts_speed(),
            provider: default_provider(),
            num_threads: default_num_threads(),
            vad_threshold: default_vad_threshold(),
            allowed_hosts: Vec::new(),
        }
    }
}

impl VoiceConfig {
    pub fn project_dirs() -> anyhow::Result<ProjectDirs> {
        ProjectDirs::from("dev", "grill-with-voice", "grill-with-voice")
            .context("unable to determine platform config/data directories")
    }

    pub fn config_path() -> anyhow::Result<PathBuf> {
        Ok(Self::project_dirs()?.config_dir().join("config.toml"))
    }

    pub fn models_dir() -> anyhow::Result<PathBuf> {
        Ok(Self::project_dirs()?.data_dir().join("models"))
    }

    pub fn load_or_default() -> anyhow::Result<Self> {
        let path = Self::config_path()?;
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read config at {}", path.display()))?;
        let cfg: Self = toml::from_str(&raw)
            .with_context(|| format!("failed to parse TOML at {}", path.display()))?;
        Ok(cfg)
    }

    /// Writes one setting into config.toml, keeping the user's other lines and comments.
    pub fn persist(key: &str, value: &str) -> anyhow::Result<()> {
        let path = Self::config_path()?;
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("failed to read config at {}", path.display()));
            }
        };
        let updated = set_key(&raw, key, value)
            .with_context(|| format!("failed to parse TOML at {}", path.display()))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, updated)
            .with_context(|| format!("failed to write config at {}", path.display()))
    }

    pub fn save(&self) -> anyhow::Result<PathBuf> {
        let path = Self::config_path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let serialized = toml::to_string_pretty(self)?;
        std::fs::write(&path, serialized)?;
        Ok(path)
    }
}

fn set_key(raw: &str, key: &str, value: &str) -> anyhow::Result<String> {
    let mut doc: toml_edit::DocumentMut = raw.parse()?;
    doc[key] = toml_edit::value(value);
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_key_keeps_other_lines_and_comments() {
        let raw = "# my hosts\nallowed_hosts = [\"a.example\"]\ntts_voice = \"af_sky\"\n";
        let out = set_key(raw, "tts_voice", "bm_lewis").unwrap();
        let out = set_key(&out, "stt_model", "parakeet-tdt-0.6b-v3").unwrap();
        assert!(out.starts_with("# my hosts\nallowed_hosts = [\"a.example\"]\n"));

        let cfg: VoiceConfig = toml::from_str(&out).unwrap();
        assert_eq!(cfg.tts_voice, "bm_lewis");
        assert_eq!(cfg.stt_model, "parakeet-tdt-0.6b-v3");
    }
}
