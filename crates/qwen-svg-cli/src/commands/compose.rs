//! `qwen-svg compose` implementation.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::{eyre::bail, Result};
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
pub fn compose_command(args: ComposeArgs, _output_format: OutputFormat) -> Result<()> {
    info!("Composing {} files", args.inputs.len());

    bail!("compose is not implemented yet; use qwen-svg create to generate new documents")
}
