//! SVG Parser for Qwen-SVG
//!
//! Parses SVG/XML into typed Qwen-SVG structures and serializes back.

use crate::types::*;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::Writer;
use roxmltree::{Document, Node, NodeType};
use std::collections::HashMap;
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
    let view_box = parse_view_box(root.attribute("viewBox"))?;
    let viewport_width = if view_box.width > 0.0 {
        view_box.width
    } else {
        512.0
    };
    let viewport_height = if view_box.height > 0.0 {
        view_box.height
    } else {
        512.0
    };

    let width = match root.attribute("width") {
        Some(value) => parse_length_with_reference(value, viewport_width)?,
        None => viewport_width,
    };
    let height = match root.attribute("height") {
        Some(value) => parse_length_with_reference(value, viewport_height)?,
        None => viewport_height,
    };

    let mut defs = Defs::default();
    for child in root.children() {
        if child.is_element() && child.tag_name().name() == "defs" {
            defs = parse_defs(child)?;
        }
    }
    let mut metadata = ImageMetadata {
        creator: root.attribute("data-qwen-creator").map(str::to_string),
        created: root.attribute("data-qwen-created").map(str::to_string),
        modified: root.attribute("data-qwen-modified").map(str::to_string),
        ..ImageMetadata::default()
    };
    let mut explicit_layers = Vec::new();
    let mut unlayered_elements = Vec::new();

    for child in root.children() {
        if !child.is_element() {
            continue;
        }

        match child.tag_name().name() {
            "defs" => {}
            "title" => metadata.title = child.text().map(str::to_string),
            "desc" => metadata.description = child.text().map(str::to_string),
            "g" if child.attribute("data-qwen-layer") == Some("true") => {
                explicit_layers.push(parse_layer(child, &defs, viewport_width, viewport_height)?);
            }
            "text" if child.attribute("data-qwen-language-element").is_some() => {}
            "path" if child.attribute("data-qwen-glyph").is_some() => {}
            "font-face" => {}
            _ => {
                if let Some(elem) = parse_element(child, &defs, viewport_width, viewport_height)? {
                    unlayered_elements.push(elem);
                }
            }
        }
    }

    let mut layers = explicit_layers;
    if !unlayered_elements.is_empty() {
        let layer_id = if layers.is_empty() {
            ElementId::new("layer-1")
        } else {
            ElementId::new("layer-main")
        };
        let layer = Layer {
            id: layer_id,
            name: "Main".to_string(),
            visible: true,
            locked: false,
            opacity: 1.0,
            elements: unlayered_elements,
        };
        if layers.is_empty() {
            layers.push(layer);
        } else {
            layers.insert(0, layer);
        }
    }
    if layers.is_empty() {
        layers.push(Layer {
            id: ElementId::new("layer-1"),
            name: "Main".to_string(),
            visible: true,
            locked: false,
            opacity: 1.0,
            elements: Vec::new(),
        });
    }

    let image = CodeImage {
        width,
        height,
        view_box,
        layers,
        defs,
        metadata,
    };
    Ok(QwenSvgDocument::Image(image))
}

fn parse_layer(
    node: Node,
    defs: &Defs,
    viewport_width: f32,
    viewport_height: f32,
) -> Result<Layer> {
    let id = node
        .attribute("id")
        .map(ElementId::new)
        .unwrap_or_else(|| ElementId::generate("layer"));
    let name = node
        .attribute("data-qwen-layer-name")
        .map(str::to_string)
        .unwrap_or_else(|| id.0.clone());
    let hidden_by_display = style_property(&node, "display")
        .or_else(|| node.attribute("display"))
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("none"));
    let hidden_by_visibility = style_property(&node, "visibility")
        .or_else(|| node.attribute("visibility"))
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("hidden"));
    let visible = !hidden_by_display && !hidden_by_visibility;
    let locked = node.attribute("data-qwen-layer-locked") == Some("true");
    let opacity = node
        .attribute("opacity")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1.0);

    let mut elements = Vec::new();
    for child in node.children() {
        if let Some(elem) = parse_element(child, defs, viewport_width, viewport_height)? {
            elements.push(elem);
        }
    }

    Ok(Layer {
        id,
        name,
        visible,
        locked,
        opacity,
        elements,
    })
}

fn style_property<'a>(node: &'a Node, property: &str) -> Option<&'a str> {
    let style = node.attribute("style")?;
    style.split(';').find_map(|declaration| {
        let (name, value) = declaration.split_once(':')?;
        (name.trim() == property).then(|| value.trim())
    })
}

/// Parse CodeVideo from SVG
fn parse_code_video(root: Node) -> Result<QwenSvgDocument> {
    let base_image = parse_code_image(root)?
        .into_image()
        .ok_or_else(|| ParseError::Parse("Failed to parse video base image".to_string()))?;
    let fps = root
        .attribute("data-qwen-fps")
        .and_then(|value| value.parse().ok())
        .unwrap_or(30);
    let duration = root
        .attribute("data-qwen-duration")
        .and_then(|value| value.parse().ok())
        .unwrap_or(5.0);
    let current_time = root
        .attribute("data-qwen-current-time")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0);
    let loop_video = root.attribute("data-qwen-loop-video") == Some("true");
    let autoplay = root.attribute("data-qwen-autoplay") == Some("true");

    let mut video = CodeVideo {
        base_image,
        ..Default::default()
    };
    video.timeline.fps = fps;
    video.timeline.duration = duration;
    video.timeline.current_time = current_time;
    video.metadata.title = video.base_image.metadata.title.clone();
    video.metadata.description = video.base_image.metadata.description.clone();
    video.metadata.loop_video = loop_video;
    video.metadata.autoplay = autoplay;

    for child in root.children() {
        if !child.is_element() {
            continue;
        }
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
    let base_image = parse_code_image(root)?
        .into_image()
        .ok_or_else(|| ParseError::Parse("Failed to parse language base image".to_string()))?;
    let primary_language = root
        .attribute("data-qwen-primary-language")
        .map(str::to_string);
    let languages = root
        .attribute("data-qwen-languages")
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|language| !language.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let has_calligraphy = root.attribute("data-qwen-has-calligraphy") == Some("true");

    let mut lang = CodeLanguage {
        base_image,
        ..Default::default()
    };
    lang.metadata.primary_language = primary_language;
    lang.metadata.languages = languages;
    lang.metadata.has_calligraphy = has_calligraphy;
    lang.metadata.title = lang.base_image.metadata.title.clone();
    lang.metadata.description = lang.base_image.metadata.description.clone();

    let defs = lang.base_image.defs.clone();
    for child in root.children() {
        if !child.is_element() {
            continue;
        }
        match child.tag_name().name() {
            "text" | "tspan" | "textPath" => {
                if let Some(text_elem) = parse_text_element(child, &defs)? {
                    lang.text_elements.push(text_elem);
                }
            }
            "path" if child.attribute("data-qwen-glyph").is_some() => {
                if let Some(glyph) = parse_glyph_path(child)? {
                    lang.glyph_paths.push(glyph);
                }
            }
            "font-face" => {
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
    audio.metadata.artist = root.attribute("data-qwen-artist").map(str::to_string);
    audio.metadata.duration = root
        .attribute("data-qwen-duration")
        .and_then(|value| value.parse().ok());
    audio.metadata.channels = root
        .attribute("data-qwen-channels")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    audio.metadata.bit_depth = root
        .attribute("data-qwen-bit-depth")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);

    for child in root.children() {
        if !child.is_element() {
            continue;
        }
        match child.tag_name().name() {
            "title" => audio.metadata.title = child.text().map(str::to_string),
            "desc" => audio.metadata.description = child.text().map(str::to_string),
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
    let value = if let Some(value) = s.strip_suffix("px") {
        value
    } else if let Some(value) = s.strip_suffix("pt") {
        return value
            .parse::<f32>()
            .map(|val| val * 1.333)
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()));
    } else if let Some(value) = s.strip_suffix("mm") {
        return value
            .parse::<f32>()
            .map(|val| val * 3.7795)
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()));
    } else if let Some(value) = s.strip_suffix("cm") {
        return value
            .parse::<f32>()
            .map(|val| val * 37.795)
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()));
    } else if let Some(value) = s.strip_suffix("in") {
        return value
            .parse::<f32>()
            .map(|val| val * 96.0)
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()));
    } else if s.ends_with('%') {
        return Err(ParseError::InvalidAttribute(format!(
            "Percentage length requires a reference: {s}"
        )));
    } else {
        s
    };

    value
        .trim()
        .parse()
        .map_err(|_| ParseError::InvalidAttribute(s.to_string()))
}

fn parse_length_with_reference(s: &str, reference: f32) -> Result<f32> {
    let trimmed = s.trim();
    if let Some(value) = trimmed.strip_suffix('%') {
        let percentage: f32 = value
            .trim()
            .parse()
            .map_err(|_| ParseError::InvalidAttribute(s.to_string()))?;
        Ok(percentage / 100.0 * reference)
    } else {
        parse_length(trimmed)
    }
}

fn parse_length_attr(node: &Node, name: &str, default: f32, reference: f32) -> Result<f32> {
    match node.attribute(name) {
        Some(value) => parse_length_with_reference(value, reference),
        None => Ok(default),
    }
}

fn parse_optional_length_attr(node: &Node, name: &str, reference: f32) -> Result<Option<f32>> {
    match node.attribute(name) {
        Some(value) => parse_length_with_reference(value, reference).map(Some),
        None => Ok(None),
    }
}

fn parse_view_box(attr: Option<&str>) -> Result<ViewBox> {
    let Some(vb) = attr else {
        return Ok(ViewBox::default());
    };
    let parts: Vec<f32> = vb
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    if parts.len() == 4 {
        Ok(ViewBox {
            x: parts[0],
            y: parts[1],
            width: parts[2],
            height: parts[3],
        })
    } else {
        Err(ParseError::InvalidAttribute(format!(
            "Invalid viewBox: {vb}"
        )))
    }
}

