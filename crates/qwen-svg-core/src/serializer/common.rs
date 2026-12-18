//! Shared serialization helpers: root start, layers and element writers.

use crate::types::*;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::Writer;

use super::defs::write_defs;

pub(crate) fn push_attr_escaped(elem: &mut BytesStart, key: &str, value: &str) {
    // `push_attribute` already escapes string values.
    elem.push_attribute((key, value));
}

pub(crate) fn write_text_content_element<W: std::io::Write>(
    writer: &mut Writer<W>,
    tag: &str,
    content: &str,
) -> quick_xml::Result<()> {
    writer.write_event(Event::Start(BytesStart::new(tag)))?;
    writer.write_event(Event::Text(BytesText::new(content)))?;
    writer.write_event(Event::End(BytesEnd::new(tag)))?;
    Ok(())
}

pub(crate) fn write_svg_root_start<W: std::io::Write>(
    writer: &mut Writer<W>,
    img: &CodeImage,
    marker: &str,
    extra_attrs: &[(&str, String)],
    title: Option<&str>,
    description: Option<&str>,
) -> quick_xml::Result<()> {
    let mut svg_elem = BytesStart::new("svg");
    svg_elem.push_attribute(("xmlns", "http://www.w3.org/2000/svg"));
    svg_elem.push_attribute(("xmlns:xlink", "http://www.w3.org/1999/xlink"));
    svg_elem.push_attribute(("width", format!("{}px", img.width).as_str()));
    svg_elem.push_attribute(("height", format!("{}px", img.height).as_str()));
    svg_elem.push_attribute((
        "viewBox",
        format!(
            "{} {} {} {}",
            img.view_box.x, img.view_box.y, img.view_box.width, img.view_box.height
        )
        .as_str(),
    ));
    svg_elem.push_attribute((marker, "true"));
    if let Some(creator) = &img.metadata.creator {
        push_attr_escaped(&mut svg_elem, "data-qwen-creator", creator);
    }
    if let Some(created) = &img.metadata.created {
        push_attr_escaped(&mut svg_elem, "data-qwen-created", created);
    }
    if let Some(modified) = &img.metadata.modified {
        push_attr_escaped(&mut svg_elem, "data-qwen-modified", modified);
    }
    for (key, value) in extra_attrs {
        push_attr_escaped(&mut svg_elem, key, value);
    }
    writer.write_event(Event::Start(svg_elem))?;

    if let Some(title) = title {
        write_text_content_element(writer, "title", title)?;
    }
    if let Some(description) = description {
        write_text_content_element(writer, "desc", description)?;
    }

    write_defs(writer, &img.defs)?;

    for layer in &img.layers {
        write_layer(writer, layer)?;
    }

    Ok(())
}

pub(crate) fn write_code_image<W: std::io::Write>(
    writer: &mut Writer<W>,
    img: &CodeImage,
) -> quick_xml::Result<()> {
    write_code_image_with_marker(writer, img, "data-qwen-code-image")
}

pub(crate) fn write_code_image_with_marker<W: std::io::Write>(
    writer: &mut Writer<W>,
    img: &CodeImage,
    marker: &str,
) -> quick_xml::Result<()> {
    write_svg_root_start(
        writer,
        img,
        marker,
        &[],
        img.metadata.title.as_deref(),
        img.metadata.description.as_deref(),
    )?;
    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}

pub(crate) fn write_layer<W: std::io::Write>(
    writer: &mut Writer<W>,
    layer: &Layer,
) -> quick_xml::Result<()> {
    let mut g = BytesStart::new("g");
    g.push_attribute(("id", layer.id.0.as_str()));
    g.push_attribute(("data-qwen-layer", "true"));
    push_attr_escaped(&mut g, "data-qwen-layer-name", &layer.name);
    if layer.locked {
        g.push_attribute(("data-qwen-layer-locked", "true"));
    }
    if layer.opacity != 1.0 {
        g.push_attribute(("opacity", layer.opacity.to_string().as_str()));
    }
    if !layer.visible {
        g.push_attribute(("display", "none"));
    }
    writer.write_event(Event::Start(g))?;

    for elem in &layer.elements {
        write_element(writer, elem)?;
    }

    writer.write_event(Event::End(BytesEnd::new("g")))?;
    Ok(())
}

