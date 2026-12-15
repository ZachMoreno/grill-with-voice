pub mod assets;
pub mod guard;
pub mod routes;
pub mod state;

use anyhow::Context;
use grill_with_voice_speech::SpeechRuntime;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;

pub async fn run_server(
    bind_addr: &str,
    allowed_hosts: &[String],
    speech: Arc<SpeechRuntime>,
) -> anyhow::Result<()> {
    let state = state::DaemonState::new(speech);
    let app = routes::build_router(state).layer(axum::middleware::from_fn_with_state(
        guard::HostGuard::new(allowed_hosts),
        guard::check,
    ));

    let addr: SocketAddr = bind_addr
        .parse()
        .with_context(|| format!("invalid bind address '{bind_addr}'"))?;
    let listener = TcpListener::bind(addr).await?;

    tracing::info!("grill-with-voice daemon listening on http://{addr}");
    eprintln!("grill-with-voice daemon listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