fn skip_svg_separators(chars: &mut std::iter::Peekable<std::str::Chars>) {
    while matches!(chars.peek(), Some(ch) if ch.is_whitespace() || *ch == ',') {
        chars.next();
    }
}

fn parse_svg_number(
    chars: &mut std::iter::Peekable<std::str::Chars>,
) -> std::result::Result<f32, String> {
    skip_svg_separators(chars);

    let mut number = String::new();
    if matches!(chars.peek(), Some('+' | '-')) {
        number.push(chars.next().unwrap());
    }

    let mut mantissa_digits = 0;
    let mut seen_dot = false;
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            mantissa_digits += 1;
            number.push(chars.next().unwrap());
        } else if ch == '.' && !seen_dot {
            seen_dot = true;
            number.push(chars.next().unwrap());
        } else {
            break;
        }
    }

    if mantissa_digits == 0 {
        return Err("Invalid number in path data".to_string());
    }

    if matches!(chars.peek(), Some('e' | 'E')) {
        number.push(chars.next().unwrap());
        if matches!(chars.peek(), Some('+' | '-')) {
            number.push(chars.next().unwrap());
        }
        let mut exponent_digits = 0;
        while let Some(&ch) = chars.peek() {
            if ch.is_ascii_digit() {
                exponent_digits += 1;
                number.push(chars.next().unwrap());
            } else {
                break;
            }
        }
        if exponent_digits == 0 {
            return Err("Invalid exponent in path data".to_string());
        }
    }

    number
        .parse()
        .map_err(|_| "Invalid number in path data".to_string())
}

fn parse_svg_number_list(value: &str) -> Result<Vec<f32>> {
    let mut chars = value.chars().peekable();
    let mut numbers = Vec::new();
    loop {
        skip_svg_separators(&mut chars);
        if chars.peek().is_none() {
            break;
        }
        let number = parse_svg_number(&mut chars)
            .map_err(|error| ParseError::InvalidAttribute(format!("{error}: {value}")))?;
        numbers.push(number);
    }
    Ok(numbers)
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
            "clipPath" => {
                let clip = parse_clip_path(child)?;
                defs.clip_paths.insert(clip.id.clone(), clip);
            }
            "mask" => {
                let mask = parse_mask(child)?;
                defs.masks.insert(mask.id.clone(), mask);
            }
            "filter" => {
                let filter = parse_filter(child)?;
                defs.filters.insert(filter.id.clone(), filter);
            }
            "pattern" => {
                let pattern = parse_pattern(child)?;
                defs.patterns.insert(pattern.id.clone(), pattern);
            }
            _ => {}
        }
    }

    Ok(defs)
}

fn parse_clip_path(node: Node) -> Result<ClipPath> {
    let id = node
        .attribute("id")
        .map(ElementId::new)
        .unwrap_or_else(|| ElementId::generate("clip"));
    let clip_path_units = match node.attribute("clipPathUnits") {
        Some("objectBoundingBox") => ClipPathUnits::ObjectBoundingBox,
        _ => ClipPathUnits::UserSpaceOnUse,
    };
    let mut elements = Vec::new();
    for child in node.children() {
        if let Some(elem) = parse_element(child, &Defs::default(), 512.0, 512.0)? {
            elements.push(elem);
        }
    }
    Ok(ClipPath {
        id,
        clip_path_units,
        elements,
    })
}

fn parse_mask(node: Node) -> Result<Mask> {
    let id = node
        .attribute("id")
        .map(ElementId::new)
        .unwrap_or_else(|| ElementId::generate("mask"));
    let mask_units = match node.attribute("maskUnits") {
        Some("objectBoundingBox") => MaskUnits::ObjectBoundingBox,
        _ => MaskUnits::UserSpaceOnUse,
    };
    let mask_content_units = match node.attribute("maskContentUnits") {
        Some("objectBoundingBox") => MaskContentUnits::ObjectBoundingBox,
        _ => MaskContentUnits::UserSpaceOnUse,
    };
    let x = parse_length_attr(&node, "x", 0.0, 512.0)?;
    let y = parse_length_attr(&node, "y", 0.0, 512.0)?;
    let width = parse_length_attr(&node, "width", 512.0, 512.0)?;
    let height = parse_length_attr(&node, "height", 512.0, 512.0)?;
    let mut elements = Vec::new();
    for child in node.children() {
        if let Some(elem) = parse_element(child, &Defs::default(), 512.0, 512.0)? {
            elements.push(elem);
        }
    }
    Ok(Mask {
        id,
        mask_units,
        mask_content_units,
        x,
        y,
        width,
        height,
        elements,
    })
}

fn parse_filter(node: Node) -> Result<Filter> {
    let id = node
        .attribute("id")
        .map(ElementId::new)
        .unwrap_or_else(|| ElementId::generate("filter"));
    let filter_units = match node.attribute("filterUnits") {
        Some("objectBoundingBox") => FilterUnits::ObjectBoundingBox,
        _ => FilterUnits::UserSpaceOnUse,
    };
    let primitive_units = match node.attribute("primitiveUnits") {
        Some("objectBoundingBox") => FilterPrimitiveUnits::ObjectBoundingBox,
        _ => FilterPrimitiveUnits::UserSpaceOnUse,
    };
    let x = parse_length_attr(&node, "x", -0.1, 512.0)?;
    let y = parse_length_attr(&node, "y", -0.1, 512.0)?;
    let width = parse_length_attr(&node, "width", 1.2, 512.0)?;
    let height = parse_length_attr(&node, "height", 1.2, 512.0)?;
    let mut primitives = Vec::new();
    for child in node.children() {
        if let Some(primitive) = parse_filter_primitive(child)? {
            primitives.push(primitive);
        }
    }
    Ok(Filter {
        id,
        filter_units,
        primitive_units,
        x,
        y,
        width,
        height,
        primitives,
    })
}

fn parse_filter_primitive(node: Node) -> Result<Option<FilterPrimitive>> {
    match node.tag_name().name() {
        "feGaussianBlur" => {
            let in_ = node.attribute("in").unwrap_or("SourceGraphic").to_string();
            let std_deviation = node
                .attribute("stdDeviation")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0);
            let result = node.attribute("result").map(str::to_string);
            Ok(Some(FilterPrimitive::GaussianBlur {
                in_,
                std_deviation,
                result,
            }))
        }
        "feOffset" => {
            let in_ = node.attribute("in").unwrap_or("SourceGraphic").to_string();
            let dx = node
                .attribute("dx")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0);
            let dy = node
                .attribute("dy")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0);
            let result = node.attribute("result").map(str::to_string);
            Ok(Some(FilterPrimitive::Offset {
                in_,
                dx,
                dy,
                result,
            }))
        }
        "feBlend" => {
            let in_ = node.attribute("in").unwrap_or("SourceGraphic").to_string();
            let in2 = node
                .attribute("in2")
                .unwrap_or("BackgroundImage")
                .to_string();
            let mode = match node.attribute("mode") {
                Some("multiply") => BlendMode::Multiply,
                Some("screen") => BlendMode::Screen,
                Some("overlay") => BlendMode::Overlay,
                Some("darken") => BlendMode::Darken,
                Some("lighten") => BlendMode::Lighten,
                Some("color-dodge") => BlendMode::ColorDodge,
                Some("color-burn") => BlendMode::ColorBurn,
                Some("hard-light") => BlendMode::HardLight,
                Some("soft-light") => BlendMode::SoftLight,
                Some("difference") => BlendMode::Difference,
                Some("exclusion") => BlendMode::Exclusion,
                Some("hue") => BlendMode::Hue,
                Some("saturation") => BlendMode::Saturation,
                Some("color") => BlendMode::Color,
                Some("luminosity") => BlendMode::Luminosity,
                _ => BlendMode::Normal,
            };
            let result = node.attribute("result").map(str::to_string);
            Ok(Some(FilterPrimitive::Blend {
                in_,
                in2,
                mode,
                result,
            }))
        }
        _ => Ok(None),
    }
}

fn parse_pattern(node: Node) -> Result<Pattern> {
    let id = node
        .attribute("id")
        .map(ElementId::new)
        .unwrap_or_else(|| ElementId::generate("pattern"));
    let pattern_units = match node.attribute("patternUnits") {
        Some("objectBoundingBox") => PatternUnits::ObjectBoundingBox,
        _ => PatternUnits::UserSpaceOnUse,
    };
    let pattern_content_units = match node.attribute("patternContentUnits") {
        Some("objectBoundingBox") => PatternContentUnits::ObjectBoundingBox,
        _ => PatternContentUnits::UserSpaceOnUse,
    };
    let x = parse_length_attr(&node, "x", 0.0, 512.0)?;
    let y = parse_length_attr(&node, "y", 0.0, 512.0)?;
    let width = parse_length_attr(&node, "width", 512.0, 512.0)?;
    let height = parse_length_attr(&node, "height", 512.0, 512.0)?;
    let mut elements = Vec::new();
    for child in node.children() {
        if let Some(elem) = parse_element(child, &Defs::default(), 512.0, 512.0)? {
            elements.push(elem);
        }
    }
    Ok(Pattern {
        id,
        pattern_units,
        pattern_content_units,
        x,
        y,
        width,
        height,
        elements,
    })
}

fn parse_gradient_coord(attr: Option<&str>) -> Option<f32> {
    let value = attr?.trim();
    if let Some(percent) = value.strip_suffix('%') {
        percent.trim().parse::<f32>().ok().map(|v| v / 100.0)
    } else {
        value.parse::<f32>().ok()
    }
}

