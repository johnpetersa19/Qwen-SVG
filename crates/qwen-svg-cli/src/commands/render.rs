//! `qwen-svg render` implementation.

use std::fmt;
use std::path::PathBuf;

use clap::{Args, ValueEnum};
use color_eyre::{eyre::bail, Result};
use qwen_svg_core::video_export::{export_video_with_ffmpeg, VideoExportOptions};
use qwen_svg_core::{parse_qwen_svg, QwenSvgDocument, RenderOptions};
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

    let render_options = RenderOptions {
        scale: args.scale,
        width: args.width,
        height: args.height,
        background: args
            .background
            .as_deref()
            .map(parse_hex_color)
            .transpose()?,
    };

    match args.format {
        RenderFormat::Png => {
            let svg_content = std::fs::read_to_string(&args.input)?;
            let document = parse_qwen_svg(&svg_content)?;
            let png = qwen_svg_core::render_png(&document, &render_options)?;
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
        }
        RenderFormat::Mp4 | RenderFormat::Webm => {
            let svg_content = std::fs::read_to_string(&args.input)?;
            let document = parse_qwen_svg(&svg_content)?;
            let video = match &document {
                QwenSvgDocument::Video(video) => video,
                QwenSvgDocument::MultiModal { videos, .. } if !videos.is_empty() => &videos[0],
                _ => bail!("rendering to {} requires a CodeVideo document", args.format),
            };
            let codec = if args.format == RenderFormat::Webm && args.codec == "h264" {
                "vp9".to_string()
            } else {
                args.codec
            };
            let export_options = VideoExportOptions {
                fps: args.fps,
                codec,
                crf: args.crf,
                render: render_options,
            };
            let frames = export_video_with_ffmpeg(video, &args.output, &export_options)?;
            match output_format {
                OutputFormat::Text => {
                    println!(
                        "Rendered: {} ({}, {} frames, {} fps)",
                        args.output.display(),
                        args.format,
                        frames,
                        export_options.fps
                    );
                }
                OutputFormat::Json | OutputFormat::Yaml => {
                    let result = serde_json::json!({
                        "file": args.output,
                        "format": args.format.to_string(),
                        "frames": frames,
                        "fps": export_options.fps,
                    });
                    if output_format == OutputFormat::Json {
                        println!("{}", serde_json::to_string_pretty(&result)?);
                    } else {
                        println!("{}", serde_yaml::to_string(&result)?);
                    }
                }
            }
        }
        RenderFormat::Wav => {
            let svg_content = std::fs::read_to_string(&args.input)?;
            let document = parse_qwen_svg(&svg_content)?;
            let audio = match &document {
                QwenSvgDocument::Audio(audio) => audio,
                QwenSvgDocument::MultiModal { audios, .. } if !audios.is_empty() => &audios[0],
                _ => bail!("rendering to wav requires a CodeAudio document"),
            };
            let wav = qwen_svg_core::audio::render_wav(audio)?;
            std::fs::write(&args.output, &wav)?;
            match output_format {
                OutputFormat::Text => {
                    println!(
                        "Rendered: {} (wav, {} bytes, {} Hz)",
                        args.output.display(),
                        wav.len(),
                        audio.sample_rate
                    );
                }
                OutputFormat::Json | OutputFormat::Yaml => {
                    let result = serde_json::json!({
                        "file": args.output,
                        "format": "wav",
                        "bytes": wav.len(),
                        "sample_rate": audio.sample_rate,
                    });
                    if output_format == OutputFormat::Json {
                        println!("{}", serde_json::to_string_pretty(&result)?);
                    } else {
                        println!("{}", serde_yaml::to_string(&result)?);
                    }
                }
            }
        }
        RenderFormat::Gif => {
            let svg_content = std::fs::read_to_string(&args.input)?;
            let document = parse_qwen_svg(&svg_content)?;
            let video = match &document {
                QwenSvgDocument::Video(video) => video,
                QwenSvgDocument::MultiModal { videos, .. } if !videos.is_empty() => &videos[0],
                _ => bail!("rendering to gif requires a CodeVideo document"),
            };
            let frames = qwen_svg_core::video_export::export_gif_with_ffmpeg(
                video,
                &args.output,
                args.fps,
                &render_options,
            )?;
            match output_format {
                OutputFormat::Text => {
                    println!(
                        "Rendered: {} (gif, {} frames, {} fps)",
                        args.output.display(),
                        frames,
                        args.fps
                    );
                }
                OutputFormat::Json | OutputFormat::Yaml => {
                    let result = serde_json::json!({
                        "file": args.output,
                        "format": "gif",
                        "frames": frames,
                        "fps": args.fps,
                    });
                    if output_format == OutputFormat::Json {
                        println!("{}", serde_json::to_string_pretty(&result)?);
                    } else {
                        println!("{}", serde_yaml::to_string(&result)?);
                    }
                }
            }
        }
        RenderFormat::Mp3 => {
            let svg_content = std::fs::read_to_string(&args.input)?;
            let document = parse_qwen_svg(&svg_content)?;
            let audio = match &document {
                QwenSvgDocument::Audio(audio) => audio,
                QwenSvgDocument::MultiModal { audios, .. } if !audios.is_empty() => &audios[0],
                _ => bail!("rendering to mp3 requires a CodeAudio document"),
            };
            let wav_bytes = qwen_svg_core::audio::export_mp3_with_ffmpeg(audio, &args.output)?;
            match output_format {
                OutputFormat::Text => {
                    println!(
                        "Rendered: {} (mp3, {} source bytes, {} Hz)",
                        args.output.display(),
                        wav_bytes,
                        audio.sample_rate
                    );
                }
                OutputFormat::Json | OutputFormat::Yaml => {
                    let result = serde_json::json!({
                        "file": args.output,
                        "format": "mp3",
                        "source_bytes": wav_bytes,
                        "sample_rate": audio.sample_rate,
                    });
                    if output_format == OutputFormat::Json {
                        println!("{}", serde_json::to_string_pretty(&result)?);
                    } else {
                        println!("{}", serde_yaml::to_string(&result)?);
                    }
                }
            }
        }
        other => {
            bail!(
                "rendering to {other} is not implemented yet; supported formats: png, mp4, webm, gif, wav, mp3"
            );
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
