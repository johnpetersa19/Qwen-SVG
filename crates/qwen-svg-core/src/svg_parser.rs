//! SVG Parser for Qwen-SVG
//!
//! Parses SVG/XML into typed Qwen-SVG structures and serializes back.

use crate::types::*;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::Writer;
use roxmltree::{Document, Node, NodeType};
use std::io::Cursor;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ParseError {
    #[error("XML parse error: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("Quick-XML error: {0}")]
    QuickXml(#[from] quick_xml::Error),
    #[error("Invalid attribute: {0}")]
    InvalidAttribute(String),
    #[error("Missing required attribute: {0}")]
    MissingAttribute(String),
    #[error("Parse error: {0}")]
    Parse(String),
    #[error("Unsupported element: {0}")]
    Unsupported(String),
}

pub type Result<T> = std::result::Result<T, ParseError>;

/// Parse SVG string into QwenSvgDocument
pub fn parse_qwen_svg(svg: &str) -> Result<QwenSvgDocument> {
    let doc = Document::parse(svg)?;
    let root = doc.root_element();

    if root.tag_name().name() != "svg" {
        return Err(ParseError::Parse("Root element must be <svg>".to_string()));
    }

    let has_code_multimodal = root.attribute("data-qwen-code-multimodal").is_some();
    let has_code_audio = root.attribute("data-qwen-code-audio").is_some();
    let has_code_video = root.attribute("data-qwen-code-video").is_some();
    let has_code_language = root.attribute("data-qwen-code-language").is_some();

    if has_code_multimodal {
        parse_code_multimodal(root)
    } else if has_code_audio {
        parse_code_audio(root)
    } else if has_code_video {
        parse_code_video(root)
    } else if has_code_language {
        parse_code_language(root)
    } else {
        parse_code_image(root)
    }
}

/// Parse CodeImage from SVG
fn parse_code_image(root: Node) -> Result<QwenSvgDocument> {
    let width = parse_length(root.attribute("width").unwrap_or("512"))?;
    let height = parse_length(root.attribute("height").unwrap_or("512"))?;
    let view_box = parse_view_box(root.attribute("viewBox"))?;

    let mut image = CodeImage {
        width,
        height,
        view_box,
        ..Default::default()
    };

    for child in root.children() {
        if child.tag_name().name() == "defs" {
            image.defs = parse_defs(child)?;
        }
    }

    let mut layer = Layer {
        id: ElementId::new("layer-1"),
        name: "Main".to_string(),
        ..Layer::default()
    };

    for child in root.children() {
        if child.tag_name().name() != "defs" {
            if let Some(elem) = parse_element(child, &image.defs)? {
                layer.elements.push(elem);
            }
        }
    }

    image.layers = vec![layer];
    Ok(QwenSvgDocument::Image(image))
}

/// Parse CodeVideo from SVG
fn parse_code_video(root: Node) -> Result<QwenSvgDocument> {
    let base_image = parse_code_image(root)?.into_image().unwrap();
    let mut video = CodeVideo {
        base_image,
        ..Default::default()
    };

    for child in root.children() {
        match child.tag_name().name() {
            "animate" | "animateTransform" | "animateMotion" => {
                if let Some(anim) = parse_smil_animation(child)? {
                    video.animations.push(anim);
                }
            }
            "style" => {
                if let Some(keyframes) = parse_css_keyframes(child)? {
                    video.keyframes.extend(keyframes);
                }
            }
            _ => {}
        }
    }

    Ok(QwenSvgDocument::Video(video))
}

/// Parse CodeLanguage from SVG
fn parse_code_language(root: Node) -> Result<QwenSvgDocument> {
    let base_image = parse_code_image(root)?.into_image().unwrap();
    let mut lang = CodeLanguage {
        base_image,
        ..Default::default()
    };

    for child in root.children() {
        match child.tag_name().name() {
            "text" | "tspan" | "textPath" => {
                if let Some(text_elem) = parse_text_element(child)? {
                    lang.text_elements.push(text_elem);
                }
            }
            "path" if child.attribute("data-qwen-glyph").is_some() => {
                if let Some(glyph) = parse_glyph_path(child)? {
                    lang.glyph_paths.push(glyph);
                }
            }
            "style" | "font-face" => {
                if let Some(font) = parse_font_face(child)? {
                    lang.font_faces.push(font);
                }
            }
            _ => {}
        }
    }

    Ok(QwenSvgDocument::Language(lang))
}

/// Parse CodeAudio from SVG
fn parse_code_audio(root: Node) -> Result<QwenSvgDocument> {
    let sample_rate = root
        .attribute("data-qwen-sample-rate")
        .and_then(|s| s.parse().ok())
        .unwrap_or(16000);
    let window_ms = root
        .attribute("data-qwen-window-ms")
        .and_then(|s| s.parse().ok())
        .unwrap_or(64.0);
    let hop_ms = root
        .attribute("data-qwen-hop-ms")
        .and_then(|s| s.parse().ok())
        .unwrap_or(32.0);

    let mut audio = CodeAudio {
        sample_rate,
        window_ms,
        hop_ms,
        ..Default::default()
    };

    for child in root.children() {
        match child.tag_name().name() {
            "cosine" => {
                if let Some(cos) = parse_cosine_window(child)? {
                    audio.cosines.push(cos);
                }
            }
            "band" => {
                if let Some(band) = parse_band_window(child)? {
                    audio.bands.push(band);
                }
            }
            "script" => {
                audio.decoder_js = child.text().unwrap_or("").to_string();
            }
            _ => {}
        }
    }

    Ok(QwenSvgDocument::Audio(audio))
}

/// Parse a multimodal document whose children are modality-specific SVG nodes.
fn parse_code_multimodal(root: Node) -> Result<QwenSvgDocument> {
    let mut images = Vec::new();
    let mut videos = Vec::new();
    let mut languages = Vec::new();
    let mut audios = Vec::new();

    for child in root.children() {
        if child.tag_name().name() != "svg" {
            continue;
        }

        if child.attribute("data-qwen-code-image").is_some() {
            if let QwenSvgDocument::Image(image) = parse_code_image(child)? {
                images.push(image);
            }
        } else if child.attribute("data-qwen-code-video").is_some() {
            if let QwenSvgDocument::Video(video) = parse_code_video(child)? {
                videos.push(video);
            }
        } else if child.attribute("data-qwen-code-language").is_some() {
            if let QwenSvgDocument::Language(language) = parse_code_language(child)? {
                languages.push(language);
            }
        } else if child.attribute("data-qwen-code-audio").is_some() {
            if let QwenSvgDocument::Audio(audio) = parse_code_audio(child)? {
                audios.push(audio);
            }
        }
    }

    Ok(QwenSvgDocument::MultiModal {
        images,
        videos,
        languages,
        audios,
    })
}

// Helper parsing functions

fn parse_length(s: &str) -> Result<f32> {
    let s = s.trim();
    if let Some(value) = s.strip_suffix("px") {
        value
            .parse()
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()))
    } else if let Some(value) = s.strip_suffix("pt") {
        let val: f32 = value
            .parse()
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()))?;
        Ok(val * 1.333)
    } else if let Some(value) = s.strip_suffix("mm") {
        let val: f32 = value
            .parse()
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()))?;
        Ok(val * 3.7795)
    } else if let Some(value) = s.strip_suffix("cm") {
        let val: f32 = value
            .parse()
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()))?;
        Ok(val * 37.795)
    } else if let Some(value) = s.strip_suffix("in") {
        let val: f32 = value
            .parse()
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()))?;
        Ok(val * 96.0)
    } else if s.ends_with("%") {
        Ok(512.0)
    } else {
        s.parse()
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()))
    }
}