fn parse_gradient_stop(child: Node) -> Result<GradientStop> {
    let offset = match child.attribute("offset") {
        Some(value) => {
            let value = value.trim();
            if let Some(percent) = value.strip_suffix('%') {
                percent.trim().parse::<f32>().unwrap_or(0.0) / 100.0
            } else {
                value.parse::<f32>().unwrap_or(0.0)
            }
        }
        None => 0.0,
    };

    let mut stop_color = child.attribute("stop-color").unwrap_or("black").to_string();
    let mut stop_opacity = child
        .attribute("stop-opacity")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1.0);

    if let Some(style_attr) = child.attribute("style") {
        for declaration in style_attr.split(';') {
            let Some((property, value)) = declaration.split_once(':') else {
                continue;
            };
            let property = property.trim();
            let value = value.trim();
            match property {
                "stop-color" => stop_color = value.to_string(),
                "stop-opacity" => {
                    if let Ok(opacity) = value.parse() {
                        stop_opacity = opacity;
                    }
                }
                _ => {}
            }
        }
    }

    Ok(GradientStop {
        offset,
        color: parse_color(&stop_color)?,
        opacity: stop_opacity,
    })
}

fn parse_linear_gradient(node: Node) -> Result<LinearGradient> {
    let id = ElementId::new(
        node.attribute("id")
            .ok_or_else(|| ParseError::MissingAttribute("id".to_string()))?,
    );
    let x1 = parse_gradient_coord(node.attribute("x1")).unwrap_or(0.0);
    let y1 = parse_gradient_coord(node.attribute("y1")).unwrap_or(0.0);
    let x2 = parse_gradient_coord(node.attribute("x2")).unwrap_or(1.0);
    let y2 = parse_gradient_coord(node.attribute("y2")).unwrap_or(0.0);

    let mut stops = Vec::new();
    for child in node.children() {
        if child.is_element() && child.tag_name().name() == "stop" {
            stops.push(parse_gradient_stop(child)?);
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
        gradient_transform: parse_transform(node.attribute("gradientTransform"))?,
        gradient_units: parse_gradient_units(node.attribute("gradientUnits")),
    })
}

fn parse_radial_gradient(node: Node) -> Result<RadialGradient> {
    let id = ElementId::new(
        node.attribute("id")
            .ok_or_else(|| ParseError::MissingAttribute("id".to_string()))?,
    );
    let cx = parse_gradient_coord(node.attribute("cx")).unwrap_or(0.5);
    let cy = parse_gradient_coord(node.attribute("cy")).unwrap_or(0.5);
    let r = parse_gradient_coord(node.attribute("r")).unwrap_or(0.5);
    let fx = parse_gradient_coord(node.attribute("fx"));
    let fy = parse_gradient_coord(node.attribute("fy"));

    let mut stops = Vec::new();
    for child in node.children() {
        if child.is_element() && child.tag_name().name() == "stop" {
            stops.push(parse_gradient_stop(child)?);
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
        gradient_transform: parse_transform(node.attribute("gradientTransform"))?,
        gradient_units: parse_gradient_units(node.attribute("gradientUnits")),
    })
}

fn parse_spread_method(attr: Option<&str>) -> SpreadMethod {
    match attr.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("reflect") => SpreadMethod::Reflect,
        Some("repeat") => SpreadMethod::Repeat,
        _ => SpreadMethod::Pad,
    }
}

fn parse_gradient_units(attr: Option<&str>) -> GradientUnits {
    match attr.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("userspaceonuse") => GradientUnits::UserSpaceOnUse,
        _ => GradientUnits::ObjectBoundingBox,
    }
}

fn parse_transform(attr: Option<&str>) -> Result<Transform> {
    let Some(value) = attr else {
        return Ok(Transform::identity());
    };
    let value = value.trim();
    if value.is_empty() {
        return Ok(Transform::identity());
    }

    let mut chars = value.chars().peekable();
    let mut result = Transform::identity();

    loop {
        skip_svg_separators(&mut chars);
        match chars.peek() {
            None => break,
            Some(ch) if ch.is_ascii_alphabetic() => {}
            Some(ch) => {
                return Err(ParseError::InvalidAttribute(format!(
                    "Invalid transform '{value}' near '{ch}'"
                )));
            }
        }

        let mut name = String::new();
        while let Some(&ch) = chars.peek() {
            if ch.is_ascii_alphabetic() {
                name.push(chars.next().unwrap());
            } else {
                break;
            }
        }
        while matches!(chars.peek(), Some(ch) if ch.is_whitespace()) {
            chars.next();
        }
        if chars.next() != Some('(') {
            return Err(ParseError::InvalidAttribute(format!(
                "Invalid transform function '{name}' in '{value}'"
            )));
        }

        let mut arguments = String::new();
        let mut closed = false;
        for ch in chars.by_ref() {
            if ch == ')' {
                closed = true;
                break;
            }
            arguments.push(ch);
        }
        if !closed {
            return Err(ParseError::InvalidAttribute(format!(
                "Unterminated transform function '{name}' in '{value}'"
            )));
        }

        let numbers = parse_svg_number_list(&arguments)?;
        let matrix = transform_from_function(&name, &numbers).ok_or_else(|| {
            ParseError::InvalidAttribute(format!(
                "Invalid transform function '{name}({arguments})'"
            ))
        })?;
        result = result.multiply(&matrix);
    }

    Ok(result)
}

fn transform_from_function(name: &str, numbers: &[f32]) -> Option<Transform> {
    match (name, numbers) {
        ("matrix", [a, b, c, d, e, f]) => Some(Transform([*a, *b, *c, *d, *e, *f])),
        ("translate", [tx]) => Some(Transform::translate(*tx, 0.0)),
        ("translate", [tx, ty]) => Some(Transform::translate(*tx, *ty)),
        ("scale", [sx]) => Some(Transform::scale(*sx, *sx)),
        ("scale", [sx, sy]) => Some(Transform::scale(*sx, *sy)),
        ("rotate", [angle]) => Some(Transform::rotate(angle.to_radians())),
        ("rotate", [angle, cx, cy]) => Some(
            Transform::translate(*cx, *cy)
                .multiply(&Transform::rotate(angle.to_radians()))
                .multiply(&Transform::translate(-*cx, -*cy)),
        ),
        ("skewX", [angle]) => Some(Transform([
            1.0,
            0.0,
            angle.to_radians().tan(),
            1.0,
            0.0,
            0.0,
        ])),
        ("skewY", [angle]) => Some(Transform([
            1.0,
            angle.to_radians().tan(),
            0.0,
            1.0,
            0.0,
            0.0,
        ])),
        _ => None,
    }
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

fn parse_style(node: &Node, defs: &Defs) -> Result<Style> {
    let mut style = Style::default();

    const PRESENTATION_ATTRIBUTES: &[(&str, &str)] = &[
        ("fill", "fill"),
        ("stroke", "stroke"),
        ("stroke-width", "stroke-width"),
        ("stroke-linecap", "stroke-linecap"),
        ("stroke-linejoin", "stroke-linejoin"),
        ("stroke-dasharray", "stroke-dasharray"),
        ("stroke-dashoffset", "stroke-dashoffset"),
        ("opacity", "opacity"),
        ("fill-opacity", "fill-opacity"),
        ("stroke-opacity", "stroke-opacity"),
        ("transform", "transform"),
        ("clip-path", "clip-path"),
        ("mask", "mask"),
        ("filter", "filter"),
    ];

    // Presentation attributes have lower priority than inline styles.
    for (attribute, property) in PRESENTATION_ATTRIBUTES {
        if let Some(value) = node.attribute(*attribute) {
            apply_style_property(&mut style, property, value, defs)?;
        }
    }

    if let Some(style_attr) = node.attribute("style") {
        for declaration in style_attr.split(';') {
            if let Some((property, value)) = declaration.split_once(':') {
                apply_style_property(&mut style, property.trim(), value.trim(), defs)?;
            }
        }
    }

    Ok(style)
}

fn apply_style_property(style: &mut Style, prop: &str, val: &str, defs: &Defs) -> Result<()> {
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
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter_map(|v| v.trim().parse().ok())
                .collect()
        }
        "stroke-dashoffset" => style.stroke_dashoffset = val.parse().unwrap_or(0.0),
        "opacity" => style.opacity = val.parse().unwrap_or(1.0),
        "fill-opacity" => style.fill_opacity = val.parse().unwrap_or(1.0),
        "stroke-opacity" => style.stroke_opacity = val.parse().unwrap_or(1.0),
        "transform" => style.transform = parse_transform(Some(val))?,
        "clip-path" => style.clip_path = Some(val.to_string()),
        "mask" => style.mask = Some(val.to_string()),
        "filter" => style.filter = Some(val.to_string()),
        _ => {}
    }
    Ok(())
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

