//! CodeVideo runtime: easing, timeline sampling, keyframe evaluation, and
//! per-frame SVG/PNG snapshot generation.

use std::collections::HashMap;

use crate::render::{render_png, RenderError, RenderOptions};
use crate::types::{
    AnimatedAttribute, Animation, AnimationTiming, AnimationValues, CodeImage, CodeVideo,
    EasingFunction, Element, FillMode, KeyframeRule, Layer, PlaybackDirection, QwenSvgDocument,
    RepeatCount, StepPosition, Transform,
};

/// Evaluates an [`EasingFunction`] at normalized progress `t` in `[0.0, 1.0]`.
pub fn evaluate_easing(easing: &EasingFunction, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match easing {
        EasingFunction::Linear | EasingFunction::Custom(_) => t,
        EasingFunction::Ease => cubic_bezier_y(0.25, 0.1, 0.25, 1.0, t),
        EasingFunction::EaseIn => cubic_bezier_y(0.42, 0.0, 1.0, 1.0, t),
        EasingFunction::EaseOut => cubic_bezier_y(0.0, 0.0, 0.58, 1.0, t),
        EasingFunction::EaseInOut => cubic_bezier_y(0.42, 0.0, 0.58, 1.0, t),
        EasingFunction::CubicBezier(x1, y1, x2, y2) => cubic_bezier_y(*x1, *y1, *x2, *y2, t),
        EasingFunction::Steps(count, position) => evaluate_steps(*count, *position, t),
    }
}

fn evaluate_steps(count: u32, position: StepPosition, t: f32) -> f32 {
    let steps = count.max(1) as f32;
    let raw = match position {
        StepPosition::Start | StepPosition::JumpStart => (t * steps).ceil() / steps,
        StepPosition::End | StepPosition::JumpEnd => {
            if t >= 1.0 {
                1.0
            } else {
                (t * steps).floor() / steps
            }
        }
        StepPosition::JumpNone => {
            if steps <= 1.0 {
                t
            } else {
                (t * steps).floor().min(steps - 1.0) / (steps - 1.0)
            }
        }
        StepPosition::JumpBoth => ((t * steps).floor() + 1.0) / (steps + 1.0),
    };
    raw.clamp(0.0, 1.0)
}

/// Evaluates a CSS `cubic-bezier(x1, y1, x2, y2)` curve using bisection for `x(u) = t`.
fn cubic_bezier_y(x1: f32, y1: f32, x2: f32, y2: f32, target_x: f32) -> f32 {
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    let mut u = target_x;
    for _ in 0..16 {
        u = 0.5 * (lo + hi);
        let x = sample_bezier_axis(x1, x2, u);
        if (x - target_x).abs() < 1e-5 {
            break;
        }
        if x < target_x {
            lo = u;
        } else {
            hi = u;
        }
    }
    sample_bezier_axis(y1, y2, u)
}

fn sample_bezier_axis(p1: f32, p2: f32, u: f32) -> f32 {
    let inv = 1.0 - u;
    3.0 * inv * inv * u * p1 + 3.0 * inv * u * u * p2 + u * u * u
}

/// Returns the eased local progress in `[0.0, 1.0]` for an animation at `time_s`,
/// or `None` when the animation is inactive (before `begin` or after `end`/`dur`
/// without a holding [`FillMode`]).
pub fn sample_timeline_progress(time_s: f32, timing: &AnimationTiming) -> Option<f32> {
    if !time_s.is_finite() || !timing.dur.is_finite() || timing.dur <= 0.0 {
        return None;
    }

    if let Some(end) = timing.end {
        if time_s > end && !matches!(timing.fill, FillMode::Forwards | FillMode::Both) {
            return None;
        }
    }

    let elapsed = time_s - timing.begin;
    if elapsed < 0.0 {
        return if matches!(timing.fill, FillMode::Backwards | FillMode::Both) {
            Some(evaluate_easing(
                &timing.easing,
                initial_direction_t(timing.direction),
            ))
        } else {
            None
        };
    }

    let iteration_float = elapsed / timing.dur;
    let finished = match timing.repeat_count {
        RepeatCount::Indefinite => false,
        RepeatCount::Count(count) => iteration_float >= count as f32,
    };

    let (iteration, raw_t) = if finished {
        if !matches!(timing.fill, FillMode::Forwards | FillMode::Both) {
            return None;
        }
        let last_iter = match timing.repeat_count {
            RepeatCount::Count(c) => c.saturating_sub(1),
            RepeatCount::Indefinite => 0,
        };
        (last_iter, 1.0)
    } else {
        (iteration_float.floor() as u32, iteration_float.fract())
    };

    let directed_t = apply_direction(raw_t, iteration, timing.direction);
    Some(evaluate_easing(&timing.easing, directed_t))
}

