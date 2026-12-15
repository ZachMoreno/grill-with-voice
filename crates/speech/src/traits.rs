use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub enum TranscriptEvent {
    Partial(String),
    Final(String),
}

#[async_trait]
pub trait SttEngine: Send + Sync {
    fn model_id(&self) -> &str;
    fn supports_streaming(&self) -> bool;

    /// Consumes 16kHz mono f32 PCM frames from `pcm_rx` until `pcm_rx` closes,
    /// emitting optional `Partial` updates and a final `Final` transcript.
    async fn transcribe_stream(
        &self,
        pcm_rx: mpsc::Receiver<Vec<f32>>,
        events_tx: mpsc::Sender<TranscriptEvent>,
    ) -> anyhow::Result<()>;
}

#[async_trait]
pub trait TtsEngine: Send + Sync {
    fn model_id(&self) -> &str;
    fn voice_name(&self) -> &str;
    fn sample_rate(&self) -> u32;

    /// Streams f32 mono PCM chunks sentence-by-sentence into `pcm_tx`.
    /// Stops promptly when `cancel` is triggered (barge-in).
    async fn synthesize_stream(
        &self,
        text: &str,
        pcm_tx: mpsc::Sender<Vec<f32>>,
        cancel: CancellationToken,
    ) -> anyhow::Result<()>;
}
