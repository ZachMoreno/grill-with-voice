// Mirrors crates/protocol/src/lib.rs (regenerate via `just export-types` when modifying Rust types)

export const BINARY_FRAME_PCM_F32 = 0x01;

export interface GrillOption {
  id: string;
  label: string;
  spoken: string;
}

export interface Recommendation {
  option_id?: string | null;
  summary_display: string;
  summary_spoken: string;
}

export interface GrillQuestion {
  id: string;
  title: string;
  body_display: string;
  body_spoken: string;
  options: GrillOption[];
  recommendation?: Recommendation | null;
}

export interface GrillRoundRequest {
  session_label?: string | null;
  round_number: number;
  round_intro_spoken?: string | null;
  questions: GrillQuestion[];
}

export interface GrillAnswer {
  question_id: string;
  accepted_recommendation: boolean;
  selected_option_id?: string | null;
  response_text?: string | null;
}

export type PlaybackState = "idle" | "speaking" | "listening" | "transcribing";

export interface ActiveRoundView {
  round_id: string;
  request: GrillRoundRequest;
  current_index: number;
  answers: GrillAnswer[];
}

export interface RuntimeInfo {
  stt_model: string;
  stt_streaming: boolean;
  tts_model: string;
  tts_voice: string;
  tts_sample_rate: number;
  mock_mode: boolean;
  stt_options: SttModelOption[];
  voice_options: VoiceOption[];
  stt_change?: SttChange | null;
}

export interface SttModelOption {
  id: string;
  label: string;
  installed: boolean;
  download_mb: number;
}

export interface VoiceOption {
  id: string;
  label: string;
  group: string;
}

export interface SttChange {
  model_id: string;
  /** Null once the model is being loaded. */
  download_percent?: number | null;
}

export interface DaemonSnapshot {
  voice_enabled: boolean;
  connected_clients: number;
  playback_state: PlaybackState;
  status_banner?: string | null;
  active_round?: ActiveRoundView | null;
  runtime: RuntimeInfo;
}

export type EarconKind =
  | "new_round"
  | "listening_start"
  | "listening_stop"
  | "round_submitted";

export type ServerMessage =
  | { type: "snapshot"; snapshot: DaemonSnapshot }
  | { type: "tts_stream_start"; sample_rate: number; utterance_id: string }
  | { type: "tts_stream_end"; utterance_id: string; cancelled: boolean }
  | { type: "transcript_partial"; question_id: string; text: string }
  | {
      type: "transcript_final";
      question_id: string;
      text: string;
      handled_as_command?: string | null;
    }
  | { type: "earcon"; kind: EarconKind }
  | { type: "error"; message: string }
  | { type: "pong" };

export type ClientMessage =
  | {
      type: "select_option";
      question_id: string;
      option_id: string;
      advance?: boolean;
    }
  | {
      type: "accept_recommendation";
      question_id: string;
      advance?: boolean;
    }
  | {
      type: "set_answer_text";
      question_id: string;
      text: string;
      advance?: boolean;
    }
  | { type: "navigate"; index: number; speak?: boolean }
  | { type: "replay"; options_only?: boolean }
  | { type: "barge_in" }
  | { type: "start_listening" }
  | { type: "stop_listening" }
  | { type: "submit_round" }
  | { type: "cancel_round" }
  | { type: "set_voice_enabled"; enabled: boolean }
  | { type: "set_stt_model"; model_id: string }
  | { type: "set_tts_voice"; voice: string }
  | { type: "ping" };
