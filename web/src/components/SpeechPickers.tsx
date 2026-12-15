import { AudioLines, Loader2, Mic } from "lucide-react";
import type { ReactNode } from "react";
import type { ClientMessage, RuntimeInfo, VoiceOption } from "../types";

interface SpeechPickersProps {
  runtime: RuntimeInfo;
  disabled: boolean;
  send: (msg: ClientMessage) => void;
}

/** Speech-to-text model and speaking voice, side by side. */
export function SpeechPickers({ runtime, disabled, send }: SpeechPickersProps) {
  const change = runtime.stt_change;

  const pickModel = (id: string) => {
    const model = runtime.stt_options.find((m) => m.id === id);
    if (!model) return;
    if (
      !model.installed &&
      !window.confirm(
        `Download ${model.label}? It is about ${model.download_mb} MB. You can keep using the current model meanwhile.`
      )
    ) {
      return;
    }
    send({ type: "set_stt_model", model_id: id });
  };

  const voiceGroups = new Map<string, VoiceOption[]>();
  for (const voice of runtime.voice_options) {
    voiceGroups.set(voice.group, [
      ...(voiceGroups.get(voice.group) ?? []),
      voice,
    ]);
  }
  const voiceListed = runtime.voice_options.some(
    (v) => v.id === runtime.tts_voice
  );

  return (
    <div className="flex min-w-0 items-center gap-2">
      <Picker
        label="Speech model"
        icon={
          change ? (
            <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-orange-400" />
          ) : (
            <Mic className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
          )
        }
        value={change?.model_id ?? runtime.stt_model}
        disabled={disabled || !!change}
        onPick={pickModel}
        status={
          change
            ? change.download_percent != null
              ? `${change.download_percent}%`
              : "Loading"
            : null
        }
      >
        {runtime.stt_options.map((m) => (
          <option key={m.id} value={m.id}>
            {m.label}
            {m.installed ? "" : ` (download ${m.download_mb} MB)`}
          </option>
        ))}
      </Picker>

      <Picker
        label="Voice"
        icon={<AudioLines className="h-3.5 w-3.5 shrink-0 text-zinc-500" />}
        value={runtime.tts_voice}
        disabled={disabled}
        onPick={(voice) => send({ type: "set_tts_voice", voice })}
      >
        {!voiceListed && (
          <option value={runtime.tts_voice}>{runtime.tts_voice}</option>
        )}
        {[...voiceGroups].map(([group, voices]) => (
          <optgroup key={group} label={group}>
            {voices.map((v) => (
              <option key={v.id} value={v.id}>
                {v.label}
              </option>
            ))}
          </optgroup>
        ))}
      </Picker>
    </div>
  );
}

interface PickerProps {
  label: string;
  icon: ReactNode;
  value: string;
  disabled: boolean;
  onPick: (value: string) => void;
  status?: string | null;
  children: ReactNode;
}

function Picker({
  label,
  icon,
  value,
  disabled,
  onPick,
  status,
  children,
}: PickerProps) {
  return (
    <label
      title={label}
      className="flex min-w-0 items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 pl-2.5 text-xs text-zinc-300 transition focus-within:border-orange-500 hover:border-zinc-600"
    >
      {icon}
      <select
        aria-label={label}
        value={value}
        disabled={disabled}
        onChange={(e) => onPick(e.target.value)}
        className="min-w-0 max-w-48 cursor-pointer truncate rounded-r-lg bg-zinc-900 py-1.5 pr-1.5 font-medium outline-none disabled:cursor-default disabled:opacity-60"
      >
        {children}
      </select>
      {status && (
        <span
          role="status"
          className="shrink-0 pr-2.5 font-mono text-[11px] text-orange-300"
        >
          {status}
        </span>
      )}
    </label>
  );
}
