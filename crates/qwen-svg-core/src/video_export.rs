//! Video export for `CodeVideo` documents via a system `ffmpeg` subprocess.
//!
//! Frames are rendered to PNG with [`render_video_frame_png`] and streamed over
//! `stdin` (`image2pipe`), avoiding heavy native C/C++ codec dependencies.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::render::{RenderError, RenderOptions};
use crate::types::CodeVideo;
use crate::video::render_video_frame_png;

/// Hard upper bound on exported frame count to prevent runaway renders.
pub const MAX_VIDEO_FRAMES: u32 = 36_000;

/// Encoding options for MP4/WebM export.
#[derive(Debug, Clone)]
pub struct VideoExportOptions {
    pub fps: u32,
    pub codec: String,
    pub crf: u8,
    pub render: RenderOptions,
}

impl Default for VideoExportOptions {
    fn default() -> Self {
        Self {
            fps: 30,
            codec: "h264".to_string(),
            crf: 23,
            render: RenderOptions::default(),
        }
    }
}

/// Failures produced during video export.
#[derive(Debug, thiserror::Error)]
pub enum VideoExportError {
    #[error("ffmpeg was not found in PATH; install ffmpeg to export MP4/WebM video")]
    FfmpegMissing,
    #[error("invalid video export options: {0}")]
    InvalidOptions(String),
    #[error("frame render error: {0}")]
    Render(#[from] RenderError),
    #[error("I/O error while piping frames to ffmpeg: {0}")]
    Io(#[from] std::io::Error),
    #[error("ffmpeg exited with status {status:?}: {stderr}")]
    FfmpegFailed { status: Option<i32>, stderr: String },
}

/// Computes the total frame count for a duration and FPS, enforcing bounds.
pub fn total_frames(duration_s: f32, fps: u32) -> Result<u32, VideoExportError> {
    if fps == 0 {
        return Err(VideoExportError::InvalidOptions(
            "fps must be greater than zero".to_string(),
        ));
    }
    if !duration_s.is_finite() || duration_s <= 0.0 {
        return Err(VideoExportError::InvalidOptions(
            "video duration must be finite and greater than zero".to_string(),
        ));
    }
    let raw = (duration_s * fps as f32).ceil();
    if !raw.is_finite() || raw > MAX_VIDEO_FRAMES as f32 {
        return Err(VideoExportError::InvalidOptions(format!(
            "frame count exceeds maximum {MAX_VIDEO_FRAMES}"
        )));
    }
    Ok(raw.max(1.0) as u32)
}

/// Maps user-facing codec names to ffmpeg encoder names.
pub fn resolve_ffmpeg_codec(codec: &str) -> Result<&'static str, VideoExportError> {
    match codec.trim().to_ascii_lowercase().as_str() {
        "h264" | "libx264" => Ok("libx264"),
        "h265" | "hevc" | "libx265" => Ok("libx265"),
        "vp9" | "libvpx-vp9" => Ok("libvpx-vp9"),
        "vp8" | "libvpx" => Ok("libvpx"),
        other => Err(VideoExportError::InvalidOptions(format!(
            "unsupported video codec '{other}' (expected h264, h265, vp9, or vp8)"
        ))),
    }
}

/// Renders every frame of `video` and pipes PNG frames to `ffmpeg` to write `output`.
pub fn export_video_with_ffmpeg(
    video: &CodeVideo,
    output: &Path,
    options: &VideoExportOptions,
) -> Result<u32, VideoExportError> {
    if options.crf > 51 {
        return Err(VideoExportError::InvalidOptions(format!(
            "crf must be within 0..=51 (got {})",
            options.crf
        )));
    }
    let encoder = resolve_ffmpeg_codec(&options.codec)?;
    let frame_count = total_frames(video.timeline.duration, options.fps)?;

    let mut child = Command::new("ffmpeg")
        .arg("-y")
        .arg("-f")
        .arg("image2pipe")
        .arg("-vcodec")
        .arg("png")
        .arg("-framerate")
        .arg(options.fps.to_string())
        .arg("-i")
        .arg("-")
        .arg("-c:v")
        .arg(encoder)
        .arg("-crf")
        .arg(options.crf.to_string())
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg(output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                VideoExportError::FfmpegMissing
            } else {
                VideoExportError::Io(error)
            }
        })?;

    {
        let mut stdin = child.stdin.take().ok_or_else(|| {
            VideoExportError::InvalidOptions("failed to open ffmpeg stdin".to_string())
        })?;
        for frame_index in 0..frame_count {
            let time_s = frame_index as f32 / options.fps as f32;
            let png = render_video_frame_png(video, time_s, &options.render)?;
            stdin.write_all(&png)?;
        }
    }

    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    let status = child.wait()?;
    if !status.success() {
        return Err(VideoExportError::FfmpegFailed {
            status: status.code(),
            stderr: stderr.trim().to_string(),
        });
    }

    Ok(frame_count)
}

/// Renders every frame of `video` and pipes PNG frames to `ffmpeg` to write an animated GIF.
pub fn export_gif_with_ffmpeg(
    video: &CodeVideo,
    output: &Path,
    fps: u32,
    render: &RenderOptions,
) -> Result<u32, VideoExportError> {
    let frame_count = total_frames(video.timeline.duration, fps)?;

    let mut child = Command::new("ffmpeg")
        .arg("-y")
        .arg("-f")
        .arg("image2pipe")
        .arg("-vcodec")
        .arg("png")
        .arg("-framerate")
        .arg(fps.to_string())
        .arg("-i")
        .arg("-")
        .arg("-vf")
        .arg("split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse")
        .arg("-loop")
        .arg("0")
        .arg(output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                VideoExportError::FfmpegMissing
            } else {
                VideoExportError::Io(error)
            }
        })?;

    {
        let mut stdin = child.stdin.take().ok_or_else(|| {
            VideoExportError::InvalidOptions("failed to open ffmpeg stdin".to_string())
        })?;
        for frame_index in 0..frame_count {
            let time_s = frame_index as f32 / fps as f32;
            let png = render_video_frame_png(video, time_s, render)?;
            stdin.write_all(&png)?;
        }
    }

    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    let status = child.wait()?;
    if !status.success() {
        return Err(VideoExportError::FfmpegFailed {
            status: status.code(),
            stderr: stderr.trim().to_string(),
        });
    }

    Ok(frame_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_frame_count_and_rejects_bounds() {
        assert_eq!(total_frames(2.0, 30).unwrap(), 60);
        assert_eq!(total_frames(0.01, 10).unwrap(), 1);
        assert!(matches!(
            total_frames(1.0, 0),
            Err(VideoExportError::InvalidOptions(_))
        ));
        assert!(matches!(
            total_frames(0.0, 30),
            Err(VideoExportError::InvalidOptions(_))
        ));
        assert!(matches!(
            total_frames(10_000.0, 60),
            Err(VideoExportError::InvalidOptions(_))
        ));
    }

    #[test]
    fn maps_allowed_codecs_and_rejects_unknown() {
        assert_eq!(resolve_ffmpeg_codec("h264").unwrap(), "libx264");
        assert_eq!(resolve_ffmpeg_codec("HEVC").unwrap(), "libx265");
        assert_eq!(resolve_ffmpeg_codec("vp9").unwrap(), "libvpx-vp9");
        assert_eq!(resolve_ffmpeg_codec("vp8").unwrap(), "libvpx");
        assert!(matches!(
            resolve_ffmpeg_codec("unknown"),
            Err(VideoExportError::InvalidOptions(_))
        ));
    }
}
