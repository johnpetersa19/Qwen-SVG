//! `<defs>` serialization: gradients, clip paths, masks, filters and patterns.

use crate::types::*;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::Writer;

use super::common::write_element;

pub(crate) fn write_defs<W: std::io::Write>(
    writer: &mut Writer<W>,
    defs: &Defs,
) -> quick_xml::Result<()> {
    if defs.linear_gradients.is_empty()
        && defs.radial_gradients.is_empty()
        && defs.clip_paths.is_empty()
        && defs.masks.is_empty()
        && defs.filters.is_empty()
        && defs.patterns.is_empty()
    {
        return Ok(());
    }

    writer.write_event(Event::Start(BytesStart::new("defs")))?;
    for grad in defs.linear_gradients.values() {
        write_linear_gradient(writer, grad)?;
    }
    for grad in defs.radial_gradients.values() {
        write_radial_gradient(writer, grad)?;
    }
    for clip in defs.clip_paths.values() {
        write_clip_path(writer, clip)?;
    }
    for mask in defs.masks.values() {
        write_mask(writer, mask)?;
    }
    for filter in defs.filters.values() {
        write_filter(writer, filter)?;
    }
    for pattern in defs.patterns.values() {
        write_pattern(writer, pattern)?;
    }
    writer.write_event(Event::End(BytesEnd::new("defs")))?;
    Ok(())
}

pub(crate) fn write_linear_gradient<W: std::io::Write>(
    writer: &mut Writer<W>,
    grad: &LinearGradient,
) -> quick_xml::Result<()> {
    let mut lg = BytesStart::new("linearGradient");
    lg.push_attribute(("id", grad.id.0.as_str()));
    lg.push_attribute(("x1", grad.x1.to_string().as_str()));
    lg.push_attribute(("y1", grad.y1.to_string().as_str()));
    lg.push_attribute(("x2", grad.x2.to_string().as_str()));
    lg.push_attribute(("y2", grad.y2.to_string().as_str()));
    lg.push_attribute((
        "spreadMethod",
        format!("{:?}", grad.spread_method).to_lowercase().as_str(),
    ));
    lg.push_attribute(("gradientUnits", gradient_units_attr(grad.gradient_units)));
    if grad.gradient_transform != Transform::identity() {
        let [a, b, c, d, e, f] = grad.gradient_transform.0;
        lg.push_attribute((
            "gradientTransform",
            format!("matrix({},{},{},{},{},{})", a, b, c, d, e, f).as_str(),
        ));
    }
    writer.write_event(Event::Start(lg))?;
    for stop in &grad.stops {
        let mut stop_elem = BytesStart::new("stop");
        stop_elem.push_attribute(("offset", format!("{}%", stop.offset * 100.0).as_str()));
        stop_elem.push_attribute(("stop-color", stop.color.to_css().as_str()));
        if stop.opacity != 1.0 {
            stop_elem.push_attribute(("stop-opacity", stop.opacity.to_string().as_str()));
        }
        writer.write_event(Event::Empty(stop_elem))?;
    }
    writer.write_event(Event::End(BytesEnd::new("linearGradient")))?;
    Ok(())
}

