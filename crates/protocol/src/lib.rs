use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Binary WebSocket frame tags (byte 0 of every binary WS message).
pub const BINARY_FRAME_PCM_F32: u8 = 0x01;

/// Input to the `grill_round` MCP tool.
/// Represents one complete `/grilling` frontier round (1..N independent questions).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct GrillRoundRequest {
    /// Optional session or Wayfinder ticket identifier (e.g. "ticket-03-auth")
    #[serde(default)]
    pub session_label: Option<String>,
    /// 1-based frontier round number
    #[serde(default = "default_round_number")]
    pub round_number: u32,
    /// Brief 1-sentence spoken intro for this round
    #[serde(default)]
    pub round_intro_spoken: Option<String>,
    /// Independent frontier questions to walk through in this round
    pub questions: Vec<GrillQuestion>,
}

fn default_round_number() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct GrillQuestion {
    /// Stable ID within the round (e.g. "1", "2", or a short slug)
    pub id: String,
    /// Short heading rendered on question cards and outline rail
    pub title: String,
    /// Full Markdown body (code paths, tradeoffs, context) rendered on screen
    pub body_display: String,
    /// 1-2 natural spoken sentences written for TTS (no Markdown or backticks)
    pub body_spoken: String,
    /// Optional structured choices (empty for open-ended questions)
    #[serde(default)]
    pub options: Vec<GrillOption>,
    /// Optional agent recommendation mirroring `/grilling`'s `➡️` line
    #[serde(default)]
    pub recommendation: Option<Recommendation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct GrillOption {
    pub id: String,
    pub label: String,
    /// Concise spoken summary (under ~15 words)
    pub spoken: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct Recommendation {
    /// Optional option ID if recommending one of the listed options
    #[serde(default)]
    pub option_id: Option<String>,
    pub summary_display: String,
    pub summary_spoken: String,
}

/// Output returned from the `grill_round` MCP tool.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct GrillRoundResponse {
    pub status: RoundStatus,
    pub answers: Vec<GrillAnswer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../web/src/generated/")]
pub enum RoundStatus {
    Completed,
    /// Returned immediately when no voice client is connected or voice mode is paused
    FallbackToText,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct GrillAnswer {
    pub question_id: String,
    #[serde(default)]
    pub accepted_recommendation: bool,
    #[serde(default)]
    pub selected_option_id: Option<String>,
    /// Raw STT transcript or typed note; passed verbatim back to the coding agent
    #[serde(default)]
    pub response_text: Option<String>,
}

/// Fire-and-forget spoken transition announcement between rounds or tickets.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct GrillStatusRequest {
    pub message_spoken: String,
    #[serde(default)]
    pub message_display: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../web/src/generated/")]
pub enum PlaybackState {
    Idle,
    Speaking,
    Listening,
    Transcribing,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct ActiveRoundView {
    pub round_id: String,
    pub request: GrillRoundRequest,
    pub current_index: usize,
    pub answers: Vec<GrillAnswer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct RuntimeInfo {
    pub stt_model: String,
    pub stt_streaming: bool,
    pub tts_model: String,
    pub tts_voice: String,
    pub tts_sample_rate: u32,
    pub mock_mode: bool,
    /// Speech-to-text models the client can pick
    pub stt_options: Vec<SttModelOption>,
    /// Voices the client can pick
    pub voice_options: Vec<VoiceOption>,
    /// Set while another STT model is being downloaded or loaded
    pub stt_change: Option<SttChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct SttModelOption {
    pub id: String,
    pub label: String,
    pub installed: bool,
    pub download_mb: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct VoiceOption {
    pub id: String,
    pub label: String,
    pub group: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct SttChange {
    pub model_id: String,
    /// Download progress; `None` once the model is being loaded
    pub download_percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../web/src/generated/")]
pub struct DaemonSnapshot {
    pub voice_enabled: bool,
    pub connected_clients: usize,
    pub playback_state: PlaybackState,
    pub status_banner: Option<String>,
    pub active_round: Option<ActiveRoundView>,
    pub runtime: RuntimeInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../web/src/generated/")]
pub enum EarconKind {
    NewRound,
    ListeningStart,
    ListeningStop,
    RoundSubmitted,
}

/// Messages sent from the Rust daemon to connected Web/Mobile PWA clients.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../web/src/generated/")]
pub enum ServerMessage {
    Snapshot {
        snapshot: DaemonSnapshot,
    },
    TtsStreamStart {
        sample_rate: u32,
        utterance_id: String,
    },
    TtsStreamEnd {
        utterance_id: String,
        cancelled: bool,
    },
    TranscriptPartial {
        question_id: String,
        text: String,
    },
    TranscriptFinal {
        question_id: String,
        text: String,
        handled_as_command: Option<String>,
    },
    Earcon {
        kind: EarconKind,
    },
    Error {
        message: String,
    },
    Pong,
}

/// Messages sent from Web/Mobile PWA clients to the Rust daemon.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../web/src/generated/")]
pub enum ClientMessage {
    SelectOption {
        question_id: String,
        option_id: String,
        #[serde(default)]
        advance: bool,
    },
    AcceptRecommendation {
        question_id: String,
        #[serde(default)]
        advance: bool,
    },
    SetAnswerText {
        question_id: String,
        text: String,
        #[serde(default)]
        advance: bool,
    },
    Navigate {
        index: usize,
        #[serde(default)]
        speak: bool,
    },
    Replay {
        #[serde(default)]
        options_only: bool,
    },
    BargeIn,
    StartListening,
    StopListening,
    SubmitRound,
    CancelRound,
    SetVoiceEnabled {
        enabled: bool,
    },
    /// Switch the speech-to-text model, downloading it first if needed
    SetSttModel {
        model_id: String,
    },
    SetTtsVoice {
        voice: String,
    },
    Ping,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_bindings() {
        let _ = GrillRoundRequest::export_all();
        let _ = GrillRoundResponse::export_all();
        let _ = GrillStatusRequest::export_all();
        let _ = ServerMessage::export_all();
        let _ = ClientMessage::export_all();
    }
}
