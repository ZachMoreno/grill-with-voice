use anyhow::{Context, bail};
use bzip2::read::BzDecoder;
use futures_util::StreamExt;
use std::io::Write;
use std::path::{Path, PathBuf};
use tar::Archive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKind {
    SttOffline,
    SttStreaming,
    Tts,
    Vad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    TarBz2,
    SingleFile,
}

#[derive(Debug, Clone)]
pub struct ModelSpec {
    pub id: &'static str,
    /// Short name for pickers
    pub label: &'static str,
    pub kind: ModelKind,
    pub description: &'static str,
    /// Download size
    pub approx_size_mb: u32,
    pub url: &'static str,
    pub format: ArchiveFormat,
    /// Expected extracted directory name (or filename for SingleFile) inside models_dir
    pub local_entry: &'static str,
}

pub const MODEL_REGISTRY: &[ModelSpec] = &[
    ModelSpec {
        id: "parakeet-tdt-0.6b-v2",
        label: "Parakeet v2 · English",
        kind: ModelKind::SttOffline,
        description: "NVIDIA Parakeet TDT 0.6B v2 (int8) — Top English accuracy with punctuation",
        approx_size_mb: 460,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8.tar.bz2",
        format: ArchiveFormat::TarBz2,
        local_entry: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8",
    },
    ModelSpec {
        id: "parakeet-tdt-0.6b-v3",
        label: "Parakeet v3 · 25 languages",
        kind: ModelKind::SttOffline,
        description: "NVIDIA Parakeet TDT 0.6B v3 (int8) — 25 European languages",
        approx_size_mb: 466,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
        format: ArchiveFormat::TarBz2,
        local_entry: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8",
    },
    ModelSpec {
        id: "nemotron-streaming-0.6b-560ms",
        label: "Nemotron · live captions",
        kind: ModelKind::SttStreaming,
        description: "NVIDIA Nemotron Speech Streaming 0.6B (560ms chunks, int8) — Live streaming captions",
        approx_size_mb: 443,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemotron-speech-streaming-en-0.6b-560ms-int8-2026-04-25.tar.bz2",
        format: ArchiveFormat::TarBz2,
        local_entry: "sherpa-onnx-nemotron-speech-streaming-en-0.6b-560ms-int8-2026-04-25",
    },
    ModelSpec {
        id: "nemotron-streaming-0.6b-160ms",
        label: "Nemotron · fastest captions",
        kind: ModelKind::SttStreaming,
        description: "NVIDIA Nemotron Speech Streaming 0.6B (160ms chunks, int8) — Ultra-low latency streaming",
        approx_size_mb: 443,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemotron-speech-streaming-en-0.6b-160ms-int8-2026-04-25.tar.bz2",
        format: ArchiveFormat::TarBz2,
        local_entry: "sherpa-onnx-nemotron-speech-streaming-en-0.6b-160ms-int8-2026-04-25",
    },
    ModelSpec {
        id: "kokoro-en-v0_19",
        label: "Kokoro · English",
        kind: ModelKind::Tts,
        description: "Kokoro English v0.19 (11 voices, 24kHz, Apache-2.0)",
        approx_size_mb: 305,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-en-v0_19.tar.bz2",
        format: ArchiveFormat::TarBz2,
        local_entry: "kokoro-en-v0_19",
    },
    ModelSpec {
        id: "silero-vad",
        label: "Silero VAD",
        kind: ModelKind::Vad,
        description: "Silero VAD ONNX — Voice activity detection & chunk segmentation",
        approx_size_mb: 1,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx",
        format: ArchiveFormat::SingleFile,
        local_entry: "silero_vad.onnx",
    },
];

pub const DEFAULT_MODEL_IDS: &[&str] = &[
    "parakeet-tdt-0.6b-v2",
    "kokoro-en-v0_19",
    "silero-vad",
];

pub fn stt_models() -> impl Iterator<Item = &'static ModelSpec> {
    MODEL_REGISTRY
        .iter()
        .filter(|m| matches!(m.kind, ModelKind::SttOffline | ModelKind::SttStreaming))
}

#[derive(Debug, Clone, Copy)]
pub struct VoiceSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
}

const fn voice(id: &'static str, label: &'static str, group: &'static str) -> VoiceSpec {
    VoiceSpec { id, label, group }
}

/// Voices bundled in `kokoro-en-v0_19`. A voice's position is its sherpa-onnx speaker ID.
pub const KOKORO_VOICES: &[VoiceSpec] = &[
    voice("af", "Bella + Sarah blend", "American, female"),
    voice("af_bella", "Bella", "American, female"),
    voice("af_nicole", "Nicole", "American, female"),
    voice("af_sarah", "Sarah", "American, female"),
    voice("af_sky", "Sky", "American, female"),
    voice("am_adam", "Adam", "American, male"),
    voice("am_michael", "Michael", "American, male"),
    voice("bf_emma", "Emma", "British, female"),
    voice("bf_isabella", "Isabella", "British, female"),
    voice("bm_george", "George", "British, male"),
    voice("bm_lewis", "Lewis", "British, male"),
];

/// A voice's speaker ID. Also takes a bare number; anything else falls back to Bella.
pub fn kokoro_speaker_id(voice_name: &str) -> i32 {
    KOKORO_VOICES
        .iter()
        .position(|v| v.id == voice_name)
        .map(|i| i as i32)
        .unwrap_or_else(|| voice_name.parse().unwrap_or(1))
}

