use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use anyhow::Result;
use axum::{Router, routing::get};
use rmcp::{
    Json, ServerHandler,
    handler::server::wrapper::Parameters,
    model::{Implementation, ServerCapabilities, ServerConfig},
    schemars, tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;

const ALLOWED_LOCAL_ORIGINS: [&str; 2] = ["http://127.0.0.1:*", "http://localhost:*"];

#[derive(Debug, Clone, Default)]
pub struct RustPptxServer;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PingParams {
    /// Optional message to echo back.
    pub message: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
pub struct PingResponse {
    pub status: String,
    pub reply: String,
    pub server: String,
    pub version: String,
}

#[tool_router]
impl RustPptxServer {
    pub fn new() -> Self {
        Self
    }

    #[tool(
        name = "ping",
        description = "Connectivity check tool that echoes an optional message."
    )]
    fn ping(&self, Parameters(params): Parameters<PingParams>) -> Json<PingResponse> {
        let reply = match params.message {
            Some(msg) if !msg.is_empty() => format!("pong: {msg}"),
            _ => "pong".to_string(),
        };

        Json(PingResponse {
            status: "ok".to_string(),
            reply,
            server: env!("CARGO_PKG_NAME").to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        })
    }
}

#[tool_handler]
impl ServerHandler for RustPptxServer {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(ServerCapabilities::builder().enable_tools().build());
        info.server_info = Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
        info.instructions = Some(
            "rust-pptx local MCP server for ppt-master compatible SVG-to-PPTX workflows."
                .to_string(),
        );
        info
    }
}

/// Returns the default Streamable HTTP configuration bound to loopback origins.
pub fn default_streamable_http_config() -> StreamableHttpServerConfig {
    StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_allowed_origins(ALLOWED_LOCAL_ORIGINS)
}

/// Builds the Axum router with `/health` and the Streamable HTTP `/mcp` endpoint.
pub fn build_router(config: StreamableHttpServerConfig) -> Router {
    let mcp_service = StreamableHttpService::new(
        || Ok(RustPptxServer::new()),
        LocalSessionManager::default().into(),
        config,
    );

    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route_service("/mcp", mcp_service)
}

/// Starts the Streamable HTTP MCP server bound strictly to `127.0.0.1:<port>`.
pub async fn serve_http(port: u16) -> Result<()> {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let listener = TcpListener::bind(addr).await?;
    let local_addr = listener.local_addr()?;

    let config = default_streamable_http_config();
    let cancellation_token = config.cancellation_token.clone();
    let app = build_router(config);

    tracing::info!(
        endpoint = %format!("http://{local_addr}/mcp"),
        "starting rust-pptx Streamable HTTP MCP server"
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            cancellation_token.cancel();
        })
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    if let Err(err) = tokio::signal::ctrl_c().await {
        tracing::error!(%err, "failed to install Ctrl+C handler");
    }
    tracing::info!("shutdown signal received");
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{Request, StatusCode, header},
    };
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;

    async fn post_mcp(app: &Router, body: Value, origin: Option<&str>) -> (StatusCode, Value) {
        let mut req_builder = Request::builder()
            .method("POST")
            .uri("/mcp")
            .header(header::HOST, "127.0.0.1:3000")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream");

        if let Some(origin) = origin {
            req_builder = req_builder.header(header::ORIGIN, origin);
        }

        let req = req_builder
            .body(Body::from(body.to_string()))
            .expect("build request");

        let resp = app.clone().oneshot(req).await.expect("send request");
        let status = resp.status();
        let bytes = resp
            .into_body()
            .collect()
            .await
            .expect("collect body")
            .to_bytes();

        let parsed = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));

        (status, parsed)
    }

    #[tokio::test]
    async fn health_endpoint_returns_ok() {
        let app = build_router(default_streamable_http_config());
        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .expect("build health request"),
            )
            .await
            .expect("call health");

        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp
            .into_body()
            .collect()
            .await
            .expect("read body")
            .to_bytes();
        assert_eq!(&bytes[..], b"ok");
    }

    #[tokio::test]
    async fn mcp_initialize_list_and_call_ping_tool() {
        let app = build_router(default_streamable_http_config());

        let (status, init_resp) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": {
                        "name": "test-client",
                        "version": "0.1.0"
                    }
                }
            }),
            Some("http://localhost:5173"),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "init response: {init_resp}");
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "rust-pptx");
        assert!(init_resp["result"]["capabilities"]["tools"].is_object());

        let (status, list_resp) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/list",
                "params": {}
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "list response: {list_resp}");
        let tools = list_resp["result"]["tools"]
            .as_array()
            .expect("tools array");
        assert!(tools.iter().any(|tool| tool["name"] == "ping"));

        let (status, call_resp) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "ping",
                    "arguments": {
                        "message": "hello"
                    }
                }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "call response: {call_resp}");
        assert_eq!(call_resp["result"]["structuredContent"]["status"], "ok");
        assert_eq!(
            call_resp["result"]["structuredContent"]["reply"],
            "pong: hello"
        );
    }

    #[tokio::test]
    async fn rejects_disallowed_origin_header() {
        let app = build_router(default_streamable_http_config());
        let (status, _resp) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/list",
                "params": {}
            }),
            Some("https://evil.example"),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
}
