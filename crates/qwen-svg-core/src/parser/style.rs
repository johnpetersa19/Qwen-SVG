//! Style, color and paint parsing.

use crate::types::*;
use roxmltree::Node;

use super::transform::parse_transform;
use super::{ParseError, Result};

pub(crate) fn parse_color(s: &str) -> Result<Color> {
    let s = s.trim();
    if s.is_empty() {
        return Err(ParseError::InvalidAttribute(
            "empty color value".to_string(),
        ));
    }
    if s == "none" || s == "transparent" {
        return Ok(Color::None);
    }
    if let Some(hex) = s.strip_prefix('#') {
        let valid_len = matches!(hex.len(), 3 | 4 | 6 | 8);
        if !valid_len || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ParseError::InvalidAttribute(format!(
                "invalid hex color '{s}'"
            )));
        }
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

pub(crate) fn parse_style(node: &Node, defs: &Defs) -> Result<Style> {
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

pub(crate) fn apply_style_property(
    style: &mut Style,
    prop: &str,
    val: &str,
    defs: &Defs,
) -> Result<()> {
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

pub(crate) fn parse_paint(s: &str, defs: &Defs) -> Paint {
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