pub(crate) fn write_radial_gradient<W: std::io::Write>(
    writer: &mut Writer<W>,
    grad: &RadialGradient,
) -> quick_xml::Result<()> {
    let mut rg = BytesStart::new("radialGradient");
    rg.push_attribute(("id", grad.id.0.as_str()));
    rg.push_attribute(("cx", grad.cx.to_string().as_str()));
    rg.push_attribute(("cy", grad.cy.to_string().as_str()));
    rg.push_attribute(("r", grad.r.to_string().as_str()));
    if let Some(fx) = grad.fx {
        rg.push_attribute(("fx", fx.to_string().as_str()));
    }
    if let Some(fy) = grad.fy {
        rg.push_attribute(("fy", fy.to_string().as_str()));
    }
    rg.push_attribute((
        "spreadMethod",
        format!("{:?}", grad.spread_method).to_lowercase().as_str(),
    ));
    rg.push_attribute(("gradientUnits", gradient_units_attr(grad.gradient_units)));
    if grad.gradient_transform != Transform::identity() {
        let [a, b, c, d, e, f] = grad.gradient_transform.0;
        rg.push_attribute((
            "gradientTransform",
            format!("matrix({},{},{},{},{},{})", a, b, c, d, e, f).as_str(),
        ));
    }
    writer.write_event(Event::Start(rg))?;
    for stop in &grad.stops {
        let mut stop_elem = BytesStart::new("stop");
        stop_elem.push_attribute(("offset", format!("{}%", stop.offset * 100.0).as_str()));
        stop_elem.push_attribute(("stop-color", stop.color.to_css().as_str()));
        if stop.opacity != 1.0 {
            stop_elem.push_attribute(("stop-opacity", stop.opacity.to_string().as_str()));
        }
        writer.write_event(Event::Empty(stop_elem))?;
    }
    writer.write_event(Event::End(BytesEnd::new("radialGradient")))?;
    Ok(())
}

pub(crate) fn gradient_units_attr(units: GradientUnits) -> &'static str {
    match units {
        GradientUnits::ObjectBoundingBox => "objectBoundingBox",
        GradientUnits::UserSpaceOnUse => "userSpaceOnUse",
    }
}