fn initial_direction_t(direction: PlaybackDirection) -> f32 {
    match direction {
        PlaybackDirection::Reverse | PlaybackDirection::AlternateReverse => 1.0,
        PlaybackDirection::Normal | PlaybackDirection::Alternate => 0.0,
    }
}

fn apply_direction(t: f32, iteration: u32, direction: PlaybackDirection) -> f32 {
    match direction {
        PlaybackDirection::Normal => t,
        PlaybackDirection::Reverse => 1.0 - t,
        PlaybackDirection::Alternate => {
            if iteration % 2 == 1 {
                1.0 - t
            } else {
                t
            }
        }
        PlaybackDirection::AlternateReverse => {
            if iteration.is_multiple_of(2) {
                1.0 - t
            } else {
                t
            }
        }
    }
}

/// Evaluates a [`KeyframeRule`] at normalized `progress` in `[0.0, 1.0]`.
///
/// Numeric scalar values (e.g. opacity) are linearly interpolated between the
/// bounding keyframes; non-numeric values hold the previous keyframe's value.
pub fn sample_keyframes(rule: &KeyframeRule, progress: f32) -> HashMap<String, String> {
    if rule.keyframes.is_empty() {
        return HashMap::new();
    }
    let mut frames = rule.keyframes.clone();
    frames.sort_by(|a, b| a.offset.total_cmp(&b.offset));

    let p = progress.clamp(0.0, 1.0);
    if p <= frames[0].offset {
        return frames[0].values.clone();
    }
    let last = &frames[frames.len() - 1];
    if p >= last.offset {
        return last.values.clone();
    }

    for pair in frames.windows(2) {
        let (prev, next) = (&pair[0], &pair[1]);
        if p >= prev.offset && p <= next.offset {
            let span = (next.offset - prev.offset).max(f32::EPSILON);
            let local_t = match &prev.easing {
                Some(easing) => evaluate_easing(easing, (p - prev.offset) / span),
                None => (p - prev.offset) / span,
            };
            let mut result = prev.values.clone();
            for (prop, next_val) in &next.values {
                if let Some(prev_val) = prev.values.get(prop) {
                    if let (Ok(a), Ok(b)) = (prev_val.parse::<f32>(), next_val.parse::<f32>()) {
                        let value = a + (b - a) * local_t;
                        result.insert(prop.clone(), value.to_string());
                        continue;
                    }
                }
                if local_t >= 1.0 {
                    result.insert(prop.clone(), next_val.clone());
                }
            }
            return result;
        }
    }

    last.values.clone()
}

/// Evaluates all animations in `video` at `time_s` and returns a snapshot
/// [`CodeImage`] ready for serialization or raster rendering.
pub fn sample_video_frame(video: &CodeVideo, time_s: f32) -> CodeImage {
    let mut image = video.base_image.clone();
    let keyframes_by_name: HashMap<&str, &KeyframeRule> = video
        .keyframes
        .iter()
        .map(|rule| (rule.name.as_str(), rule))
        .collect();

    for animation in &video.animations {
        let Some(progress) = sample_timeline_progress(time_s, &animation.timing) else {
            continue;
        };
        apply_animation_to_image(&mut image, animation, progress, &keyframes_by_name);
    }
    image
}