fn parse_view_box(attr: Option<&str>) -> Result<ViewBox> {
    let vb = attr.unwrap_or("0 0 512 512");
    let parts: Vec<f32> = vb
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    if parts.len() == 4 {
        Ok(ViewBox {
            x: parts[0],
            y: parts[1],
            width: parts[2],
            height: parts[3],
        })
    } else {
        Ok(ViewBox::default())
    }
}

fn parse_defs(node: Node) -> Result<Defs> {
    let mut defs = Defs::default();

    for child in node.children() {
        match child.tag_name().name() {
            "linearGradient" => {
                let grad = parse_linear_gradient(child)?;
                defs.linear_gradients.insert(grad.id.clone(), grad);
            }
            "radialGradient" => {
                let grad = parse_radial_gradient(child)?;
                defs.radial_gradients.insert(grad.id.clone(), grad);
            }
            _ => {}
        }
    }

    Ok(defs)
}

fn parse_linear_gradient(node: Node) -> Result<LinearGradient> {
    let id = ElementId::new(
        node.attribute("id")
            .ok_or_else(|| ParseError::MissingAttribute("id".to_string()))?,
    );
    let x1 = node
        .attribute("x1")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let y1 = node
        .attribute("y1")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let x2 = node
        .attribute("x2")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0);
    let y2 = node
        .attribute("y2")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);

    let mut stops = Vec::new();
    for child in node.children() {
        if child.tag_name().name() == "stop" {
            let offset = child
                .attribute("offset")
                .and_then(|s| s.trim_end_matches('%').parse::<f32>().ok())
                .map(|v| v / 100.0)
                .unwrap_or(0.0);
            let stop_color = child.attribute("stop-color").unwrap_or("black");
            let stop_opacity = child
                .attribute("stop-opacity")
                .and_then(|s| s.parse().ok())
                .unwrap_or(1.0);
            stops.push(GradientStop {
                offset,
                color: parse_color(stop_color)?,
                opacity: stop_opacity,
            });
        }
    }

    Ok(LinearGradient {
        id,
        x1,
        y1,
        x2,
        y2,
        stops,
        spread_method: parse_spread_method(node.attribute("spreadMethod")),
        gradient_transform: parse_transform(node.attribute("gradientTransform"))
            .unwrap_or_default(),
        gradient_units: parse_gradient_units(node.attribute("gradientUnits")),
    })
}

fn parse_radial_gradient(node: Node) -> Result<RadialGradient> {
    let id = ElementId::new(
        node.attribute("id")
            .ok_or_else(|| ParseError::MissingAttribute("id".to_string()))?,
    );
    let cx = node
        .attribute("cx")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.5);
    let cy = node
        .attribute("cy")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.5);
    let r = node
        .attribute("r")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.5);
    let fx = node.attribute("fx").and_then(|s| s.parse().ok());
    let fy = node.attribute("fy").and_then(|s| s.parse().ok());

    let mut stops = Vec::new();
    for child in node.children() {
        if child.tag_name().name() == "stop" {
            let offset = child
                .attribute("offset")
                .and_then(|s| s.trim_end_matches('%').parse::<f32>().ok())
                .map(|v| v / 100.0)
                .unwrap_or(0.0);
            let stop_color = child.attribute("stop-color").unwrap_or("black");
            let stop_opacity = child
                .attribute("stop-opacity")
                .and_then(|s| s.parse().ok())
                .unwrap_or(1.0);
            stops.push(GradientStop {
                offset,
                color: parse_color(stop_color)?,
                opacity: stop_opacity,
            });
        }
    }

    Ok(RadialGradient {
        id,
        cx,
        cy,
        r,
        fx,
        fy,
        stops,
        spread_method: parse_spread_method(node.attribute("spreadMethod")),
        gradient_transform: parse_transform(node.attribute("gradientTransform"))
            .unwrap_or_default(),
        gradient_units: parse_gradient_units(node.attribute("gradientUnits")),
    })
}

fn parse_spread_method(attr: Option<&str>) -> SpreadMethod {
    match attr {
        Some("reflect") => SpreadMethod::Reflect,
        Some("repeat") => SpreadMethod::Repeat,
        _ => SpreadMethod::Pad,
    }
}

fn parse_gradient_units(attr: Option<&str>) -> GradientUnits {
    match attr {
        Some("userSpaceOnUse") => GradientUnits::UserSpaceOnUse,
        _ => GradientUnits::ObjectBoundingBox,
    }
}

fn parse_transform(attr: Option<&str>) -> Result<Transform> {
    let s = attr.unwrap_or("");
    if s.is_empty() {
        return Ok(Transform::identity());
    }
    if s.starts_with("matrix(") && s.ends_with(")") {
        let vals: Vec<f32> = s[7..s.len() - 1]
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        if vals.len() == 6 {
            return Ok(Transform(vals.try_into().unwrap()));
        }
    }
    Ok(Transform::identity())
}

fn parse_color(s: &str) -> Result<Color> {
    let s = s.trim();
    if s == "none" || s == "transparent" {
        return Ok(Color::None);
    }
    if s.starts_with('#') {
        return Ok(Color::Hex(s.to_string()));
    }
    if s.starts_with("rgb(") && s.ends_with(")") {
        let vals: Vec<u8> = s[4..s.len() - 1]
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        if vals.len() == 3 {
            return Ok(Color::Rgb(vals[0], vals[1], vals[2]));
        }
    }
    if s.starts_with("rgba(") && s.ends_with(")") {
        let parts: Vec<&str> = s[5..s.len() - 1].split(',').collect();
        if parts.len() == 4 {
            let r = parts[0].trim().parse().unwrap_or(0);
            let g = parts[1].trim().parse().unwrap_or(0);
            let b = parts[2].trim().parse().unwrap_or(0);
            let a = parts[3].trim().parse().unwrap_or(1.0);
            return Ok(Color::Rgba(r, g, b, a));
        }
    }
    Ok(Color::Named(s.to_string()))
}

fn parse_style(node: &Node, defs: &Defs) -> Style {
    let mut style = Style::default();

    if let Some(style_attr) = node.attribute("style") {
        for decl in style_attr.split(';') {
            let parts: Vec<&str> = decl.split(':').collect();
            if parts.len() == 2 {
                let prop = parts[0].trim();
                let val = parts[1].trim();
                apply_style_property(&mut style, prop, val, defs);
            }
        }
    }

    if let Some(fill) = node.attribute("fill") {
        style.fill = parse_paint(fill, defs);
    }
    if let Some(stroke) = node.attribute("stroke") {
        style.stroke = parse_paint(stroke, defs);
    }
    if let Some(sw) = node.attribute("stroke-width") {
        style.stroke_width = sw.parse().unwrap_or(1.0);
    }
    if let Some(opacity) = node.attribute("opacity") {
        style.opacity = opacity.parse().unwrap_or(1.0);
    }
    if let Some(fill_opacity) = node.attribute("fill-opacity") {
        style.fill_opacity = fill_opacity.parse().unwrap_or(1.0);
    }
    if let Some(stroke_opacity) = node.attribute("stroke-opacity") {
        style.stroke_opacity = stroke_opacity.parse().unwrap_or(1.0);
    }
    if let Some(transform) = node.attribute("transform") {
        style.transform = parse_transform(Some(transform)).unwrap_or_default();
    }
    if let Some(clip_path) = node.attribute("clip-path") {
        style.clip_path = Some(clip_path.to_string());
    }

    style
}

