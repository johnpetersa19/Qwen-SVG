//! Standalone Qwen-SVG MCP server executable.

use clap::Parser;
use qwen_svg_mcp::McpServer;

#[derive(Debug, Parser)]
#[command(name = "qwen-svg-mcp", about = "Qwen-SVG MCP server (stdio)")]
struct Args {
    /// Sandbox root: every tool path must resolve inside this directory.
    #[arg(long)]
    root: Option<std::path::PathBuf>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    tracing_subscriber::fmt()
        .with_env_filter(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "qwen_svg_mcp=info".to_string()),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let server = match args.root {
        Some(root) => McpServer::new().with_root(root),
        None => McpServer::new(),
    };
    server
        .run_stdio()
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))
}