/// Renders a single video frame at `time_s` directly to PNG bytes.
pub fn render_video_frame_png(
    video: &CodeVideo,
    time_s: f32,
    options: &RenderOptions,
) -> Result<Vec<u8>, RenderError> {
    let frame = sample_video_frame(video, time_s);
    render_png(&QwenSvgDocument::Image(frame), options)
}

fn apply_animation_to_image(
    image: &mut CodeImage,
    animation: &Animation,
    progress: f32,
    keyframes_by_name: &HashMap<&str, &KeyframeRule>,
) {
    let target_id = animation.target.0.trim_start_matches('#');
    match &animation.values {
        AnimationValues::Keyframes { keyframes_ref } => {
            if let Some(rule) = keyframes_by_name.get(keyframes_ref.as_str()) {
                let props = sample_keyframes(rule, progress);
                if let Some(opacity) = props.get("opacity").and_then(|v| v.parse::<f32>().ok()) {
                    set_element_opacity(&mut image.layers, target_id, opacity.clamp(0.0, 1.0));
                }
                if let Some(transform_str) = props.get("transform") {
                    if let Ok(transform) = crate::parser::parse_transform(Some(transform_str)) {
                        set_element_transform(&mut image.layers, target_id, transform);
                    }
                }
            }
        }
        AnimationValues::FromTo { from, to } => match animation.attribute {
            AnimatedAttribute::Opacity => {
                if let (Ok(a), Ok(b)) = (from.parse::<f32>(), to.parse::<f32>()) {
                    let opacity = (a + (b - a) * progress).clamp(0.0, 1.0);
                    set_element_opacity(&mut image.layers, target_id, opacity);
                }
            }
            AnimatedAttribute::Transform => {
                let chosen = if progress >= 1.0 { to } else { from };
                if let Ok(transform) = crate::parser::parse_transform(Some(chosen)) {
                    set_element_transform(&mut image.layers, target_id, transform);
                }
            }
            _ => {}
        },
        AnimationValues::Values { values } => {
            if values.is_empty() {
                return;
            }
            let idx =
                ((progress * (values.len() - 1) as f32).round() as usize).min(values.len() - 1);
            if animation.attribute == AnimatedAttribute::Opacity {
                if let Ok(opacity) = values[idx].parse::<f32>() {
                    set_element_opacity(&mut image.layers, target_id, opacity.clamp(0.0, 1.0));
                }
            }
        }
    }
}

fn set_element_opacity(layers: &mut [Layer], id: &str, opacity: f32) {
    for layer in layers {
        if apply_to_elements(&mut layer.elements, id, &mut |style| {
            style.opacity = opacity;
        }) {
            return;
        }
    }
}

fn set_element_transform(layers: &mut [Layer], id: &str, transform: Transform) {
    for layer in layers {
        if apply_to_elements(&mut layer.elements, id, &mut |style| {
            style.transform = transform;
        }) {
            return;
        }
    }
}

fn apply_to_elements(
    elements: &mut [Element],
    target_id: &str,
    mutate: &mut impl FnMut(&mut crate::types::Style),
) -> bool {
    for element in elements {
        if crate::validation::element_id(element).0 == target_id {
            mutate(element_style_mut(element));
            return true;
        }
        if let Element::Group { children, .. } = element {
            if apply_to_elements(children, target_id, mutate) {
                return true;
            }
        }
    }
    false
}