fn apply_style_property(style: &mut Style, prop: &str, val: &str, defs: &Defs) {
    match prop {
        "fill" => style.fill = parse_paint(val, defs),
        "stroke" => style.stroke = parse_paint(val, defs),
        "stroke-width" => style.stroke_width = val.parse().unwrap_or(1.0),
        "stroke-linecap" => {
            style.stroke_linecap = match val {
                "round" => LineCap::Round,
                "square" => LineCap::Square,
                _ => LineCap::Butt,
            }
        }
        "stroke-linejoin" => {
            style.stroke_linejoin = match val {
                "round" => LineJoin::Round,
                "bevel" => LineJoin::Bevel,
                _ => LineJoin::Miter,
            }
        }
        "stroke-dasharray" => {
            style.stroke_dasharray = val
                .split(',')
                .filter_map(|v| v.trim().parse().ok())
                .collect()
        }
        "stroke-dashoffset" => style.stroke_dashoffset = val.parse().unwrap_or(0.0),
        "opacity" => style.opacity = val.parse().unwrap_or(1.0),
        "fill-opacity" => style.fill_opacity = val.parse().unwrap_or(1.0),
        "stroke-opacity" => style.stroke_opacity = val.parse().unwrap_or(1.0),
        "transform" => style.transform = parse_transform(Some(val)).unwrap_or_default(),
        "clip-path" => style.clip_path = Some(val.to_string()),
        _ => {}
    }
}

fn parse_paint(s: &str, defs: &Defs) -> Paint {
    let s = s.trim();
    if s == "none" {
        return Paint::None;
    }
    if s.starts_with("url(#") && s.ends_with(')') {
        let id = &s[5..s.len() - 1];
        if defs.linear_gradients.contains_key(&ElementId::new(id)) {
            return Paint::GradientRef(id.to_string());
        }
        if defs.radial_gradients.contains_key(&ElementId::new(id)) {
            return Paint::GradientRef(id.to_string());
        }
        return Paint::PatternRef(id.to_string());
    }
    Paint::Color(parse_color(s).unwrap_or(Color::None))
}

fn parse_element(node: Node, defs: &Defs) -> Result<Option<Element>> {
    if node.node_type() != NodeType::Element {
        return Ok(None);
    }

    let tag = node.tag_name().name();
    let id = ElementId::new(node.attribute("id").unwrap_or(&ElementId::generate(tag).0));
    let style = parse_style(&node, defs);

    let elem = match tag {
        "path" => {
            let d = node.attribute("d").unwrap_or("");
            Element::Path {
                id,
                data: PathData::from_string(d)?,
                style,
            }
        }
        "rect" => Element::Rect {
            id,
            x: node
                .attribute("x")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            y: node
                .attribute("y")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            width: node
                .attribute("width")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            height: node
                .attribute("height")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            rx: node.attribute("rx").and_then(|s| s.parse().ok()),
            ry: node.attribute("ry").and_then(|s| s.parse().ok()),
            style,
        },
        "circle" => Element::Circle {
            id,
            cx: node
                .attribute("cx")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            cy: node
                .attribute("cy")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            r: node
                .attribute("r")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            style,
        },
        "ellipse" => Element::Ellipse {
            id,
            cx: node
                .attribute("cx")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            cy: node
                .attribute("cy")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            rx: node
                .attribute("rx")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            ry: node
                .attribute("ry")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            style,
        },
        "polygon" => {
            let points = parse_points(node.attribute("points").unwrap_or(""));
            Element::Polygon { id, points, style }
        }
        "polyline" => {
            let points = parse_points(node.attribute("points").unwrap_or(""));
            Element::Polyline { id, points, style }
        }
        "line" => Element::Line {
            id,
            x1: node
                .attribute("x1")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            y1: node
                .attribute("y1")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            x2: node
                .attribute("x2")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            y2: node
                .attribute("y2")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            style,
        },
        "g" => {
            let mut children = Vec::new();
            for child in node.children() {
                if let Some(elem) = parse_element(child, defs)? {
                    children.push(elem);
                }
            }
            Element::Group {
                id,
                children,
                style,
            }
        }
        "text" => Element::Text {
            id,
            x: node
                .attribute("x")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            y: node
                .attribute("y")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            content: node.text().unwrap_or("").to_string(),
            style,
            font_family: node.attribute("font-family").map(|s| s.to_string()),
            font_size: node
                .attribute("font-size")
                .and_then(|s| parse_length(s).ok()),
            font_weight: node.attribute("font-weight").map(|s| s.to_string()),
            text_anchor: node.attribute("text-anchor").map(|s| match s {
                "middle" => TextAnchor::Middle,
                "end" => TextAnchor::End,
                _ => TextAnchor::Start,
            }),
            dominant_baseline: node.attribute("dominant-baseline").and_then(|s| match s {
                "middle" => Some(DominantBaseline::Middle),
                "central" => Some(DominantBaseline::Central),
                _ => None,
            }),
        },
        "tspan" => Element::TSpan {
            id,
            content: node.text().unwrap_or("").to_string(),
            style,
            dx: node.attribute("dx").and_then(|s| s.parse().ok()),
            dy: node.attribute("dy").and_then(|s| s.parse().ok()),
        },
        "textPath" => Element::TextPath {
            id,
            href: node
                .attribute("href")
                .or_else(|| node.attribute("xlink:href"))
                .unwrap_or("")
                .to_string(),
            content: node.text().unwrap_or("").to_string(),
            style,
            start_offset: node
                .attribute("startOffset")
                .and_then(|s| s.trim_end_matches('%').parse::<f32>().ok())
                .map(|v| v / 100.0),
            method: node.attribute("method").map(|s| match s {
                "stretch" => TextPathMethod::Stretch,
                _ => TextPathMethod::Align,
            }),
            spacing: node.attribute("spacing").map(|s| match s {
                "auto" => TextPathSpacing::Auto,
                _ => TextPathSpacing::Exact,
            }),
        },
        "use" => Element::Use {
            id,
            href: node
                .attribute("href")
                .or_else(|| node.attribute("xlink:href"))
                .unwrap_or("")
                .to_string(),
            x: node
                .attribute("x")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            y: node
                .attribute("y")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            width: node.attribute("width").and_then(|s| s.parse().ok()),
            height: node.attribute("height").and_then(|s| s.parse().ok()),
            style,
        },
        "image" => Element::Image {
            id,
            href: node
                .attribute("href")
                .or_else(|| node.attribute("xlink:href"))
                .unwrap_or("")
                .to_string(),
            x: node
                .attribute("x")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            y: node
                .attribute("y")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            width: node
                .attribute("width")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            height: node
                .attribute("height")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            style,
        },
        _ => return Ok(None),
    };

    Ok(Some(elem))
}

