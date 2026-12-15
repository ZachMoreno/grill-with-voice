import { useCallback, useEffect, useRef, useState } from "react";
import { AudioEngine } from "../audio/AudioEngine";
import {
  BINARY_FRAME_PCM_F32,
  ClientMessage,
  DaemonSnapshot,
  ServerMessage,
} from "../types";

export interface UseGrillWithVoice {
  connected: boolean;
  snapshot: DaemonSnapshot | null;
  liveTranscript: string;
  micLevel: number;
  error: string | null;
  send: (msg: ClientMessage) => void;
  startListening: () => Promise<void>;
  stopListening: () => void;
  bargeIn: () => void;
  unlockAudio: () => Promise<void>;
}

export function useGrillSocket(): UseGrillWithVoice {
  const [connected, setConnected] = useState(false);
  const [snapshot, setSnapshot] = useState<DaemonSnapshot | null>(null);
  const [liveTranscript, setLiveTranscript] = useState("");
  const [micLevel, setMicLevel] = useState(0);
  const [error, setError] = useState<string | null>(null);

  const wsRef = useRef<WebSocket | null>(null);
  const audioRef = useRef<AudioEngine | null>(null);
  if (!audioRef.current) {
    audioRef.current = new AudioEngine();
  }

  const send = useCallback((msg: ClientMessage) => {
    const ws = wsRef.current;
    if (ws && ws.readyState === WebSocket.OPEN) {
      setError(null);
      ws.send(JSON.stringify(msg));
    }
  }, []);

  const unlockAudio = useCallback(async () => {
    await audioRef.current?.unlock();
  }, []);

  const bargeIn = useCallback(() => {
    audioRef.current?.stopPlayback();
    send({ type: "barge_in" });
  }, [send]);

  const stopListening = useCallback(() => {
    audioRef.current?.stopMic();
    setMicLevel(0);
    send({ type: "stop_listening" });
  }, [send]);

  const startListening = useCallback(async () => {
    setError(null);
    setLiveTranscript("");
    try {
      await audioRef.current?.startMic((pcm, rms) => {
        setMicLevel(Math.min(1, rms * 8));
        const ws = wsRef.current;
        if (ws && ws.readyState === WebSocket.OPEN) {
          const buf = new ArrayBuffer(1 + pcm.byteLength);
          const view = new Uint8Array(buf);
          view[0] = BINARY_FRAME_PCM_F32;
          view.set(new Uint8Array(pcm.buffer), 1);
          ws.send(buf);
        }
      });
      send({ type: "start_listening" });
    } catch (err) {
      const msg =
        err instanceof Error
          ? err.message
          : "Microphone access denied. On mobile, ensure you are using HTTPS.";
      setError(msg);
      audioRef.current?.stopMic();
    }
  }, [send]);

  useEffect(() => {
    let disposed = false;
    let reconnectTimer: number | undefined;

    const connect = () => {
      if (disposed) return;
      const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
      const ws = new WebSocket(`${proto}//${window.location.host}/ws`);
      ws.binaryType = "arraybuffer";
      wsRef.current = ws;

      ws.onopen = () => {
        setConnected(true);
        setError(null);
      };

      ws.onclose = () => {
        setConnected(false);
        audioRef.current?.stopMic();
        if (!disposed) {
          reconnectTimer = window.setTimeout(connect, 1500);
        }
      };

      ws.onmessage = (ev) => {
        if (ev.data instanceof ArrayBuffer) {
          const bytes = new Uint8Array(ev.data);
          if (bytes[0] === BINARY_FRAME_PCM_F32 && bytes.byteLength > 1) {
            const floatCopy = new Float32Array(ev.data.slice(1));
            audioRef.current?.enqueuePcm(floatCopy);
          }
          return;
        }

        const msg = JSON.parse(ev.data as string) as ServerMessage;
        switch (msg.type) {
          case "snapshot":
            setSnapshot(msg.snapshot);
            break;
          case "tts_stream_start":
            audioRef.current?.setTtsSampleRate(msg.sample_rate);
            break;
          case "tts_stream_end":
            if (msg.cancelled) {
              audioRef.current?.stopPlayback();
            }
            break;
          case "transcript_partial":
            setLiveTranscript(msg.text);
            break;
          case "transcript_final":
            setLiveTranscript(
              msg.handled_as_command ? `[cmd] ${msg.text}` : msg.text
            );
            break;
          case "earcon":
            audioRef.current?.playEarcon(msg.kind);
            break;
          case "error":
            setError(msg.message);
            break;
          case "pong":
            break;
        }
      };
    };

    connect();
    return () => {
      disposed = true;
      window.clearTimeout(reconnectTimer);
      wsRef.current?.close();
      audioRef.current?.stopMic();
      audioRef.current?.stopPlayback();
      void audioRef.current?.releaseWakeLock();
    };
  }, []);

  useEffect(() => {
    if (snapshot?.active_round) {
      void audioRef.current?.requestWakeLock();
    } else {
      void audioRef.current?.releaseWakeLock();
    }
  }, [snapshot?.active_round]);

  useEffect(() => {
    if (!("mediaSession" in navigator)) return;
    navigator.mediaSession.metadata = new MediaMetadata({
      title: snapshot?.active_round
        ? `Round ${snapshot.active_round.request.round_number} — grill-with-voice`
        : "grill-with-voice",
      artist: "Local Voice Grilling",
    });

    const toggle = () => {
      const state = snapshot?.playback_state;
      if (state === "speaking") {
        bargeIn();
        void startListening();
      } else if (state === "listening") {
        stopListening();
      } else if (snapshot?.active_round) {
        void startListening();
      }
    };

    navigator.mediaSession.setActionHandler("play", toggle);
    navigator.mediaSession.setActionHandler("pause", toggle);
    return () => {
      navigator.mediaSession.setActionHandler("play", null);
      navigator.mediaSession.setActionHandler("pause", null);
    };
  }, [snapshot, bargeIn, startListening, stopListening]);

  return {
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
  };
}
