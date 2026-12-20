//! SVG parsing: `QwenSvgDocument` from SVG text.
//!
//! Entry point `parse_qwen_svg` plus per-modality document parsers.

use crate::types::*;
use roxmltree::{Document, Node};
use thiserror::Error;

mod audio;
mod defs;
mod elements;
mod lengths;
mod paths;
mod style;
mod text;
mod transform;

use self::audio::{parse_band_window, parse_cosine_window, parse_optional_f32};
use self::defs::parse_defs;
use self::elements::{parse_css_keyframes, parse_element, parse_smil_animation};
use self::lengths::{parse_length_with_reference, parse_view_box};
pub use self::paths::{parse_path_data, path_data_to_string};
pub(crate) use self::style::parse_color;
pub(crate) use self::transform::parse_transform;

use self::text::{parse_font_face, parse_glyph_path, parse_text_element};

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
pub(crate) fn parse_code_image(root: Node) -> Result<QwenSvgDocument> {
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

pub(crate) fn parse_layer(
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

pub(crate) fn style_property<'a>(node: &'a Node, property: &str) -> Option<&'a str> {
    let style = node.attribute("style")?;
    style.split(';').find_map(|declaration| {
        let (name, value) = declaration.split_once(':')?;
        (name.trim() == property).then(|| value.trim())
    })
}

/// Parse CodeVideo from SVG
pub(crate) fn parse_code_video(root: Node) -> Result<QwenSvgDocument> {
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
pub(crate) fn parse_code_language(root: Node) -> Result<QwenSvgDocument> {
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
pub(crate) fn parse_code_audio(root: Node) -> Result<QwenSvgDocument> {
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

    collect_audio_children(root, 0.0, &mut audio)?;

    Ok(QwenSvgDocument::Audio(audio))
}

fn collect_audio_children(node: Node, base_gain_db: f32, audio: &mut CodeAudio) -> Result<()> {
    for child in node.children() {
        if !child.is_element() {
            continue;
        }
        match child.tag_name().name() {
            "title" => audio.metadata.title = child.text().map(str::to_string),
            "desc" => audio.metadata.description = child.text().map(str::to_string),
            "audio" => {
                if let Some(rate) = child.attribute("rate").and_then(|s| s.parse().ok()) {
                    audio.sample_rate = rate;
                }
                collect_audio_children(child, base_gain_db, audio)?;
            }
            "g" => {
                let group_gain = parse_optional_f32(child, "gainDb")?;
                collect_audio_children(child, base_gain_db + group_gain, audio)?;
            }
            "cosine" => {
                if let Some(cos) = parse_cosine_window(child, base_gain_db)? {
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
    Ok(())
}

/// Parse a multimodal document whose children are modality-specific SVG nodes.
pub(crate) fn parse_code_multimodal(root: Node) -> Result<QwenSvgDocument> {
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
