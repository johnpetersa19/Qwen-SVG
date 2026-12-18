//! Standalone Qwen-SVG MCP server executable.

use anyhow::Result;
use qwen_svg_mcp::McpServer;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "qwen_svg_mcp=info".to_string()),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    McpServer::new().run_stdio().await
}
