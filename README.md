# grill-with-voice

Local-first conversational voice mode for Matt Pocock's `/grilling` skill family (`/wayfinder`, `/grill-me`, `/grill-with-docs`).

Instead of reading and typing through dense decision trees at your keyboard, `grill-with-voice` intercepts `/grilling` frontier rounds over MCP and walks you through each question aloud—at your desk or on your phone—using local, pluggable ONNX speech models (Parakeet TDT, Nemotron Speech Streaming, Kokoro TTS, Silero VAD).

## Architecture

```text
Coding Agent (Claude Code / Codex / OpenCode / Cursor)
   │  MCP stdio (`grill_round`, `grill_status`)
   ▼
grill-with-voice mcp  ──HTTP──▶  grill-with-voice serve (Rust + Axum + sherpa-onnx)
                                │  Embedded TypeScript PWA + WebSocket (JSON + raw f32 PCM)
                                ▼
                     Desktop Browser / Mobile PWA (HTTPS)
```

* **Round-native MCP contract:** Matches `/grilling`'s frontier-round design—your coding agent sends all independent questions for a round in one `grill_round` call; `grill-with-voice` walks you through them one by one by voice (with barge-in, replay, and quick taps) and returns all settled answers together.
* **Zero-friction fallback:** When no voice client is connected (or voice mode is paused), `grill_round` immediately returns `fallback_to_text` so your agent falls back cleanly to normal keyboard grilling.
* **Single compiled binary:** Rust core (`rmcp` + `axum` + `sherpa-onnx`) with the compiled React/TypeScript PWA embedded directly via `rust-embed`. No Python venvs or Node runtime required at runtime.
* **Pluggable local models:** Swap between high-accuracy offline ASR (NVIDIA Parakeet TDT v2/v3), true low-latency streaming ASR (NVIDIA Nemotron Speech Streaming 0.6B), and Kokoro TTS.

## Quick Start

### 1. Build from source

Requires **Rust 1.88+** and **Node.js 20+**.

```bash
# Build the embedded web UI
cd web && npm install && npm run build && cd ..

# Build the Rust binary (automatically links prebuilt sherpa-onnx static libs)
cargo build --release
```

> Want to test the MCP + Web UI flow immediately without downloading speech models? Run `cargo run --no-default-features -- serve --mock`.

### 2. Pull local voice models

```bash
# Pull defaults: parakeet-tdt-0.6b-v2 + kokoro-en-v0_19 + silero-vad
./target/release/grill-with-voice models pull defaults

# Or pull NVIDIA Nemotron Streaming for live partial transcripts as you speak
./target/release/grill-with-voice models pull nemotron-streaming-0.6b-560ms

# See all available models and local status
./target/release/grill-with-voice models list
```

### 3. Start the local voice daemon

```bash
./target/release/grill-with-voice serve
# Listening on http://127.0.0.1:4190
```

Open `http://127.0.0.1:4190` in your browser and click **Load Demo Round** to test TTS, barge-in, option taps, and voice replies immediately.

### 4. Register the MCP server & companion skill

Add `grill-with-voice` to your coding harness MCP configuration (e.g. Claude Code `~/.claude.json`, Cursor `.cursor/mcp.json`, or OpenCode config):

```json
{
  "mcpServers": {
    "grill-with-voice": {
      "command": "/path/to/grill-with-voice",
      "args": ["mcp"]
    }
  }
}
```

Install the drop-in companion skill from `skill/grill-with-voice/SKILL.md` into your agent's skills directory (e.g. `~/.claude/skills/grill-with-voice/SKILL.md` or `.agents/skills/grill-with-voice/SKILL.md`).

## Supported Voice Models

| Role | Model ID | Mode | Notes |
|---|---|---|---|
| **STT (Default EN)** | `parakeet-tdt-0.6b-v2` | Offline + Silero VAD | Highest English accuracy, automatic punctuation & casing |
| **STT (Multilingual)** | `parakeet-tdt-0.6b-v3` | Offline + Silero VAD | 25 European languages with auto language detection |
| **STT (Streaming)** | `nemotron-streaming-0.6b-560ms` | True Streaming | Live partial captions as you talk (balanced latency/accuracy) |
| **STT (Ultra-Low Latency)** | `nemotron-streaming-0.6b-160ms` | True Streaming | Fastest partial updates for crisp turn-taking |
| **TTS (Default)** | `kokoro-en-v0_19` | Sentence-streamed | 11 built-in voices (`af_bella`, `am_michael`, `bf_emma`, etc.) |
| **VAD** | `silero-vad` | Streaming | Silence segmentation for Parakeet chunking & end-of-turn |

Models are downloaded from the [sherpa-onnx releases](https://github.com/k2-fsa/sherpa-onnx/releases) and are not part of this repository; each carries its own upstream license. Kokoro is fetched with `lexicon-en-us.txt`, because sherpa-onnx 2.x no longer phonemizes with espeak-ng.

Pick the speech model and the voice in the page header. Choosing a model that is not installed downloads it (about 450 MB) while the current one keeps working. Picks apply at once and are saved to `config.toml`.

Or set them with CLI flags, which win over the saved picks at startup, or in `~/.config/grill-with-voice/config.toml`:

```bash
grill-with-voice serve --stt nemotron-streaming-0.6b-560ms --tts kokoro-en-v0_19 --voice am_michael
```

## Security

The daemon has no login. Anything that can reach it can read the current round, hear your transcripts, and answer for you, and those answers go to your coding agent as decisions. So it keeps other websites out:

* **Loopback only by default.** It binds `127.0.0.1:4190` and answers only to `localhost`, `*.localhost`, `127.0.0.1` and `::1`. Requests with any other `Host` header are refused (HTTP 421), which stops DNS rebinding.
* **Same-origin only.** A browser request whose `Origin` differs from the address it was sent to is refused (HTTP 403). This covers the WebSocket, which browsers do not protect with CORS.

To reach the daemon through another name (a Tailscale Serve name, or a local HTTPS proxy), allow that name explicitly:

```bash
grill-with-voice serve --allow-host my-box.my-tailnet.ts.net
```

or in `~/.config/grill-with-voice/config.toml`:

```toml
allowed_hosts = ["my-box.my-tailnet.ts.net", "grill.example.internal"]
```

Only expose it to networks you trust (your own tailnet, not a public tunnel). Local processes on the same machine can always reach it.

## Using on Mobile (Android / iOS)

Browsers require **HTTPS** for microphone access (`getUserMedia`) on any non-localhost address. `grill-with-voice` stays transport-agnostic and binds to `127.0.0.1:4190` by default.

See [docs/mobile-https.md](docs/mobile-https.md) for 1-command recipes using **Tailscale Serve**, **Caddy + mkcert**, or **Cloudflare Tunnel**.

## Voice Commands

During a round, `grill-with-voice` handles common navigation phrases locally without burning an agent turn:
* *"Repeat"* / *"Say that again"* — replays the current question
* *"Read the options"* — reads only the options and recommendation
* *"Take the recommendation"* / *"Sounds good"* — accepts the agent's `➡️` recommendation and advances
* *"Skip"* / *"Next"* / *"Go back"* — moves across questions in the frontier round
* *"Submit round"* — submits all recorded answers to the waiting agent

Anything else—including hybrid answers like *"Go with option B, except keep Postgres instead of SQLite"*—is passed verbatim in `response_text` to the coding agent.

## License

MIT
