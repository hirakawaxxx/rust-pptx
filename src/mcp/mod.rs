use axum::{Router, routing::get};
use rmcp::transport::streamable_http_server::StreamableHttpServerConfig;

/// Returns the base HTTP router and default Streamable HTTP server configuration.
/// Full MCP handler wiring is tracked in TSK-002.
pub fn default_streamable_http_config() -> StreamableHttpServerConfig {
    StreamableHttpServerConfig::default()
}

pub fn health_router() -> Router {
    Router::new().route("/health", get(|| async { "ok" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructs_router_and_rmcp_config() {
        let _router = health_router();
        let _config = default_streamable_http_config();
    }
}
