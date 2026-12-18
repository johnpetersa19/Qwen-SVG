//! `<defs>` parsing: gradients, clip paths, masks, filters and patterns.

use crate::types::*;
use roxmltree::Node;

use super::elements::parse_element;
use super::lengths::parse_length_attr;
use super::style::parse_color;
use super::transform::parse_transform;
use super::{ParseError, Result};

pub(crate) fn parse_defs(node: Node) -> Result<Defs> {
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

pub(crate) fn parse_clip_path(node: Node) -> Result<ClipPath> {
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

pub(crate) fn parse_mask(node: Node) -> Result<Mask> {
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

pub(crate) fn parse_filter(node: Node) -> Result<Filter> {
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

pub(crate) fn parse_filter_primitive(node: Node) -> Result<Option<FilterPrimitive>> {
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

pub(crate) fn parse_pattern(node: Node) -> Result<Pattern> {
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

pub(crate) fn parse_gradient_coord(attr: Option<&str>) -> Option<f32> {
    let value = attr?.trim();
    if let Some(percent) = value.strip_suffix('%') {
        percent.trim().parse::<f32>().ok().map(|v| v / 100.0)
    } else {
        value.parse::<f32>().ok()
    }
}

pub(crate) fn parse_gradient_stop(child: Node) -> Result<GradientStop> {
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

pub(crate) fn parse_linear_gradient(node: Node) -> Result<LinearGradient> {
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

pub(crate) fn parse_radial_gradient(node: Node) -> Result<RadialGradient> {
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

pub(crate) fn parse_spread_method(attr: Option<&str>) -> SpreadMethod {
    match attr.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("reflect") => SpreadMethod::Reflect,
        Some("repeat") => SpreadMethod::Repeat,
        _ => SpreadMethod::Pad,
    }
}

pub(crate) fn parse_gradient_units(attr: Option<&str>) -> GradientUnits {
    match attr.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("userspaceonuse") => GradientUnits::UserSpaceOnUse,
        _ => GradientUnits::ObjectBoundingBox,
    }
}