fn parse_element(
    node: Node,
    defs: &Defs,
    viewport_width: f32,
    viewport_height: f32,
) -> Result<Option<Element>> {
    if node.node_type() != NodeType::Element {
        return Ok(None);
    }

    let tag = node.tag_name().name();
    let id = match node.attribute("id") {
        Some(id) => ElementId::new(id),
        None => ElementId::generate(tag),
    };
    let style = parse_style(&node, defs)?;
    let diagonal = (viewport_width * viewport_width + viewport_height * viewport_height).sqrt()
        / std::f32::consts::SQRT_2;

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
            x: parse_length_attr(&node, "x", 0.0, viewport_width)?,
            y: parse_length_attr(&node, "y", 0.0, viewport_height)?,
            width: parse_length_attr(&node, "width", 0.0, viewport_width)?,
            height: parse_length_attr(&node, "height", 0.0, viewport_height)?,
            rx: parse_optional_length_attr(&node, "rx", viewport_width)?,
            ry: parse_optional_length_attr(&node, "ry", viewport_height)?,
            style,
        },
        "circle" => Element::Circle {
            id,
            cx: parse_length_attr(&node, "cx", 0.0, viewport_width)?,
            cy: parse_length_attr(&node, "cy", 0.0, viewport_height)?,
            r: parse_length_attr(&node, "r", 0.0, diagonal)?,
            style,
        },
        "ellipse" => Element::Ellipse {
            id,
            cx: parse_length_attr(&node, "cx", 0.0, viewport_width)?,
            cy: parse_length_attr(&node, "cy", 0.0, viewport_height)?,
            rx: parse_length_attr(&node, "rx", 0.0, viewport_width)?,
            ry: parse_length_attr(&node, "ry", 0.0, viewport_height)?,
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
            x1: parse_length_attr(&node, "x1", 0.0, viewport_width)?,
            y1: parse_length_attr(&node, "y1", 0.0, viewport_height)?,
            x2: parse_length_attr(&node, "x2", 0.0, viewport_width)?,
            y2: parse_length_attr(&node, "y2", 0.0, viewport_height)?,
            style,
        },
        "g" => {
            let mut children = Vec::new();
            for child in node.children() {
                if let Some(elem) = parse_element(child, defs, viewport_width, viewport_height)? {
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
            x: parse_length_attr(&node, "x", 0.0, viewport_width)?,
            y: parse_length_attr(&node, "y", 0.0, viewport_height)?,
            content: node.text().unwrap_or("").to_string(),
            style,
            font_family: node.attribute("font-family").map(str::to_string),
            font_size: parse_optional_length_attr(&node, "font-size", diagonal)?,
            font_weight: node.attribute("font-weight").map(str::to_string),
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
            dx: parse_optional_length_attr(&node, "dx", viewport_width)?,
            dy: parse_optional_length_attr(&node, "dy", viewport_height)?,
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
            start_offset: node.attribute("startOffset").and_then(|s| {
                let s = s.trim();
                if let Some(percent) = s.strip_suffix('%') {
                    percent.parse::<f32>().ok().map(|v| v / 100.0)
                } else {
                    s.parse::<f32>().ok()
                }
            }),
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
            x: parse_length_attr(&node, "x", 0.0, viewport_width)?,
            y: parse_length_attr(&node, "y", 0.0, viewport_height)?,
            width: parse_optional_length_attr(&node, "width", viewport_width)?,
            height: parse_optional_length_attr(&node, "height", viewport_height)?,
            style,
        },
        "image" => Element::Image {
            id,
            href: node
                .attribute("href")
                .or_else(|| node.attribute("xlink:href"))
                .unwrap_or("")
                .to_string(),
            x: parse_length_attr(&node, "x", 0.0, viewport_width)?,
            y: parse_length_attr(&node, "y", 0.0, viewport_height)?,
            width: parse_length_attr(&node, "width", 0.0, viewport_width)?,
            height: parse_length_attr(&node, "height", 0.0, viewport_height)?,
            style,
        },
        _ => return Ok(None),
    };

    Ok(Some(elem))
}

fn parse_points(s: &str) -> Vec<(f32, f32)> {
    let numbers = parse_svg_number_list(s).unwrap_or_default();
    numbers
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0], pair[1]))
        .collect()
}

// SMIL Animation parsing
fn parse_smil_animation(node: Node) -> Result<Option<Animation>> {
    let id = match node.attribute("id") {
        Some(id) => ElementId::new(id),
        None => ElementId::generate("anim"),
    };
    let target_raw = node
        .attribute("href")
        .or_else(|| node.attribute("xlink:href"))
        .unwrap_or("");
    let target = ElementId::new(target_raw.trim().trim_start_matches('#'));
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
        "offset-distance" => AnimatedAttribute::OffsetDistance,
        "offset-rotate" => AnimatedAttribute::OffsetRotate,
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
            values: if values_attr.trim().is_empty() {
                Vec::new()
            } else {
                values_attr
                    .split(';')
                    .map(|s| s.trim().to_string())
                    .collect()
            },
        }
    } else if let Some(keyframes) = node
        .attribute("keyframes")
        .or_else(|| node.attribute("data-qwen-keyframes"))
    {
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
    let easing = node
        .attribute("data-qwen-easing")
        .and_then(parse_easing)
        .unwrap_or(EasingFunction::Linear);
    let direction = parse_playback_direction(node.attribute("data-qwen-direction"));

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
            easing,
            direction,
        },
    }))
}

fn parse_playback_direction(value: Option<&str>) -> PlaybackDirection {
    match value {
        Some("reverse") => PlaybackDirection::Reverse,
        Some("alternate") => PlaybackDirection::Alternate,
        Some("alternate-reverse") => PlaybackDirection::AlternateReverse,
        _ => PlaybackDirection::Normal,
    }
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

fn parse_css_keyframes(node: Node) -> Result<Option<Vec<KeyframeRule>>> {
    let Some(css) = node.text() else {
        return Ok(None);
    };
    let mut rules = Vec::new();
    let mut remaining = css;

    while let Some(index) = remaining.find("@keyframes") {
        let after_name = &remaining[index + "@keyframes".len()..];
        let Some(open) = after_name.find('{') else {
            break;
        };
        let name = after_name[..open].trim().to_string();
        let body_start = open + 1;
        let Some(close) = find_matching_brace(&after_name[body_start..]) else {
            break;
        };
        let body = &after_name[body_start..body_start + close];
        let keyframes = parse_keyframe_blocks(body)?;
        if !name.is_empty() {
            rules.push(KeyframeRule { name, keyframes });
        }
        remaining = &after_name[body_start + close + 1..];
    }

    Ok(if rules.is_empty() { None } else { Some(rules) })
}

fn find_matching_brace(value: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (index, ch) in value.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                if depth == 0 {
                    return Some(index);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

fn parse_keyframe_blocks(body: &str) -> Result<Vec<Keyframe>> {
    let mut keyframes = Vec::new();
    let mut remaining = body;

    while let Some(open) = remaining.find('{') {
        let selector = remaining[..open].trim();
        let rest = &remaining[open + 1..];
        let Some(close) = find_matching_brace(rest) else {
            break;
        };
        let declarations = &rest[..close];
        let mut values = HashMap::new();
        let mut easing = None;
        for declaration in declarations.split(';') {
            let Some((property, value)) = declaration.split_once(':') else {
                continue;
            };
            let property = property.trim();
            let value = value.trim();
            if property.is_empty() || value.is_empty() {
                continue;
            }
            if property == "animation-timing-function" {
                easing = parse_easing(value);
            } else {
                values.insert(property.to_string(), value.to_string());
            }
        }
        for offset in parse_keyframe_offsets(selector) {
            keyframes.push(Keyframe {
                offset,
                values: values.clone(),
                easing: easing.clone(),
            });
        }
        remaining = &rest[close + 1..];
    }

    Ok(keyframes)
}

fn parse_keyframe_offsets(selector: &str) -> Vec<f32> {
    selector
        .split(',')
        .filter_map(|part| {
            let part = part.trim();
            match part {
                "from" => Some(0.0),
                "to" => Some(1.0),
                _ => part
                    .strip_suffix('%')
                    .and_then(|value| value.trim().parse::<f32>().ok())
                    .map(|value| value / 100.0),
            }
        })
        .collect()
}

fn parse_easing(value: &str) -> Option<EasingFunction> {
    let value = value.trim();
    match value {
        "linear" => Some(EasingFunction::Linear),
        "ease" => Some(EasingFunction::Ease),
        "ease-in" => Some(EasingFunction::EaseIn),
        "ease-out" => Some(EasingFunction::EaseOut),
        "ease-in-out" => Some(EasingFunction::EaseInOut),
        _ => {
            if let Some(inner) = value
                .strip_prefix("cubic-bezier(")
                .and_then(|v| v.strip_suffix(')'))
            {
                let numbers = parse_svg_number_list(inner).ok()?;
                if numbers.len() == 4 {
                    return Some(EasingFunction::CubicBezier(
                        numbers[0], numbers[1], numbers[2], numbers[3],
                    ));
                }
            }
            if let Some(inner) = value
                .strip_prefix("steps(")
                .and_then(|v| v.strip_suffix(')'))
            {
                let mut parts = inner.split(',');
                if let Some(count) = parts.next().and_then(|v| v.trim().parse::<u32>().ok()) {
                    let position = match parts.next().map(str::trim) {
                        Some("jump-start") => StepPosition::JumpStart,
                        Some("jump-end") => StepPosition::JumpEnd,
                        Some("jump-none") => StepPosition::JumpNone,
                        Some("jump-both") => StepPosition::JumpBoth,
                        Some("start") => StepPosition::Start,
                        _ => StepPosition::End,
                    };
                    return Some(EasingFunction::Steps(count, position));
                }
            }
            if value.is_empty() {
                None
            } else {
                Some(EasingFunction::Custom(value.to_string()))
            }
        }
    }
}

fn parse_text_element(node: Node, defs: &Defs) -> Result<Option<TextElement>> {
    if node.tag_name().name() != "text"
        || node.attribute("data-qwen-language-element") != Some("true")
    {
        return Ok(None);
    }

    let id = match node.attribute("id") {
        Some(id) => ElementId::new(id),
        None => ElementId::generate("text"),
    };
    let style = parse_style(&node, defs)?;
    let x = parse_length_attr(&node, "x", 0.0, 512.0)?;
    let y = parse_length_attr(&node, "y", 0.0, 512.0)?;
    let direction = match node.attribute("data-qwen-direction").unwrap_or("ltr") {
        "rtl" => TextDirection::Rtl,
        "ttb" => TextDirection::Ttb,
        "btt" => TextDirection::Btt,
        _ => TextDirection::Ltr,
    };
    let writing_mode = match node
        .attribute("data-qwen-writing-mode")
        .unwrap_or("horizontal-tb")
    {
        "vertical-rl" => WritingMode::VerticalRl,
        "vertical-lr" => WritingMode::VerticalLr,
        "sideways-rl" => WritingMode::SidewaysRl,
        "sideways-lr" => WritingMode::SidewaysLr,
        _ => WritingMode::HorizontalTb,
    };
    let text_align = match node.attribute("text-align").unwrap_or("left") {
        "center" => TextAlign::Center,
        "right" => TextAlign::Right,
        "justify" => TextAlign::Justify,
        "start" => TextAlign::Start,
        "end" => TextAlign::End,
        _ => TextAlign::Left,
    };
    let vertical_align = match node.attribute("vertical-align").unwrap_or("baseline") {
        "top" => VerticalAlign::Top,
        "middle" => VerticalAlign::Middle,
        "bottom" => VerticalAlign::Bottom,
        "text-top" => VerticalAlign::TextTop,
        "text-bottom" => VerticalAlign::TextBottom,
        _ => VerticalAlign::Baseline,
    };

    Ok(Some(TextElement {
        id,
        content: node.text().unwrap_or("").to_string(),
        language: node.attribute("data-qwen-language").map(str::to_string),
        direction,
        writing_mode,
        layout: TextLayout {
            x,
            y,
            width: parse_optional_length_attr(&node, "width", 512.0)?,
            height: parse_optional_length_attr(&node, "height", 512.0)?,
            line_height: node
                .attribute("data-qwen-line-height")
                .and_then(|value| value.parse().ok())
                .unwrap_or(1.2),
            letter_spacing: node
                .attribute("letter-spacing")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0.0),
            word_spacing: node
                .attribute("word-spacing")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0.0),
            text_align,
            vertical_align,
        },
        style,
    }))
}

fn parse_glyph_path(node: Node) -> Result<Option<GlyphPath>> {
    if node.tag_name().name() != "path" || node.attribute("data-qwen-glyph").is_none() {
        return Ok(None);
    }

    let id = match node.attribute("id") {
        Some(id) => ElementId::new(id),
        None => ElementId::generate("glyph"),
    };
    let char = node.attribute("data-qwen-char").unwrap_or("").to_string();
    let unicode = node
        .attribute("data-qwen-unicode")
        .and_then(|value| value.parse().ok())
        .or_else(|| char.chars().next().map(|ch| ch as u32))
        .unwrap_or(0);
    let ink_path = PathData::from_string(node.attribute("d").unwrap_or(""))?;
    let median_path = node
        .attribute("data-qwen-median-path")
        .filter(|value| !value.is_empty())
        .map(PathData::from_string)
        .transpose()?;
    let advance_width = node
        .attribute("data-qwen-advance-width")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0);
    let advance_height = node
        .attribute("data-qwen-advance-height")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0);
    let bounds = match node.attribute("data-qwen-bounds") {
        Some(value) => {
            let numbers = parse_svg_number_list(value)?;
            if numbers.len() == 4 {
                ViewBox {
                    x: numbers[0],
                    y: numbers[1],
                    width: numbers[2],
                    height: numbers[3],
                }
            } else {
                ViewBox::default()
            }
        }
        None => ViewBox::default(),
    };

    Ok(Some(GlyphPath {
        id,
        char,
        unicode,
        ink_path,
        median_path,
        advance_width,
        advance_height,
        bounds,
    }))
}

