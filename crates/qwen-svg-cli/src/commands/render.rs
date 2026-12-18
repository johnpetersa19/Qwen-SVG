//! `qwen-svg render` implementation.

use std::fmt;
use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::{eyre::bail, Result};
use qwen_svg_core::{parse_qwen_svg, RenderOptions};
use tracing::info;

use crate::output::OutputFormat;

/// Output format accepted by the render command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RenderFormat {
    /// PNG image.
    Png,
    /// JPEG image.
    Jpg,
    /// WebP image.
    Webp,
    /// MP4 video.
    Mp4,
    /// WebM video.
    Webm,
    /// GIF animation.
    Gif,
    /// MP3 audio.
    Mp3,
    /// WAV audio.
    Wav,
    /// FLAC audio.
    Flac,
    /// Ogg audio.
    Ogg,
}

impl fmt::Display for RenderFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::Webp => "webp",
            Self::Mp4 => "mp4",
            Self::Webm => "webm",
            Self::Gif => "gif",
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
        };
        formatter.write_str(value)
    }
}

/// Audio format accepted by the render command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AudioFormat {
    /// WAV audio.
    Wav,
    /// MP3 audio.
    Mp3,
    /// FLAC audio.
    Flac,
    /// Ogg audio.
    Ogg,
}

impl fmt::Display for AudioFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = match self {
            Self::Wav => "wav",
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
        };
        formatter.write_str(value)
    }
}

/// Arguments accepted by `qwen-svg render`.
#[derive(Debug, Args)]
pub struct RenderArgs {
    /// Input SVG file.
    pub input: PathBuf,

    /// Output file.
    #[arg(short, long)]
    pub output: PathBuf,

    /// Output format.
    #[arg(short, long, value_enum, default_value = "png")]
    pub format: RenderFormat,

    /// Width in pixels for raster output.
    #[arg(long)]
    pub width: Option<u32>,

    /// Height in pixels for raster output.
    #[arg(long)]
    pub height: Option<u32>,

    /// Scale factor.
    #[arg(long, default_value = "1.0")]
    pub scale: f32,

    /// Opaque background color as hex (e.g. `ffffff` or `#ffffff`).
    #[arg(long)]
    pub background: Option<String>,

    /// Video frames per second.
    #[arg(long, default_value = "30")]
    pub fps: u32,

    /// Video codec.
    #[arg(long, default_value = "h264")]
    pub codec: String,

    /// Video CRF quality (0-51, lower is better).
    #[arg(long, default_value = "23")]
    pub crf: u8,

    /// Audio output format.
    #[arg(long, value_enum, default_value = "wav")]
    pub audio_format: AudioFormat,
}

/// Validates and renders a Qwen-SVG document.
pub fn render_command(args: RenderArgs, output_format: OutputFormat) -> Result<()> {
    info!(
        "Rendering: {} -> {}",
        args.input.display(),
        args.output.display()
    );

    if args.format != RenderFormat::Png {
        bail!(
            "rendering to {} is not implemented yet; only png is supported",
            args.format
        );
    }

    let svg_content = std::fs::read_to_string(&args.input)?;
    let document = parse_qwen_svg(&svg_content)?;

    let options = RenderOptions {
        scale: args.scale,
        width: args.width,
        height: args.height,
        background: args
            .background
            .as_deref()
            .map(parse_hex_color)
            .transpose()?,
    };
    let png = qwen_svg_core::render_png(&document, &options)?;
    std::fs::write(&args.output, &png)?;

    let (width, height) = png_dimensions(&png);
    match output_format {
        OutputFormat::Text => {
            println!(
                "Rendered: {} (png, {}x{})",
                args.output.display(),
                width,
                height
            );
        }
        OutputFormat::Json => {
            let result = serde_json::json!({
                "file": args.output,
                "format": "png",
                "width": width,
                "height": height,
            });
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        OutputFormat::Yaml => {
            let result = serde_json::json!({
                "file": args.output,
                "format": "png",
                "width": width,
                "height": height,
            });
            println!("{}", serde_yaml::to_string(&result)?);
        }
    }

    Ok(())
}

/// Parses `rgb` or `#rgb` hex colors into RGB bytes.
fn parse_hex_color(value: &str) -> Result<[u8; 3]> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("invalid background color '{value}'; expected 6 hex digits (e.g. ffffff)");
    }
    let mut bytes = [0u8; 3];
    for (index, chunk) in hex.as_bytes().chunks(2).enumerate() {
        bytes[index] = u8::from_str_radix(std::str::from_utf8(chunk)?, 16)?;
    }
    Ok(bytes)
}

/// Reads width/height from the PNG IHDR chunk (bytes 16..24).
fn png_dimensions(png: &[u8]) -> (u32, u32) {
    if png.len() < 24 {
        return (0, 0);
    }
    let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    (width, height)
}
