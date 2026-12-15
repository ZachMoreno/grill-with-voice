import { useState } from "react";
import {
  Check,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  MicOff,
  Play,
  RotateCcw,
  Send,
  Sparkles,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { MarkdownView } from "./components/MarkdownView";
import { SpeechPickers } from "./components/SpeechPickers";
import { VoiceOrb } from "./components/VoiceOrb";
import { useGrillSocket } from "./hooks/useGrillSocket";

export function App() {
  const {
    connected,
    snapshot,
    liveTranscript,
    micLevel,
    error,
    send,
    startListening,
    stopListening,
    bargeIn,
    unlockAudio,
  } = useGrillSocket();

  const [typedDraft, setTypedDraft] = useState("");
  const [audioUnlocked, setAudioUnlocked] = useState(false);

  const ensureAudio = async () => {
    if (!audioUnlocked) {
      await unlockAudio();
      setAudioUnlocked(true);
    }
  };

  const loadDemoRound = async () => {
    await ensureAudio();
    await fetch("/api/demo", { method: "POST" });
  };

  const activeRound = snapshot?.active_round ?? null;
  const questions = activeRound?.request.questions ?? [];
  const currentIndex = activeRound?.current_index ?? 0;
  const currentQuestion = questions[currentIndex] ?? null;

  const answerMap = new Map(
    (activeRound?.answers ?? []).map((a) => [a.question_id, a])
  );
  const currentAnswer = currentQuestion
    ? answerMap.get(currentQuestion.id)
    : undefined;

  const answeredCount = questions.filter((q) => answerMap.has(q.id)).length;
  const allAnswered = questions.length > 0 && answeredCount === questions.length;

  return (
    <div
      className="flex min-h-full flex-col bg-zinc-950 text-zinc-100"
      onClick={() => void ensureAudio()}
    >
      {/* Top Bar */}
      <header className="sticky top-0 z-20 flex flex-wrap items-center justify-between gap-x-4 gap-y-2.5 border-b border-zinc-800/80 bg-zinc-950/90 px-4 py-3 backdrop-blur">
        <div className="flex items-center gap-2.5">
          <span
            className={`h-2.5 w-2.5 rounded-full ${
              connected ? "bg-emerald-400" : "bg-red-500 animate-pulse"
            }`}
          />
          <span className="font-mono text-sm font-semibold tracking-tight">
            grill-with-voice
          </span>
          {snapshot?.runtime.mock_mode && (
            <span className="rounded-full border border-zinc-800 bg-zinc-900 px-2.5 py-0.5 font-mono text-[11px] text-zinc-400">
              mock
            </span>
          )}
        </div>

        {/* Pickers drop to their own row on phones */}
        {snapshot?.runtime && (
          <div className="order-last w-full min-w-0 sm:order-none sm:ml-auto sm:w-auto">
            <SpeechPickers
              runtime={snapshot.runtime}
              disabled={!connected}
              send={send}
            />
          </div>
        )}

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() =>
              send({
                type: "set_voice_enabled",
                enabled: !(snapshot?.voice_enabled ?? true),
              })
            }
            className={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium transition ${
              snapshot?.voice_enabled
                ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-300"
                : "border-zinc-700 bg-zinc-900 text-zinc-400"
            }`}
          >
            {snapshot?.voice_enabled ? (
              <>
                <Volume2 className="h-3.5 w-3.5" /> Voice On
              </>
            ) : (
              <>
                <VolumeX className="h-3.5 w-3.5" /> Keyboard Fallback
              </>
            )}
          </button>
        </div>
      </header>

      {error && (
        <div className="border-b border-red-500/30 bg-red-500/10 px-4 py-2 text-xs text-red-300">
          {error}
        </div>
      )}

      {/* Main Content */}
      {!activeRound || !currentQuestion ? (
        <main className="mx-auto flex w-full max-w-lg flex-1 flex-col items-center justify-center gap-6 px-6 py-12 text-center">
          <div className="flex h-16 w-16 items-center justify-center rounded-2xl border border-zinc-800 bg-zinc-900 text-orange-400">
            <Sparkles className="h-7 w-7" />
          </div>
          <div className="space-y-2">
            <h1 className="text-xl font-semibold tracking-tight">
              Waiting for a grilling round
            </h1>
            <p className="text-sm text-zinc-400">
              {snapshot?.status_banner ??
                "Start /wayfinder, /grill-me, or /grilling in your coding agent. When a frontier round arrives, it will speak aloud here automatically."}
            </p>
          </div>
          <div className="flex flex-wrap justify-center gap-3">
            <button
              type="button"
              onClick={() => void loadDemoRound()}
              className="inline-flex items-center gap-2 rounded-xl bg-orange-500 px-4 py-2.5 text-sm font-semibold text-zinc-950 transition hover:bg-orange-400"
            >
              <Play className="h-4 w-4 fill-current" /> Load Demo Round
            </button>
          </div>
        </main>
      ) : (
        <div className="mx-auto grid w-full max-w-6xl flex-1 grid-cols-1 lg:grid-cols-[300px_1fr]">
          {/* Wide Viewport / Unfolded Foldable / Desktop Rail */}
          <aside className="hidden border-r border-zinc-800/80 p-4 lg:flex lg:flex-col lg:justify-between">
            <div className="space-y-4">
              <div>
                <div className="text-xs font-medium uppercase tracking-wider text-zinc-500">
                  {activeRound.request.session_label ?? "Grilling Session"}
                </div>
                <div className="mt-1 text-base font-semibold">
                  Round {activeRound.request.round_number} · {answeredCount}/
                  {questions.length} settled
                </div>
              </div>

              <nav className="space-y-1.5">
                {questions.map((q, idx) => {
                  const ans = answerMap.get(q.id);
                  const active = idx === currentIndex;
                  return (
                    <button
                      key={q.id}
                      type="button"
                      onClick={() =>
                        send({ type: "navigate", index: idx, speak: true })
                      }
                      className={`flex w-full items-start gap-2.5 rounded-xl border p-3 text-left transition ${
                        active
                          ? "border-orange-500/60 bg-orange-500/10"
                          : "border-transparent bg-zinc-900/50 hover:bg-zinc-900"
                      }`}
                    >
                      <span className="mt-0.5 shrink-0">
                        {ans ? (
                          <CheckCircle2 className="h-4 w-4 text-emerald-400" />
                        ) : (
                          <span className="flex h-4 w-4 items-center justify-center rounded-full border border-zinc-600 font-mono text-[10px] text-zinc-400">
                            {idx + 1}
                          </span>
                        )}
                      </span>
                      <div className="min-w-0">
                        <div className="truncate text-sm font-medium text-zinc-100">
                          {q.title}
                        </div>
                        {ans && (
                          <div className="mt-0.5 truncate text-xs text-emerald-300/90">
                            {ans.accepted_recommendation
                              ? "Accepted recommendation"
                              : ans.selected_option_id
                                ? `Option ${ans.selected_option_id}`
                                : ans.response_text ?? "Answered"}
                          </div>
                        )}
                      </div>
                    </button>
                  );
                })}
              </nav>
            </div>

            <div className="space-y-2 pt-4">
              <button
                type="button"
                onClick={() => send({ type: "submit_round" })}
                className={`flex w-full items-center justify-center gap-2 rounded-xl px-4 py-2.5 text-sm font-semibold transition ${
                  allAnswered
                    ? "bg-emerald-500 text-zinc-950 hover:bg-emerald-400"
                    : "bg-zinc-800 text-zinc-200 hover:bg-zinc-700"
                }`}
              >
                <Send className="h-4 w-4" /> Submit Round ({answeredCount}/
                {questions.length})
              </button>
              <button
                type="button"
                onClick={() => send({ type: "cancel_round" })}
                className="flex w-full items-center justify-center gap-1.5 rounded-xl border border-zinc-800 py-2 text-xs text-zinc-400 hover:bg-zinc-900"
              >
                <X className="h-3.5 w-3.5" /> Cancel Round
              </button>
            </div>
          </aside>

          {/* Active Question Stage */}
          <main className="flex flex-col justify-between p-4 pb-6 lg:p-8">
            <div className="space-y-5">
              {/* Mobile Progress Pills */}
              <div className="flex items-center justify-between lg:hidden">
                <div className="flex items-center gap-1.5">
                  {questions.map((q, idx) => (
                    <button
                      key={q.id}
                      type="button"
                      onClick={() =>
                        send({ type: "navigate", index: idx, speak: true })
                      }
                      className={`h-2 rounded-full transition-all ${
                        idx === currentIndex
                          ? "w-8 bg-orange-500"
                          : answerMap.has(q.id)
                            ? "w-4 bg-emerald-400"
                            : "w-4 bg-zinc-700"
                      }`}
                      aria-label={`Question ${idx + 1}`}
                    />
                  ))}
                </div>
                <span className="font-mono text-xs text-zinc-400">
                  R{activeRound.request.round_number} · Q{currentIndex + 1}/
                  {questions.length}
                </span>
              </div>

              {/* Question Card */}
              <section className="rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
                <div className="flex items-start justify-between gap-4">
                  <h2 className="text-lg font-semibold tracking-tight text-zinc-50">
                    {currentQuestion.title}
                  </h2>
                  <button
                    type="button"
                    onClick={() =>
                      send({ type: "replay", options_only: false })
                    }
                    className="shrink-0 rounded-lg border border-zinc-700/80 bg-zinc-800/80 p-2 text-zinc-300 hover:bg-zinc-700"
                    title="Replay question aloud"
                  >
                    <RotateCcw className="h-4 w-4" />
                  </button>
                </div>
                <div className="mt-3">
                  <MarkdownView content={currentQuestion.body_display} />
                </div>
              </section>

              {/* Agent Recommendation Banner */}
              {currentQuestion.recommendation && (
                <button
                  type="button"
                  onClick={() =>
                    send({
                      type: "accept_recommendation",
                      question_id: currentQuestion.id,
                      advance: true,
                    })
                  }
                  className={`flex w-full items-start gap-3 rounded-2xl border p-4 text-left transition ${
                    currentAnswer?.accepted_recommendation
                      ? "border-emerald-500 bg-emerald-500/15"
                      : "border-orange-500/40 bg-orange-500/10 hover:border-orange-400"
                  }`}
                >
                  <Sparkles className="mt-0.5 h-5 w-5 shrink-0 text-orange-400" />
                  <div className="flex-1">
                    <div className="flex items-center justify-between">
                      <span className="text-xs font-semibold uppercase tracking-wider text-orange-300">
                        Recommendation — Tap to Accept
                      </span>
                      {currentAnswer?.accepted_recommendation && (
                        <Check className="h-4 w-4 text-emerald-400" />
                      )}
                    </div>
                    <p className="mt-1 text-sm text-zinc-100">
                      {currentQuestion.recommendation.summary_display}
                    </p>
                  </div>
                </button>
              )}

              {/* Discrete Option Cards */}
              {currentQuestion.options.length > 0 && (
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  {currentQuestion.options.map((opt) => {
                    const selected =
                      currentAnswer?.selected_option_id === opt.id;
                    return (
                      <button
                        key={opt.id}
                        type="button"
                        onClick={() =>
                          send({
                            type: "select_option",
                            question_id: currentQuestion.id,
                            option_id: opt.id,
                            advance: true,
                          })
                        }
                        className={`flex items-start gap-3 rounded-xl border p-3.5 text-left transition ${
                          selected
                            ? "border-emerald-500 bg-emerald-500/15"
                            : "border-zinc-800 bg-zinc-900/70 hover:border-zinc-600"
                        }`}
                      >
                        <span
                          className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-md font-mono text-xs font-bold ${
                            selected
                              ? "bg-emerald-500 text-zinc-950"
                              : "bg-zinc-800 text-zinc-300"
                          }`}
                        >
                          {opt.id}
                        </span>
                        <div>
                          <div className="text-sm font-medium text-zinc-100">
                            {opt.label}
                          </div>
                          <div className="mt-0.5 text-xs text-zinc-400">
                            {opt.spoken}
                          </div>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}

              {/* Recorded / Live Transcript + Optional Quick Note */}
              {(liveTranscript || currentAnswer?.response_text) && (
                <div className="rounded-xl border border-zinc-800 bg-zinc-900/80 p-3.5">
                  <div className="text-[11px] font-medium uppercase tracking-wider text-zinc-500">
                    Voice / Text Answer
                  </div>
                  <p className="mt-1 text-sm text-zinc-100">
                    {snapshot?.playback_state === "listening" && liveTranscript
                      ? liveTranscript
                      : currentAnswer?.response_text ?? liveTranscript}
                  </p>
                </div>
              )}

              <form
                className="flex gap-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (!typedDraft.trim()) return;
                  send({
                    type: "set_answer_text",
                    question_id: currentQuestion.id,
                    text: typedDraft,
                    advance: true,
                  });
                  setTypedDraft("");
                }}
              >
                <input
                  type="text"
                  value={typedDraft}
                  onChange={(e) => setTypedDraft(e.target.value)}
                  placeholder="Or type a caveat / freeform answer..."
                  className="flex-1 rounded-xl border border-zinc-800 bg-zinc-900 px-3.5 py-2.5 text-sm text-zinc-100 placeholder:text-zinc-500 focus:border-orange-500 focus:outline-none"
                />
                <button
                  type="submit"
                  className="rounded-xl border border-zinc-700 bg-zinc-800 px-3.5 py-2 text-sm font-medium text-zinc-200 hover:bg-zinc-700"
                >
                  Save
                </button>
              </form>
            </div>

            {/* Bottom Voice Cockpit */}
            <footer className="mt-8 border-t border-zinc-800/80 pt-5">
              <div className="flex items-center justify-between gap-4">
                <button
                  type="button"
                  disabled={currentIndex === 0}
                  onClick={() =>
                    send({
                      type: "navigate",
                      index: Math.max(0, currentIndex - 1),
                      speak: true,
                    })
                  }
                  className="flex items-center gap-1 rounded-xl border border-zinc-800 bg-zinc-900 px-3 py-2.5 text-xs font-medium text-zinc-300 disabled:opacity-30"
                >
                  <ChevronLeft className="h-4 w-4" /> Prev
                </button>

                <VoiceOrb
                  playbackState={snapshot?.playback_state ?? "idle"}
                  micLevel={micLevel}
                  disabled={!connected}
                  onStartListening={() => void startListening()}
                  onStopListening={stopListening}
                  onBargeIn={bargeIn}
                />

                {currentIndex + 1 < questions.length ? (
                  <button
                    type="button"
                    onClick={() =>
                      send({
                        type: "navigate",
                        index: currentIndex + 1,
                        speak: true,
                      })
                    }
                    className="flex items-center gap-1 rounded-xl border border-zinc-800 bg-zinc-900 px-3 py-2.5 text-xs font-medium text-zinc-300"
                  >
                    Next <ChevronRight className="h-4 w-4" />
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={() => send({ type: "submit_round" })}
                    className={`flex items-center gap-1.5 rounded-xl px-4 py-2.5 text-xs font-semibold ${
                      allAnswered
                        ? "bg-emerald-500 text-zinc-950"
                        : "bg-orange-500 text-zinc-950"
                    }`}
                  >
                    <Send className="h-3.5 w-3.5" /> Submit
                  </button>
                )}
              </div>

              {snapshot?.playback_state === "speaking" && (
                <div className="mt-3 flex justify-center">
                  <button
                    type="button"
                    onClick={bargeIn}
                    className="inline-flex items-center gap-1.5 text-xs text-zinc-400 hover:text-zinc-200"
                  >
                    <MicOff className="h-3.5 w-3.5" /> Mute readout
                  </button>
                </div>
              )}
            </footer>
          </main>
        </div>
      )}
    </div>
  );
}

export default App;