pub(crate) fn write_element<W: std::io::Write>(
    writer: &mut Writer<W>,
    elem: &Element,
) -> quick_xml::Result<()> {
    match elem {
        Element::Path { id, data, style } => {
            let mut path = BytesStart::new("path");
            path.push_attribute(("id", id.0.as_str()));
            path.push_attribute(("d", data.to_string().as_str()));
            write_style_attributes(writer, &mut path, style)?;
            writer.write_event(Event::Empty(path))?;
        }
        Element::Rect {
            id,
            x,
            y,
            width,
            height,
            rx,
            ry,
            style,
        } => {
            let mut rect = BytesStart::new("rect");
            rect.push_attribute(("id", id.0.as_str()));
            rect.push_attribute(("x", x.to_string().as_str()));
            rect.push_attribute(("y", y.to_string().as_str()));
            rect.push_attribute(("width", width.to_string().as_str()));
            rect.push_attribute(("height", height.to_string().as_str()));
            if let Some(rx) = rx {
                rect.push_attribute(("rx", rx.to_string().as_str()));
            }
            if let Some(ry) = ry {
                rect.push_attribute(("ry", ry.to_string().as_str()));
            }
            write_style_attributes(writer, &mut rect, style)?;
            writer.write_event(Event::Empty(rect))?;
        }
        Element::Circle {
            id,
            cx,
            cy,
            r,
            style,
        } => {
            let mut circle = BytesStart::new("circle");
            circle.push_attribute(("id", id.0.as_str()));
            circle.push_attribute(("cx", cx.to_string().as_str()));
            circle.push_attribute(("cy", cy.to_string().as_str()));
            circle.push_attribute(("r", r.to_string().as_str()));
            write_style_attributes(writer, &mut circle, style)?;
            writer.write_event(Event::Empty(circle))?;
        }
        Element::Ellipse {
            id,
            cx,
            cy,
            rx,
            ry,
            style,
        } => {
            let mut ellipse = BytesStart::new("ellipse");
            ellipse.push_attribute(("id", id.0.as_str()));
            ellipse.push_attribute(("cx", cx.to_string().as_str()));
            ellipse.push_attribute(("cy", cy.to_string().as_str()));
            ellipse.push_attribute(("rx", rx.to_string().as_str()));
            ellipse.push_attribute(("ry", ry.to_string().as_str()));
            write_style_attributes(writer, &mut ellipse, style)?;
            writer.write_event(Event::Empty(ellipse))?;
        }
        Element::Polygon { id, points, style } => {
            let mut polygon = BytesStart::new("polygon");
            polygon.push_attribute(("id", id.0.as_str()));
            let points_str = points
                .iter()
                .map(|(x, y)| format!("{},{}", x, y))
                .collect::<Vec<_>>()
                .join(" ");
            polygon.push_attribute(("points", points_str.as_str()));
            write_style_attributes(writer, &mut polygon, style)?;
            writer.write_event(Event::Empty(polygon))?;
        }
        Element::Polyline { id, points, style } => {
            let mut polyline = BytesStart::new("polyline");
            polyline.push_attribute(("id", id.0.as_str()));
            let points_str = points
                .iter()
                .map(|(x, y)| format!("{},{}", x, y))
                .collect::<Vec<_>>()
                .join(" ");
            polyline.push_attribute(("points", points_str.as_str()));
            write_style_attributes(writer, &mut polyline, style)?;
            writer.write_event(Event::Empty(polyline))?;
        }
        Element::Line {
            id,
            x1,
            y1,
            x2,
            y2,
            style,
        } => {
            let mut line = BytesStart::new("line");
            line.push_attribute(("id", id.0.as_str()));
            line.push_attribute(("x1", x1.to_string().as_str()));
            line.push_attribute(("y1", y1.to_string().as_str()));
            line.push_attribute(("x2", x2.to_string().as_str()));
            line.push_attribute(("y2", y2.to_string().as_str()));
            write_style_attributes(writer, &mut line, style)?;
            writer.write_event(Event::Empty(line))?;
        }
        Element::Group {
            id,
            children,
            style,
        } => {
            let mut g = BytesStart::new("g");
            g.push_attribute(("id", id.0.as_str()));
            write_style_attributes(writer, &mut g, style)?;
            writer.write_event(Event::Start(g))?;
            for child in children {
                write_element(writer, child)?;
            }
            writer.write_event(Event::End(BytesEnd::new("g")))?;
        }
        Element::Text {
            id,
            x,
            y,
            content,
            style,
            font_family,
            font_size,
            font_weight,
            text_anchor,
            dominant_baseline,
        } => {
            let mut text = BytesStart::new("text");
            text.push_attribute(("id", id.0.as_str()));
            text.push_attribute(("x", x.to_string().as_str()));
            text.push_attribute(("y", y.to_string().as_str()));
            if let Some(ff) = font_family {
                text.push_attribute(("font-family", ff.as_str()));
            }
            if let Some(fs) = font_size {
                text.push_attribute(("font-size", format!("{}px", fs).as_str()));
            }
            if let Some(fw) = font_weight {
                text.push_attribute(("font-weight", fw.as_str()));
            }
            if let Some(ta) = text_anchor {
                text.push_attribute(("text-anchor", format!("{:?}", ta).to_lowercase().as_str()));
            }
            if let Some(db) = dominant_baseline {
                text.push_attribute((
                    "dominant-baseline",
                    format!("{:?}", db).to_lowercase().as_str(),
                ));
            }
            write_style_attributes(writer, &mut text, style)?;
            writer.write_event(Event::Start(text))?;
            writer.write_event(Event::Text(BytesText::new(content)))?;
            writer.write_event(Event::End(BytesEnd::new("text")))?;
        }
        Element::TSpan {
            id,
            content,
            style,
            dx,
            dy,
        } => {
            let mut tspan = BytesStart::new("tspan");
            tspan.push_attribute(("id", id.0.as_str()));
            if let Some(dx) = dx {
                tspan.push_attribute(("dx", dx.to_string().as_str()));
            }
            if let Some(dy) = dy {
                tspan.push_attribute(("dy", dy.to_string().as_str()));
            }
            write_style_attributes(writer, &mut tspan, style)?;
            writer.write_event(Event::Start(tspan))?;
            writer.write_event(Event::Text(BytesText::new(content)))?;
            writer.write_event(Event::End(BytesEnd::new("tspan")))?;
        }
        Element::TextPath {
            id,
            href,
            content,
            style,
            start_offset,
            method,
            spacing,
        } => {
            let mut textpath = BytesStart::new("textPath");
            textpath.push_attribute(("id", id.0.as_str()));
            textpath.push_attribute(("href", href.as_str()));
            if let Some(so) = start_offset {
                textpath.push_attribute(("startOffset", format!("{}%", so * 100.0).as_str()));
            }
            if let Some(m) = method {
                textpath.push_attribute(("method", format!("{:?}", m).to_lowercase().as_str()));
            }
            if let Some(s) = spacing {
                textpath.push_attribute(("spacing", format!("{:?}", s).to_lowercase().as_str()));
            }
            write_style_attributes(writer, &mut textpath, style)?;
            writer.write_event(Event::Start(textpath))?;
            writer.write_event(Event::Text(BytesText::new(content)))?;
            writer.write_event(Event::End(BytesEnd::new("textPath")))?;
        }
        Element::Use {
            id,
            href,
            x,
            y,
            width,
            height,
            style,
        } => {
            let mut use_elem = BytesStart::new("use");
            use_elem.push_attribute(("id", id.0.as_str()));
            use_elem.push_attribute(("href", href.as_str()));
            use_elem.push_attribute(("x", x.to_string().as_str()));
            use_elem.push_attribute(("y", y.to_string().as_str()));
            if let Some(w) = width {
                use_elem.push_attribute(("width", w.to_string().as_str()));
            }
            if let Some(h) = height {
                use_elem.push_attribute(("height", h.to_string().as_str()));
            }
            write_style_attributes(writer, &mut use_elem, style)?;
            writer.write_event(Event::Empty(use_elem))?;
        }
        Element::Image {
            id,
            href,
            x,
            y,
            width,
            height,
            style,
        } => {
            let mut image = BytesStart::new("image");
            image.push_attribute(("id", id.0.as_str()));
            image.push_attribute(("href", href.as_str()));
            image.push_attribute(("x", x.to_string().as_str()));
            image.push_attribute(("y", y.to_string().as_str()));
            image.push_attribute(("width", width.to_string().as_str()));
            image.push_attribute(("height", height.to_string().as_str()));
            write_style_attributes(writer, &mut image, style)?;
            writer.write_event(Event::Empty(image))?;
        }
    }
    Ok(())
}

