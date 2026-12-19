//! PNG rendering of Qwen-SVG documents via `resvg` + `tiny-skia`.

use crate::serializer::document_to_svg;
use crate::types::QwenSvgDocument;

/// Options controlling PNG output size and background.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderOptions {
    /// Scale factor applied to the document canvas. Ignored when
    /// `width` or `height` is set.
    pub scale: f32,
    /// Target width in pixels; overrides `scale` when set.
    pub width: Option<u32>,
    /// Target height in pixels; used only when `width` is absent.
    pub height: Option<u32>,
    /// Opaque background color as RGB bytes; transparent when `None`.
    pub background: Option<[u8; 3]>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            scale: 1.0,
            width: None,
            height: None,
            background: None,
        }
    }
}

/// Maximum dimension (in pixels) allowed for raster output to prevent OOM.
const MAX_RENDER_DIM: u32 = 16_384;

/// Rendering failures, from parsing to PNG encoding.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("SVG parse error: {0}")]
    Parse(#[from] resvg::usvg::Error),
    #[error("invalid render dimensions: {0}")]
    InvalidDimensions(String),
    #[error("failed to create a {width}x{height} pixel buffer")]
    Pixmap { width: u32, height: u32 },
    #[error("PNG encoding failed: {0}")]
    Encode(String),
}

/// Renders a parsed Qwen-SVG document to PNG bytes.
pub fn render_png(
    document: &QwenSvgDocument,
    options: &RenderOptions,
) -> Result<Vec<u8>, RenderError> {
    render_svg_png(&document_to_svg(document), options)
}

/// Renders an SVG string to PNG bytes.
///
/// Accepts any SVG `usvg` understands; Qwen-SVG documents should be rendered
/// through [`render_png`] so the serializer output stays canonical.
pub fn render_svg_png(svg: &str, options: &RenderOptions) -> Result<Vec<u8>, RenderError> {
    let tree = resvg::usvg::Tree::from_str(
        svg,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )?;

    let canvas = tree.size().to_int_size();
    if canvas.width() == 0 || canvas.height() == 0 {
        return Err(RenderError::InvalidDimensions(
            "SVG canvas width and height must be greater than zero".to_string(),
        ));
    }

    let scale = if let Some(width) = options.width {
        if width == 0 {
            return Err(RenderError::InvalidDimensions(
                "target width must be greater than zero".to_string(),
            ));
        }
        width as f32 / canvas.width() as f32
    } else if let Some(height) = options.height {
        if height == 0 {
            return Err(RenderError::InvalidDimensions(
                "target height must be greater than zero".to_string(),
            ));
        }
        height as f32 / canvas.height() as f32
    } else {
        options.scale
    };

    if !scale.is_finite() || scale <= 0.0 {
        return Err(RenderError::InvalidDimensions(format!(
            "scale must be finite and greater than zero (got {scale})"
        )));
    }

    let out_f_w = (canvas.width() as f32 * scale).round();
    let out_f_h = (canvas.height() as f32 * scale).round();
    if !out_f_w.is_finite()
        || !out_f_h.is_finite()
        || out_f_w > MAX_RENDER_DIM as f32
        || out_f_h > MAX_RENDER_DIM as f32
    {
        return Err(RenderError::InvalidDimensions(format!(
            "output size exceeds maximum {MAX_RENDER_DIM}px per side"
        )));
    }
    let out_width = out_f_w.max(1.0) as u32;
    let out_height = out_f_h.max(1.0) as u32;

    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(out_width, out_height).ok_or(RenderError::Pixmap {
            width: out_width,
            height: out_height,
        })?;
    if let Some([r, g, b]) = options.background {
        pixmap.fill(resvg::tiny_skia::Color::from_rgba8(r, g, b, 255));
    }

    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    pixmap
        .encode_png()
        .map_err(|error| RenderError::Encode(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create_document;
    use crate::document::{CreateDocumentOptions, DocumentKind};

    #[test]
    fn renders_png_with_canvas_dimensions() {
        let document = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: 320,
            height: 240,
            ..CreateDocumentOptions::default()
        });
        let png = render_png(&document, &RenderOptions::default()).expect("render should succeed");
        assert_png_size(&png, 320, 240);
    }

    #[test]
    fn scale_doubles_output_dimensions() {
        let document = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: 100,
            height: 50,
            ..CreateDocumentOptions::default()
        });
        let png = render_png(
            &document,
            &RenderOptions {
                scale: 2.0,
                ..RenderOptions::default()
            },
        )
        .expect("render should succeed");
        assert_png_size(&png, 200, 100);
    }

    #[test]
    fn explicit_width_overrides_scale() {
        let document = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: 100,
            height: 100,
            ..CreateDocumentOptions::default()
        });
        let png = render_png(
            &document,
            &RenderOptions {
                scale: 1.0,
                width: Some(64),
                height: None,
                background: None,
            },
        )
        .expect("render should succeed");
        assert_png_size(&png, 64, 64);
    }

    #[test]
    fn background_makes_pixels_opaque() {
        let document = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: 10,
            height: 10,
            ..CreateDocumentOptions::default()
        });
        let png = render_png(
            &document,
            &RenderOptions {
                background: Some([255, 0, 0]),
                ..RenderOptions::default()
            },
        )
        .expect("render should succeed");

        let image = image::load_from_memory(&png).expect("PNG should decode");
        let rgba = image.to_rgba8();
        let pixel = rgba.get_pixel(0, 0);
        assert_eq!(pixel.0, [255, 0, 0, 255]);
    }

    #[test]
    fn invalid_svg_fails_with_parse_error() {
        let error = render_svg_png("<html />", &RenderOptions::default())
            .expect_err("non-SVG input should fail");
        assert!(matches!(error, RenderError::Parse(_)));
    }

    #[test]
    fn rejects_invalid_scale_and_excessive_dimensions() {
        let document = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: 100,
            height: 100,
            ..CreateDocumentOptions::default()
        });
        assert!(matches!(
            render_png(
                &document,
                &RenderOptions {
                    scale: -1.0,
                    ..RenderOptions::default()
                }
            ),
            Err(RenderError::InvalidDimensions(_))
        ));
        assert!(matches!(
            render_png(
                &document,
                &RenderOptions {
                    scale: f32::NAN,
                    ..RenderOptions::default()
                }
            ),
            Err(RenderError::InvalidDimensions(_))
        ));
        assert!(matches!(
            render_png(
                &document,
                &RenderOptions {
                    width: Some(MAX_RENDER_DIM + 1),
                    ..RenderOptions::default()
                }
            ),
            Err(RenderError::InvalidDimensions(_))
        ));
    }

    /// PNG layout: 8-byte signature, then IHDR with big-endian width/height.
    fn assert_png_size(png: &[u8], width: u32, height: u32) {
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]));
        let ihdr_width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let ihdr_height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        assert_eq!(ihdr_width, width);
        assert_eq!(ihdr_height, height);
    }
}
