use crate::assets::static_handler;
use crate::state::{DaemonState, OutboundFrame};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use grill_with_voice_protocol::{
    BINARY_FRAME_PCM_F32, ClientMessage, EarconKind, GrillAnswer, GrillOption, GrillQuestion,
    GrillRoundRequest, GrillRoundResponse, GrillStatusRequest, PlaybackState, Recommendation,
    RoundStatus, ServerMessage,
};
use grill_with_voice_speech::sentence::{VoiceCommand, detect_local_command};
use grill_with_voice_speech::traits::TranscriptEvent;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

pub fn build_router(state: Arc<DaemonState>) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/state", get(get_state))
        .route("/api/rounds", post(post_round))
        .route("/api/status", post(post_status))
        .route("/api/demo", post(post_demo_round))
        .route("/ws", get(ws_upgrade))
        .fallback(static_handler)
        .with_state(state)
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "ok": true, "service": "grill-with-voice" }))
}

async fn get_state(State(state): State<Arc<DaemonState>>) -> impl IntoResponse {
    Json(state.snapshot().await)
}

/// Blocking MCP bridge endpoint: holds open until the user completes/cancels the round,
/// or returns `fallback_to_text` immediately if no voice client is connected.
async fn post_round(
    State(state): State<Arc<DaemonState>>,
    Json(req): Json<GrillRoundRequest>,
) -> impl IntoResponse {
    let (tx, rx) = oneshot::channel();
    if let Err(fallback) = state.enqueue_round(req, Some(tx)).await {
        return (StatusCode::OK, Json(fallback));
    }
    match rx.await {
        Ok(resp) => (StatusCode::OK, Json(resp)),
        Err(_) => (
            StatusCode::OK,
            Json(GrillRoundResponse {
                status: RoundStatus::Cancelled,
                answers: vec![],
            }),
        ),
    }
}

async fn post_status(
    State(state): State<Arc<DaemonState>>,
    Json(req): Json<GrillStatusRequest>,
) -> impl IntoResponse {
    {
        let mut guard = state.inner.write().await;
        guard.status_banner = Some(
            req.message_display
                .clone()
                .unwrap_or_else(|| req.message_spoken.clone()),
        );
    }
    state.broadcast_snapshot().await;
    let should_speak = {
        let guard = state.inner.read().await;
        guard.voice_enabled && guard.connected_clients > 0
    };
    if should_speak {
        state.speak_text(req.message_spoken).await;
    }
    StatusCode::NO_CONTENT
}

/// Loads a realistic 3-question Wayfinder frontier round for instant local testing.
async fn post_demo_round(State(state): State<Arc<DaemonState>>) -> impl IntoResponse {
    let demo = GrillRoundRequest {
        session_label: Some("demo-wayfinder-spec".to_string()),
        round_number: 1,
        round_intro_spoken: Some(
            "Round one has three quick architecture questions for the notification service."
                .to_string(),
        ),
        questions: vec![
            GrillQuestion {
                id: "1".to_string(),
                title: "Delivery queue storage".to_string(),
                body_display: "Where should pending notification jobs live before dispatch?\n\n* **Option A (`sqlite`):** Embedded WAL table inside the existing service binary.\n* **Option B (`postgres`):** `SKIP LOCKED` job table in the primary database.\n* **Option C (`redis`):** Redis Streams for sub-millisecond fanout.".to_string(),
                body_spoken: "Where should pending notification jobs live before dispatch?".to_string(),
                options: vec![
                    GrillOption {
                        id: "A".to_string(),
                        label: "Embedded SQLite WAL".to_string(),
                        spoken: "Embedded SQLite with write-ahead logging for zero extra infrastructure".to_string(),
                    },
                    GrillOption {
                        id: "B".to_string(),
                        label: "Postgres SKIP LOCKED".to_string(),
                        spoken: "A Postgres queue table using skip locked inside your primary database".to_string(),
                    },
                    GrillOption {
                        id: "C".to_string(),
                        label: "Redis Streams".to_string(),
                        spoken: "Redis Streams for lowest latency fanout".to_string(),
                    },
                ],
                recommendation: Some(Recommendation {
                    option_id: Some("B".to_string()),
                    summary_display: "Option B — keeps transactional outbox guarantees with zero new ops surface.".to_string(),
                    summary_spoken: "Option B, Postgres skip locked, so jobs stay transactional with your existing data.".to_string(),
                }),
            },
            GrillQuestion {
                id: "2".to_string(),
                title: "Retry & dead-letter policy".to_string(),
                body_display: "How aggressively should webhook delivery retry transient `5xx` errors before moving to a dead-letter state?".to_string(),
                body_spoken: "How aggressively should webhook delivery retry transient server errors before giving up?".to_string(),
                options: vec![
                    GrillOption {
                        id: "A".to_string(),
                        label: "5 attempts / 1 hour".to_string(),
                        spoken: "Five exponential retries spanning one hour".to_string(),
                    },
                    GrillOption {
                        id: "B".to_string(),
                        label: "10 attempts / 24 hours".to_string(),
                        spoken: "Ten exponential retries spanning twenty four hours".to_string(),
                    },
                ],
                recommendation: Some(Recommendation {
                    option_id: Some("B".to_string()),
                    summary_display: "Option B — survives overnight downstream outages without manual replays.".to_string(),
                    summary_spoken: "Option B, ten attempts over twenty four hours, so overnight outages self-heal.".to_string(),
                }),
            },
            GrillQuestion {
                id: "3".to_string(),
                title: "Rate limit scope".to_string(),
                body_display: "Should outbound rate limits be enforced **per workspace** or **per webhook endpoint URL**? Feel free to describe any burst exemptions.".to_string(),
                body_spoken: "Should outbound rate limits be enforced per workspace or per endpoint, and do you need burst exemptions?".to_string(),
                options: vec![],
                recommendation: Some(Recommendation {
                    option_id: None,
                    summary_display: "Token bucket per endpoint URL (60 req/min) with a 2x burst ceiling.".to_string(),
                    summary_spoken: "A token bucket per endpoint at sixty requests per minute with a two-x burst ceiling.".to_string(),
                }),
            },
        ],
    };

    let _ = state.enqueue_round(demo, None).await;
    Json(serde_json::json!({ "ok": true }))
}