fn parse_font_face(node: Node) -> Result<Option<FontFace>> {
    if node.tag_name().name() != "font-face" {
        return Ok(None);
    }
    let id = match node.attribute("id") {
        Some(id) => ElementId::new(id),
        None => ElementId::generate("font"),
    };
    let family = node
        .attribute("font-family")
        .or_else(|| node.attribute("data-qwen-family"))
        .unwrap_or("sans-serif")
        .to_string();
    let weight = parse_font_weight(node.attribute("font-weight"));
    let style = match node.attribute("font-style").unwrap_or("normal") {
        "italic" => FontStyle::Italic,
        "oblique" => FontStyle::Oblique,
        _ => FontStyle::Normal,
    };
    let stretch = parse_font_stretch(node.attribute("font-stretch"));
    let src = parse_font_source(node.attribute("data-qwen-font-src"), &family);

    Ok(Some(FontFace {
        id,
        family,
        weight,
        style,
        stretch,
        src,
        unicode_range: node.attribute("unicode-range").map(str::to_string),
    }))
}

fn parse_font_weight(value: Option<&str>) -> FontWeight {
    match value.unwrap_or("normal").trim() {
        "thin" => FontWeight::Thin,
        "extra-light" => FontWeight::ExtraLight,
        "light" => FontWeight::Light,
        "medium" => FontWeight::Medium,
        "semi-bold" => FontWeight::SemiBold,
        "bold" => FontWeight::Bold,
        "extra-bold" => FontWeight::ExtraBold,
        "black" => FontWeight::Black,
        other => other
            .parse::<u16>()
            .map(FontWeight::Weight)
            .unwrap_or(FontWeight::Normal),
    }
}

fn parse_font_stretch(value: Option<&str>) -> FontStretch {
    match value.unwrap_or("normal") {
        "ultra-condensed" => FontStretch::UltraCondensed,
        "extra-condensed" => FontStretch::ExtraCondensed,
        "condensed" => FontStretch::Condensed,
        "semi-condensed" => FontStretch::SemiCondensed,
        "semi-expanded" => FontStretch::SemiExpanded,
        "expanded" => FontStretch::Expanded,
        "extra-expanded" => FontStretch::ExtraExpanded,
        "ultra-expanded" => FontStretch::UltraExpanded,
        _ => FontStretch::Normal,
    }
}

fn parse_font_source(value: Option<&str>, family: &str) -> FontSource {
    let Some(value) = value else {
        return FontSource::Local {
            name: family.to_string(),
        };
    };
    if let Some(name) = value.strip_prefix("local:") {
        FontSource::Local {
            name: name.to_string(),
        }
    } else if let Some(rest) = value.strip_prefix("url:") {
        let (url, format) = rest
            .split_once('|')
            .map(|(url, format)| {
                (
                    url.to_string(),
                    (!format.is_empty()).then(|| format.to_string()),
                )
            })
            .unwrap_or_else(|| (rest.to_string(), None));
        FontSource::Url { url, format }
    } else if let Some(rest) = value.strip_prefix("data:") {
        let mut parts = rest.splitn(2, ':');
        let format = parts.next().unwrap_or("truetype").to_string();
        let data = parts.next().map(decode_hex_bytes).unwrap_or_default();
        FontSource::Data { data, format }
    } else {
        FontSource::Local {
            name: value.to_string(),
        }
    }
}

