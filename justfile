set shell := ["bash", "-cu"]

# Build the TypeScript PWA so rust-embed bundles it into the Rust binary
build-web:
    cd web && npm install && npm run build

# Build the full single-binary Rust CLI (with embedded PWA + sherpa-onnx)
build: build-web
    cargo build --release

# Fast dev build without linking sherpa-onnx (for UI / MCP protocol work)
build-mock: build-web
    cargo build --no-default-features

# Export TypeScript bindings from Rust protocol crate via ts-rs
export-types:
    cargo test -p grill-with-voice-protocol export_bindings

# Run daemon in mock speech mode (no model downloads needed)
dev-daemon:
    cargo run --no-default-features -- serve --mock

# Run Vite frontend dev server with proxy to local daemon
dev-web:
    cd web && npm run dev

# Download default local voice models (Parakeet TDT v2 + Kokoro + Silero VAD)
pull-defaults:
    cargo run --release -- models pull defaults
