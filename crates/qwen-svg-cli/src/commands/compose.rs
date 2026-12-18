//! `qwen-svg compose` implementation.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::Result;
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

impl ComposeMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Overlay => "overlay",
            Self::Sequence => "sequence",
            Self::Grid => "grid",
            Self::Timeline => "timeline",
        }
    }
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

    // TODO: Parse and compose the input documents.
    match output_format {
        OutputFormat::Text => {
            println!(
                "Would compose {} mode -> {}",
                args.mode.as_str(),
                args.output.display()
            )
        }
        OutputFormat::Json => {
            let result = serde_json::json!({
                "inputs": args.inputs,
                "output": args.output,
                "mode": args.mode.as_str(),
            });
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        OutputFormat::Yaml => {
            let result = serde_json::json!({
                "inputs": args.inputs,
                "output": args.output,
                "mode": args.mode.as_str(),
            });
            println!("{}", serde_yaml::to_string(&result)?);
        }
    }

    Ok(())
}