fn decode_hex_bytes(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index + 1 < bytes.len() {
        if let (Some(high), Some(low)) = (hex_value(bytes[index]), hex_value(bytes[index + 1])) {
            decoded.push(high * 16 + low);
        }
        index += 2;
    }
    decoded
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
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

fn push_attr_escaped(elem: &mut BytesStart, key: &str, value: &str) {
    // `push_attribute` already escapes string values.
    elem.push_attribute((key, value));
}

fn write_text_content_element<W: std::io::Write>(
    writer: &mut Writer<W>,
    tag: &str,
    content: &str,
) -> quick_xml::Result<()> {
    writer.write_event(Event::Start(BytesStart::new(tag)))?;
    writer.write_event(Event::Text(BytesText::new(content)))?;
    writer.write_event(Event::End(BytesEnd::new(tag)))?;
    Ok(())
}

fn write_defs<W: std::io::Write>(writer: &mut Writer<W>, defs: &Defs) -> quick_xml::Result<()> {
    if defs.linear_gradients.is_empty()
        && defs.radial_gradients.is_empty()
        && defs.clip_paths.is_empty()
        && defs.masks.is_empty()
        && defs.filters.is_empty()
        && defs.patterns.is_empty()
    {
        return Ok(());
    }

    writer.write_event(Event::Start(BytesStart::new("defs")))?;
    for grad in defs.linear_gradients.values() {
        write_linear_gradient(writer, grad)?;
    }
    for grad in defs.radial_gradients.values() {
        write_radial_gradient(writer, grad)?;
    }
    for clip in defs.clip_paths.values() {
        write_clip_path(writer, clip)?;
    }
    for mask in defs.masks.values() {
        write_mask(writer, mask)?;
    }
    for filter in defs.filters.values() {
        write_filter(writer, filter)?;
    }
    for pattern in defs.patterns.values() {
        write_pattern(writer, pattern)?;
    }
    writer.write_event(Event::End(BytesEnd::new("defs")))?;
    Ok(())
}

fn write_svg_root_start<W: std::io::Write>(
    writer: &mut Writer<W>,
    img: &CodeImage,
    marker: &str,
    extra_attrs: &[(&str, String)],
    title: Option<&str>,
    description: Option<&str>,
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
    if let Some(creator) = &img.metadata.creator {
        push_attr_escaped(&mut svg_elem, "data-qwen-creator", creator);
    }
    if let Some(created) = &img.metadata.created {
        push_attr_escaped(&mut svg_elem, "data-qwen-created", created);
    }
    if let Some(modified) = &img.metadata.modified {
        push_attr_escaped(&mut svg_elem, "data-qwen-modified", modified);
    }
    for (key, value) in extra_attrs {
        push_attr_escaped(&mut svg_elem, key, value);
    }
    writer.write_event(Event::Start(svg_elem))?;

    if let Some(title) = title {
        write_text_content_element(writer, "title", title)?;
    }
    if let Some(description) = description {
        write_text_content_element(writer, "desc", description)?;
    }

    write_defs(writer, &img.defs)?;

    for layer in &img.layers {
        write_layer(writer, layer)?;
    }

    Ok(())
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
    write_svg_root_start(
        writer,
        img,
        marker,
        &[],
        img.metadata.title.as_deref(),
        img.metadata.description.as_deref(),
    )?;
    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}

fn write_layer<W: std::io::Write>(writer: &mut Writer<W>, layer: &Layer) -> quick_xml::Result<()> {
    let mut g = BytesStart::new("g");
    g.push_attribute(("id", layer.id.0.as_str()));
    g.push_attribute(("data-qwen-layer", "true"));
    push_attr_escaped(&mut g, "data-qwen-layer-name", &layer.name);
    if layer.locked {
        g.push_attribute(("data-qwen-layer-locked", "true"));
    }
    if layer.opacity != 1.0 {
        g.push_attribute(("opacity", layer.opacity.to_string().as_str()));
    }
    if !layer.visible {
        g.push_attribute(("display", "none"));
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
    if let Some(mask) = &style.mask {
        elem.push_attribute(("mask", mask.as_str()));
    }
    if let Some(filter) = &style.filter {
        elem.push_attribute(("filter", filter.as_str()));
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
    lg.push_attribute(("gradientUnits", gradient_units_attr(grad.gradient_units)));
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
    rg.push_attribute(("gradientUnits", gradient_units_attr(grad.gradient_units)));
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

fn gradient_units_attr(units: GradientUnits) -> &'static str {
    match units {
        GradientUnits::ObjectBoundingBox => "objectBoundingBox",
        GradientUnits::UserSpaceOnUse => "userSpaceOnUse",
    }
}

fn clip_path_units_attr(units: ClipPathUnits) -> &'static str {
    match units {
        ClipPathUnits::UserSpaceOnUse => "userSpaceOnUse",
        ClipPathUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

fn mask_units_attr(units: MaskUnits) -> &'static str {
    match units {
        MaskUnits::UserSpaceOnUse => "userSpaceOnUse",
        MaskUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

fn mask_content_units_attr(units: MaskContentUnits) -> &'static str {
    match units {
        MaskContentUnits::UserSpaceOnUse => "userSpaceOnUse",
        MaskContentUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

fn filter_units_attr(units: FilterUnits) -> &'static str {
    match units {
        FilterUnits::UserSpaceOnUse => "userSpaceOnUse",
        FilterUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

fn filter_primitive_units_attr(units: FilterPrimitiveUnits) -> &'static str {
    match units {
        FilterPrimitiveUnits::UserSpaceOnUse => "userSpaceOnUse",
        FilterPrimitiveUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

fn pattern_units_attr(units: PatternUnits) -> &'static str {
    match units {
        PatternUnits::UserSpaceOnUse => "userSpaceOnUse",
        PatternUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

fn pattern_content_units_attr(units: PatternContentUnits) -> &'static str {
    match units {
        PatternContentUnits::UserSpaceOnUse => "userSpaceOnUse",
        PatternContentUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

fn blend_mode_attr(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal => "normal",
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::HardLight => "hard-light",
        BlendMode::SoftLight => "soft-light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
    }
}

fn write_clip_path<W: std::io::Write>(
    writer: &mut Writer<W>,
    clip: &ClipPath,
) -> quick_xml::Result<()> {
    let mut cp = BytesStart::new("clipPath");
    cp.push_attribute(("id", clip.id.0.as_str()));
    cp.push_attribute(("clipPathUnits", clip_path_units_attr(clip.clip_path_units)));
    writer.write_event(Event::Start(cp))?;
    for elem in &clip.elements {
        write_element(writer, elem)?;
    }
    writer.write_event(Event::End(BytesEnd::new("clipPath")))?;
    Ok(())
}

fn write_mask<W: std::io::Write>(writer: &mut Writer<W>, mask: &Mask) -> quick_xml::Result<()> {
    let mut m = BytesStart::new("mask");
    m.push_attribute(("id", mask.id.0.as_str()));
    m.push_attribute(("maskUnits", mask_units_attr(mask.mask_units)));
    m.push_attribute((
        "maskContentUnits",
        mask_content_units_attr(mask.mask_content_units),
    ));
    m.push_attribute(("x", mask.x.to_string().as_str()));
    m.push_attribute(("y", mask.y.to_string().as_str()));
    m.push_attribute(("width", mask.width.to_string().as_str()));
    m.push_attribute(("height", mask.height.to_string().as_str()));
    writer.write_event(Event::Start(m))?;
    for elem in &mask.elements {
        write_element(writer, elem)?;
    }
    writer.write_event(Event::End(BytesEnd::new("mask")))?;
    Ok(())
}

fn write_filter<W: std::io::Write>(
    writer: &mut Writer<W>,
    filter: &Filter,
) -> quick_xml::Result<()> {
    let mut f = BytesStart::new("filter");
    f.push_attribute(("id", filter.id.0.as_str()));
    f.push_attribute(("filterUnits", filter_units_attr(filter.filter_units)));
    f.push_attribute((
        "primitiveUnits",
        filter_primitive_units_attr(filter.primitive_units),
    ));
    f.push_attribute(("x", filter.x.to_string().as_str()));
    f.push_attribute(("y", filter.y.to_string().as_str()));
    f.push_attribute(("width", filter.width.to_string().as_str()));
    f.push_attribute(("height", filter.height.to_string().as_str()));
    writer.write_event(Event::Start(f))?;
    for primitive in &filter.primitives {
        write_filter_primitive(writer, primitive)?;
    }
    writer.write_event(Event::End(BytesEnd::new("filter")))?;
    Ok(())
}

fn write_filter_primitive<W: std::io::Write>(
    writer: &mut Writer<W>,
    primitive: &FilterPrimitive,
) -> quick_xml::Result<()> {
    match primitive {
        FilterPrimitive::GaussianBlur {
            in_,
            std_deviation,
            result,
        } => {
            let mut fe = BytesStart::new("feGaussianBlur");
            fe.push_attribute(("in", in_.as_str()));
            fe.push_attribute(("stdDeviation", std_deviation.to_string().as_str()));
            if let Some(result) = result {
                fe.push_attribute(("result", result.as_str()));
            }
            writer.write_event(Event::Empty(fe))?;
        }
        FilterPrimitive::Offset {
            in_,
            dx,
            dy,
            result,
        } => {
            let mut fe = BytesStart::new("feOffset");
            fe.push_attribute(("in", in_.as_str()));
            fe.push_attribute(("dx", dx.to_string().as_str()));
            fe.push_attribute(("dy", dy.to_string().as_str()));
            if let Some(result) = result {
                fe.push_attribute(("result", result.as_str()));
            }
            writer.write_event(Event::Empty(fe))?;
        }
        FilterPrimitive::Blend {
            in_,
            in2,
            mode,
            result,
        } => {
            let mut fe = BytesStart::new("feBlend");
            fe.push_attribute(("in", in_.as_str()));
            fe.push_attribute(("in2", in2.as_str()));
            fe.push_attribute(("mode", blend_mode_attr(*mode)));
            if let Some(result) = result {
                fe.push_attribute(("result", result.as_str()));
            }
            writer.write_event(Event::Empty(fe))?;
        }
    }
    Ok(())
}

fn write_pattern<W: std::io::Write>(
    writer: &mut Writer<W>,
    pattern: &Pattern,
) -> quick_xml::Result<()> {
    let mut p = BytesStart::new("pattern");
    p.push_attribute(("id", pattern.id.0.as_str()));
    p.push_attribute(("patternUnits", pattern_units_attr(pattern.pattern_units)));
    p.push_attribute((
        "patternContentUnits",
        pattern_content_units_attr(pattern.pattern_content_units),
    ));
    p.push_attribute(("x", pattern.x.to_string().as_str()));
    p.push_attribute(("y", pattern.y.to_string().as_str()));
    p.push_attribute(("width", pattern.width.to_string().as_str()));
    p.push_attribute(("height", pattern.height.to_string().as_str()));
    writer.write_event(Event::Start(p))?;
    for elem in &pattern.elements {
        write_element(writer, elem)?;
    }
    writer.write_event(Event::End(BytesEnd::new("pattern")))?;
    Ok(())
}

fn animated_attribute_name(attribute: &AnimatedAttribute) -> String {
    let name = match attribute {
        AnimatedAttribute::Transform => "transform",
        AnimatedAttribute::Opacity => "opacity",
        AnimatedAttribute::Fill => "fill",
        AnimatedAttribute::Stroke => "stroke",
        AnimatedAttribute::StrokeWidth => "stroke-width",
        AnimatedAttribute::X => "x",
        AnimatedAttribute::Y => "y",
        AnimatedAttribute::Width => "width",
        AnimatedAttribute::Height => "height",
        AnimatedAttribute::Rx => "rx",
        AnimatedAttribute::Ry => "ry",
        AnimatedAttribute::Cx => "cx",
        AnimatedAttribute::Cy => "cy",
        AnimatedAttribute::R => "r",
        AnimatedAttribute::Points => "points",
        AnimatedAttribute::D => "d",
        AnimatedAttribute::OffsetDistance => "offset-distance",
        AnimatedAttribute::OffsetRotate => "offset-rotate",
        AnimatedAttribute::Custom(name) => return name.clone(),
    };
    name.to_string()
}

fn fill_mode_name(fill: FillMode) -> &'static str {
    match fill {
        FillMode::None => "none",
        FillMode::Forwards => "forwards",
        FillMode::Backwards => "backwards",
        FillMode::Both => "both",
        FillMode::Remove => "remove",
    }
}

fn step_position_name(position: StepPosition) -> &'static str {
    match position {
        StepPosition::JumpStart => "jump-start",
        StepPosition::JumpEnd => "jump-end",
        StepPosition::JumpNone => "jump-none",
        StepPosition::JumpBoth => "jump-both",
        StepPosition::Start => "start",
        StepPosition::End => "end",
    }
}

fn easing_to_string(easing: &EasingFunction) -> String {
    match easing {
        EasingFunction::Linear => "linear".to_string(),
        EasingFunction::Ease => "ease".to_string(),
        EasingFunction::EaseIn => "ease-in".to_string(),
        EasingFunction::EaseOut => "ease-out".to_string(),
        EasingFunction::EaseInOut => "ease-in-out".to_string(),
        EasingFunction::CubicBezier(a, b, c, d) => {
            format!("cubic-bezier({a}, {b}, {c}, {d})")
        }
        EasingFunction::Steps(count, position) => {
            format!("steps({}, {})", count, step_position_name(*position))
        }
        EasingFunction::Custom(value) => value.clone(),
    }
}

fn playback_direction_name(direction: PlaybackDirection) -> &'static str {
    match direction {
        PlaybackDirection::Normal => "normal",
        PlaybackDirection::Reverse => "reverse",
        PlaybackDirection::Alternate => "alternate",
        PlaybackDirection::AlternateReverse => "alternate-reverse",
    }
}

fn write_animation<W: std::io::Write>(
    writer: &mut Writer<W>,
    animation: &Animation,
) -> quick_xml::Result<()> {
    let mut elem = BytesStart::new("animate");
    elem.push_attribute(("id", animation.id.0.as_str()));
    let target = if animation.target.0.starts_with('#') {
        animation.target.0.clone()
    } else {
        format!("#{}", animation.target.0)
    };
    push_attr_escaped(&mut elem, "href", &target);
    push_attr_escaped(
        &mut elem,
        "attributeName",
        &animated_attribute_name(&animation.attribute),
    );

    match &animation.values {
        AnimationValues::FromTo { from, to } => {
            push_attr_escaped(&mut elem, "from", from);
            push_attr_escaped(&mut elem, "to", to);
        }
        AnimationValues::Values { values } => {
            if !values.is_empty() {
                push_attr_escaped(&mut elem, "values", &values.join(";"));
            }
        }
        AnimationValues::Keyframes { keyframes_ref } => {
            push_attr_escaped(&mut elem, "keyframes", keyframes_ref);
        }
    }

    elem.push_attribute(("begin", format!("{}s", animation.timing.begin).as_str()));
    elem.push_attribute(("dur", format!("{}s", animation.timing.dur).as_str()));
    if let Some(end) = animation.timing.end {
        elem.push_attribute(("end", format!("{end}s").as_str()));
    }
    match animation.timing.repeat_count {
        RepeatCount::Count(count) => {
            elem.push_attribute(("repeatCount", count.to_string().as_str()));
        }
        RepeatCount::Indefinite => {
            elem.push_attribute(("repeatCount", "indefinite"));
        }
    }
    elem.push_attribute(("fill", fill_mode_name(animation.timing.fill)));
    push_attr_escaped(
        &mut elem,
        "data-qwen-easing",
        &easing_to_string(&animation.timing.easing),
    );
    elem.push_attribute((
        "data-qwen-direction",
        playback_direction_name(animation.timing.direction),
    ));

    writer.write_event(Event::Empty(elem))?;
    Ok(())
}

fn write_keyframes<W: std::io::Write>(
    writer: &mut Writer<W>,
    rules: &[KeyframeRule],
) -> quick_xml::Result<()> {
    if rules.is_empty() {
        return Ok(());
    }

    let mut css = String::new();
    for rule in rules {
        css.push_str("@keyframes ");
        css.push_str(&rule.name);
        css.push_str(" {\n");
        for keyframe in &rule.keyframes {
            let percentage = keyframe.offset * 100.0;
            let offset = if (percentage - percentage.round()).abs() < 0.001 {
                format!("{}%", percentage.round() as i64)
            } else {
                format!("{percentage}%")
            };
            css.push_str(&format!("  {offset} {{\n"));
            let mut properties: Vec<_> = keyframe.values.iter().collect();
            properties.sort_by(|left, right| left.0.cmp(right.0));
            for (property, value) in properties {
                css.push_str(&format!("    {property}: {value};\n"));
            }
            if let Some(easing) = &keyframe.easing {
                css.push_str(&format!(
                    "    animation-timing-function: {};\n",
                    easing_to_string(easing)
                ));
            }
            css.push_str("  }\n");
        }
        css.push_str("}\n");
    }

    write_text_content_element(writer, "style", &css)?;
    Ok(())
}

fn write_code_video<W: std::io::Write>(
    writer: &mut Writer<W>,
    vid: &CodeVideo,
) -> quick_xml::Result<()> {
    let extra_attrs = vec![
        ("data-qwen-fps", vid.timeline.fps.to_string()),
        ("data-qwen-duration", vid.timeline.duration.to_string()),
        (
            "data-qwen-current-time",
            vid.timeline.current_time.to_string(),
        ),
        ("data-qwen-loop-video", vid.metadata.loop_video.to_string()),
        ("data-qwen-autoplay", vid.metadata.autoplay.to_string()),
    ];
    let title = vid
        .metadata
        .title
        .as_deref()
        .or(vid.base_image.metadata.title.as_deref());
    let description = vid.metadata.description.as_deref().or(vid
        .base_image
        .metadata
        .description
        .as_deref());

    write_svg_root_start(
        writer,
        &vid.base_image,
        "data-qwen-code-video",
        &extra_attrs,
        title,
        description,
    )?;
    for animation in &vid.animations {
        write_animation(writer, animation)?;
    }
    write_keyframes(writer, &vid.keyframes)?;
    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}

fn text_direction_name(direction: TextDirection) -> &'static str {
    match direction {
        TextDirection::Ltr => "ltr",
        TextDirection::Rtl => "rtl",
        TextDirection::Ttb => "ttb",
        TextDirection::Btt => "btt",
    }
}

fn writing_mode_name(mode: WritingMode) -> &'static str {
    match mode {
        WritingMode::HorizontalTb => "horizontal-tb",
        WritingMode::VerticalRl => "vertical-rl",
        WritingMode::VerticalLr => "vertical-lr",
        WritingMode::SidewaysRl => "sideways-rl",
        WritingMode::SidewaysLr => "sideways-lr",
    }
}

fn text_align_name(align: TextAlign) -> &'static str {
    match align {
        TextAlign::Left => "left",
        TextAlign::Center => "center",
        TextAlign::Right => "right",
        TextAlign::Justify => "justify",
        TextAlign::Start => "start",
        TextAlign::End => "end",
    }
}

fn vertical_align_name(align: VerticalAlign) -> &'static str {
    match align {
        VerticalAlign::Top => "top",
        VerticalAlign::Middle => "middle",
        VerticalAlign::Bottom => "bottom",
        VerticalAlign::Baseline => "baseline",
        VerticalAlign::TextTop => "text-top",
        VerticalAlign::TextBottom => "text-bottom",
    }
}

fn write_language_text_element<W: std::io::Write>(
    writer: &mut Writer<W>,
    element: &TextElement,
) -> quick_xml::Result<()> {
    let mut text = BytesStart::new("text");
    text.push_attribute(("id", element.id.0.as_str()));
    text.push_attribute(("data-qwen-language-element", "true"));
    if let Some(language) = &element.language {
        push_attr_escaped(&mut text, "data-qwen-language", language);
    }
    text.push_attribute((
        "data-qwen-direction",
        text_direction_name(element.direction),
    ));
    text.push_attribute((
        "data-qwen-writing-mode",
        writing_mode_name(element.writing_mode),
    ));
    text.push_attribute(("x", element.layout.x.to_string().as_str()));
    text.push_attribute(("y", element.layout.y.to_string().as_str()));
    if let Some(width) = element.layout.width {
        text.push_attribute(("width", width.to_string().as_str()));
    }
    if let Some(height) = element.layout.height {
        text.push_attribute(("height", height.to_string().as_str()));
    }
    text.push_attribute((
        "data-qwen-line-height",
        element.layout.line_height.to_string().as_str(),
    ));
    text.push_attribute((
        "letter-spacing",
        element.layout.letter_spacing.to_string().as_str(),
    ));
    text.push_attribute((
        "word-spacing",
        element.layout.word_spacing.to_string().as_str(),
    ));
    text.push_attribute(("text-align", text_align_name(element.layout.text_align)));
    text.push_attribute((
        "vertical-align",
        vertical_align_name(element.layout.vertical_align),
    ));
    write_style_attributes(writer, &mut text, &element.style)?;
    writer.write_event(Event::Start(text))?;
    writer.write_event(Event::Text(BytesText::new(&element.content)))?;
    writer.write_event(Event::End(BytesEnd::new("text")))?;
    Ok(())
}

fn write_glyph_path<W: std::io::Write>(
    writer: &mut Writer<W>,
    glyph: &GlyphPath,
) -> quick_xml::Result<()> {
    let mut path = BytesStart::new("path");
    path.push_attribute(("id", glyph.id.0.as_str()));
    path.push_attribute(("data-qwen-glyph", "true"));
    push_attr_escaped(&mut path, "data-qwen-char", &glyph.char);
    path.push_attribute(("data-qwen-unicode", glyph.unicode.to_string().as_str()));
    path.push_attribute(("d", path_data_to_string(&glyph.ink_path).as_str()));
    if let Some(median) = &glyph.median_path {
        path.push_attribute((
            "data-qwen-median-path",
            path_data_to_string(median).as_str(),
        ));
    }
    path.push_attribute((
        "data-qwen-advance-width",
        glyph.advance_width.to_string().as_str(),
    ));
    path.push_attribute((
        "data-qwen-advance-height",
        glyph.advance_height.to_string().as_str(),
    ));
    path.push_attribute((
        "data-qwen-bounds",
        format!(
            "{} {} {} {}",
            glyph.bounds.x, glyph.bounds.y, glyph.bounds.width, glyph.bounds.height
        )
        .as_str(),
    ));
    writer.write_event(Event::Empty(path))?;
    Ok(())
}

fn font_weight_name(weight: FontWeight) -> String {
    match weight {
        FontWeight::Thin => "thin".to_string(),
        FontWeight::ExtraLight => "extra-light".to_string(),
        FontWeight::Light => "light".to_string(),
        FontWeight::Normal => "normal".to_string(),
        FontWeight::Medium => "medium".to_string(),
        FontWeight::SemiBold => "semi-bold".to_string(),
        FontWeight::Bold => "bold".to_string(),
        FontWeight::ExtraBold => "extra-bold".to_string(),
        FontWeight::Black => "black".to_string(),
        FontWeight::Weight(value) => value.to_string(),
    }
}

fn font_style_name(style: FontStyle) -> &'static str {
    match style {
        FontStyle::Normal => "normal",
        FontStyle::Italic => "italic",
        FontStyle::Oblique => "oblique",
    }
}

fn font_stretch_name(stretch: FontStretch) -> &'static str {
    match stretch {
        FontStretch::UltraCondensed => "ultra-condensed",
        FontStretch::ExtraCondensed => "extra-condensed",
        FontStretch::Condensed => "condensed",
        FontStretch::SemiCondensed => "semi-condensed",
        FontStretch::Normal => "normal",
        FontStretch::SemiExpanded => "semi-expanded",
        FontStretch::Expanded => "expanded",
        FontStretch::ExtraExpanded => "extra-expanded",
        FontStretch::UltraExpanded => "ultra-expanded",
    }
}

