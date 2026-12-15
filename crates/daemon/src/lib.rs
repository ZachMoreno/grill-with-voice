pub mod assets;
pub mod routes;
pub mod state;

use anyhow::Context;
use grill_voice_speech::SpeechRuntime;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;

pub async fn run_server(bind_addr: &str, speech: Arc<SpeechRuntime>) -> anyhow::Result<()> {
    let state = state::DaemonState::new(speech);
    let app = routes::build_router(state);

    let addr: SocketAddr = bind_addr
        .parse()
        .with_context(|| format!("invalid bind address '{bind_addr}'"))?;
    let listener = TcpListener::bind(addr).await?;

    tracing::info!("grill-voice daemon listening on http://{addr}");
    eprintln!("grill-voice daemon listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
