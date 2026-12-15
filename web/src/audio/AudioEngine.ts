import { EarconKind } from "../types";

const CAPTURE_WORKLET_SOURCE = `
class Pcm16kCaptureProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.ratio = sampleRate / 16000;
    this.buffer = [];
    this.chunkSize = 1600; // 100ms at 16kHz
  }

  process(inputs) {
    const input = inputs[0];
    if (!input || !input[0]) return true;
    const channel = input[0];

    const step = this.ratio;
    let sumSq = 0;
    for (let i = 0; i < channel.length; i += step) {
      const idx = Math.floor(i);
      const sample = channel[idx] || 0;
      this.buffer.push(sample);
      sumSq += sample * sample;
    }

    if (this.buffer.length >= this.chunkSize) {
      const out = new Float32Array(this.buffer.splice(0, this.chunkSize));
      const rms = Math.sqrt(sumSq / Math.max(1, channel.length / step));
      this.port.postMessage({ pcm: out, rms }, [out.buffer]);
    }
    return true;
  }
}
registerProcessor("pcm-16k-capture", Pcm16kCaptureProcessor);
`;

export class AudioEngine {
  private ctx: AudioContext | null = null;
  private nextPlayTime = 0;
  private activeSources = new Set<AudioBufferSourceNode>();
  private ttsSampleRate = 24000;

  private micStream: MediaStream | null = null;
  private micSource: MediaStreamAudioSourceNode | null = null;
  private captureNode: AudioWorkletNode | null = null;
  private workletLoaded = false;

  private wakeLock: WakeLockSentinel | null = null;

  public async unlock(): Promise<void> {
    if (!this.ctx) {
      this.ctx = new AudioContext();
    }
    if (this.ctx.state === "suspended") {
      await this.ctx.resume();
    }
  }

  public setTtsSampleRate(sampleRate: number): void {
    this.ttsSampleRate = sampleRate;
  }

  public enqueuePcm(samples: Float32Array<ArrayBuffer>): void {
    if (!this.ctx || samples.length === 0) return;
    if (this.ctx.state === "suspended") {
      void this.ctx.resume();
    }

    const buffer = this.ctx.createBuffer(1, samples.length, this.ttsSampleRate);
    buffer.copyToChannel(samples, 0);

    const source = this.ctx.createBufferSource();
    source.buffer = buffer;
    source.connect(this.ctx.destination);

    const now = this.ctx.currentTime;
    const startAt = Math.max(now + 0.015, this.nextPlayTime);
    source.start(startAt);
    this.nextPlayTime = startAt + buffer.duration;

    this.activeSources.add(source);
    source.onended = () => {
      this.activeSources.delete(source);
    };
  }

  public stopPlayback(): void {
    for (const src of this.activeSources) {
      try {
        src.stop();
      } catch {
        // already stopped
      }
    }
    this.activeSources.clear();
    if (this.ctx) {
      this.nextPlayTime = this.ctx.currentTime;
    }
  }

  public playEarcon(kind: EarconKind): void {
    if (!this.ctx) return;
    const now = this.ctx.currentTime;
    const osc = this.ctx.createOscillator();
    const gain = this.ctx.createGain();
    osc.connect(gain);
    gain.connect(this.ctx.destination);

    const [f1, f2, dur] =
      kind === "new_round"
        ? [523.25, 659.25, 0.16]
        : kind === "listening_start"
          ? [440, 587.33, 0.1]
          : kind === "listening_stop"
            ? [587.33, 392.0, 0.1]
            : [523.25, 783.99, 0.18];

    osc.type = "sine";
    osc.frequency.setValueAtTime(f1, now);
    osc.frequency.exponentialRampToValueAtTime(f2, now + dur);

    gain.gain.setValueAtTime(0.001, now);
    gain.gain.exponentialRampToValueAtTime(0.07, now + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.001, now + dur);

    osc.start(now);
    osc.stop(now + dur + 0.02);
  }

  public async startMic(
    onChunk: (pcm: Float32Array, rms: number) => void
  ): Promise<void> {
    await this.unlock();
    this.stopPlayback();

    if (!this.ctx) throw new Error("AudioContext unavailable");

    if (!this.workletLoaded) {
      const blob = new Blob([CAPTURE_WORKLET_SOURCE], {
        type: "application/javascript",
      });
      const url = URL.createObjectURL(blob);
      await this.ctx.audioWorklet.addModule(url);
      URL.revokeObjectURL(url);
      this.workletLoaded = true;
    }

    this.micStream = await navigator.mediaDevices.getUserMedia({
      audio: {
        channelCount: 1,
        echoCancellation: true,
        noiseSuppression: true,
        autoGainControl: true,
      },
    });

    this.micSource = this.ctx.createMediaStreamSource(this.micStream);
    this.captureNode = new AudioWorkletNode(this.ctx, "pcm-16k-capture");
    this.captureNode.port.onmessage = (ev) => {
      const { pcm, rms } = ev.data as { pcm: Float32Array; rms: number };
      onChunk(pcm, rms);
    };

    this.micSource.connect(this.captureNode);
  }

  public stopMic(): void {
    if (this.captureNode) {
      this.captureNode.disconnect();
      this.captureNode.port.onmessage = null;
      this.captureNode = null;
    }
    if (this.micSource) {
      this.micSource.disconnect();
      this.micSource = null;
    }
    if (this.micStream) {
      for (const track of this.micStream.getTracks()) {
        track.stop();
      }
      this.micStream = null;
    }
  }

  public async requestWakeLock(): Promise<void> {
    if ("wakeLock" in navigator && !this.wakeLock) {
      try {
        this.wakeLock = await navigator.wakeLock.request("screen");
        this.wakeLock.addEventListener("release", () => {
          this.wakeLock = null;
        });
      } catch {
        // Ignore on unsupported or backgrounded tabs
      }
    }
  }

  public async releaseWakeLock(): Promise<void> {
    if (this.wakeLock) {
      try {
        await this.wakeLock.release();
      } catch {
        // Ignore
      }
      this.wakeLock = null;
    }
  }
}
