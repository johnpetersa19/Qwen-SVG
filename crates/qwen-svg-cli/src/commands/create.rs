//! `qwen-svg create` implementation.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::Result;
use qwen_svg_core::{
    create_document, document_to_svg, validate_create_options, CreateDocumentOptions, DocumentKind,
};
use tracing::info;

use crate::output::OutputFormat;

/// Kind of Qwen-SVG document to create.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CreateType {
    /// Static vector image.
    Image,
    /// Animated vector document.
    Video,
    /// Text and calligraphy document.
    Text,
    /// Audio synthesis document.
    Audio,
    /// Document containing multiple modalities.
    Multimodal,
}

/// Arguments accepted by `qwen-svg create`.
#[derive(Debug, Args)]
pub struct CreateArgs {
    /// Type of Qwen-SVG document to create.
    #[arg(value_enum)]
    pub r#type: CreateType,

    /// Output file path.
    #[arg(short, long, default_value = "output.svg")]
    pub output: PathBuf,

    /// Width in pixels.
    #[arg(long, default_value = "512")]
    pub width: u32,

    /// Height in pixels.
    #[arg(long, default_value = "512")]
    pub height: u32,

    /// Title metadata.
    #[arg(long)]
    pub title: Option<String>,

    /// Description metadata.
    #[arg(long)]
    pub description: Option<String>,

    /// Primary language (BCP 47) for text/language documents.
    #[arg(long)]
    pub language: Option<String>,

    /// Video duration in seconds.
    #[arg(long, default_value = "5.0")]
    pub duration: f32,

    /// Video frames per second.
    #[arg(long, default_value = "30")]
    pub fps: u32,

    /// Audio sample rate in Hz.
    #[arg(long, default_value = "16000")]
    pub sample_rate: u32,

    /// Audio analysis window size in milliseconds.
    #[arg(long, default_value = "64")]
    pub window_ms: f32,

    /// Audio analysis hop size in milliseconds.
    #[arg(long, default_value = "32")]
    pub hop_ms: f32,
}

/// Creates and serializes a new Qwen-SVG document.
pub fn create_command(args: CreateArgs, output_format: OutputFormat) -> Result<()> {
    info!("Creating {:?} Qwen-SVG", args.r#type);

    let kind = match args.r#type {
        CreateType::Image => DocumentKind::Image,
        CreateType::Video => DocumentKind::Video,
        CreateType::Text => DocumentKind::Text,
        CreateType::Audio => DocumentKind::Audio,
        CreateType::Multimodal => DocumentKind::Multimodal,
    };
    let options = CreateDocumentOptions {
        kind,
        width: args.width,
        height: args.height,
        title: args.title,
        description: args.description,
        language: args.language,
        duration: args.duration,
        fps: args.fps,
        sample_rate: args.sample_rate,
        window_ms: args.window_ms,
        hop_ms: args.hop_ms,
    };
    validate_create_options(&options).map_err(|error| color_eyre::eyre::eyre!(error))?;
    let document = create_document(&options);

    std::fs::write(&args.output, document_to_svg(&document))?;
    let doc_type = document.kind_name();

    match output_format {
        OutputFormat::Text => println!("Created: {} ({doc_type})", args.output.display()),
        OutputFormat::Json => {
            let result = serde_json::json!({
                "file": args.output,
                "type": doc_type,
            });
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        OutputFormat::Yaml => {
            let result = serde_json::json!({
                "file": args.output,
                "type": doc_type,
            });
            println!("{}", serde_yaml::to_string(&result)?);
        }
    }

    Ok(())
}
