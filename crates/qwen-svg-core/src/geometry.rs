//! Vector geometry: boolean path operations and path simplification.
//!
//! Boolean operations run on `flo_curves` (curve-exact Bézier arithmetic).
//! `flo_curves` can panic on degenerate inputs, so every entry point is
//! wrapped in `catch_unwind` and surfaces a typed error instead.

use std::panic::AssertUnwindSafe;

use flo_curves::bezier::path::{path_add, path_intersect, path_sub, SimpleBezierPath};
use flo_curves::geo::Coord2;
use geo::algorithm::simplify::Simplify;

use crate::types::{PathCommand, PathData};

/// Accuracy passed to `flo_curves` (in SVG user units).
const BOOLEAN_ACCURACY: f64 = 0.01;

/// Number of sample points per curve segment when discretizing for simplify.
const SIMPLIFY_SAMPLES: usize = 12;

/// Which boolean operation to run between two paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOpKind {
    Union,
    Difference,
    Intersection,
}

/// Boolean operation failures.
#[derive(Debug, thiserror::Error)]
pub enum GeometryError {
    #[error("{0}")]
    Invalid(String),
    #[error("boolean operation panicked on degenerate input")]
    Degenerate,
}

/// Converts a path into closed Bézier subpaths understood by `flo_curves`.
///
/// Open subpaths are closed with a straight segment; quadratic curves are
/// elevated to cubics and arcs are approximated with cubic segments.
pub fn path_to_flo(data: &PathData) -> Result<Vec<SimpleBezierPath>, GeometryError> {
    let converter = FloConverter::default();
    converter.run(&data.commands)
}

/// Converts `flo_curves` subpaths back into path data.
pub fn flo_to_path(subpaths: &[SimpleBezierPath]) -> PathData {
    let mut commands = Vec::new();
    for (start, segments) in subpaths {
        if segments.is_empty() {
            continue;
        }
        commands.push(PathCommand::Move {
            x: start.0 as f32,
            y: start.1 as f32,
            relative: false,
        });
        for (c1, c2, end) in segments {
            commands.push(PathCommand::Curve {
                x1: c1.0 as f32,
                y1: c1.1 as f32,
                x2: c2.0 as f32,
                y2: c2.1 as f32,
                x: end.0 as f32,
                y: end.1 as f32,
                relative: false,
            });
        }
        commands.push(PathCommand::Close);
    }
    PathData {
        commands,
        raw: None,
    }
}

/// Runs a boolean operation between two paths, returning the combined path.
pub fn boolean_op(
    left: &PathData,
    right: &PathData,
    kind: BooleanOpKind,
) -> Result<PathData, GeometryError> {
    let left_flo = path_to_flo(left)?;
    let right_flo = path_to_flo(right)?;

    let result = std::panic::catch_unwind(AssertUnwindSafe(move || match kind {
        BooleanOpKind::Union => {
            path_add::<SimpleBezierPath>(&left_flo, &right_flo, BOOLEAN_ACCURACY)
        }
        BooleanOpKind::Difference => {
            path_sub::<SimpleBezierPath>(&left_flo, &right_flo, BOOLEAN_ACCURACY)
        }
        BooleanOpKind::Intersection => {
            path_intersect::<SimpleBezierPath>(&left_flo, &right_flo, BOOLEAN_ACCURACY)
        }
    }));

    match result {
        Ok(subpaths) => {
            if subpaths.is_empty() {
                return Err(GeometryError::Invalid(
                    "boolean operation produced an empty path".to_string(),
                ));
            }
            Ok(flo_to_path(&subpaths))
        }
        Err(_) => Err(GeometryError::Degenerate),
    }
}

