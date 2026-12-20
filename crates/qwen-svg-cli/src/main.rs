//! Qwen-SVG command-line interface.
//!
//! Parsing and dispatch live here; each command owns its arguments and
//! implementation in the `commands` module.

mod commands;
mod output;

use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use color_eyre::Result;

use commands::{
    compose::{compose_command, ComposeArgs},
    create::{create_command, CreateArgs},
    diff::{diff_command, DiffArgs},
    edit::{edit_command, EditArgs},
    extract::{extract_command, ExtractArgs},
    mcp::{mcp_command, McpArgs},
    render::{render_command, RenderArgs},
    validate::{validate_command, ValidateArgs},
};
use output::OutputFormat;

#[derive(Debug, Parser)]
#[command(
    name = "qwen-svg",
    version,
    about = "Qwen-SVG CLI: create, edit, render, and validate multimodal SVG files"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Enable verbose logging.
    #[arg(short, long, global = true)]
    verbose: bool,

    /// Output format for machine-readable output.
    #[arg(
        long = "output-format",
        global = true,
        value_enum,
        default_value = "text"
    )]
    output_format: OutputFormat,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Create a new Qwen-SVG file.
    Create(CreateArgs),

    /// Edit an existing Qwen-SVG file.
    Edit(EditArgs),

    /// Validate one or more Qwen-SVG files.
    Validate(ValidateArgs),

    /// Render a Qwen-SVG file to an image, video, or audio format.
    Render(RenderArgs),

    /// Extract components from a Qwen-SVG file.
    Extract(ExtractArgs),

    /// Compose multiple Qwen-SVG files.
    Compose(ComposeArgs),

    /// Compare two Qwen-SVG files semantically.
    Diff(DiffArgs),

    /// Start the MCP server for AI integration.
    Mcp(McpArgs),

    /// Generate shell completions.
    Completions {
        /// Shell for which completions should be generated.
        shell: Shell,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    color_eyre::install()?;

    let cli = Cli::parse();
    let level = if cli.verbose { "debug" } else { "info" };

    tracing_subscriber::fmt()
        .with_env_filter(format!("qwen_svg_cli={level},qwen_svg_core={level}"))
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    match cli.command {
        Commands::Create(args) => create_command(args, cli.output_format),
        Commands::Edit(args) => edit_command(args, cli.output_format),
        Commands::Validate(args) => validate_command(args, cli.output_format),
        Commands::Render(args) => render_command(args, cli.output_format),
        Commands::Extract(args) => extract_command(args, cli.output_format),
        Commands::Compose(args) => compose_command(args, cli.output_format),
        Commands::Diff(args) => diff_command(args, cli.output_format),
        Commands::Mcp(args) => mcp_command(args).await,
        Commands::Completions { shell } => {
            clap_complete::generate(
                shell,
                &mut Cli::command(),
                "qwen-svg",
                &mut std::io::stdout(),
            );
            Ok(())
        }
    }
}
