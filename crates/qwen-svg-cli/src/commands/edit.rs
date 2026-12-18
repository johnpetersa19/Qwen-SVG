//! `qwen-svg edit` implementation.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::Result;
use qwen_svg_core::{document_to_svg, parse_qwen_svg};
use tracing::info;

use crate::output::OutputFormat;

/// Edit operation requested by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum EditOperation {
    /// Add a path.
    AddPath,
    /// Remove a path.
    RemovePath,
    /// Update a path.
    UpdatePath,
    /// Simplify a path.
    SimplifyPath,
    /// Union two paths.
    BooleanUnion,
    /// Difference between two paths.
    BooleanDifference,
    /// Intersection of two paths.
    BooleanIntersection,
    /// Group elements.
    Group,
    /// Ungroup elements.
    Ungroup,
    /// Set an element's fill.
    SetFill,
    /// Set an element's stroke.
    SetStroke,
    /// Set an element's opacity.
    SetOpacity,
    /// Set an element's transform.
    SetTransform,
    /// Add a layer.
    AddLayer,
    /// Remove a layer.
    RemoveLayer,
    /// Move an element to a layer.
    MoveToLayer,
    /// Add an animation.
    AddAnimation,
    /// Remove an animation.
    RemoveAnimation,
    /// Add animation keyframes.
    AddKeyframes,
    /// Add text.
    AddText,
    /// Update text.
    UpdateText,
    /// Add a glyph path.
    AddGlyphPath,
    /// Add a cosine audio window.
    AddCosineWindow,
    /// Add a band audio window.
    AddBandWindow,
    /// Set audio parameters.
    SetAudioParams,
}

/// Arguments accepted by `qwen-svg edit`.
#[derive(Debug, Args)]
pub struct EditArgs {
    /// Input SVG file.
    pub input: PathBuf,

    /// Output file. The input is overwritten when omitted.
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Operations to perform. May be repeated.
    #[arg(short, long, value_name = "OP")]
    pub op: Vec<EditOperation>,

    /// JSON file containing edit operations.
    #[arg(long)]
    pub ops_file: Option<PathBuf>,
}

/// Parses, edits, and serializes a Qwen-SVG document.
pub fn edit_command(args: EditArgs, output_format: OutputFormat) -> Result<()> {
    info!("Editing: {}", args.input.display());

    if args.op.is_empty() && args.ops_file.is_none() {
        return Err(color_eyre::eyre::eyre!(
            "no edit operations specified; pass --op or --ops-file"
        ));
    }
    if let Some(path) = &args.ops_file {
        std::fs::read_to_string(path)?;
    }

    let svg_content = std::fs::read_to_string(&args.input)?;
    let document = parse_qwen_svg(&svg_content)?;

    // TODO: Apply the requested operations to `document`.
    let output_svg = document_to_svg(&document);
    let output_path = args.output.unwrap_or_else(|| args.input.clone());
    std::fs::write(&output_path, output_svg)?;

    let operation_count = args.op.len();
    match output_format {
        OutputFormat::Text => println!("Edited: {}", output_path.display()),
        OutputFormat::Json => {
            let result = serde_json::json!({
                "file": output_path,
                "operations": operation_count,
            });
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        OutputFormat::Yaml => {
            let result = serde_json::json!({
                "file": output_path,
                "operations": operation_count,
            });
            println!("{}", serde_yaml::to_string(&result)?);
        }
    }

    Ok(())
}
