//! Animation and CodeVideo serialization.

use crate::types::*;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::Writer;

use super::common::{push_attr_escaped, write_svg_root_start, write_text_content_element};

pub(crate) fn animated_attribute_name(attribute: &AnimatedAttribute) -> String {
    let name = match attribute {
        AnimatedAttribute::Transform => "transform",
        AnimatedAttribute::Opacity => "opacity",
        AnimatedAttribute::Fill => "fill",
        AnimatedAttribute::Stroke => "stroke",
        AnimatedAttribute::StrokeWidth => "stroke-width",
        AnimatedAttribute::X => "x",
        AnimatedAttribute::Y => "y",
        AnimatedAttribute::Width => "width",
        AnimatedAttribute::Height => "height",
        AnimatedAttribute::Rx => "rx",
        AnimatedAttribute::Ry => "ry",
        AnimatedAttribute::Cx => "cx",
        AnimatedAttribute::Cy => "cy",
        AnimatedAttribute::R => "r",
        AnimatedAttribute::Points => "points",
        AnimatedAttribute::D => "d",
        AnimatedAttribute::OffsetDistance => "offset-distance",
        AnimatedAttribute::OffsetRotate => "offset-rotate",
        AnimatedAttribute::Custom(name) => return name.clone(),
    };
    name.to_string()
}

pub(crate) fn fill_mode_name(fill: FillMode) -> &'static str {
    match fill {
        FillMode::None => "none",
        FillMode::Forwards => "forwards",
        FillMode::Backwards => "backwards",
        FillMode::Both => "both",
        FillMode::Remove => "remove",
    }
}

pub(crate) fn step_position_name(position: StepPosition) -> &'static str {
    match position {
        StepPosition::JumpStart => "jump-start",
        StepPosition::JumpEnd => "jump-end",
        StepPosition::JumpNone => "jump-none",
        StepPosition::JumpBoth => "jump-both",
        StepPosition::Start => "start",
        StepPosition::End => "end",
    }
}

pub(crate) fn easing_to_string(easing: &EasingFunction) -> String {
    match easing {
        EasingFunction::Linear => "linear".to_string(),
        EasingFunction::Ease => "ease".to_string(),
        EasingFunction::EaseIn => "ease-in".to_string(),
        EasingFunction::EaseOut => "ease-out".to_string(),
        EasingFunction::EaseInOut => "ease-in-out".to_string(),
        EasingFunction::CubicBezier(a, b, c, d) => {
            format!("cubic-bezier({a}, {b}, {c}, {d})")
        }
        EasingFunction::Steps(count, position) => {
            format!("steps({}, {})", count, step_position_name(*position))
        }
        EasingFunction::Custom(value) => value.clone(),
    }
}

pub(crate) fn playback_direction_name(direction: PlaybackDirection) -> &'static str {
    match direction {
        PlaybackDirection::Normal => "normal",
        PlaybackDirection::Reverse => "reverse",
        PlaybackDirection::Alternate => "alternate",
        PlaybackDirection::AlternateReverse => "alternate-reverse",
    }
}

pub(crate) fn write_animation<W: std::io::Write>(
    writer: &mut Writer<W>,
    animation: &Animation,
) -> quick_xml::Result<()> {
    let mut elem = BytesStart::new("animate");
    elem.push_attribute(("id", animation.id.0.as_str()));
    let target = if animation.target.0.starts_with('#') {
        animation.target.0.clone()
    } else {
        format!("#{}", animation.target.0)
    };
    push_attr_escaped(&mut elem, "href", &target);
    push_attr_escaped(
        &mut elem,
        "attributeName",
        &animated_attribute_name(&animation.attribute),
    );

    match &animation.values {
        AnimationValues::FromTo { from, to } => {
            push_attr_escaped(&mut elem, "from", from);
            push_attr_escaped(&mut elem, "to", to);
        }
        AnimationValues::Values { values } => {
            if !values.is_empty() {
                push_attr_escaped(&mut elem, "values", &values.join(";"));
            }
        }
        AnimationValues::Keyframes { keyframes_ref } => {
            push_attr_escaped(&mut elem, "keyframes", keyframes_ref);
        }
    }

    elem.push_attribute(("begin", format!("{}s", animation.timing.begin).as_str()));
    elem.push_attribute(("dur", format!("{}s", animation.timing.dur).as_str()));
    if let Some(end) = animation.timing.end {
        elem.push_attribute(("end", format!("{end}s").as_str()));
    }
    match animation.timing.repeat_count {
        RepeatCount::Count(count) => {
            elem.push_attribute(("repeatCount", count.to_string().as_str()));
        }
        RepeatCount::Indefinite => {
            elem.push_attribute(("repeatCount", "indefinite"));
        }
    }
    elem.push_attribute(("fill", fill_mode_name(animation.timing.fill)));
    push_attr_escaped(
        &mut elem,
        "data-qwen-easing",
        &easing_to_string(&animation.timing.easing),
    );
    elem.push_attribute((
        "data-qwen-direction",
        playback_direction_name(animation.timing.direction),
    ));

    writer.write_event(Event::Empty(elem))?;
    Ok(())
}

pub(crate) fn write_keyframes<W: std::io::Write>(
    writer: &mut Writer<W>,
    rules: &[KeyframeRule],
) -> quick_xml::Result<()> {
    if rules.is_empty() {
        return Ok(());
    }

    let mut css = String::new();
    for rule in rules {
        css.push_str("@keyframes ");
        css.push_str(&rule.name);
        css.push_str(" {\n");
        for keyframe in &rule.keyframes {
            let percentage = keyframe.offset * 100.0;
            let offset = if (percentage - percentage.round()).abs() < 0.001 {
                format!("{}%", percentage.round() as i64)
            } else {
                format!("{percentage}%")
            };
            css.push_str(&format!("  {offset} {{\n"));
            let mut properties: Vec<_> = keyframe.values.iter().collect();
            properties.sort_by(|left, right| left.0.cmp(right.0));
            for (property, value) in properties {
                css.push_str(&format!("    {property}: {value};\n"));
            }
            if let Some(easing) = &keyframe.easing {
                css.push_str(&format!(
                    "    animation-timing-function: {};\n",
                    easing_to_string(easing)
                ));
            }
            css.push_str("  }\n");
        }
        css.push_str("}\n");
    }

    write_text_content_element(writer, "style", &css)?;
    Ok(())
}

pub(crate) fn write_code_video<W: std::io::Write>(
    writer: &mut Writer<W>,
    vid: &CodeVideo,
) -> quick_xml::Result<()> {
    let extra_attrs = vec![
        ("data-qwen-fps", vid.timeline.fps.to_string()),
        ("data-qwen-duration", vid.timeline.duration.to_string()),
        (
            "data-qwen-current-time",
            vid.timeline.current_time.to_string(),
        ),
        ("data-qwen-loop-video", vid.metadata.loop_video.to_string()),
        ("data-qwen-autoplay", vid.metadata.autoplay.to_string()),
    ];
    let title = vid
        .metadata
        .title
        .as_deref()
        .or(vid.base_image.metadata.title.as_deref());
    let description = vid.metadata.description.as_deref().or(vid
        .base_image
        .metadata
        .description
        .as_deref());

    write_svg_root_start(
        writer,
        &vid.base_image,
        "data-qwen-code-video",
        &extra_attrs,
        title,
        description,
    )?;
    for animation in &vid.animations {
        write_animation(writer, animation)?;
    }
    write_keyframes(writer, &vid.keyframes)?;
    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}