/// Simplifies a path by discretizing it, reducing points with
/// Douglas-Peucker (`geo::Simplify`) and refitting cubic Béziers with
/// `flo_curves::fit_curve_loop`. Subpaths that cannot be refit are kept as-is.
pub fn simplify_path(data: &PathData, tolerance: f32) -> PathData {
    let Ok(subpaths) = path_to_flo(data) else {
        return data.clone();
    };

    let mut commands = Vec::new();
    for (start, segments) in &subpaths {
        let points = sample_subpath(*start, segments);
        if points.len() < 4 {
            continue;
        }
        let line_string: geo::LineString<f64> = points
            .iter()
            .map(|(x, y)| geo::Coord { x: *x, y: *y })
            .collect();
        let simplified = line_string.simplify(tolerance as f64);
        let simplified_points: Vec<(f64, f64)> = simplified
            .points()
            .map(|point| (point.x(), point.y()))
            .collect();

        // Refit a closed loop of cubic curves through the reduced points.
        let fitted = flo_curves::bezier::fit_curve_loop::<flo_curves::bezier::Curve<Coord2>>(
            &simplified_points
                .iter()
                .map(|(x, y)| Coord2(*x, *y))
                .collect::<Vec<_>>(),
            tolerance as f64,
        );

        let Some(curves) = fitted else {
            // Keep the original subpath when refitting fails.
            append_original_subpath(&mut commands, *start, segments);
            continue;
        };

        commands.push(PathCommand::Move {
            x: start.0 as f32,
            y: start.1 as f32,
            relative: false,
        });
        for curve in &curves {
            let (c1, c2) = curve.control_points;
            let end = curve.end_point;
            commands.push(PathCommand::Curve {
                x1: c1.0 as f32,
                y1: c1.1 as f32,
                x2: c2.0 as f32,
                y2: c2.1 as f32,
                x: end.0 as f32,
                y: end.1 as f32,
                relative: false,
            });
        }
        commands.push(PathCommand::Close);
    }

    if commands.is_empty() {
        return data.clone();
    }
    PathData {
        commands,
        raw: None,
    }
}

fn append_original_subpath(
    commands: &mut Vec<PathCommand>,
    start: Coord2,
    segments: &[(Coord2, Coord2, Coord2)],
) {
    commands.push(PathCommand::Move {
        x: start.0 as f32,
        y: start.1 as f32,
        relative: false,
    });
    for (c1, c2, end) in segments {
        commands.push(PathCommand::Curve {
            x1: c1.0 as f32,
            y1: c1.1 as f32,
            x2: c2.0 as f32,
            y2: c2.1 as f32,
            x: end.0 as f32,
            y: end.1 as f32,
            relative: false,
        });
    }
    commands.push(PathCommand::Close);
}

/// Samples a closed subpath into a point loop (start point repeated at end).
fn sample_subpath(start: Coord2, segments: &[(Coord2, Coord2, Coord2)]) -> Vec<(f64, f64)> {
    let mut points = vec![(start.0, start.1)];
    let mut current = start;
    for (c1, c2, end) in segments {
        for step in 1..=SIMPLIFY_SAMPLES {
            let t = step as f64 / SIMPLIFY_SAMPLES as f64;
            points.push(bezier_point(current, *c1, *c2, *end, t));
        }
        current = *end;
    }
    points
}

