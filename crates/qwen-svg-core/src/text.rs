//! CodeLanguage utilities: multilingual line layout, calligraphy glyph helpers,
//! and direct Bézier control-point editing for glyph paths.

use crate::types::{
    Element, ElementId, GlyphPath, PathCommand, PathData, Style, TextDirection, ViewBox,
    WritingMode,
};

/// Positioned text line produced by [`layout_text_lines`].
#[derive(Debug, Clone, PartialEq)]
pub struct PositionedLine {
    pub x: f32,
    pub y: f32,
    pub content: String,
    pub direction: TextDirection,
    pub writing_mode: WritingMode,
}

/// Computes positioned lines for horizontal (LTR/RTL) or vertical (TTB) typesetting.
pub fn layout_text_lines(
    content: &str,
    origin_x: f32,
    origin_y: f32,
    font_size: f32,
    line_height: f32,
    direction: TextDirection,
    writing_mode: WritingMode,
) -> Vec<PositionedLine> {
    let step = (font_size * line_height).max(1.0);
    content
        .lines()
        .enumerate()
        .map(|(index, line)| {
            let offset = index as f32 * step;
            let (x, y) = match writing_mode {
                WritingMode::VerticalRl | WritingMode::SidewaysRl => (origin_x - offset, origin_y),
                WritingMode::VerticalLr | WritingMode::SidewaysLr => (origin_x + offset, origin_y),
                WritingMode::HorizontalTb => (origin_x, origin_y + offset),
            };
            PositionedLine {
                x,
                y,
                content: line.to_string(),
                direction,
                writing_mode,
            }
        })
        .collect()
}

/// Builds a [`GlyphPath`] entry for a single calligraphic character with an `ink`
/// outline path and an optional `median` stroke-centerline path.
pub fn build_glyph_path(
    char_index: usize,
    ch: char,
    ink_path: PathData,
    median_path: Option<PathData>,
    advance_width: f32,
    advance_height: f32,
    bounds: ViewBox,
) -> GlyphPath {
    GlyphPath {
        id: ElementId::new(format!("glyph-{char_index}")),
        char: ch.to_string(),
        unicode: ch as u32,
        ink_path,
        median_path,
        advance_width,
        advance_height,
        bounds,
    }
}

/// Converts a [`GlyphPath`] into a grouped SVG subtree containing its `ink` outline
/// and optional `median` centerline path.
pub fn glyph_to_group(glyph: &GlyphPath, ink_style: Style, median_style: Style) -> Element {
    let mut children = vec![Element::Path {
        id: ElementId::new(format!("{}-ink", glyph.id.0)),
        data: glyph.ink_path.clone(),
        style: ink_style,
    }];
    if let Some(median) = &glyph.median_path {
        children.push(Element::Path {
            id: ElementId::new(format!("{}-median", glyph.id.0)),
            data: median.clone(),
            style: median_style,
        });
    }
    Element::Group {
        id: glyph.id.clone(),
        children,
        style: Style::default(),
    }
}

/// Translates the endpoint (and control points, when present) of a single command
/// inside a glyph path — used for direct calligraphic contour editing (Phase 5.4).
pub fn nudge_path_command(data: &mut PathData, command_index: usize, dx: f32, dy: f32) -> bool {
    let Some(command) = data.commands.get_mut(command_index) else {
        return false;
    };
    match command {
        PathCommand::Move { x, y, .. }
        | PathCommand::Line { x, y, .. }
        | PathCommand::SmoothQuadratic { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
        PathCommand::Horizontal { x, .. } => *x += dx,
        PathCommand::Vertical { y, .. } => *y += dy,
        PathCommand::Quadratic { x1, y1, x, y, .. } => {
            *x1 += dx;
            *y1 += dy;
            *x += dx;
            *y += dy;
        }
        PathCommand::SmoothCurve { x2, y2, x, y, .. } => {
            *x2 += dx;
            *y2 += dy;
            *x += dx;
            *y += dy;
        }
        PathCommand::Curve {
            x1,
            y1,
            x2,
            y2,
            x,
            y,
            ..
        } => {
            *x1 += dx;
            *y1 += dy;
            *x2 += dx;
            *y2 += dy;
            *x += dx;
            *y += dy;
        }
        PathCommand::Arc { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
        PathCommand::Close => return false,
    }
    data.raw = None;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_path_data;

    #[test]
    fn layouts_horizontal_and_vertical_lines() {
        let horiz = layout_text_lines(
            "line 1\nline 2",
            10.0,
            20.0,
            20.0,
            1.5,
            TextDirection::Ltr,
            WritingMode::HorizontalTb,
        );
        assert_eq!(horiz.len(), 2);
        assert_eq!((horiz[0].x, horiz[0].y), (10.0, 20.0));
        assert_eq!((horiz[1].x, horiz[1].y), (10.0, 50.0));

        let vert = layout_text_lines(
            "春眠\n处处",
            200.0,
            40.0,
            20.0,
            1.25,
            TextDirection::Ttb,
            WritingMode::VerticalRl,
        );
        assert_eq!(vert.len(), 2);
        assert_eq!((vert[1].x, vert[1].y), (175.0, 40.0));
    }

    #[test]
    fn builds_calligraphy_glyph_group_and_nudges_command() {
        let mut ink = parse_path_data("M 10 10 Q 20 0 30 10 Z").expect("ink path should parse");
        let median = parse_path_data("M 10 10 L 30 10").expect("median path should parse");

        assert!(nudge_path_command(&mut ink, 1, 5.0, -2.0));
        assert!(ink.raw.is_none());
        match &ink.commands[1] {
            PathCommand::Quadratic { x1, y1, x, y, .. } => {
                assert_eq!((*x1, *y1, *x, *y), (25.0, -2.0, 35.0, 8.0));
            }
            _ => panic!("expected quadratic curve"),
        }
        assert!(!nudge_path_command(&mut ink, 99, 1.0, 1.0));

        let glyph = build_glyph_path(0, '大', ink, Some(median), 100.0, 100.0, ViewBox::default());
        assert_eq!(glyph.unicode, '大' as u32);
        let group = glyph_to_group(&glyph, Style::default(), Style::default());
        match group {
            Element::Group { id, children, .. } => {
                assert_eq!(id.0, "glyph-0");
                assert_eq!(children.len(), 2);
            }
            _ => panic!("expected group"),
        }
    }
}