fn font_source_to_attr(source: &FontSource) -> String {
    match source {
        FontSource::Local { name } => format!("local:{name}"),
        FontSource::Url { url, format } => match format {
            Some(format) => format!("url:{url}|{format}"),
            None => format!("url:{url}"),
        },
        FontSource::Data { data, format } => {
            let hex = data
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            format!("data:{format}:{hex}")
        }
    }
}

fn write_font_face<W: std::io::Write>(
    writer: &mut Writer<W>,
    font: &FontFace,
) -> quick_xml::Result<()> {
    let mut face = BytesStart::new("font-face");
    face.push_attribute(("id", font.id.0.as_str()));
    push_attr_escaped(&mut face, "font-family", &font.family);
    face.push_attribute(("font-weight", font_weight_name(font.weight).as_str()));
    face.push_attribute(("font-style", font_style_name(font.style)));
    face.push_attribute(("font-stretch", font_stretch_name(font.stretch)));
    if let Some(range) = &font.unicode_range {
        push_attr_escaped(&mut face, "unicode-range", range);
    }
    push_attr_escaped(
        &mut face,
        "data-qwen-font-src",
        &font_source_to_attr(&font.src),
    );
    writer.write_event(Event::Empty(face))?;
    Ok(())
}

fn write_code_language<W: std::io::Write>(
    writer: &mut Writer<W>,
    lang: &CodeLanguage,
) -> quick_xml::Result<()> {
    let mut extra_attrs = Vec::new();
    if let Some(primary) = &lang.metadata.primary_language {
        extra_attrs.push(("data-qwen-primary-language", primary.clone()));
    }
    if !lang.metadata.languages.is_empty() {
        extra_attrs.push(("data-qwen-languages", lang.metadata.languages.join(", ")));
    }
    extra_attrs.push((
        "data-qwen-has-calligraphy",
        lang.metadata.has_calligraphy.to_string(),
    ));
    let title = lang
        .metadata
        .title
        .as_deref()
        .or(lang.base_image.metadata.title.as_deref());
    let description = lang.metadata.description.as_deref().or(lang
        .base_image
        .metadata
        .description
        .as_deref());

    write_svg_root_start(
        writer,
        &lang.base_image,
        "data-qwen-code-language",
        &extra_attrs,
        title,
        description,
    )?;
    for element in &lang.text_elements {
        write_language_text_element(writer, element)?;
    }
    for glyph in &lang.glyph_paths {
        write_glyph_path(writer, glyph)?;
    }
    for font in &lang.font_faces {
        write_font_face(writer, font)?;
    }
    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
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
    if let Some(artist) = &audio.metadata.artist {
        push_attr_escaped(&mut svg, "data-qwen-artist", artist);
    }
    if let Some(duration) = audio.metadata.duration {
        svg.push_attribute(("data-qwen-duration", duration.to_string().as_str()));
    }
    if audio.metadata.channels != 0 {
        svg.push_attribute((
            "data-qwen-channels",
            audio.metadata.channels.to_string().as_str(),
        ));
    }
    if audio.metadata.bit_depth != 0 {
        svg.push_attribute((
            "data-qwen-bit-depth",
            audio.metadata.bit_depth.to_string().as_str(),
        ));
    }
    writer.write_event(Event::Start(svg))?;

    if let Some(title) = &audio.metadata.title {
        write_text_content_element(writer, "title", title)?;
    }
    if let Some(description) = &audio.metadata.description {
        write_text_content_element(writer, "desc", description)?;
    }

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

struct PathScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathScanner<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    fn skip_separators(&mut self) {
        while let Some(byte) = self.peek() {
            if byte.is_ascii_whitespace() || byte == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn next_command(&mut self) -> Result<Option<u8>> {
        self.skip_separators();
        let Some(byte) = self.peek() else {
            return Ok(None);
        };
        if byte.is_ascii_alphabetic() {
            self.pos += 1;
            Ok(Some(byte))
        } else {
            Err(ParseError::Parse(format!(
                "Unexpected character '{}' in path data",
                byte as char
            )))
        }
    }

    fn at_command_or_end(&mut self) -> bool {
        self.skip_separators();
        match self.peek() {
            None => true,
            Some(byte) => byte.is_ascii_alphabetic(),
        }
    }

    fn parse_number(&mut self) -> Result<f32> {
        self.skip_separators();
        let start = self.pos;

        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.pos += 1;
        }

        let mut mantissa_digits = 0usize;
        while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
            self.pos += 1;
            mantissa_digits += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
                self.pos += 1;
                mantissa_digits += 1;
            }
        }

        if mantissa_digits == 0 {
            return Err(ParseError::Parse("Invalid number in path data".to_string()));
        }

        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let mut exponent_digits = 0usize;
            while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
                self.pos += 1;
                exponent_digits += 1;
            }
            if exponent_digits == 0 {
                return Err(ParseError::Parse(
                    "Invalid exponent in path data".to_string(),
                ));
            }
        }

        let token = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| ParseError::Parse("Invalid number in path data".to_string()))?;
        token
            .parse::<f32>()
            .map_err(|_| ParseError::Parse("Invalid number in path data".to_string()))
    }

    fn parse_flag(&mut self) -> Result<bool> {
        self.skip_separators();
        match self.bump() {
            Some(b'0') => Ok(false),
            Some(b'1') => Ok(true),
            Some(other) => Err(ParseError::Parse(format!(
                "Invalid arc flag '{}' in path data",
                other as char
            ))),
            None => Err(ParseError::Parse(
                "Missing arc flag in path data".to_string(),
            )),
        }
    }
}

