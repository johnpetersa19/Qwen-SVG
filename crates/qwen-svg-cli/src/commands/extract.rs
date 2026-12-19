//! `qwen-svg extract` implementation.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::Result;
use qwen_svg_core::extract::{extract_assets, ExtractKind};
use qwen_svg_core::parse_qwen_svg;
use serde::Serialize;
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
    let document = parse_qwen_svg(&svg_content)?;
    let kind = match args.what {
        ExtractWhat::All => ExtractKind::All,
        ExtractWhat::Paths => ExtractKind::Paths,
        ExtractWhat::Gradients => ExtractKind::Gradients,
        ExtractWhat::Text => ExtractKind::Text,
        ExtractWhat::Animations => ExtractKind::Animations,
        ExtractWhat::Audio => ExtractKind::Audio,
        ExtractWhat::Fonts => ExtractKind::Fonts,
        ExtractWhat::Layers => ExtractKind::Layers,
    };

    let assets = extract_assets(&document, kind);
    std::fs::create_dir_all(&args.output_dir)?;

    let mut extracted = Vec::new();
    fn write_json<T: Serialize>(
        dir: &std::path::Path,
        filename: &str,
        value: &T,
        out: &mut Vec<String>,
    ) -> Result<()> {
        let path = dir.join(filename);
        std::fs::write(&path, serde_json::to_string_pretty(value)?)?;
        out.push(filename.to_string());
        Ok(())
    }

    if let Some(paths) = &assets.paths {
        write_json(&args.output_dir, "paths.json", paths, &mut extracted)?;
    }
    if let Some(gradients) = &assets.gradients {
        write_json(
            &args.output_dir,
            "gradients.json",
            gradients,
            &mut extracted,
        )?;
    }
    if let Some(text) = &assets.text {
        write_json(&args.output_dir, "text.json", text, &mut extracted)?;
    }
    if let Some(animations) = &assets.animations {
        write_json(
            &args.output_dir,
            "animations.json",
            animations,
            &mut extracted,
        )?;
    }
    if let Some(audios) = &assets.audios {
        write_json(&args.output_dir, "audio.json", audios, &mut extracted)?;
    }
    if let Some(fonts) = &assets.fonts {
        write_json(&args.output_dir, "fonts.json", fonts, &mut extracted)?;
    }
    if let Some(layers) = &assets.layers {
        write_json(&args.output_dir, "layers.json", layers, &mut extracted)?;
    }

    match output_format {
        OutputFormat::Text => {
            println!(
                "Extracted {} file(s) to {}: {}",
                extracted.len(),
                args.output_dir.display(),
                extracted.join(", ")
            );
        }
        OutputFormat::Json | OutputFormat::Yaml => {
            let result = serde_json::json!({
                "output_dir": args.output_dir,
                "extracted": extracted,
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
