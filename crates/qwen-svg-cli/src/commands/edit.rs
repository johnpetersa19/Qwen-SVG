//! `qwen-svg edit` implementation.

use std::path::PathBuf;

use clap::Args;
use color_eyre::{eyre::bail, Result};
use qwen_svg_core::{
    document_to_svg,
    edit::{apply_operations, EditOperation},
    parse_qwen_svg,
};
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
    #[arg(long, conflicts_with = "ops_file")]
    pub ops_json: Option<String>,

    /// JSON file containing an array of edit operations.
    #[arg(long, conflicts_with = "ops_json")]
    pub ops_file: Option<PathBuf>,
}

/// Parses, edits, and serializes a Qwen-SVG document.
pub fn edit_command(args: EditArgs, output_format: OutputFormat) -> Result<()> {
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

    let svg_content = std::fs::read_to_string(&args.input)?;
    let mut document = parse_qwen_svg(&svg_content)?;
    let outcome = apply_operations(&mut document, &operations);

    let output_path = args.output.clone().unwrap_or_else(|| args.input.clone());
    if outcome.applied > 0 {
        std::fs::write(&output_path, document_to_svg(&document))?;
    }

    let failures: Vec<_> = outcome
        .failures
        .iter()
        .map(|failure| {
            serde_json::json!({
                "index": failure.index,
                "operation": failure.operation,
                "message": failure.message,
            })
        })
        .collect();
    let success = outcome.failures.is_empty();

    match output_format {
        OutputFormat::Text => {
            println!(
                "Applied {}/{} operations to {}",
                outcome.applied,
                operations.len(),
                output_path.display()
            );
            for failure in &outcome.failures {
                println!(
                    "  failed [{}] {}: {}",
                    failure.index, failure.operation, failure.message
                );
            }
        }
        OutputFormat::Json | OutputFormat::Yaml => {
            let result = serde_json::json!({
                "file": output_path,
                "applied": outcome.applied,
                "total": operations.len(),
                "created_ids": outcome.created_ids,
                "failures": failures,
                "success": success,
            });
            if output_format == OutputFormat::Json {
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else {
                println!("{}", serde_yaml::to_string(&result)?);
            }
        }
    }

    if !success {
        bail!(
            "{} of {} operation(s) failed",
            outcome.failures.len(),
            operations.len()
        );
    }

    Ok(())
}