fn missing_parameters(command: u8) -> ParseError {
    ParseError::Parse(format!(
        "Command '{}' is missing parameters",
        command as char
    ))
}

pub fn parse_path_data(s: &str) -> Result<PathData> {
    let mut commands = Vec::new();
    let mut scanner = PathScanner::new(s);

    while let Some(command) = scanner.next_command()? {
        let relative = command.is_ascii_lowercase();
        let upper = command.to_ascii_uppercase();

        match upper {
            b'M' => {
                let mut first = true;
                while !scanner.at_command_or_end() {
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    if first {
                        commands.push(PathCommand::Move { x, y, relative });
                        first = false;
                    } else {
                        commands.push(PathCommand::Line { x, y, relative });
                    }
                }
                if first {
                    return Err(missing_parameters(upper));
                }
            }
            b'L' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::Line { x, y, relative });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'H' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x = scanner.parse_number()?;
                    commands.push(PathCommand::Horizontal { x, relative });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'V' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::Vertical { y, relative });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'C' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x1 = scanner.parse_number()?;
                    let y1 = scanner.parse_number()?;
                    let x2 = scanner.parse_number()?;
                    let y2 = scanner.parse_number()?;
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::Curve {
                        x1,
                        y1,
                        x2,
                        y2,
                        x,
                        y,
                        relative,
                    });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'S' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x2 = scanner.parse_number()?;
                    let y2 = scanner.parse_number()?;
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::SmoothCurve {
                        x2,
                        y2,
                        x,
                        y,
                        relative,
                    });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'Q' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x1 = scanner.parse_number()?;
                    let y1 = scanner.parse_number()?;
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::Quadratic {
                        x1,
                        y1,
                        x,
                        y,
                        relative,
                    });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'T' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::SmoothQuadratic { x, y, relative });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'A' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let rx = scanner.parse_number()?;
                    let ry = scanner.parse_number()?;
                    let x_axis_rotation = scanner.parse_number()?;
                    let large_arc = scanner.parse_flag()?;
                    let sweep = scanner.parse_flag()?;
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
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
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'Z' => commands.push(PathCommand::Close),
            _ => {
                return Err(ParseError::Parse(format!(
                    "Unknown path command: {}",
                    upper as char
                )));
            }
        }
    }

    Ok(PathData {
        commands,
        raw: Some(s.to_string()),
    })
}

pub fn path_data_to_string(data: &PathData) -> String {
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
