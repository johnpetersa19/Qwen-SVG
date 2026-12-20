//! `qwen-svg diff` implementation.

use std::path::PathBuf;

use clap::Args;
use color_eyre::Result;
use qwen_svg_core::diff::diff_documents;
use qwen_svg_core::parse_qwen_svg;
use tracing::info;

use crate::output::OutputFormat;

/// Arguments accepted by `qwen-svg diff`.
#[derive(Debug, Args)]
pub struct DiffArgs {
    /// Original SVG file.
    pub before: PathBuf,

    /// Updated SVG file.
    pub after: PathBuf,
}

/// Computes a semantic AST diff between two Qwen-SVG documents.
pub fn diff_command(args: DiffArgs, output_format: OutputFormat) -> Result<()> {
    info!(
        "Diffing: {} -> {}",
        args.before.display(),
        args.after.display()
    );

    let before_svg = std::fs::read_to_string(&args.before)?;
    let after_svg = std::fs::read_to_string(&args.after)?;
    let before = parse_qwen_svg(&before_svg)?;
    let after = parse_qwen_svg(&after_svg)?;

    let diff = diff_documents(&before, &after);

    match output_format {
        OutputFormat::Text => {
            if diff.is_empty() {
                println!("No semantic differences.");
            } else {
                if diff.modality_changed {
                    println!("modality: changed");
                }
                if diff.canvas_changed {
                    println!("canvas: changed");
                }
                if !diff.added_layers.is_empty() {
                    println!("layers +: {}", diff.added_layers.join(", "));
                }
                if !diff.removed_layers.is_empty() {
                    println!("layers -: {}", diff.removed_layers.join(", "));
                }
                if !diff.added_elements.is_empty() {
                    println!("elements +: {}", diff.added_elements.join(", "));
                }
                if !diff.removed_elements.is_empty() {
                    println!("elements -: {}", diff.removed_elements.join(", "));
                }
                if !diff.modified_elements.is_empty() {
                    println!("elements ~: {}", diff.modified_elements.join(", "));
                }
                if diff.animation_count_delta != 0 {
                    println!("animations delta: {:+}", diff.animation_count_delta);
                }
                if diff.audio_windows_delta != 0 {
                    println!("audio windows delta: {:+}", diff.audio_windows_delta);
                }
            }
        }
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&diff)?);
        }
        OutputFormat::Yaml => {
            println!("{}", serde_yaml::to_string(&diff)?);
        }
    }

    Ok(())
}