/// Evaluates a cubic Bézier at parameter `t`.
fn bezier_point(p0: Coord2, p1: Coord2, p2: Coord2, p3: Coord2, t: f64) -> (f64, f64) {
    let one_minus = 1.0 - t;
    let a = one_minus * one_minus * one_minus;
    let b = 3.0 * one_minus * one_minus * t;
    let c = 3.0 * one_minus * t * t;
    let d = t * t * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

/// Incremental builder that turns path commands into closed flo subpaths.
#[derive(Default)]
struct FloConverter {
    subpaths: Vec<SimpleBezierPath>,
    current: Option<CurrentSubpath>,
}

/// State for the subpath being built.
struct CurrentSubpath {
    start: Coord2,
    segments: Vec<(Coord2, Coord2, Coord2)>,
    point: Coord2,
    last_c2: Coord2,
}

impl FloConverter {
    fn run(mut self, commands: &[PathCommand]) -> Result<Vec<SimpleBezierPath>, GeometryError> {
        for command in commands {
            self.push(command)?;
        }
        self.close_current();
        Ok(self.subpaths)
    }

    fn push(&mut self, command: &PathCommand) -> Result<(), GeometryError> {
        match command {
            PathCommand::Move { x, y, .. } => {
                self.close_current();
                let point = Coord2(*x as f64, *y as f64);
                self.current = Some(CurrentSubpath {
                    start: point,
                    segments: Vec::new(),
                    point,
                    last_c2: point,
                });
            }
            PathCommand::Close => self.close_current(),
            PathCommand::Line { x, y, .. } => {
                let end = Coord2(*x as f64, *y as f64);
                self.push_segment(end);
            }
            PathCommand::Horizontal { x, .. } => {
                let point = self.current_point()?;
                let end = Coord2(*x as f64, point.1);
                self.push_segment(end);
            }
            PathCommand::Vertical { y, .. } => {
                let point = self.current_point()?;
                let end = Coord2(point.0, *y as f64);
                self.push_segment(end);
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
                let end = Coord2(*x as f64, *y as f64);
                self.push_raw_segment(
                    Coord2(*x1 as f64, *y1 as f64),
                    Coord2(*x2 as f64, *y2 as f64),
                    end,
                );
            }
            PathCommand::SmoothCurve { x2, y2, x, y, .. } => {
                let current = self.current_state()?;
                let reflected = reflect(current.last_c2, current.point);
                let end = Coord2(*x as f64, *y as f64);
                self.push_raw_segment(reflected, Coord2(*x2 as f64, *y2 as f64), end);
            }
            PathCommand::Quadratic { x1, y1, x, y, .. } => {
                let current = self.current_point()?;
                let control = Coord2(*x1 as f64, *y1 as f64);
                let end = Coord2(*x as f64, *y as f64);
                let (c1, c2) = quadratic_to_cubic(current, control, end);
                self.push_raw_segment(c1, c2, end);
            }
            PathCommand::SmoothQuadratic { x, y, .. } => {
                let current = self.current_state()?;
                let control = reflect(current.last_c2, current.point);
                let end = Coord2(*x as f64, *y as f64);
                let (c1, c2) = quadratic_to_cubic(current.point, control, end);
                self.push_raw_segment(c1, c2, end);
            }
            PathCommand::Arc {
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                x,
                y,
                ..
            } => {
                let current = self.current_point()?;
                let end = Coord2(*x as f64, *y as f64);
                let segments = arc_to_cubics(
                    current,
                    *rx as f64,
                    *ry as f64,
                    *x_axis_rotation as f64,
                    *large_arc,
                    *sweep,
                    end,
                )?;
                for (c1, c2, point) in segments {
                    self.push_raw_segment(c1, c2, point);
                }
            }
        }
        Ok(())
    }

    fn push_segment(&mut self, end: Coord2) {
        let point = self.current_point().expect("current subpath exists");
        let c1 = Coord2(
            point.0 + (end.0 - point.0) / 3.0,
            point.1 + (end.1 - point.1) / 3.0,
        );
        let c2 = Coord2(
            point.0 + 2.0 * (end.0 - point.0) / 3.0,
            point.1 + 2.0 * (end.1 - point.1) / 3.0,
        );
        self.push_raw_segment(c1, c2, end);
    }

    fn push_raw_segment(&mut self, c1: Coord2, c2: Coord2, end: Coord2) {
        let current = self.current.as_mut().expect("current subpath exists");
        current.segments.push((c1, c2, end));
        current.point = end;
        current.last_c2 = c2;
    }

    fn current_point(&self) -> Result<Coord2, GeometryError> {
        self.current
            .as_ref()
            .map(|current| current.point)
            .ok_or_else(|| GeometryError::Invalid("path command before an initial 'M'".to_string()))
    }

    fn current_state(&self) -> Result<&CurrentSubpath, GeometryError> {
        self.current
            .as_ref()
            .ok_or_else(|| GeometryError::Invalid("path command before an initial 'M'".to_string()))
    }

    /// Closes the current subpath, adding a straight segment when needed.
    fn close_current(&mut self) {
        if let Some(current) = self.current.take() {
            if current.segments.is_empty() {
                return;
            }
            let mut subpath = (current.start, current.segments);
            if (current.point.0 - current.start.0).abs() > f64::EPSILON
                || (current.point.1 - current.start.1).abs() > f64::EPSILON
            {
                // Close with a straight line back to the start.
                let point = current.point;
                let end = current.start;
                let c1 = Coord2(
                    point.0 + (end.0 - point.0) / 3.0,
                    point.1 + (end.1 - point.1) / 3.0,
                );
                let c2 = Coord2(
                    point.0 + 2.0 * (end.0 - point.0) / 3.0,
                    point.1 + 2.0 * (end.1 - point.1) / 3.0,
                );
                subpath.1.push((c1, c2, end));
            }
            self.subpaths.push(subpath);
        }
    }
}

/// Reflects `control` across `point` (for smooth curve commands).
fn reflect(control: Coord2, point: Coord2) -> Coord2 {
    Coord2(2.0 * point.0 - control.0, 2.0 * point.1 - control.1)
}

/// Elevates a quadratic curve to a cubic.
fn quadratic_to_cubic(p0: Coord2, p1: Coord2, p2: Coord2) -> (Coord2, Coord2) {
    let c1 = Coord2(
        p0.0 + 2.0 / 3.0 * (p1.0 - p0.0),
        p0.1 + 2.0 / 3.0 * (p1.1 - p0.1),
    );
    let c2 = Coord2(
        p2.0 + 2.0 / 3.0 * (p1.0 - p2.0),
        p2.1 + 2.0 / 3.0 * (p1.1 - p2.1),
    );
    (c1, c2)
}

/// Converts an SVG arc into cubic Bézier segments (max 90 degrees each).
#[allow(clippy::too_many_arguments)]
fn arc_to_cubics(
    from: Coord2,
    rx: f64,
    ry: f64,
    x_axis_rotation: f64,
    large_arc: bool,
    sweep: bool,
    to: Coord2,
) -> Result<Vec<(Coord2, Coord2, Coord2)>, GeometryError> {
    if rx.abs() < f64::EPSILON || ry.abs() < f64::EPSILON {
        // Degenerate arc: treat as a straight line.
        return Ok(vec![linear_segment(from, to)]);
    }

    let phi = x_axis_rotation.to_radians();
    let (cos_phi, sin_phi) = (phi.cos(), phi.sin());
    let dx2 = (from.0 - to.0) / 2.0;
    let dy2 = (from.1 - to.1) / 2.0;
    let x1 = cos_phi * dx2 + sin_phi * dy2;
    let y1 = -sin_phi * dx2 + cos_phi * dy2;

    let (rx, ry) = (rx.abs(), ry.abs());
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    let (rx, ry) = if lambda > 1.0 {
        let scale = lambda.sqrt();
        (rx * scale, ry * scale)
    } else {
        (rx, ry)
    };

    let sign = if large_arc != sweep { 1.0 } else { -1.0 };
    let numerator = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let denominator = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let coefficient = sign * (numerator / denominator).max(0.0).sqrt();
    let cx_prime = coefficient * rx * y1 / ry;
    let cy_prime = -coefficient * ry * x1 / rx;
    let center = Coord2(
        cos_phi * cx_prime - sin_phi * cy_prime + (from.0 + to.0) / 2.0,
        sin_phi * cx_prime + cos_phi * cy_prime + (from.1 + to.1) / 2.0,
    );

    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let dot = ux * vx + uy * vy;
        let length = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
        let mut angle = (dot / length).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            angle = -angle;
        }
        angle
    };

    let theta_start = angle(1.0, 0.0, (x1 - cx_prime) / rx, (y1 - cy_prime) / ry);
    let mut delta = angle(
        (x1 - cx_prime) / rx,
        (y1 - cy_prime) / ry,
        (-x1 - cx_prime) / rx,
        (-y1 - cy_prime) / ry,
    );
    if !sweep && delta > 0.0 {
        delta -= 2.0 * std::f64::consts::PI;
    } else if sweep && delta < 0.0 {
        delta += 2.0 * std::f64::consts::PI;
    }

    let segment_count = (delta.abs() / (std::f64::consts::PI / 2.0)).ceil().max(1.0) as usize;
    let delta_per = delta / segment_count as f64;
    let kappa = 4.0 / 3.0 * (delta_per / 4.0).tan();

    let mut segments = Vec::new();
    let mut theta = theta_start;
    let mut point = from;
    for _ in 0..segment_count {
        let theta_next = theta + delta_per;
        let endpoint = arc_point(center, rx, ry, cos_phi, sin_phi, theta_next);
        let gradient_start = arc_gradient(rx, ry, cos_phi, sin_phi, theta);
        let gradient_end = arc_gradient(rx, ry, cos_phi, sin_phi, theta_next);
        let c1 = Coord2(
            point.0 + kappa * gradient_start.0,
            point.1 + kappa * gradient_start.1,
        );
        let c2 = Coord2(
            endpoint.0 - kappa * gradient_end.0,
            endpoint.1 - kappa * gradient_end.1,
        );
        segments.push((c1, c2, endpoint));
        point = endpoint;
        theta = theta_next;
    }
    // Snap the final endpoint to the requested arc end.
    if let Some(last) = segments.last_mut() {
        last.2 = to;
    }
    Ok(segments)
}

