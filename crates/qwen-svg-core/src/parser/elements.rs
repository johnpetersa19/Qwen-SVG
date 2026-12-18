//! Element tree and animation (SMIL + CSS keyframes) parsing.

use crate::types::*;
use roxmltree::{Node, NodeType};
use std::collections::HashMap;

use super::lengths::{parse_length_attr, parse_optional_length_attr, parse_svg_number_list};
use super::style::parse_style;
use super::Result;

pub(crate) fn parse_element(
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

pub(crate) fn parse_points(s: &str) -> Vec<(f32, f32)> {
    let numbers = parse_svg_number_list(s).unwrap_or_default();
    numbers
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0], pair[1]))
        .collect()
}

// SMIL Animation parsing
pub(crate) fn parse_smil_animation(node: Node) -> Result<Option<Animation>> {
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

pub(crate) fn parse_playback_direction(value: Option<&str>) -> PlaybackDirection {
    match value {
        Some("reverse") => PlaybackDirection::Reverse,
        Some("alternate") => PlaybackDirection::Alternate,
        Some("alternate-reverse") => PlaybackDirection::AlternateReverse,
        _ => PlaybackDirection::Normal,
    }
}

pub(crate) fn parse_time(s: Option<&str>) -> Result<f32> {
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

pub(crate) fn parse_repeat_count(s: Option<&str>) -> RepeatCount {
    match s {
        Some("indefinite") => RepeatCount::Indefinite,
        Some(v) => v
            .parse()
            .map(RepeatCount::Count)
            .unwrap_or(RepeatCount::Count(1)),
        None => RepeatCount::Count(1),
    }
}

pub(crate) fn parse_fill_mode(s: Option<&str>) -> FillMode {
    match s {
        Some("forwards") => FillMode::Forwards,
        Some("backwards") => FillMode::Backwards,
        Some("both") => FillMode::Both,
        Some("remove") => FillMode::Remove,
        _ => FillMode::None,
    }
}

pub(crate) fn parse_css_keyframes(node: Node) -> Result<Option<Vec<KeyframeRule>>> {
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

pub(crate) fn find_matching_brace(value: &str) -> Option<usize> {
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

pub(crate) fn parse_keyframe_blocks(body: &str) -> Result<Vec<Keyframe>> {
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

pub(crate) fn parse_keyframe_offsets(selector: &str) -> Vec<f32> {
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

pub(crate) fn parse_easing(value: &str) -> Option<EasingFunction> {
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
