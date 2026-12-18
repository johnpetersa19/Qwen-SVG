//! `qwen-svg extract` implementation.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::Result;
use qwen_svg_core::parse_qwen_svg;
use tracing::info;

use crate::output::OutputFormat;

/// Component category to extract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ExtractWhat {
    /// All supported components.
    All,
    /// Vector paths.
    Paths,
    /// Gradients.
    Gradients,
    /// Text elements.
    Text,
    /// Animations.
    Animations,
    /// Audio data.
    Audio,
    /// Font definitions.
    Fonts,
    /// Layers.
    Layers,
}

impl ExtractWhat {
    fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Paths => "paths",
            Self::Gradients => "gradients",
            Self::Text => "text",
            Self::Animations => "animations",
            Self::Audio => "audio",
            Self::Fonts => "fonts",
            Self::Layers => "layers",
        }
    }
}

/// Arguments accepted by `qwen-svg extract`.
#[derive(Debug, Args)]
pub struct ExtractArgs {
    /// Input SVG file.
    pub input: PathBuf,

    /// Output directory.
    #[arg(short, long, default_value = "extracted")]
    pub output_dir: PathBuf,

    /// Component category to extract.
    #[arg(short, long, value_enum, default_value = "all")]
    pub what: ExtractWhat,
}

/// Extracts components from a Qwen-SVG document.
pub fn extract_command(args: ExtractArgs, output_format: OutputFormat) -> Result<()> {
    info!("Extracting from: {}", args.input.display());

    let svg_content = std::fs::read_to_string(&args.input)?;
    parse_qwen_svg(&svg_content)?;
    std::fs::create_dir_all(&args.output_dir)?;

    // TODO: Write the selected components to `output_dir`.
    match output_format {
        OutputFormat::Text => {
            println!(
                "Would extract {} to {}",
                args.what.as_str(),
                args.output_dir.display()
            )
        }
        OutputFormat::Json => {
            let result = serde_json::json!({
                "outputDir": args.output_dir,
                "what": args.what.as_str(),
            });
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        OutputFormat::Yaml => {
            let result = serde_json::json!({
                "outputDir": args.output_dir,
                "what": args.what.as_str(),
            });
            println!("{}", serde_yaml::to_string(&result)?);
        }
    }

    Ok(())
}
