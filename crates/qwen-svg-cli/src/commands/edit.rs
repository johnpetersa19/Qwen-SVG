//! `qwen-svg edit` implementation.

use std::path::PathBuf;

use clap::Args;
use color_eyre::{eyre::bail, Result};
use qwen_svg_core::{edit::EditOperation, parse_qwen_svg};
use tracing::info;

use crate::output::OutputFormat;

/// Arguments accepted by `qwen-svg edit`.
#[derive(Debug, Args)]
pub struct EditArgs {
    /// Input SVG file.
    pub input: PathBuf,

    /// Output file. The input is overwritten when omitted.
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Inline JSON array of edit operations (same contract as MCP `edit_svg`).
    #[arg(long)]
    pub ops_json: Option<String>,

    /// JSON file containing an array of edit operations.
    #[arg(long)]
    pub ops_file: Option<PathBuf>,
}

/// Parses, validates, and (once implemented) edits a Qwen-SVG document.
pub fn edit_command(args: EditArgs, _output_format: OutputFormat) -> Result<()> {
    info!("Editing: {}", args.input.display());

    let operations: Vec<EditOperation> = if let Some(json) = &args.ops_json {
        serde_json::from_str(json)
            .map_err(|error| color_eyre::eyre::eyre!("invalid --ops-json: {error}"))?
    } else if let Some(path) = &args.ops_file {
        let content = std::fs::read_to_string(path)?;
        serde_json::from_str(&content).map_err(|error| {
            color_eyre::eyre::eyre!("invalid operations file {}: {error}", path.display())
        })?
    } else {
        return Err(color_eyre::eyre::eyre!(
            "no edit operations specified; pass --ops-json or --ops-file"
        ));
    };

    let _svg_content = std::fs::read_to_string(&args.input)?;
    let _document = parse_qwen_svg(&_svg_content)?;
    info!("Parsed {} edit operation(s)", operations.len());

    bail!(
        "edit operations (--ops-json/--ops-file) are not implemented yet; use qwen-svg create to generate new documents"
    )
}