fn element_style_mut(element: &mut Element) -> &mut crate::types::Style {
    match element {
        Element::Path { style, .. }
        | Element::Rect { style, .. }
        | Element::Circle { style, .. }
        | Element::Ellipse { style, .. }
        | Element::Polygon { style, .. }
        | Element::Polyline { style, .. }
        | Element::Line { style, .. }
        | Element::Group { style, .. }
        | Element::Text { style, .. }
        | Element::TSpan { style, .. }
        | Element::TextPath { style, .. }
        | Element::Use { style, .. }
        | Element::Image { style, .. } => style,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{create_document, CreateDocumentOptions, DocumentKind};
    use crate::edit::{apply_operations, EditOperation};
    use crate::types::{ElementId, Keyframe};

    #[test]
    fn easing_supports_linear_steps_and_cubic_bezier() {
        assert!((evaluate_easing(&EasingFunction::Linear, 0.4) - 0.4).abs() < 1e-6);
        let step_end = EasingFunction::Steps(1, StepPosition::End);
        assert_eq!(evaluate_easing(&step_end, 0.0), 0.0);
        assert_eq!(evaluate_easing(&step_end, 0.99), 0.0);
        assert_eq!(evaluate_easing(&step_end, 1.0), 1.0);
        let ease = evaluate_easing(&EasingFunction::Ease, 0.5);
        assert!(ease > 0.5 && ease < 1.0);
    }

    #[test]
    fn timeline_handles_delay_repeat_alternate_and_fill() {
        let timing = AnimationTiming {
            begin: 1.0,
            dur: 2.0,
            end: None,
            repeat_count: RepeatCount::Count(2),
            fill: FillMode::Forwards,
            easing: EasingFunction::Linear,
            direction: PlaybackDirection::Alternate,
        };
        assert_eq!(sample_timeline_progress(0.5, &timing), None);
        assert_eq!(sample_timeline_progress(2.0, &timing), Some(0.5));
        // Second iteration alternates backward: 3.5 -> 0.25 -> 1.0 - 0.25 = 0.75
        assert!((sample_timeline_progress(3.5, &timing).unwrap() - 0.75).abs() < 1e-5);
        // After end with FillMode::Forwards, holds last iteration's end (0.0 for odd alternate iter)
        assert_eq!(sample_timeline_progress(10.0, &timing), Some(0.0));
    }

    #[test]
    fn samples_keyframes_and_renders_frame_png() {
        let mut doc = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Video,
            width: 64,
            height: 64,
            duration: 2.0,
            fps: 30,
            ..CreateDocumentOptions::default()
        });
        let added = apply_operations(
            &mut doc,
            &[EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 10 10 L 50 10 L 50 50 L 10 50 Z".to_string(),
                style: None,
            }],
        );
        let target_id = added.created_ids[0].clone();

        let mut video = match doc {
            QwenSvgDocument::Video(v) => v,
            _ => unreachable!(),
        };
        let mut kf0 = HashMap::new();
        kf0.insert("opacity".to_string(), "0.0".to_string());
        let mut kf1 = HashMap::new();
        kf1.insert("opacity".to_string(), "1.0".to_string());
        video.keyframes.push(KeyframeRule {
            name: "fade".to_string(),
            keyframes: vec![
                Keyframe {
                    offset: 0.0,
                    values: kf0,
                    easing: None,
                },
                Keyframe {
                    offset: 1.0,
                    values: kf1,
                    easing: None,
                },
            ],
        });
        video.animations.push(Animation {
            id: ElementId::new("anim-1"),
            target: ElementId::new(target_id.clone()),
            attribute: AnimatedAttribute::Opacity,
            values: AnimationValues::Keyframes {
                keyframes_ref: "fade".to_string(),
            },
            timing: AnimationTiming {
                begin: 0.0,
                dur: 2.0,
                end: None,
                repeat_count: RepeatCount::Count(1),
                fill: FillMode::Forwards,
                easing: EasingFunction::Linear,
                direction: PlaybackDirection::Normal,
            },
        });

        let mid = sample_video_frame(&video, 1.0);
        match &mid.layers[0].elements[0] {
            Element::Path { style, .. } => assert!((style.opacity - 0.5).abs() < 1e-5),
            _ => panic!("expected path"),
        }

        let png = render_video_frame_png(&video, 1.0, &RenderOptions::default())
            .expect("frame PNG should render");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]));
    }
}