fn parse_points(s: &str) -> Vec<(f32, f32)> {
    s.split_whitespace()
        .filter_map(|p| {
            let coords: Vec<f32> = p.split(',').filter_map(|c| c.parse().ok()).collect();
            if coords.len() == 2 {
                Some((coords[0], coords[1]))
            } else {
                None
            }
        })
        .collect()
}

// SMIL Animation parsing
fn parse_smil_animation(node: Node) -> Result<Option<Animation>> {
    let id = ElementId::new(
        node.attribute("id")
            .unwrap_or(&ElementId::generate("anim").0),
    );
    let target = ElementId::new(
        node.attribute("href")
            .or_else(|| node.attribute("xlink:href"))
            .unwrap_or(""),
    );
    let attribute_name = node.attribute("attributeName").unwrap_or("");

    let attribute = match attribute_name {
        "transform" => AnimatedAttribute::Transform,
        "opacity" => AnimatedAttribute::Opacity,
        "fill" => AnimatedAttribute::Fill,
        "stroke" => AnimatedAttribute::Stroke,
        "stroke-width" => AnimatedAttribute::StrokeWidth,
        "x" => AnimatedAttribute::X,
        "y" => AnimatedAttribute::Y,
        "width" => AnimatedAttribute::Width,
        "height" => AnimatedAttribute::Height,
        "rx" => AnimatedAttribute::Rx,
        "ry" => AnimatedAttribute::Ry,
        "cx" => AnimatedAttribute::Cx,
        "cy" => AnimatedAttribute::Cy,
        "r" => AnimatedAttribute::R,
        "points" => AnimatedAttribute::Points,
        "d" => AnimatedAttribute::D,
        _ => AnimatedAttribute::Custom(attribute_name.to_string()),
    };

    let values = if let Some(from) = node.attribute("from") {
        if let Some(to) = node.attribute("to") {
            AnimationValues::FromTo {
                from: from.to_string(),
                to: to.to_string(),
            }
        } else {
            AnimationValues::Values {
                values: vec![from.to_string()],
            }
        }
    } else if let Some(values_attr) = node.attribute("values") {
        AnimationValues::Values {
            values: values_attr
                .split(';')
                .map(|s| s.trim().to_string())
                .collect(),
        }
    } else if let Some(keyframes) = node.attribute("keyframes") {
        AnimationValues::Keyframes {
            keyframes_ref: keyframes.to_string(),
        }
    } else {
        AnimationValues::Values { values: vec![] }
    };

    let begin = parse_time(node.attribute("begin")).unwrap_or(0.0);
    let dur = parse_time(node.attribute("dur")).unwrap_or(1.0);
    let repeat_count = parse_repeat_count(node.attribute("repeatCount"));
    let fill = parse_fill_mode(node.attribute("fill"));

    Ok(Some(Animation {
        id,
        target,
        attribute,
        values,
        timing: AnimationTiming {
            begin,
            dur,
            end: node.attribute("end").and_then(|s| parse_time(Some(s)).ok()),
            repeat_count,
            fill,
            easing: EasingFunction::Linear,
            direction: PlaybackDirection::Normal,
        },
    }))
}

fn parse_time(s: Option<&str>) -> Result<f32> {
    let s = s.unwrap_or("0s");
    if let Some(value) = s.strip_suffix("ms") {
        Ok(value.parse::<f32>().unwrap_or(0.0) / 1000.0)
    } else if let Some(value) = s.strip_suffix('s') {
        Ok(value.parse::<f32>().unwrap_or(0.0))
    } else if let Some(value) = s.strip_suffix("min") {
        Ok(value.parse::<f32>().unwrap_or(0.0) * 60.0)
    } else if let Some(value) = s.strip_suffix('h') {
        Ok(value.parse::<f32>().unwrap_or(0.0) * 3600.0)
    } else {
        Ok(s.parse::<f32>().unwrap_or(0.0))
    }
}

fn parse_repeat_count(s: Option<&str>) -> RepeatCount {
    match s {
        Some("indefinite") => RepeatCount::Indefinite,
        Some(v) => v
            .parse()
            .map(RepeatCount::Count)
            .unwrap_or(RepeatCount::Count(1)),
        None => RepeatCount::Count(1),
    }
}

fn parse_fill_mode(s: Option<&str>) -> FillMode {
    match s {
        Some("forwards") => FillMode::Forwards,
        Some("backwards") => FillMode::Backwards,
        Some("both") => FillMode::Both,
        Some("remove") => FillMode::Remove,
        _ => FillMode::None,
    }
}

fn parse_css_keyframes(_node: Node) -> Result<Option<Vec<KeyframeRule>>> {
    Ok(None)
}

fn parse_text_element(_node: Node) -> Result<Option<TextElement>> {
    Ok(None)
}

fn parse_glyph_path(_node: Node) -> Result<Option<GlyphPath>> {
    Ok(None)
}

fn parse_font_face(_node: Node) -> Result<Option<FontFace>> {
    Ok(None)
}

fn parse_cosine_window(node: Node) -> Result<Option<CosineWindow>> {
    let at = parse_time(node.attribute("at")).unwrap_or(0.0);
    let gain_offset_db = node
        .attribute("gainOffsetDb")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let bins_str = node.attribute("bins").unwrap_or("");
    let bins = bins_str
        .split(' ')
        .filter_map(|b| {
            let parts: Vec<&str> = b.split(':').collect();
            if parts.len() == 2 {
                Some(CosineBin {
                    index: parts[0].parse().ok()?,
                    coefficient: parts[1].parse().ok()?,
                })
            } else {
                None
            }
        })
        .collect();
    Ok(Some(CosineWindow {
        at_seconds: at,
        gain_offset_db,
        bins,
    }))
}

fn parse_band_window(node: Node) -> Result<Option<BandWindow>> {
    let at = parse_time(node.attribute("at")).unwrap_or(0.0);
    let gain_db = node
        .attribute("gainDb")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let envelope_str = node.attribute("envelope").unwrap_or("");
    let envelope = envelope_str
        .split(' ')
        .filter_map(|b| {
            let parts: Vec<&str> = b.split(':').collect();
            if parts.len() == 2 {
                Some(BandBin {
                    index: parts[0].parse().ok()?,
                    energy: parts[1].parse().ok()?,
                })
            } else {
                None
            }
        })
        .collect();
    Ok(Some(BandWindow {
        at_seconds: at,
        gain_db,
        envelope,
    }))
}

// ========================================================================
// Serialization: QwenSvgDocument -> SVG String
// ========================================================================

pub fn document_to_svg(doc: &QwenSvgDocument) -> String {
    let mut writer = Writer::new(Cursor::new(Vec::new()));

    writer
        .write_event(Event::Decl(quick_xml::events::BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            None,
        )))
        .unwrap();

    match doc {
        QwenSvgDocument::Image(img) => write_code_image(&mut writer, img),
        QwenSvgDocument::Video(vid) => write_code_video(&mut writer, vid),
        QwenSvgDocument::Language(lang) => write_code_language(&mut writer, lang),
        QwenSvgDocument::Audio(audio) => write_code_audio(&mut writer, audio),
        QwenSvgDocument::MultiModal { .. } => write_multimodal(&mut writer, doc),
    }
    .unwrap();

    String::from_utf8(writer.into_inner().into_inner()).unwrap()
}

