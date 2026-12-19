//! `qwen-svg mcp` implementation.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::Result;
use qwen_svg_mcp::McpServer;
use tracing::info;

/// Transport used by the MCP server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum McpTransport {
    /// Standard input/output.
    Stdio,
    /// HTTP transport.
    Http,
    /// Server-sent events transport.
    Sse,
}

/// Arguments accepted by `qwen-svg mcp`.
#[derive(Debug, Args)]
pub struct McpArgs {
    /// Transport used by the server.
    #[arg(long, value_enum, default_value = "stdio")]
    pub transport: McpTransport,

    /// Port used by HTTP and SSE transports.
    #[arg(long, default_value = "3000")]
    pub port: u16,

    /// Enable permissive CORS for HTTP transports.
    #[arg(long)]
    pub cors: bool,

    /// Sandbox root: every tool path must resolve inside this directory.
    #[arg(long)]
    pub root: Option<PathBuf>,
}

/// Starts the MCP server.
pub async fn mcp_command(args: McpArgs) -> Result<()> {
    info!("Starting MCP server with {:?} transport", args.transport);

    match args.transport {
        McpTransport::Stdio => {
            let server = match args.root {
                Some(root) => McpServer::new().with_root(root),
                None => McpServer::new(),
            };
            server
                .run_stdio()
                .await
                .map_err(|error| color_eyre::Report::msg(error.to_string()))
        }
        McpTransport::Http | McpTransport::Sse => Err(color_eyre::Report::msg(format!(
            "{:?} transport is not implemented yet",
            args.transport
        ))),
    }
}
