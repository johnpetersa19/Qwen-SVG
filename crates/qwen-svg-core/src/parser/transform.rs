//! `transform` attribute parsing (matrix/translate/scale/rotate/skew).

use crate::types::*;

use super::lengths::{parse_svg_number_list, skip_svg_separators};
use super::{ParseError, Result};

pub(crate) fn parse_transform(attr: Option<&str>) -> Result<Transform> {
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

pub(crate) fn transform_from_function(name: &str, numbers: &[f32]) -> Option<Transform> {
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