pub(crate) fn clip_path_units_attr(units: ClipPathUnits) -> &'static str {
    match units {
        ClipPathUnits::UserSpaceOnUse => "userSpaceOnUse",
        ClipPathUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

pub(crate) fn mask_units_attr(units: MaskUnits) -> &'static str {
    match units {
        MaskUnits::UserSpaceOnUse => "userSpaceOnUse",
        MaskUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

pub(crate) fn mask_content_units_attr(units: MaskContentUnits) -> &'static str {
    match units {
        MaskContentUnits::UserSpaceOnUse => "userSpaceOnUse",
        MaskContentUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

pub(crate) fn filter_units_attr(units: FilterUnits) -> &'static str {
    match units {
        FilterUnits::UserSpaceOnUse => "userSpaceOnUse",
        FilterUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

pub(crate) fn filter_primitive_units_attr(units: FilterPrimitiveUnits) -> &'static str {
    match units {
        FilterPrimitiveUnits::UserSpaceOnUse => "userSpaceOnUse",
        FilterPrimitiveUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

pub(crate) fn pattern_units_attr(units: PatternUnits) -> &'static str {
    match units {
        PatternUnits::UserSpaceOnUse => "userSpaceOnUse",
        PatternUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

pub(crate) fn pattern_content_units_attr(units: PatternContentUnits) -> &'static str {
    match units {
        PatternContentUnits::UserSpaceOnUse => "userSpaceOnUse",
        PatternContentUnits::ObjectBoundingBox => "objectBoundingBox",
    }
}

pub(crate) fn blend_mode_attr(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal => "normal",
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::HardLight => "hard-light",
        BlendMode::SoftLight => "soft-light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
    }
}

pub(crate) fn write_clip_path<W: std::io::Write>(
    writer: &mut Writer<W>,
    clip: &ClipPath,
) -> quick_xml::Result<()> {
    let mut cp = BytesStart::new("clipPath");
    cp.push_attribute(("id", clip.id.0.as_str()));
    cp.push_attribute(("clipPathUnits", clip_path_units_attr(clip.clip_path_units)));
    writer.write_event(Event::Start(cp))?;
    for elem in &clip.elements {
        write_element(writer, elem)?;
    }
    writer.write_event(Event::End(BytesEnd::new("clipPath")))?;
    Ok(())
}

pub(crate) fn write_mask<W: std::io::Write>(
    writer: &mut Writer<W>,
    mask: &Mask,
) -> quick_xml::Result<()> {
    let mut m = BytesStart::new("mask");
    m.push_attribute(("id", mask.id.0.as_str()));
    m.push_attribute(("maskUnits", mask_units_attr(mask.mask_units)));
    m.push_attribute((
        "maskContentUnits",
        mask_content_units_attr(mask.mask_content_units),
    ));
    m.push_attribute(("x", mask.x.to_string().as_str()));
    m.push_attribute(("y", mask.y.to_string().as_str()));
    m.push_attribute(("width", mask.width.to_string().as_str()));
    m.push_attribute(("height", mask.height.to_string().as_str()));
    writer.write_event(Event::Start(m))?;
    for elem in &mask.elements {
        write_element(writer, elem)?;
    }
    writer.write_event(Event::End(BytesEnd::new("mask")))?;
    Ok(())
}

pub(crate) fn write_filter<W: std::io::Write>(
    writer: &mut Writer<W>,
    filter: &Filter,
) -> quick_xml::Result<()> {
    let mut f = BytesStart::new("filter");
    f.push_attribute(("id", filter.id.0.as_str()));
    f.push_attribute(("filterUnits", filter_units_attr(filter.filter_units)));
    f.push_attribute((
        "primitiveUnits",
        filter_primitive_units_attr(filter.primitive_units),
    ));
    f.push_attribute(("x", filter.x.to_string().as_str()));
    f.push_attribute(("y", filter.y.to_string().as_str()));
    f.push_attribute(("width", filter.width.to_string().as_str()));
    f.push_attribute(("height", filter.height.to_string().as_str()));
    writer.write_event(Event::Start(f))?;
    for primitive in &filter.primitives {
        write_filter_primitive(writer, primitive)?;
    }
    writer.write_event(Event::End(BytesEnd::new("filter")))?;
    Ok(())
}

pub(crate) fn write_filter_primitive<W: std::io::Write>(
    writer: &mut Writer<W>,
    primitive: &FilterPrimitive,
) -> quick_xml::Result<()> {
    match primitive {
        FilterPrimitive::GaussianBlur {
            in_,
            std_deviation,
            result,
        } => {
            let mut fe = BytesStart::new("feGaussianBlur");
            fe.push_attribute(("in", in_.as_str()));
            fe.push_attribute(("stdDeviation", std_deviation.to_string().as_str()));
            if let Some(result) = result {
                fe.push_attribute(("result", result.as_str()));
            }
            writer.write_event(Event::Empty(fe))?;
        }
        FilterPrimitive::Offset {
            in_,
            dx,
            dy,
            result,
        } => {
            let mut fe = BytesStart::new("feOffset");
            fe.push_attribute(("in", in_.as_str()));
            fe.push_attribute(("dx", dx.to_string().as_str()));
            fe.push_attribute(("dy", dy.to_string().as_str()));
            if let Some(result) = result {
                fe.push_attribute(("result", result.as_str()));
            }
            writer.write_event(Event::Empty(fe))?;
        }
        FilterPrimitive::Blend {
            in_,
            in2,
            mode,
            result,
        } => {
            let mut fe = BytesStart::new("feBlend");
            fe.push_attribute(("in", in_.as_str()));
            fe.push_attribute(("in2", in2.as_str()));
            fe.push_attribute(("mode", blend_mode_attr(*mode)));
            if let Some(result) = result {
                fe.push_attribute(("result", result.as_str()));
            }
            writer.write_event(Event::Empty(fe))?;
        }
    }
    Ok(())
}

pub(crate) fn write_pattern<W: std::io::Write>(
    writer: &mut Writer<W>,
    pattern: &Pattern,
) -> quick_xml::Result<()> {
    let mut p = BytesStart::new("pattern");
    p.push_attribute(("id", pattern.id.0.as_str()));
    p.push_attribute(("patternUnits", pattern_units_attr(pattern.pattern_units)));
    p.push_attribute((
        "patternContentUnits",
        pattern_content_units_attr(pattern.pattern_content_units),
    ));
    p.push_attribute(("x", pattern.x.to_string().as_str()));
    p.push_attribute(("y", pattern.y.to_string().as_str()));
    p.push_attribute(("width", pattern.width.to_string().as_str()));
    p.push_attribute(("height", pattern.height.to_string().as_str()));
    writer.write_event(Event::Start(p))?;
    for elem in &pattern.elements {
        write_element(writer, elem)?;
    }
    writer.write_event(Event::End(BytesEnd::new("pattern")))?;
    Ok(())
}