fn write_code_image<W: std::io::Write>(
    writer: &mut Writer<W>,
    img: &CodeImage,
) -> quick_xml::Result<()> {
    write_code_image_with_marker(writer, img, "data-qwen-code-image")
}

fn write_code_image_with_marker<W: std::io::Write>(
    writer: &mut Writer<W>,
    img: &CodeImage,
    marker: &str,
) -> quick_xml::Result<()> {
    let mut svg_elem = BytesStart::new("svg");
    svg_elem.push_attribute(("xmlns", "http://www.w3.org/2000/svg"));
    svg_elem.push_attribute(("xmlns:xlink", "http://www.w3.org/1999/xlink"));
    svg_elem.push_attribute(("width", format!("{}px", img.width).as_str()));
    svg_elem.push_attribute(("height", format!("{}px", img.height).as_str()));
    svg_elem.push_attribute((
        "viewBox",
        format!(
            "{} {} {} {}",
            img.view_box.x, img.view_box.y, img.view_box.width, img.view_box.height
        )
        .as_str(),
    ));
    svg_elem.push_attribute((marker, "true"));
    writer.write_event(Event::Start(svg_elem))?;

    if !img.defs.linear_gradients.is_empty() || !img.defs.radial_gradients.is_empty() {
        writer.write_event(Event::Start(BytesStart::new("defs")))?;
        for grad in img.defs.linear_gradients.values() {
            write_linear_gradient(writer, grad)?;
        }
        for grad in img.defs.radial_gradients.values() {
            write_radial_gradient(writer, grad)?;
        }
        writer.write_event(Event::End(BytesEnd::new("defs")))?;
    }

    for layer in &img.layers {
        if !layer.visible {
            continue;
        }
        write_layer(writer, layer)?;
    }

    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}

fn write_layer<W: std::io::Write>(writer: &mut Writer<W>, layer: &Layer) -> quick_xml::Result<()> {
    let mut g = BytesStart::new("g");
    g.push_attribute(("id", layer.id.0.as_str()));
    if layer.opacity != 1.0 {
        g.push_attribute(("opacity", layer.opacity.to_string().as_str()));
    }
    writer.write_event(Event::Start(g))?;

    for elem in &layer.elements {
        write_element(writer, elem)?;
    }

    writer.write_event(Event::End(BytesEnd::new("g")))?;
    Ok(())
}

fn write_element<W: std::io::Write>(
    writer: &mut Writer<W>,
    elem: &Element,
) -> quick_xml::Result<()> {
    match elem {
        Element::Path { id, data, style } => {
            let mut path = BytesStart::new("path");
            path.push_attribute(("id", id.0.as_str()));
            path.push_attribute(("d", data.to_string().as_str()));
            write_style_attributes(writer, &mut path, style)?;
            writer.write_event(Event::Empty(path))?;
        }
        Element::Rect {
            id,
            x,
            y,
            width,
            height,
            rx,
            ry,
            style,
        } => {
            let mut rect = BytesStart::new("rect");
            rect.push_attribute(("id", id.0.as_str()));
            rect.push_attribute(("x", x.to_string().as_str()));
            rect.push_attribute(("y", y.to_string().as_str()));
            rect.push_attribute(("width", width.to_string().as_str()));
            rect.push_attribute(("height", height.to_string().as_str()));
            if let Some(rx) = rx {
                rect.push_attribute(("rx", rx.to_string().as_str()));
            }
            if let Some(ry) = ry {
                rect.push_attribute(("ry", ry.to_string().as_str()));
            }
            write_style_attributes(writer, &mut rect, style)?;
            writer.write_event(Event::Empty(rect))?;
        }
        Element::Circle {
            id,
            cx,
            cy,
            r,
            style,
        } => {
            let mut circle = BytesStart::new("circle");
            circle.push_attribute(("id", id.0.as_str()));
            circle.push_attribute(("cx", cx.to_string().as_str()));
            circle.push_attribute(("cy", cy.to_string().as_str()));
            circle.push_attribute(("r", r.to_string().as_str()));
            write_style_attributes(writer, &mut circle, style)?;
            writer.write_event(Event::Empty(circle))?;
        }
        Element::Ellipse {
            id,
            cx,
            cy,
            rx,
            ry,
            style,
        } => {
            let mut ellipse = BytesStart::new("ellipse");
            ellipse.push_attribute(("id", id.0.as_str()));
            ellipse.push_attribute(("cx", cx.to_string().as_str()));
            ellipse.push_attribute(("cy", cy.to_string().as_str()));
            ellipse.push_attribute(("rx", rx.to_string().as_str()));
            ellipse.push_attribute(("ry", ry.to_string().as_str()));
            write_style_attributes(writer, &mut ellipse, style)?;
            writer.write_event(Event::Empty(ellipse))?;
        }
        Element::Polygon { id, points, style } => {
            let mut polygon = BytesStart::new("polygon");
            polygon.push_attribute(("id", id.0.as_str()));
            let points_str = points
                .iter()
                .map(|(x, y)| format!("{},{}", x, y))
                .collect::<Vec<_>>()
                .join(" ");
            polygon.push_attribute(("points", points_str.as_str()));
            write_style_attributes(writer, &mut polygon, style)?;
            writer.write_event(Event::Empty(polygon))?;
        }
        Element::Polyline { id, points, style } => {
            let mut polyline = BytesStart::new("polyline");
            polyline.push_attribute(("id", id.0.as_str()));
            let points_str = points
                .iter()
                .map(|(x, y)| format!("{},{}", x, y))
                .collect::<Vec<_>>()
                .join(" ");
            polyline.push_attribute(("points", points_str.as_str()));
            write_style_attributes(writer, &mut polyline, style)?;
            writer.write_event(Event::Empty(polyline))?;
        }
        Element::Line {
            id,
            x1,
            y1,
            x2,
            y2,
            style,
        } => {
            let mut line = BytesStart::new("line");
            line.push_attribute(("id", id.0.as_str()));
            line.push_attribute(("x1", x1.to_string().as_str()));
            line.push_attribute(("y1", y1.to_string().as_str()));
            line.push_attribute(("x2", x2.to_string().as_str()));
            line.push_attribute(("y2", y2.to_string().as_str()));
            write_style_attributes(writer, &mut line, style)?;
            writer.write_event(Event::Empty(line))?;
        }
        Element::Group {
            id,
            children,
            style,
        } => {
            let mut g = BytesStart::new("g");
            g.push_attribute(("id", id.0.as_str()));
            write_style_attributes(writer, &mut g, style)?;
            writer.write_event(Event::Start(g))?;
            for child in children {
                write_element(writer, child)?;
            }
            writer.write_event(Event::End(BytesEnd::new("g")))?;
        }
        Element::Text {
            id,
            x,
            y,
            content,
            style,
            font_family,
            font_size,
            font_weight,
            text_anchor,
            dominant_baseline,
        } => {
            let mut text = BytesStart::new("text");
            text.push_attribute(("id", id.0.as_str()));
            text.push_attribute(("x", x.to_string().as_str()));
            text.push_attribute(("y", y.to_string().as_str()));
            if let Some(ff) = font_family {
                text.push_attribute(("font-family", ff.as_str()));
            }
            if let Some(fs) = font_size {
                text.push_attribute(("font-size", format!("{}px", fs).as_str()));
            }
            if let Some(fw) = font_weight {
                text.push_attribute(("font-weight", fw.as_str()));
            }
            if let Some(ta) = text_anchor {
                text.push_attribute(("text-anchor", format!("{:?}", ta).to_lowercase().as_str()));
            }
            if let Some(db) = dominant_baseline {
                text.push_attribute((
                    "dominant-baseline",
                    format!("{:?}", db).to_lowercase().as_str(),
                ));
            }
            write_style_attributes(writer, &mut text, style)?;
            writer.write_event(Event::Start(text))?;
            writer.write_event(Event::Text(BytesText::new(content)))?;
            writer.write_event(Event::End(BytesEnd::new("text")))?;
        }
        Element::TSpan {
            id,
            content,
            style,
            dx,
            dy,
        } => {
            let mut tspan = BytesStart::new("tspan");
            tspan.push_attribute(("id", id.0.as_str()));
            if let Some(dx) = dx {
                tspan.push_attribute(("dx", dx.to_string().as_str()));
            }
            if let Some(dy) = dy {
                tspan.push_attribute(("dy", dy.to_string().as_str()));
            }
            write_style_attributes(writer, &mut tspan, style)?;
            writer.write_event(Event::Start(tspan))?;
            writer.write_event(Event::Text(BytesText::new(content)))?;
            writer.write_event(Event::End(BytesEnd::new("tspan")))?;
        }
        Element::TextPath {
            id,
            href,
            content,
            style,
            start_offset,
            method,
            spacing,
        } => {
            let mut textpath = BytesStart::new("textPath");
            textpath.push_attribute(("id", id.0.as_str()));
            textpath.push_attribute(("href", href.as_str()));
            if let Some(so) = start_offset {
                textpath.push_attribute(("startOffset", format!("{}%", so * 100.0).as_str()));
            }
            if let Some(m) = method {
                textpath.push_attribute(("method", format!("{:?}", m).to_lowercase().as_str()));
            }
            if let Some(s) = spacing {
                textpath.push_attribute(("spacing", format!("{:?}", s).to_lowercase().as_str()));
            }
            write_style_attributes(writer, &mut textpath, style)?;
            writer.write_event(Event::Start(textpath))?;
            writer.write_event(Event::Text(BytesText::new(content)))?;
            writer.write_event(Event::End(BytesEnd::new("textPath")))?;
        }
        Element::Use {
            id,
            href,
            x,
            y,
            width,
            height,
            style,
        } => {
            let mut use_elem = BytesStart::new("use");
            use_elem.push_attribute(("id", id.0.as_str()));
            use_elem.push_attribute(("href", href.as_str()));
            use_elem.push_attribute(("x", x.to_string().as_str()));
            use_elem.push_attribute(("y", y.to_string().as_str()));
            if let Some(w) = width {
                use_elem.push_attribute(("width", w.to_string().as_str()));
            }
            if let Some(h) = height {
                use_elem.push_attribute(("height", h.to_string().as_str()));
            }
            write_style_attributes(writer, &mut use_elem, style)?;
            writer.write_event(Event::Empty(use_elem))?;
        }
        Element::Image {
            id,
            href,
            x,
            y,
            width,
            height,
            style,
        } => {
            let mut image = BytesStart::new("image");
            image.push_attribute(("id", id.0.as_str()));
            image.push_attribute(("href", href.as_str()));
            image.push_attribute(("x", x.to_string().as_str()));
            image.push_attribute(("y", y.to_string().as_str()));
            image.push_attribute(("width", width.to_string().as_str()));
            image.push_attribute(("height", height.to_string().as_str()));
            write_style_attributes(writer, &mut image, style)?;
            writer.write_event(Event::Empty(image))?;
        }
    }
    Ok(())
}

