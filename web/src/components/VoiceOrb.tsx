import { Loader2, Mic, Square, Volume2 } from "lucide-react";
import { PlaybackState } from "../types";

interface Props {
  playbackState: PlaybackState;
  micLevel: number;
  disabled?: boolean;
  onStartListening: () => void;
  onStopListening: () => void;
  onBargeIn: () => void;
}

export function VoiceOrb({
  playbackState,
  micLevel,
  disabled,
  onStartListening,
  onStopListening,
  onBargeIn,
}: Props) {
  const handleClick = () => {
    if (disabled) return;
    if (playbackState === "speaking") {
      onBargeIn();
      onStartListening();
    } else if (playbackState === "listening") {
      onStopListening();
    } else if (playbackState === "idle") {
      onStartListening();
    }
  };

  const scale =
    playbackState === "listening" ? 1 + Math.min(0.28, micLevel * 0.35) : 1;

  const ringColor =
    playbackState === "listening"
      ? "bg-orange-500/25 ring-orange-500"
      : playbackState === "speaking"
        ? "bg-sky-500/20 ring-sky-400"
        : "bg-zinc-800/60 ring-zinc-700";

  const buttonBg =
    playbackState === "listening"
      ? "bg-orange-500 text-zinc-950 shadow-lg shadow-orange-500/30"
      : playbackState === "speaking"
        ? "bg-sky-500 text-zinc-950 shadow-lg shadow-sky-500/25"
        : "bg-zinc-100 text-zinc-950 hover:bg-white";

  const label =
    playbackState === "listening"
      ? "Listening — tap to finish"
      : playbackState === "speaking"
        ? "Speaking — tap to interrupt & answer"
        : playbackState === "transcribing"
          ? "Transcribing..."
          : "Tap to speak";

  return (
    <div className="flex flex-col items-center gap-2">
      <div className="relative flex items-center justify-center">
        <div
          className={`pointer-events-none absolute h-20 w-20 rounded-full ring-2 transition-transform duration-75 ${ringColor}`}
          style={{ transform: `scale(${scale})` }}
        />
        <button
          type="button"
          disabled={disabled || playbackState === "transcribing"}
          onClick={handleClick}
          className={`relative z-10 flex h-16 w-16 items-center justify-center rounded-full transition-all active:scale-95 disabled:opacity-40 ${buttonBg}`}
          aria-label={label}
        >
          {playbackState === "listening" ? (
            <Square className="h-6 w-6 fill-current" />
          ) : playbackState === "speaking" ? (
            <Volume2 className="h-7 w-7 animate-pulse" />
          ) : playbackState === "transcribing" ? (
            <Loader2 className="h-7 w-7 animate-spin" />
          ) : (
            <Mic className="h-7 w-7" />
          )}
        </button>
      </div>
      <span className="text-xs font-medium text-zinc-400">{label}</span>
    </div>
  );
}
