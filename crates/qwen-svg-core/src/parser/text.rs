//! CodeLanguage parsing: text elements, glyph paths and font faces.

use crate::types::*;
use roxmltree::Node;

use super::lengths::{parse_length_attr, parse_optional_length_attr, parse_svg_number_list};
use super::style::parse_style;
use super::Result;

pub(crate) fn parse_text_element(node: Node, defs: &Defs) -> Result<Option<TextElement>> {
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

pub(crate) fn parse_glyph_path(node: Node) -> Result<Option<GlyphPath>> {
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

pub(crate) fn parse_font_face(node: Node) -> Result<Option<FontFace>> {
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

pub(crate) fn parse_font_weight(value: Option<&str>) -> FontWeight {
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

pub(crate) fn parse_font_stretch(value: Option<&str>) -> FontStretch {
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

pub(crate) fn parse_font_source(value: Option<&str>, family: &str) -> FontSource {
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

pub(crate) fn decode_hex_bytes(value: &str) -> Vec<u8> {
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

pub(crate) fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
