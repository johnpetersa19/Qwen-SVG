//! `qwen-svg validate` implementation.

use std::path::PathBuf;

use clap::Args;
use color_eyre::Result;
use qwen_svg_core::{parse_qwen_svg, QwenSvgDocument};
use serde::Serialize;
use tracing::info;

use crate::output::OutputFormat;

/// Arguments accepted by `qwen-svg validate`.
#[derive(Debug, Args)]
pub struct ValidateArgs {
    /// Input SVG files.
    pub inputs: Vec<PathBuf>,

    /// Validate against the Qwen-SVG schema.
    #[arg(long)]
    pub strict: bool,

    /// Write a JSON validation report to this path.
    #[arg(short, long)]
    pub report: Option<PathBuf>,
}

#[derive(Debug, Serialize)]
struct ValidationResult {
    file: PathBuf,
    valid: bool,
    errors: Vec<String>,
    warnings: Vec<String>,
    doc_type: String,
}

fn document_type(document: &QwenSvgDocument) -> &'static str {
    match document {
        QwenSvgDocument::Image(_) => "image",
        QwenSvgDocument::Video(_) => "video",
        QwenSvgDocument::Language(_) => "language",
        QwenSvgDocument::Audio(_) => "audio",
        QwenSvgDocument::MultiModal { .. } => "multimodal",
    }
}

/// Validates one or more Qwen-SVG files.
pub fn validate_command(args: ValidateArgs, output_format: OutputFormat) -> Result<()> {
    info!("Validating {} file(s)", args.inputs.len());

    let mut results = Vec::with_capacity(args.inputs.len());

    for input in &args.inputs {
        let svg_content = std::fs::read_to_string(input)?;
        let result = match parse_qwen_svg(&svg_content) {
            Ok(document) => ValidationResult {
                file: input.clone(),
                valid: true,
                errors: vec![],
                warnings: vec![],
                doc_type: document_type(&document).to_string(),
            },
            Err(error) => ValidationResult {
                file: input.clone(),
                valid: false,
                errors: vec![error.to_string()],
                warnings: vec![],
                doc_type: "unknown".to_string(),
            },
        };
        results.push(result);
    }

    let valid_count = results.iter().filter(|result| result.valid).count();

    match output_format {
        OutputFormat::Text => {
            for result in &results {
                if result.valid {
                    println!("✓ {} ({})", result.file.display(), result.doc_type);
                } else {
                    println!("✗ {} - {}", result.file.display(), result.errors.join(", "));
                }
            }
            println!(
                "
Valid: {valid_count}/{}",
                results.len()
            );
        }
        OutputFormat::Json => println!("{}", serde_json::to_string_pretty(&results)?),
        OutputFormat::Yaml => println!("{}", serde_yaml::to_string(&results)?),
    }

    if let Some(report_path) = args.report {
        std::fs::write(report_path, serde_json::to_string_pretty(&results)?)?;
    }

    Ok(())
}