fn write_style_attributes<W: std::io::Write>(
    _writer: &mut Writer<W>,
    elem: &mut BytesStart,
    style: &Style,
) -> quick_xml::Result<()> {
    match &style.fill {
        Paint::Color(Color::None) => {
            elem.push_attribute(("fill", "none"));
        }
        Paint::Color(c) => {
            elem.push_attribute(("fill", c.to_css().as_str()));
        }
        Paint::GradientRef(id) => {
            elem.push_attribute(("fill", format!("url(#{})", id).as_str()));
        }
        Paint::PatternRef(id) => {
            elem.push_attribute(("fill", format!("url(#{})", id).as_str()));
        }
        Paint::None => {
            elem.push_attribute(("fill", "none"));
        }
    }
    match &style.stroke {
        Paint::Color(Color::None) => {
            elem.push_attribute(("stroke", "none"));
        }
        Paint::Color(c) => {
            elem.push_attribute(("stroke", c.to_css().as_str()));
        }
        Paint::GradientRef(id) => {
            elem.push_attribute(("stroke", format!("url(#{})", id).as_str()));
        }
        Paint::PatternRef(id) => {
            elem.push_attribute(("stroke", format!("url(#{})", id).as_str()));
        }
        Paint::None => {
            elem.push_attribute(("stroke", "none"));
        }
    }
    if style.stroke_width != 1.0 {
        elem.push_attribute(("stroke-width", style.stroke_width.to_string().as_str()));
    }
    if style.stroke_linecap != LineCap::Butt {
        elem.push_attribute((
            "stroke-linecap",
            format!("{:?}", style.stroke_linecap)
                .to_lowercase()
                .as_str(),
        ));
    }
    if style.stroke_linejoin != LineJoin::Miter {
        elem.push_attribute((
            "stroke-linejoin",
            format!("{:?}", style.stroke_linejoin)
                .to_lowercase()
                .as_str(),
        ));
    }
    if !style.stroke_dasharray.is_empty() {
        let dash = style
            .stroke_dasharray
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(",");
        elem.push_attribute(("stroke-dasharray", dash.as_str()));
    }
    if style.stroke_dashoffset != 0.0 {
        elem.push_attribute((
            "stroke-dashoffset",
            style.stroke_dashoffset.to_string().as_str(),
        ));
    }
    if style.opacity != 1.0 {
        elem.push_attribute(("opacity", style.opacity.to_string().as_str()));
    }
    if style.fill_opacity != 1.0 {
        elem.push_attribute(("fill-opacity", style.fill_opacity.to_string().as_str()));
    }
    if style.stroke_opacity != 1.0 {
        elem.push_attribute(("stroke-opacity", style.stroke_opacity.to_string().as_str()));
    }
    if style.transform != Transform::identity() {
        let [a, b, c, d, e, f] = style.transform.0;
        elem.push_attribute((
            "transform",
            format!("matrix({},{},{},{},{},{})", a, b, c, d, e, f).as_str(),
        ));
    }
    if let Some(clip) = &style.clip_path {
        elem.push_attribute(("clip-path", clip.as_str()));
    }
    Ok(())
}

