//! Qwen-SVG MCP Server
//!
//! Model Context Protocol server for AI integration.

pub mod server;
pub mod tools;

pub use server::McpServer;
pub use tools::*;
