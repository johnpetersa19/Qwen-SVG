//! Length, viewBox and numeric attribute parsing.

use crate::types::*;
use roxmltree::Node;

use super::{ParseError, Result};

pub(crate) fn parse_length(s: &str) -> Result<f32> {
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

pub(crate) fn parse_length_with_reference(s: &str, reference: f32) -> Result<f32> {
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

pub(crate) fn parse_length_attr(
    node: &Node,
    name: &str,
    default: f32,
    reference: f32,
) -> Result<f32> {
    match node.attribute(name) {
        Some(value) => parse_length_with_reference(value, reference),
        None => Ok(default),
    }
}

pub(crate) fn parse_optional_length_attr(
    node: &Node,
    name: &str,
    reference: f32,
) -> Result<Option<f32>> {
    match node.attribute(name) {
        Some(value) => parse_length_with_reference(value, reference).map(Some),
        None => Ok(None),
    }
}

pub(crate) fn parse_view_box(attr: Option<&str>) -> Result<ViewBox> {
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

pub(crate) fn skip_svg_separators(chars: &mut std::iter::Peekable<std::str::Chars>) {
    while matches!(chars.peek(), Some(ch) if ch.is_whitespace() || *ch == ',') {
        chars.next();
    }
}

pub(crate) fn parse_svg_number(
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

pub(crate) fn parse_svg_number_list(value: &str) -> Result<Vec<f32>> {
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