fn write_linear_gradient<W: std::io::Write>(
    writer: &mut Writer<W>,
    grad: &LinearGradient,
) -> quick_xml::Result<()> {
    let mut lg = BytesStart::new("linearGradient");
    lg.push_attribute(("id", grad.id.0.as_str()));
    lg.push_attribute(("x1", grad.x1.to_string().as_str()));
    lg.push_attribute(("y1", grad.y1.to_string().as_str()));
    lg.push_attribute(("x2", grad.x2.to_string().as_str()));
    lg.push_attribute(("y2", grad.y2.to_string().as_str()));
    lg.push_attribute((
        "spreadMethod",
        format!("{:?}", grad.spread_method).to_lowercase().as_str(),
    ));
    lg.push_attribute((
        "gradientUnits",
        format!("{:?}", grad.gradient_units).to_lowercase().as_str(),
    ));
    if grad.gradient_transform != Transform::identity() {
        let [a, b, c, d, e, f] = grad.gradient_transform.0;
        lg.push_attribute((
            "gradientTransform",
            format!("matrix({},{},{},{},{},{})", a, b, c, d, e, f).as_str(),
        ));
    }
    writer.write_event(Event::Start(lg))?;
    for stop in &grad.stops {
        let mut stop_elem = BytesStart::new("stop");
        stop_elem.push_attribute(("offset", format!("{}%", stop.offset * 100.0).as_str()));
        stop_elem.push_attribute(("stop-color", stop.color.to_css().as_str()));
        if stop.opacity != 1.0 {
            stop_elem.push_attribute(("stop-opacity", stop.opacity.to_string().as_str()));
        }
        writer.write_event(Event::Empty(stop_elem))?;
    }
    writer.write_event(Event::End(BytesEnd::new("linearGradient")))?;
    Ok(())
}

fn write_radial_gradient<W: std::io::Write>(
    writer: &mut Writer<W>,
    grad: &RadialGradient,
) -> quick_xml::Result<()> {
    let mut rg = BytesStart::new("radialGradient");
    rg.push_attribute(("id", grad.id.0.as_str()));
    rg.push_attribute(("cx", grad.cx.to_string().as_str()));
    rg.push_attribute(("cy", grad.cy.to_string().as_str()));
    rg.push_attribute(("r", grad.r.to_string().as_str()));
    if let Some(fx) = grad.fx {
        rg.push_attribute(("fx", fx.to_string().as_str()));
    }
    if let Some(fy) = grad.fy {
        rg.push_attribute(("fy", fy.to_string().as_str()));
    }
    rg.push_attribute((
        "spreadMethod",
        format!("{:?}", grad.spread_method).to_lowercase().as_str(),
    ));
    rg.push_attribute((
        "gradientUnits",
        format!("{:?}", grad.gradient_units).to_lowercase().as_str(),
    ));
    if grad.gradient_transform != Transform::identity() {
        let [a, b, c, d, e, f] = grad.gradient_transform.0;
        rg.push_attribute((
            "gradientTransform",
            format!("matrix({},{},{},{},{},{})", a, b, c, d, e, f).as_str(),
        ));
    }
    writer.write_event(Event::Start(rg))?;
    for stop in &grad.stops {
        let mut stop_elem = BytesStart::new("stop");
        stop_elem.push_attribute(("offset", format!("{}%", stop.offset * 100.0).as_str()));
        stop_elem.push_attribute(("stop-color", stop.color.to_css().as_str()));
        if stop.opacity != 1.0 {
            stop_elem.push_attribute(("stop-opacity", stop.opacity.to_string().as_str()));
        }
        writer.write_event(Event::Empty(stop_elem))?;
    }
    writer.write_event(Event::End(BytesEnd::new("radialGradient")))?;
    Ok(())
}

fn write_code_video<W: std::io::Write>(
    writer: &mut Writer<W>,
    vid: &CodeVideo,
) -> quick_xml::Result<()> {
    write_code_image_with_marker(writer, &vid.base_image, "data-qwen-code-video")
}

fn write_code_language<W: std::io::Write>(
    writer: &mut Writer<W>,
    lang: &CodeLanguage,
) -> quick_xml::Result<()> {
    write_code_image_with_marker(writer, &lang.base_image, "data-qwen-code-language")
}

fn write_code_audio<W: std::io::Write>(
    writer: &mut Writer<W>,
    audio: &CodeAudio,
) -> quick_xml::Result<()> {
    let mut svg = BytesStart::new("svg");
    svg.push_attribute(("xmlns", "http://www.w3.org/2000/svg"));
    svg.push_attribute(("data-qwen-code-audio", "true"));
    svg.push_attribute((
        "data-qwen-sample-rate",
        audio.sample_rate.to_string().as_str(),
    ));
    svg.push_attribute(("data-qwen-window-ms", audio.window_ms.to_string().as_str()));
    svg.push_attribute(("data-qwen-hop-ms", audio.hop_ms.to_string().as_str()));
    writer.write_event(Event::Start(svg))?;

    for cos in &audio.cosines {
        let mut cos_elem = BytesStart::new("cosine");
        cos_elem.push_attribute(("at", format!("{}s", cos.at_seconds).as_str()));
        cos_elem.push_attribute(("gainOffsetDb", cos.gain_offset_db.to_string().as_str()));
        let bins_str = cos
            .bins
            .iter()
            .map(|b| format!("{}:{}", b.index, b.coefficient))
            .collect::<Vec<_>>()
            .join(" ");
        cos_elem.push_attribute(("bins", bins_str.as_str()));
        writer.write_event(Event::Empty(cos_elem))?;
    }

    for band in &audio.bands {
        let mut band_elem = BytesStart::new("band");
        band_elem.push_attribute(("at", format!("{}s", band.at_seconds).as_str()));
        band_elem.push_attribute(("gainDb", band.gain_db.to_string().as_str()));
        let env_str = band
            .envelope
            .iter()
            .map(|b| format!("{}:{}", b.index, b.energy))
            .collect::<Vec<_>>()
            .join(" ");
        band_elem.push_attribute(("envelope", env_str.as_str()));
        writer.write_event(Event::Empty(band_elem))?;
    }

    writer.write_event(Event::Start(BytesStart::new("script")))?;
    writer.write_event(Event::Text(BytesText::new(&audio.decoder_js)))?;
    writer.write_event(Event::End(BytesEnd::new("script")))?;

    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}

fn write_multimodal<W: std::io::Write>(
    writer: &mut Writer<W>,
    doc: &QwenSvgDocument,
) -> quick_xml::Result<()> {
    let mut svg = BytesStart::new("svg");
    svg.push_attribute(("xmlns", "http://www.w3.org/2000/svg"));
    svg.push_attribute(("data-qwen-code-multimodal", "true"));
    writer.write_event(Event::Start(svg))?;

    if let QwenSvgDocument::MultiModal {
        images,
        videos,
        languages,
        audios,
    } = doc
    {
        for image in images {
            write_code_image(writer, image)?;
        }
        for video in videos {
            write_code_video(writer, video)?;
        }
        for language in languages {
            write_code_language(writer, language)?;
        }
        for audio in audios {
            write_code_audio(writer, audio)?;
        }
    }

    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}

// ========================================================================
// Path Data Parsing and Serialization
// ========================================================================

