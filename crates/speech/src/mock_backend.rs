use crate::sentence::split_sentences;
use crate::traits::{SttEngine, TranscriptEvent, TtsEngine};
use async_trait::async_trait;
use std::f32::consts::PI;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub struct MockSttEngine {
    pub model_id: String,
}

#[async_trait]
impl SttEngine for MockSttEngine {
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
        let mut total_samples: usize = 0;
        while let Some(chunk) = pcm_rx.recv().await {
            total_samples += chunk.len();
            if total_samples > 8_000 && total_samples % 16_000 < chunk.len() {
                let secs = total_samples as f32 / 16_000.0;
                let _ = events_tx
                    .send(TranscriptEvent::Partial(format!(
                        "[mock listening... {:.1}s captured]",
                        secs
                    )))
                    .await;
            }
        }
        let secs = total_samples as f32 / 16_000.0;
        let _ = events_tx
            .send(TranscriptEvent::Final(format!(
                "Mock voice response ({:.1}s of audio captured). Switch off --mock to run Parakeet/Nemotron.",
                secs
            )))
            .await;
        Ok(())
    }
}

pub struct MockTtsEngine {
    pub model_id: String,
    pub voice_name: String,
}

#[async_trait]
impl TtsEngine for MockTtsEngine {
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
        })
    }

    fn sample_rate(&self) -> u32 {
        24_000
    }

    async fn synthesize_stream(
        &self,
        text: &str,
        pcm_tx: mpsc::Sender<Vec<f32>>,
        cancel: CancellationToken,
    ) -> anyhow::Result<()> {
        let sentences = split_sentences(text);
        let sr = 24_000usize;

        for (i, _sentence) in sentences.iter().enumerate() {
            if cancel.is_cancelled() {
                break;
            }
            let freq = 440.0 + (i as f32 * 55.0).min(220.0);
            let tone_len = (sr as f32 * 0.16) as usize;
            let mut samples = Vec::with_capacity(tone_len);
            for n in 0..tone_len {
                let t = n as f32 / sr as f32;
                let env = (1.0 - (n as f32 / tone_len as f32)).powi(2);
                samples.push((2.0 * PI * freq * t).sin() * 0.08 * env);
            }
            if pcm_tx.send(samples).await.is_err() {
                break;
            }
            tokio::select! {
                _ = cancel.cancelled() => break,
                _ = tokio::time::sleep(std::time::Duration::from_millis(320)) => {}
            }
        }
        Ok(())
    }
}
