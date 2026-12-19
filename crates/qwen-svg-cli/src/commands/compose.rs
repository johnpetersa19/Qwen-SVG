//! `qwen-svg compose` implementation.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::{eyre::bail, Result};
use qwen_svg_core::compose::{compose_documents, ComposeMode as CoreComposeMode};
use qwen_svg_core::{document_to_svg, parse_qwen_svg};
use tracing::info;

use crate::output::OutputFormat;

/// Composition strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ComposeMode {
    /// Overlay documents.
    Overlay,
    /// Arrange documents in sequence.
    Sequence,
    /// Arrange documents in a grid.
    Grid,
    /// Compose documents on a timeline.
    Timeline,
}

/// Arguments accepted by `qwen-svg compose`.
#[derive(Debug, Args)]
pub struct ComposeArgs {
    /// Input SVG files.
    pub inputs: Vec<PathBuf>,

    /// Output file.
    #[arg(short, long, default_value = "composed.svg")]
    pub output: PathBuf,

    /// Composition strategy.
    #[arg(long, value_enum, default_value = "overlay")]
    pub mode: ComposeMode,
}

/// Composes multiple Qwen-SVG documents.
pub fn compose_command(args: ComposeArgs, output_format: OutputFormat) -> Result<()> {
    info!("Composing {} files", args.inputs.len());

    if args.inputs.is_empty() {
        bail!("compose requires at least one input SVG file");
    }

    let mut documents = Vec::with_capacity(args.inputs.len());
    for path in &args.inputs {
        let content = std::fs::read_to_string(path)?;
        let document = parse_qwen_svg(&content)?;
        documents.push(document);
    }

    let mode = match args.mode {
        ComposeMode::Overlay => CoreComposeMode::Overlay,
        ComposeMode::Sequence => CoreComposeMode::Sequence,
        ComposeMode::Grid => CoreComposeMode::Grid,
        ComposeMode::Timeline => CoreComposeMode::Timeline,
    };

    let composed = compose_documents(&documents, mode)?;
    let kind = composed.kind_name().to_string();
    std::fs::write(&args.output, document_to_svg(&composed))?;

    match output_format {
        OutputFormat::Text => {
            println!(
                "Composed {} document(s) into {} ({kind})",
                documents.len(),
                args.output.display()
            );
        }
        OutputFormat::Json | OutputFormat::Yaml => {
            let result = serde_json::json!({
                "output": args.output,
                "inputs": documents.len(),
                "type": kind,
                "success": true,
            });
            if output_format == OutputFormat::Json {
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else {
                println!("{}", serde_yaml::to_string(&result)?);
            }
        }
    }

    Ok(())
}
