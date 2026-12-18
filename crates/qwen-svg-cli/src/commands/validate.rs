//! `qwen-svg validate` implementation.

use std::path::PathBuf;

use clap::Args;
use color_eyre::Result;
use qwen_svg_core::{parse_qwen_svg, validate_document};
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

/// Validates one or more Qwen-SVG files.
pub fn validate_command(args: ValidateArgs, output_format: OutputFormat) -> Result<()> {
    info!("Validating {} file(s)", args.inputs.len());

    let mut results = Vec::with_capacity(args.inputs.len());

    for input in &args.inputs {
        let result = match std::fs::read_to_string(input) {
            Err(error) => ValidationResult {
                file: input.clone(),
                valid: false,
                errors: vec![format!("failed to read input: {error}")],
                warnings: vec![],
                doc_type: "unknown".to_string(),
            },
            Ok(svg_content) => match parse_qwen_svg(&svg_content) {
                Ok(document) => {
                    let report = validate_document(&document, args.strict);
                    ValidationResult {
                        file: input.clone(),
                        valid: report.is_valid(),
                        errors: report.errors,
                        warnings: report.warnings,
                        doc_type: document.kind_name().to_string(),
                    }
                }
                Err(error) => ValidationResult {
                    file: input.clone(),
                    valid: false,
                    errors: vec![error.to_string()],
                    warnings: vec![],
                    doc_type: "unknown".to_string(),
                },
            },
        };
        results.push(result);
    }

    let valid_count = results.iter().filter(|result| result.valid).count();
    let invalid_count = results.len() - valid_count;

    match output_format {
        OutputFormat::Text => {
            for result in &results {
                if result.valid {
                    println!("✓ {} ({})", result.file.display(), result.doc_type);
                } else {
                    println!("✗ {} - {}", result.file.display(), result.errors.join(", "));
                }
                for warning in &result.warnings {
                    println!("  warning: {warning}");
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

    if invalid_count > 0 {
        return Err(color_eyre::eyre::eyre!(
            "{invalid_count} of {} file(s) failed validation",
            results.len()
        ));
    }

    Ok(())
}