pub(crate) fn write_style_attributes<W: std::io::Write>(
    _writer: &mut Writer<W>,
    elem: &mut BytesStart,
    style: &Style,
) -> quick_xml::Result<()> {
    match &style.fill {
        Paint::Color(Color::None) => {
            elem.push_attribute(("fill", "none"));
        }
        Paint::Color(c) => {
            elem.push_attribute(("fill", c.to_css().as_str()));
        }
        Paint::GradientRef(id) => {
            elem.push_attribute(("fill", format!("url(#{})", id).as_str()));
        }
        Paint::PatternRef(id) => {
            elem.push_attribute(("fill", format!("url(#{})", id).as_str()));
        }
        Paint::None => {
            elem.push_attribute(("fill", "none"));
        }
    }
    match &style.stroke {
        Paint::Color(Color::None) => {
            elem.push_attribute(("stroke", "none"));
        }
        Paint::Color(c) => {
            elem.push_attribute(("stroke", c.to_css().as_str()));
        }
        Paint::GradientRef(id) => {
            elem.push_attribute(("stroke", format!("url(#{})", id).as_str()));
        }
        Paint::PatternRef(id) => {
            elem.push_attribute(("stroke", format!("url(#{})", id).as_str()));
        }
        Paint::None => {
            elem.push_attribute(("stroke", "none"));
        }
    }
    if style.stroke_width != 1.0 {
        elem.push_attribute(("stroke-width", style.stroke_width.to_string().as_str()));
    }
    if style.stroke_linecap != LineCap::Butt {
        elem.push_attribute((
            "stroke-linecap",
            format!("{:?}", style.stroke_linecap)
                .to_lowercase()
                .as_str(),
        ));
    }
    if style.stroke_linejoin != LineJoin::Miter {
        elem.push_attribute((
            "stroke-linejoin",
            format!("{:?}", style.stroke_linejoin)
                .to_lowercase()
                .as_str(),
        ));
    }
    if !style.stroke_dasharray.is_empty() {
        let dash = style
            .stroke_dasharray
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(",");
        elem.push_attribute(("stroke-dasharray", dash.as_str()));
    }
    if style.stroke_dashoffset != 0.0 {
        elem.push_attribute((
            "stroke-dashoffset",
            style.stroke_dashoffset.to_string().as_str(),
        ));
    }
    if style.opacity != 1.0 {
        elem.push_attribute(("opacity", style.opacity.to_string().as_str()));
    }
    if style.fill_opacity != 1.0 {
        elem.push_attribute(("fill-opacity", style.fill_opacity.to_string().as_str()));
    }
    if style.stroke_opacity != 1.0 {
        elem.push_attribute(("stroke-opacity", style.stroke_opacity.to_string().as_str()));
    }
    if style.transform != Transform::identity() {
        let [a, b, c, d, e, f] = style.transform.0;
        elem.push_attribute((
            "transform",
            format!("matrix({},{},{},{},{},{})", a, b, c, d, e, f).as_str(),
        ));
    }
    if let Some(clip) = &style.clip_path {
        elem.push_attribute(("clip-path", clip.as_str()));
    }
    if let Some(mask) = &style.mask {
        elem.push_attribute(("mask", mask.as_str()));
    }
    if let Some(filter) = &style.filter {
        elem.push_attribute(("filter", filter.as_str()));
    }
    Ok(())
}