pub fn parse_path_data(s: &str) -> Result<PathData> {
    let mut commands = Vec::new();
    let mut chars = s.chars().peekable();

    fn parse_num(chars: &mut std::iter::Peekable<std::str::Chars>) -> Result<f32> {
        while matches!(chars.peek(), Some(ch) if ch.is_whitespace() || *ch == ',') {
            chars.next();
        }

        let mut num_str = String::new();
        if matches!(chars.peek(), Some('+' | '-')) {
            num_str.push(chars.next().unwrap());
        }

        let mut has_digits = false;
        while let Some(&ch) = chars.peek() {
            if ch.is_ascii_digit() {
                has_digits = true;
                num_str.push(chars.next().unwrap());
            } else if ch == '.' {
                num_str.push(chars.next().unwrap());
            } else {
                break;
            }
        }

        if matches!(chars.peek(), Some('e' | 'E')) {
            num_str.push(chars.next().unwrap());
            if matches!(chars.peek(), Some('+' | '-')) {
                num_str.push(chars.next().unwrap());
            }
            while let Some(&ch) = chars.peek() {
                if ch.is_ascii_digit() {
                    has_digits = true;
                    num_str.push(chars.next().unwrap());
                } else {
                    break;
                }
            }
        }

        if !has_digits {
            return Err(ParseError::Parse("Invalid number in path data".to_string()));
        }

        num_str
            .parse()
            .map_err(|_| ParseError::Parse("Invalid number in path data".to_string()))
    }

    while let Some(c) = chars.next() {
        if c.is_whitespace() || c == ',' {
            continue;
        }

        let relative = c.is_lowercase();
        let cmd = c.to_ascii_uppercase();

        match cmd {
            'M' => {
                let x = parse_num(&mut chars)?;
                let y = parse_num(&mut chars)?;
                commands.push(PathCommand::Move { x, y, relative });
            }
            'L' => {
                let x = parse_num(&mut chars)?;
                let y = parse_num(&mut chars)?;
                commands.push(PathCommand::Line { x, y, relative });
            }
            'H' => {
                let x = parse_num(&mut chars)?;
                commands.push(PathCommand::Horizontal { x, relative });
            }
            'V' => {
                let y = parse_num(&mut chars)?;
                commands.push(PathCommand::Vertical { y, relative });
            }
            'C' => {
                let x1 = parse_num(&mut chars)?;
                let y1 = parse_num(&mut chars)?;
                let x2 = parse_num(&mut chars)?;
                let y2 = parse_num(&mut chars)?;
                let x = parse_num(&mut chars)?;
                let y = parse_num(&mut chars)?;
                commands.push(PathCommand::Curve {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                    relative,
                });
            }
            'S' => {
                let x2 = parse_num(&mut chars)?;
                let y2 = parse_num(&mut chars)?;
                let x = parse_num(&mut chars)?;
                let y = parse_num(&mut chars)?;
                commands.push(PathCommand::SmoothCurve {
                    x2,
                    y2,
                    x,
                    y,
                    relative,
                });
            }
            'Q' => {
                let x1 = parse_num(&mut chars)?;
                let y1 = parse_num(&mut chars)?;
                let x = parse_num(&mut chars)?;
                let y = parse_num(&mut chars)?;
                commands.push(PathCommand::Quadratic {
                    x1,
                    y1,
                    x,
                    y,
                    relative,
                });
            }
            'T' => {
                let x = parse_num(&mut chars)?;
                let y = parse_num(&mut chars)?;
                commands.push(PathCommand::SmoothQuadratic { x, y, relative });
            }
            'A' => {
                let rx = parse_num(&mut chars)?;
                let ry = parse_num(&mut chars)?;
                let x_axis_rotation = parse_num(&mut chars)?;
                let large_arc = parse_num(&mut chars)? != 0.0;
                let sweep = parse_num(&mut chars)? != 0.0;
                let x = parse_num(&mut chars)?;
                let y = parse_num(&mut chars)?;
                commands.push(PathCommand::Arc {
                    rx,
                    ry,
                    x_axis_rotation,
                    large_arc,
                    sweep,
                    x,
                    y,
                    relative,
                });
            }
            'Z' => commands.push(PathCommand::Close),
            _ => return Err(ParseError::Parse(format!("Unknown path command: {}", cmd))),
        }
    }

    Ok(PathData {
        commands,
        raw: Some(s.to_string()),
    })
}

pub fn path_data_to_string(data: &PathData) -> String {
    if let Some(raw) = &data.raw {
        return raw.clone();
    }
    let mut s = String::new();
    for cmd in &data.commands {
        match cmd {
            PathCommand::Move { x, y, relative } => {
                let c = if *relative { 'm' } else { 'M' };
                s.push_str(&format!("{} {} {}", c, x, y));
            }
            PathCommand::Line { x, y, relative } => {
                let c = if *relative { 'l' } else { 'L' };
                s.push_str(&format!("{} {} {}", c, x, y));
            }
            PathCommand::Horizontal { x, relative } => {
                let c = if *relative { 'h' } else { 'H' };
                s.push_str(&format!("{} {}", c, x));
            }
            PathCommand::Vertical { y, relative } => {
                let c = if *relative { 'v' } else { 'V' };
                s.push_str(&format!("{} {}", c, y));
            }
            PathCommand::Curve {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
                relative,
            } => {
                let c = if *relative { 'c' } else { 'C' };
                s.push_str(&format!("{} {} {} {} {} {} {}", c, x1, y1, x2, y2, x, y));
            }
            PathCommand::SmoothCurve {
                x2,
                y2,
                x,
                y,
                relative,
            } => {
                let c = if *relative { 's' } else { 'S' };
                s.push_str(&format!("{} {} {} {} {}", c, x2, y2, x, y));
            }
            PathCommand::Quadratic {
                x1,
                y1,
                x,
                y,
                relative,
            } => {
                let c = if *relative { 'q' } else { 'Q' };
                s.push_str(&format!("{} {} {} {} {}", c, x1, y1, x, y));
            }
            PathCommand::SmoothQuadratic { x, y, relative } => {
                let c = if *relative { 't' } else { 'T' };
                s.push_str(&format!("{} {} {}", c, x, y));
            }
            PathCommand::Arc {
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                x,
                y,
                relative,
            } => {
                let c = if *relative { 'a' } else { 'A' };
                s.push_str(&format!(
                    "{} {} {} {} {} {} {} {}",
                    c,
                    rx,
                    ry,
                    x_axis_rotation,
                    if *large_arc { 1 } else { 0 },
                    if *sweep { 1 } else { 0 },
                    x,
                    y
                ));
            }
            PathCommand::Close => s.push('Z'),
        }
        s.push(' ');
    }
    s.trim().to_string()
}
// Helper trait for QwenSvgDocument
impl QwenSvgDocument {
    pub fn into_image(self) -> Option<CodeImage> {
        match self {
            QwenSvgDocument::Image(img) => Some(img),
            QwenSvgDocument::Video(vid) => Some(vid.base_image),
            QwenSvgDocument::Language(lang) => Some(lang.base_image),
            _ => None,
        }
    }
}

impl Default for CodeAudio {
    fn default() -> Self {
        Self {
            sample_rate: 16000,
            window_ms: 64.0,
            hop_ms: 32.0,
            cosines: Vec::new(),
            bands: Vec::new(),
            decoder_js: String::new(),
            metadata: AudioMetadata::default(),
        }
    }
}
