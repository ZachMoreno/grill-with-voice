use clap::{Parser, Subcommand};
use grill_with_voice_speech::SpeechRuntime;
use grill_with_voice_speech::config::VoiceConfig;
use grill_with_voice_speech::registry::{
    DEFAULT_MODEL_IDS, MODEL_REGISTRY, download_model, is_installed,
};
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "grill-with-voice",
    version,
    about = "Local-first voice conversation mode for /grilling and /wayfinder"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the local voice daemon + embedded TypeScript PWA
    Serve {
        /// Address to bind HTTP + WebSocket server (e.g. 127.0.0.1:4190)
        #[arg(long)]
        bind: Option<String>,
        /// Override STT model ID (e.g. parakeet-tdt-0.6b-v2, nemotron-streaming-0.6b-560ms)
        #[arg(long)]
        stt: Option<String>,
        /// Override TTS model ID (e.g. kokoro-en-v0_19)
        #[arg(long)]
        tts: Option<String>,
        /// Override Kokoro voice name (e.g. af_bella, am_michael, bf_emma)
        #[arg(long)]
        voice: Option<String>,
        /// Run with zero-download mock speech engines for instant UI/MCP testing
        #[arg(long)]
        mock: bool,
        /// Also answer to this hostname (repeatable), e.g. a Tailscale Serve or
        /// local HTTPS proxy name. Loopback names are always allowed.
        #[arg(long = "allow-host", value_name = "HOST")]
        allow_hosts: Vec<String>,
    },
    /// Run the MCP stdio server (configure your coding harness to invoke `grill-with-voice mcp`)
    Mcp {
        /// URL of the running local voice daemon
        #[arg(long, default_value = "http://127.0.0.1:4190")]
        daemon_url: String,
    },
    /// Manage local ONNX speech models
    Models {
        #[command(subcommand)]
        action: ModelAction,
    },
    /// Initialize ~/.config/grill-with-voice/config.toml and print MCP setup snippet
    Init,
}

#[derive(Subcommand)]
enum ModelAction {
    /// List supported speech models and installation status
    List,
    /// Download a model by ID, or pass `defaults` for Parakeet + Kokoro + Silero VAD
    Pull {
        /// Model ID (e.g. parakeet-tdt-0.6b-v2, nemotron-streaming-0.6b-560ms, defaults)
        model: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Always log to stderr so `grill-with-voice mcp` keeps stdout clean for JSON-RPC.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Serve {
            bind,
            stt,
            tts,
            voice,
            mock,
            allow_hosts,
        } => {
            let mut cfg = VoiceConfig::load_or_default()?;
            if let Some(b) = bind {
                cfg.bind_addr = b;
            }
            if let Some(s) = stt {
                cfg.stt_model = s;
            }
            if let Some(t) = tts {
                cfg.tts_model = t;
            }
            if let Some(v) = voice {
                cfg.tts_voice = v;
            }
            cfg.allowed_hosts.extend(allow_hosts);
            let speech = Arc::new(SpeechRuntime::initialize(&cfg, mock)?);
            grill_with_voice_daemon::run_server(&cfg.bind_addr, &cfg.allowed_hosts, speech).await?;
        }
        Commands::Mcp { daemon_url } => {
            grill_with_voice_mcp::run_stdio_server(daemon_url).await?;
        }
        Commands::Models { action } => {
            let models_dir = VoiceConfig::models_dir()?;
            match action {
                ModelAction::List => {
                    println!("Models directory: {}\n", models_dir.display());
                    println!(
                        "{:<32} {:<14} {:<10} {}",
                        "MODEL ID", "ROLE", "STATUS", "DESCRIPTION"
                    );
                    println!("{}", "-".repeat(96));
                    for spec in MODEL_REGISTRY {
                        let status = if is_installed(&models_dir, spec) {
                            "installed"
                        } else {
                            "available"
                        };
                        println!(
                            "{:<32} {:<14} {:<10} {} (~{} MB)",
                            spec.id,
                            format!("{:?}", spec.kind),
                            status,
                            spec.description,
                            spec.approx_size_mb
                        );
                    }
                }
                ModelAction::Pull { model } => {
                    if model == "defaults" {
                        for id in DEFAULT_MODEL_IDS {
                            let path = download_model(&models_dir, id, |_| {}).await?;
                            println!("Ready: {} -> {}", id, path.display());
                        }
                    } else {
                        let path = download_model(&models_dir, &model, |_| {}).await?;
                        println!("Ready: {} -> {}", model, path.display());
                    }
                }
            }
        }
        Commands::Init => {
            let cfg = VoiceConfig::load_or_default()?;
            let saved = cfg.save()?;
            let exe = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "grill-with-voice".to_string());

            println!("Saved config: {}\n", saved.display());
            println!("Add this MCP server entry to Claude Code, Cursor, Codex, or OpenCode:\n");
            let snippet = serde_json::json!({
                "mcpServers": {
                    "grill-with-voice": {
                        "command": exe,
                        "args": ["mcp"]
                    }
                }
            });
            println!("{}", serde_json::to_string_pretty(&snippet)?);
            println!("\nNext steps:");
            println!("  1. Copy skill/grill-with-voice/SKILL.md into your agent skills folder.");
            println!("  2. Pull models: grill-with-voice models pull defaults");
            println!("  3. Start daemon: grill-with-voice serve");
        }
    }

    Ok(())
}