/// Files a model needs beyond its archive, fetched into the model's directory.
/// sherpa-onnx >= 2.0 no longer phonemizes with espeak-ng, so Kokoro needs a lexicon.
pub fn extra_files(id: &str) -> &'static [(&'static str, &'static str)] {
    match id {
        "kokoro-en-v0_19" => &[(
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/lexicon-en-us.txt",
            "lexicon-en-us.txt",
        )],
        _ => &[],
    }
}

fn http_client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("grill-with-voice/0.1")
        // A stalled download must fail rather than hang.
        .read_timeout(std::time::Duration::from_secs(60))
        .build()
}

async fn fetch_extra_files(target: &Path, id: &str) -> anyhow::Result<()> {
    for (url, name) in extra_files(id) {
        let dest = target.join(name);
        if dest.exists() {
            continue;
        }
        tracing::info!(model = id, url, "downloading extra file");
        let bytes = http_client()?
            .get(*url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let tmp = target.join(format!(".{name}.download"));
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, &dest)?;
    }
    Ok(())
}

pub fn find_model(id: &str) -> Option<&'static ModelSpec> {
    MODEL_REGISTRY.iter().find(|m| m.id == id)
}

pub fn model_path(models_dir: &Path, spec: &ModelSpec) -> PathBuf {
    models_dir.join(spec.local_entry)
}

pub fn is_installed(models_dir: &Path, spec: &ModelSpec) -> bool {
    let path = model_path(models_dir, spec);
    path.exists()
        && extra_files(spec.id)
            .iter()
            .all(|(_, name)| path.join(name).exists())
}

/// Downloads and unpacks a model, reporting whole percentages as they change.
pub async fn download_model(
    models_dir: &Path,
    id: &str,
    on_percent: impl Fn(u8),
) -> anyhow::Result<PathBuf> {
    let spec = find_model(id)
        .with_context(|| format!("unknown model id '{id}'. Run `grill-with-voice models list`"))?;

    std::fs::create_dir_all(models_dir)?;
    let target = model_path(models_dir, spec);
    if target.exists() {
        fetch_extra_files(&target, spec.id).await?;
        tracing::info!(model = spec.id, path = %target.display(), "model already installed");
        return Ok(target);
    }

    tracing::info!(model = spec.id, url = spec.url, "downloading model");
    let resp = http_client()?.get(spec.url).send().await?.error_for_status()?;
    let total_bytes = resp.content_length();

    let tmp_path = models_dir.join(format!(".{}.download", spec.id));
    let mut file = std::fs::File::create(&tmp_path)?;
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_logged_mb: u64 = 0;
    let mut last_percent: u8 = 0;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        file.write_all(&bytes)?;
        downloaded += bytes.len() as u64;
        if let Some(total) = total_bytes.filter(|t| *t > 0) {
            let percent = (downloaded * 100 / total).min(100) as u8;
            if percent != last_percent {
                last_percent = percent;
                on_percent(percent);
            }
        }
        let mb = downloaded / (1024 * 1024);
        if mb >= last_logged_mb + 25 {
            last_logged_mb = mb;
            if let Some(total) = total_bytes {
                eprintln!(
                    "  [{}] {} MB / {} MB",
                    spec.id,
                    mb,
                    total / (1024 * 1024)
                );
            } else {
                eprintln!("  [{}] {} MB", spec.id, mb);
            }
        }
    }
    file.flush()?;
    drop(file);

    match spec.format {
        ArchiveFormat::SingleFile => {
            std::fs::rename(&tmp_path, &target)?;
        }
        ArchiveFormat::TarBz2 => {
            eprintln!("  [{}] extracting archive...", spec.id);
            // Unpack beside the target and move it into place, so an interrupted
            // extraction never looks like an installed model.
            let unpack_dir = models_dir.join(format!(".{}.unpack", spec.id));
            let unpacked = unpack_dir.join(spec.local_entry);
            let target_owned = target.clone();
            let tmp_owned = tmp_path.clone();
            tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                let f = std::fs::File::open(&tmp_owned)?;
                let decoder = BzDecoder::new(f);
                let mut archive = Archive::new(decoder);
                if unpack_dir.exists() {
                    std::fs::remove_dir_all(&unpack_dir)?;
                }
                std::fs::create_dir_all(&unpack_dir)?;
                archive.unpack(&unpack_dir)?;
                if unpacked.exists() {
                    std::fs::rename(&unpacked, &target_owned)?;
                }
                std::fs::remove_dir_all(&unpack_dir)?;
                Ok(())
            })
            .await??;
            let _ = std::fs::remove_file(&tmp_path);
        }
    }

    if target.exists() {
        fetch_extra_files(&target, spec.id).await?;
    }

    if !target.exists() {
        bail!(
            "download completed, but expected path {} was not found",
            target.display()
        );
    }

    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_positions_are_speaker_ids() {
        assert_eq!(kokoro_speaker_id("af"), 0);
        assert_eq!(kokoro_speaker_id("am_michael"), 6);
        assert_eq!(kokoro_speaker_id("bm_lewis"), 10);
        assert_eq!(kokoro_speaker_id("4"), 4);
        assert_eq!(kokoro_speaker_id("nobody"), 1);
    }
}