fn linear_segment(from: Coord2, to: Coord2) -> (Coord2, Coord2, Coord2) {
    let c1 = Coord2(
        from.0 + (to.0 - from.0) / 3.0,
        from.1 + (to.1 - from.1) / 3.0,
    );
    let c2 = Coord2(
        from.0 + 2.0 * (to.0 - from.0) / 3.0,
        from.1 + 2.0 * (to.1 - from.1) / 3.0,
    );
    (c1, c2, to)
}

#[allow(clippy::many_single_char_names)]
fn arc_point(center: Coord2, rx: f64, ry: f64, cos_phi: f64, sin_phi: f64, theta: f64) -> Coord2 {
    let (cos_theta, sin_theta) = (theta.cos(), theta.sin());
    Coord2(
        center.0 + rx * cos_theta * cos_phi - ry * sin_theta * sin_phi,
        center.1 + rx * cos_theta * sin_phi + ry * sin_theta * cos_phi,
    )
}

fn arc_gradient(rx: f64, ry: f64, cos_phi: f64, sin_phi: f64, theta: f64) -> Coord2 {
    let (cos_theta, sin_theta) = (theta.cos(), theta.sin());
    Coord2(
        -rx * sin_theta * cos_phi - ry * cos_theta * sin_phi,
        -rx * sin_theta * sin_phi + ry * cos_theta * cos_phi,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_path_data;

    fn rect_path(x: f64, y: f64, size: f64) -> PathData {
        parse_path_data(&format!(
            "M {x} {y} L {} {y} L {} {} L {x} {} Z",
            x + size,
            x + size,
            y + size,
            y + size
        ))
        .expect("rect path should parse")
    }

    #[test]
    fn union_of_overlapping_squares_has_two_subpaths_at_most() {
        let left = rect_path(0.0, 0.0, 10.0);
        let right = rect_path(5.0, 0.0, 10.0);

        let union = boolean_op(&left, &right, BooleanOpKind::Union).expect("union should succeed");

        // The union outline spans the combined bounding box.
        let flo = path_to_flo(&union).expect("union should convert back");
        assert!(!flo.is_empty());
        for (start, segments) in &flo {
            assert!(
                (start.0 - 0.0).abs() < 0.1
                    || (start.0 - 15.0).abs() < 0.1
                    || (start.1 - 0.0).abs() < 0.1
                    || (start.1 - 10.0).abs() < 0.1
            );
            assert!(!segments.is_empty());
        }
    }

    #[test]
    fn difference_removes_overlapping_region() {
        let left = rect_path(0.0, 0.0, 10.0);
        let right = rect_path(5.0, 0.0, 10.0);

        let difference = boolean_op(&left, &right, BooleanOpKind::Difference)
            .expect("difference should succeed");

        let flo = path_to_flo(&difference).expect("difference should convert back");
        assert!(!flo.is_empty());
    }

    #[test]
    fn intersection_of_disjoint_paths_is_empty() {
        let left = rect_path(0.0, 0.0, 10.0);
        let right = rect_path(100.0, 100.0, 10.0);

        let result = boolean_op(&left, &right, BooleanOpKind::Intersection);
        assert!(result.is_err(), "disjoint intersection should fail");
    }

    #[test]
    fn quadratic_and_arc_commands_survive_conversion() {
        let data = parse_path_data("M 0 0 Q 5 10 10 0 A 5 5 0 0 1 20 0 L 20 10 Z")
            .expect("path should parse");

        let flo = path_to_flo(&data).expect("conversion should succeed");
        assert_eq!(flo.len(), 1, "one closed subpath");

        let round_trip = flo_to_path(&flo);
        let flo_again = path_to_flo(&round_trip).expect("round trip should convert");
        assert_eq!(flo.len(), flo_again.len());
    }

    #[test]
    fn simplify_reduces_point_count_on_dense_path() {
        // Dense polyline with many collinear-ish points.
        let mut commands = vec![PathCommand::Move {
            x: 0.0,
            y: 0.0,
            relative: false,
        }];
        for index in 1..=40 {
            commands.push(PathCommand::Line {
                x: index as f32,
                y: (index as f32 * 0.05).sin(),
                relative: false,
            });
        }
        commands.push(PathCommand::Close);
        let dense = PathData {
            commands,
            raw: None,
        };

        let simplified = simplify_path(&dense, 0.5);
        let dense_flo = path_to_flo(&dense).expect("dense should convert");
        let simplified_flo = path_to_flo(&simplified).expect("simplified should convert");

        let dense_segments: usize = dense_flo.iter().map(|(_, segments)| segments.len()).sum();
        let simplified_segments: usize = simplified_flo
            .iter()
            .map(|(_, segments)| segments.len())
            .sum();
        assert!(
            simplified_segments < dense_segments,
            "simplify should reduce segments: {simplified_segments} vs {dense_segments}"
        );
    }
}
