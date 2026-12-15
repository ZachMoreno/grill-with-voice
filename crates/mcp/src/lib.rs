use grill_with_voice_protocol::{
    GrillRoundRequest, GrillRoundResponse, GrillStatusRequest, RoundStatus,
};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock as Content};
use rmcp::transport::stdio;
use rmcp::{ErrorData as McpError, ServiceExt, tool, tool_router};

#[derive(Clone)]
pub struct GrillWithVoiceMcpServer {
    daemon_url: String,
    http: reqwest::Client,
}

impl GrillWithVoiceMcpServer {
    pub fn new(daemon_url: String) -> Self {
        Self {
            daemon_url: daemon_url.trim_end_matches('/').to_string(),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(3600))
                .build()
                .expect("reqwest client"),
        }
    }
}

#[tool_router(server_handler)]
impl GrillWithVoiceMcpServer {
    #[tool(
        description = "Present a complete /grilling frontier round to the user via local voice conversation mode. Blocks until the user answers all questions via voice or tap, or returns status='fallback_to_text' immediately if voice mode is offline/paused."
    )]
    async fn grill_round(
        &self,
        Parameters(request): Parameters<GrillRoundRequest>,
    ) -> Result<CallToolResult, McpError> {
        let endpoint = format!("{}/api/rounds", self.daemon_url);
        let response = match self.http.post(&endpoint).json(&request).send().await {
            Ok(resp) if resp.status().is_success() => match resp.json::<GrillRoundResponse>().await
            {
                Ok(parsed) => parsed,
                Err(err) => {
                    tracing::warn!(?err, "failed to parse daemon response; falling back to text");
                    GrillRoundResponse {
                        status: RoundStatus::FallbackToText,
                        answers: vec![],
                    }
                }
            },
            Ok(resp) => {
                tracing::warn!(status = %resp.status(), "daemon returned non-2xx; falling back to text");
                GrillRoundResponse {
                    status: RoundStatus::FallbackToText,
                    answers: vec![],
                }
            }
            Err(err) => {
                tracing::debug!(?err, "grill-with-voice daemon unreachable; falling back to text");
                GrillRoundResponse {
                    status: RoundStatus::FallbackToText,
                    answers: vec![],
                }
            }
        };

        let payload = serde_json::to_string_pretty(&response)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Ok(CallToolResult::success(vec![Content::text(payload)]))
    }

    #[tool(
        description = "Speak a brief one-sentence transition or status update to the connected voice client while reading code, updating specs, or moving to the next Wayfinder ticket."
    )]
    async fn grill_status(
        &self,
        Parameters(request): Parameters<GrillStatusRequest>,
    ) -> Result<CallToolResult, McpError> {
        let endpoint = format!("{}/api/status", self.daemon_url);
        let delivered = self
            .http
            .post(&endpoint)
            .json(&request)
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false);

        let payload = serde_json::json!({ "delivered": delivered }).to_string();
        Ok(CallToolResult::success(vec![Content::text(payload)]))
    }
}

pub async fn run_stdio_server(daemon_url: String) -> anyhow::Result<()> {
    tracing::info!(daemon_url = %daemon_url, "starting grill-with-voice MCP stdio server");
    let service = GrillWithVoiceMcpServer::new(daemon_url)
        .serve(stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}