async fn ws_upgrade(
    ws: WebSocketUpgrade,
    State(state): State<Arc<DaemonState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

struct ActiveSttSession {
    pcm_tx: mpsc::Sender<Vec<f32>>,
}

async fn handle_socket(socket: WebSocket, state: Arc<DaemonState>) {
    {
        let mut guard = state.inner.write().await;
        guard.connected_clients += 1;
    }
    state.broadcast_snapshot().await;

    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut bcast_rx = state.tx.subscribe();

    let initial = state.snapshot().await;
    if let Ok(json) = serde_json::to_string(&ServerMessage::Snapshot { snapshot: initial }) {
        let _ = ws_tx.send(Message::Text(json.into())).await;
    }

    let writer = tokio::spawn(async move {
        while let Ok(frame) = bcast_rx.recv().await {
            let send_res = match frame {
                OutboundFrame::Json(msg) => match serde_json::to_string(&msg) {
                    Ok(txt) => ws_tx.send(Message::Text(txt.into())).await,
                    Err(_) => Ok(()),
                },
                OutboundFrame::Binary(bytes) => ws_tx.send(Message::Binary(bytes.into())).await,
            };
            if send_res.is_err() {
                break;
            }
        }
    });

    let mut stt_session: Option<ActiveSttSession> = None;

    while let Some(Ok(msg)) = ws_rx.next().await {
        match msg {
            Message::Text(txt) => match serde_json::from_str::<ClientMessage>(&txt) {
                Ok(cmd) => {
                    handle_client_message(cmd, &state, &mut stt_session).await;
                }
                Err(err) => {
                    state.broadcast_json(ServerMessage::Error {
                        message: format!("invalid client message: {err}"),
                    });
                }
            },
            Message::Binary(bytes) => {
                if bytes.first() == Some(&BINARY_FRAME_PCM_F32) && bytes.len() > 1 {
                    if let Some(session) = &stt_session {
                        let pcm_bytes = &bytes[1..];
                        let mut samples = Vec::with_capacity(pcm_bytes.len() / 4);
                        for chunk in pcm_bytes.chunks_exact(4) {
                            samples.push(f32::from_le_bytes([
                                chunk[0], chunk[1], chunk[2], chunk[3],
                            ]));
                        }
                        let _ = session.pcm_tx.try_send(samples);
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    drop(stt_session);
    writer.abort();

    {
        let mut guard = state.inner.write().await;
        guard.connected_clients = guard.connected_clients.saturating_sub(1);
    }
    state.broadcast_snapshot().await;
}

async fn handle_client_message(
    msg: ClientMessage,
    state: &Arc<DaemonState>,
    stt_session: &mut Option<ActiveSttSession>,
) {
    match msg {
        ClientMessage::Ping => {
            state.broadcast_json(ServerMessage::Pong);
        }
        ClientMessage::BargeIn => {
            state.cancel_tts().await;
            state.broadcast_snapshot().await;
        }
        ClientMessage::SetVoiceEnabled { enabled } => {
            if !enabled {
                state.cancel_tts().await;
            }
            {
                let mut guard = state.inner.write().await;
                guard.voice_enabled = enabled;
            }
            state.broadcast_snapshot().await;
        }
        ClientMessage::SetSttModel { model_id } => {
            state.change_stt_model(model_id).await;
        }
        ClientMessage::SetTtsVoice { voice } => {
            state.change_voice(&voice).await;
        }
        ClientMessage::Replay { options_only } => {
            state.speak_current_question(options_only).await;
        }
        ClientMessage::Navigate { index, speak } => {
            state.cancel_tts().await;
            let moved = {
                let mut guard = state.inner.write().await;
                if let Some(round) = guard.active_round.as_mut() {
                    if index < round.request.questions.len() {
                        round.current_index = index;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            state.broadcast_snapshot().await;
            if moved && speak {
                state.speak_current_question(false).await;
            }
        }
        ClientMessage::SelectOption {
            question_id,
            option_id,
            advance,
        } => {
            state.cancel_tts().await;
            let should_speak_next = {
                let mut guard = state.inner.write().await;
                if let Some(round) = guard.active_round.as_mut() {
                    let entry = round
                        .answers
                        .entry(question_id.clone())
                        .or_insert_with(|| GrillAnswer {
                            question_id,
                            accepted_recommendation: false,
                            selected_option_id: None,
                            response_text: None,
                        });
                    entry.selected_option_id = Some(option_id);
                    entry.accepted_recommendation = false;
                    if advance && round.current_index + 1 < round.request.questions.len() {
                        round.current_index += 1;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            state.broadcast_snapshot().await;
            if should_speak_next {
                state.speak_current_question(false).await;
            }
        }
        ClientMessage::AcceptRecommendation {
            question_id,
            advance,
        } => {
            state.cancel_tts().await;
            let should_speak_next = {
                let mut guard = state.inner.write().await;
                if let Some(round) = guard.active_round.as_mut() {
                    let rec_opt = round
                        .request
                        .questions
                        .iter()
                        .find(|q| q.id == question_id)
                        .and_then(|q| q.recommendation.as_ref())
                        .and_then(|r| r.option_id.clone());
                    let entry = round
                        .answers
                        .entry(question_id.clone())
                        .or_insert_with(|| GrillAnswer {
                            question_id,
                            accepted_recommendation: true,
                            selected_option_id: rec_opt.clone(),
                            response_text: None,
                        });
                    entry.accepted_recommendation = true;
                    if rec_opt.is_some() {
                        entry.selected_option_id = rec_opt;
                    }
                    if advance && round.current_index + 1 < round.request.questions.len() {
                        round.current_index += 1;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            state.broadcast_snapshot().await;
            if should_speak_next {
                state.speak_current_question(false).await;
            }
        }
        ClientMessage::SetAnswerText {
            question_id,
            text,
            advance,
        } => {
            state.cancel_tts().await;
            let should_speak_next = {
                let mut guard = state.inner.write().await;
                if let Some(round) = guard.active_round.as_mut() {
                    let entry = round
                        .answers
                        .entry(question_id.clone())
                        .or_insert_with(|| GrillAnswer {
                            question_id,
                            accepted_recommendation: false,
                            selected_option_id: None,
                            response_text: None,
                        });
                    entry.response_text = if text.trim().is_empty() {
                        None
                    } else {
                        Some(text.trim().to_string())
                    };
                    if advance && round.current_index + 1 < round.request.questions.len() {
                        round.current_index += 1;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            state.broadcast_snapshot().await;
            if should_speak_next {
                state.speak_current_question(false).await;
            }
        }
        ClientMessage::StartListening => {
            state.cancel_tts().await;
            let current_q_id = {
                let mut guard = state.inner.write().await;
                guard.playback_state = PlaybackState::Listening;
                guard
                    .active_round
                    .as_ref()
                    .and_then(|r| r.current_question().map(|q| q.id.clone()))
            };
            let Some(question_id) = current_q_id else {
                let mut guard = state.inner.write().await;
                guard.playback_state = PlaybackState::Idle;
                return;
            };

            state.broadcast_earcon(EarconKind::ListeningStart);
            state.broadcast_snapshot().await;

            let (pcm_tx, pcm_rx) = mpsc::channel::<Vec<f32>>(64);
            let (events_tx, mut events_rx) = mpsc::channel::<TranscriptEvent>(32);

            let stt = state.speech.stt();
            tokio::spawn(async move {
                if let Err(err) = stt.transcribe_stream(pcm_rx, events_tx).await {
                    tracing::error!(?err, "STT stream error");
                }
            });

            let state_for_events = Arc::clone(state);
            tokio::spawn(async move {
                while let Some(ev) = events_rx.recv().await {
                    match ev {
                        TranscriptEvent::Partial(text) => {
                            state_for_events.broadcast_json(ServerMessage::TranscriptPartial {
                                question_id: question_id.clone(),
                                text,
                            });
                        }
                        TranscriptEvent::Final(text) => {
                            apply_final_transcript(&state_for_events, &question_id, text).await;
                        }
                    }
                }
            });

            *stt_session = Some(ActiveSttSession { pcm_tx });
        }
        ClientMessage::StopListening => {
            if stt_session.take().is_some() {
                {
                    let mut guard = state.inner.write().await;
                    guard.playback_state = PlaybackState::Transcribing;
                }
                state.broadcast_earcon(EarconKind::ListeningStop);
                state.broadcast_snapshot().await;
            }
        }
        ClientMessage::SubmitRound => {
            *stt_session = None;
            state.finish_round(RoundStatus::Completed).await;
        }
        ClientMessage::CancelRound => {
            *stt_session = None;
            state.finish_round(RoundStatus::Cancelled).await;
        }
    }
}

async fn apply_final_transcript(state: &Arc<DaemonState>, question_id: &str, text: String) {
    let trimmed = text.trim().to_string();
    {
        let mut guard = state.inner.write().await;
        if matches!(
            guard.playback_state,
            PlaybackState::Listening | PlaybackState::Transcribing
        ) {
            guard.playback_state = PlaybackState::Idle;
        }
    }

    if trimmed.is_empty() {
        state.broadcast_snapshot().await;
        return;
    }

    if let Some(cmd) = detect_local_command(&trimmed) {
        let cmd_label = format!("{cmd:?}");
        state.broadcast_json(ServerMessage::TranscriptFinal {
            question_id: question_id.to_string(),
            text: trimmed,
            handled_as_command: Some(cmd_label),
        });

        match cmd {
            VoiceCommand::Repeat => {
                state.speak_current_question(false).await;
            }
            VoiceCommand::ReadOptions => {
                state.speak_current_question(true).await;
            }
            VoiceCommand::AcceptRecommendation => {
                let mut dummy = None;
                boxed_handle_client_message(
                    ClientMessage::AcceptRecommendation {
                        question_id: question_id.to_string(),
                        advance: true,
                    },
                    state,
                    &mut dummy,
                )
                .await;
            }
            VoiceCommand::NextQuestion => {
                let next_idx = {
                    let guard = state.inner.read().await;
                    guard
                        .active_round
                        .as_ref()
                        .map(|r| (r.current_index + 1).min(r.request.questions.len().saturating_sub(1)))
                };
                if let Some(idx) = next_idx {
                    let mut dummy = None;
                    boxed_handle_client_message(
                        ClientMessage::Navigate {
                            index: idx,
                            speak: true,
                        },
                        state,
                        &mut dummy,
                    )
                    .await;
                }
            }
            VoiceCommand::PreviousQuestion => {
                let prev_idx = {
                    let guard = state.inner.read().await;
                    guard
                        .active_round
                        .as_ref()
                        .map(|r| r.current_index.saturating_sub(1))
                };
                if let Some(idx) = prev_idx {
                    let mut dummy = None;
                    boxed_handle_client_message(
                        ClientMessage::Navigate {
                            index: idx,
                            speak: true,
                        },
                        state,
                        &mut dummy,
                    )
                    .await;
                }
            }
            VoiceCommand::JumpToQuestion(idx) => {
                let mut dummy = None;
                boxed_handle_client_message(
                    ClientMessage::Navigate {
                        index: idx,
                        speak: true,
                    },
                    state,
                    &mut dummy,
                )
                .await;
            }
            VoiceCommand::SubmitRound => {
                state.finish_round(RoundStatus::Completed).await;
            }
        }
        return;
    }

    let should_speak_next = {
        let mut guard = state.inner.write().await;
        if let Some(round) = guard.active_round.as_mut() {
            let entry = round
                .answers
                .entry(question_id.to_string())
                .or_insert_with(|| GrillAnswer {
                    question_id: question_id.to_string(),
                    accepted_recommendation: false,
                    selected_option_id: None,
                    response_text: None,
                });
            entry.response_text = Some(trimmed.clone());

            if round.current_index + 1 < round.request.questions.len() {
                round.current_index += 1;
                true
            } else {
                false
            }
        } else {
            false
        }
    };

    state.broadcast_json(ServerMessage::TranscriptFinal {
        question_id: question_id.to_string(),
        text: trimmed,
        handled_as_command: None,
    });
    state.broadcast_snapshot().await;

    if should_speak_next {
        state.speak_current_question(false).await;
    }
}

/// Recursion from voice commands back into `handle_client_message` goes through a
/// `dyn Future + Send` box so the compiler can prove the spawned task is `Send`.
fn boxed_handle_client_message<'a>(
    msg: ClientMessage,
    state: &'a Arc<DaemonState>,
    stt_session: &'a mut Option<ActiveSttSession>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
    Box::pin(handle_client_message(msg, state, stt_session))
}
