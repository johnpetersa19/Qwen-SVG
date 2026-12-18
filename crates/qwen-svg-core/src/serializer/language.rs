//! CodeLanguage serialization: text elements, glyph paths and font faces.

use crate::types::*;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::Writer;

use super::common::{push_attr_escaped, write_style_attributes, write_svg_root_start};
use crate::parser::path_data_to_string;

pub(crate) fn text_direction_name(direction: TextDirection) -> &'static str {
    match direction {
        TextDirection::Ltr => "ltr",
        TextDirection::Rtl => "rtl",
        TextDirection::Ttb => "ttb",
        TextDirection::Btt => "btt",
    }
}

pub(crate) fn writing_mode_name(mode: WritingMode) -> &'static str {
    match mode {
        WritingMode::HorizontalTb => "horizontal-tb",
        WritingMode::VerticalRl => "vertical-rl",
        WritingMode::VerticalLr => "vertical-lr",
        WritingMode::SidewaysRl => "sideways-rl",
        WritingMode::SidewaysLr => "sideways-lr",
    }
}

pub(crate) fn text_align_name(align: TextAlign) -> &'static str {
    match align {
        TextAlign::Left => "left",
        TextAlign::Center => "center",
        TextAlign::Right => "right",
        TextAlign::Justify => "justify",
        TextAlign::Start => "start",
        TextAlign::End => "end",
    }
}

pub(crate) fn vertical_align_name(align: VerticalAlign) -> &'static str {
    match align {
        VerticalAlign::Top => "top",
        VerticalAlign::Middle => "middle",
        VerticalAlign::Bottom => "bottom",
        VerticalAlign::Baseline => "baseline",
        VerticalAlign::TextTop => "text-top",
        VerticalAlign::TextBottom => "text-bottom",
    }
}

pub(crate) fn write_language_text_element<W: std::io::Write>(
    writer: &mut Writer<W>,
    element: &TextElement,
) -> quick_xml::Result<()> {
    let mut text = BytesStart::new("text");
    text.push_attribute(("id", element.id.0.as_str()));
    text.push_attribute(("data-qwen-language-element", "true"));
    if let Some(language) = &element.language {
        push_attr_escaped(&mut text, "data-qwen-language", language);
    }
    text.push_attribute((
        "data-qwen-direction",
        text_direction_name(element.direction),
    ));
    text.push_attribute((
        "data-qwen-writing-mode",
        writing_mode_name(element.writing_mode),
    ));
    text.push_attribute(("x", element.layout.x.to_string().as_str()));
    text.push_attribute(("y", element.layout.y.to_string().as_str()));
    if let Some(width) = element.layout.width {
        text.push_attribute(("width", width.to_string().as_str()));
    }
    if let Some(height) = element.layout.height {
        text.push_attribute(("height", height.to_string().as_str()));
    }
    text.push_attribute((
        "data-qwen-line-height",
        element.layout.line_height.to_string().as_str(),
    ));
    text.push_attribute((
        "letter-spacing",
        element.layout.letter_spacing.to_string().as_str(),
    ));
    text.push_attribute((
        "word-spacing",
        element.layout.word_spacing.to_string().as_str(),
    ));
    text.push_attribute(("text-align", text_align_name(element.layout.text_align)));
    text.push_attribute((
        "vertical-align",
        vertical_align_name(element.layout.vertical_align),
    ));
    write_style_attributes(writer, &mut text, &element.style)?;
    writer.write_event(Event::Start(text))?;
    writer.write_event(Event::Text(BytesText::new(&element.content)))?;
    writer.write_event(Event::End(BytesEnd::new("text")))?;
    Ok(())
}

pub(crate) fn write_glyph_path<W: std::io::Write>(
    writer: &mut Writer<W>,
    glyph: &GlyphPath,
) -> quick_xml::Result<()> {
    let mut path = BytesStart::new("path");
    path.push_attribute(("id", glyph.id.0.as_str()));
    path.push_attribute(("data-qwen-glyph", "true"));
    push_attr_escaped(&mut path, "data-qwen-char", &glyph.char);
    path.push_attribute(("data-qwen-unicode", glyph.unicode.to_string().as_str()));
    path.push_attribute(("d", path_data_to_string(&glyph.ink_path).as_str()));
    if let Some(median) = &glyph.median_path {
        path.push_attribute((
            "data-qwen-median-path",
            path_data_to_string(median).as_str(),
        ));
    }
    path.push_attribute((
        "data-qwen-advance-width",
        glyph.advance_width.to_string().as_str(),
    ));
    path.push_attribute((
        "data-qwen-advance-height",
        glyph.advance_height.to_string().as_str(),
    ));
    path.push_attribute((
        "data-qwen-bounds",
        format!(
            "{} {} {} {}",
            glyph.bounds.x, glyph.bounds.y, glyph.bounds.width, glyph.bounds.height
        )
        .as_str(),
    ));
    writer.write_event(Event::Empty(path))?;
    Ok(())
}

pub(crate) fn font_weight_name(weight: FontWeight) -> String {
    match weight {
        FontWeight::Thin => "thin".to_string(),
        FontWeight::ExtraLight => "extra-light".to_string(),
        FontWeight::Light => "light".to_string(),
        FontWeight::Normal => "normal".to_string(),
        FontWeight::Medium => "medium".to_string(),
        FontWeight::SemiBold => "semi-bold".to_string(),
        FontWeight::Bold => "bold".to_string(),
        FontWeight::ExtraBold => "extra-bold".to_string(),
        FontWeight::Black => "black".to_string(),
        FontWeight::Weight(value) => value.to_string(),
    }
}

pub(crate) fn font_style_name(style: FontStyle) -> &'static str {
    match style {
        FontStyle::Normal => "normal",
        FontStyle::Italic => "italic",
        FontStyle::Oblique => "oblique",
    }
}

pub(crate) fn font_stretch_name(stretch: FontStretch) -> &'static str {
    match stretch {
        FontStretch::UltraCondensed => "ultra-condensed",
        FontStretch::ExtraCondensed => "extra-condensed",
        FontStretch::Condensed => "condensed",
        FontStretch::SemiCondensed => "semi-condensed",
        FontStretch::Normal => "normal",
        FontStretch::SemiExpanded => "semi-expanded",
        FontStretch::Expanded => "expanded",
        FontStretch::ExtraExpanded => "extra-expanded",
        FontStretch::UltraExpanded => "ultra-expanded",
    }
}

pub(crate) fn font_source_to_attr(source: &FontSource) -> String {
    match source {
        FontSource::Local { name } => format!("local:{name}"),
        FontSource::Url { url, format } => match format {
            Some(format) => format!("url:{url}|{format}"),
            None => format!("url:{url}"),
        },
        FontSource::Data { data, format } => {
            let hex = data
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            format!("data:{format}:{hex}")
        }
    }
}

pub(crate) fn write_font_face<W: std::io::Write>(
    writer: &mut Writer<W>,
    font: &FontFace,
) -> quick_xml::Result<()> {
    let mut face = BytesStart::new("font-face");
    face.push_attribute(("id", font.id.0.as_str()));
    push_attr_escaped(&mut face, "font-family", &font.family);
    face.push_attribute(("font-weight", font_weight_name(font.weight).as_str()));
    face.push_attribute(("font-style", font_style_name(font.style)));
    face.push_attribute(("font-stretch", font_stretch_name(font.stretch)));
    if let Some(range) = &font.unicode_range {
        push_attr_escaped(&mut face, "unicode-range", range);
    }
    push_attr_escaped(
        &mut face,
        "data-qwen-font-src",
        &font_source_to_attr(&font.src),
    );
    writer.write_event(Event::Empty(face))?;
    Ok(())
}

pub(crate) fn write_code_language<W: std::io::Write>(
    writer: &mut Writer<W>,
    lang: &CodeLanguage,
) -> quick_xml::Result<()> {
    let mut extra_attrs = Vec::new();
    if let Some(primary) = &lang.metadata.primary_language {
        extra_attrs.push(("data-qwen-primary-language", primary.clone()));
    }
    if !lang.metadata.languages.is_empty() {
        extra_attrs.push(("data-qwen-languages", lang.metadata.languages.join(", ")));
    }
    extra_attrs.push((
        "data-qwen-has-calligraphy",
        lang.metadata.has_calligraphy.to_string(),
    ));
    let title = lang
        .metadata
        .title
        .as_deref()
        .or(lang.base_image.metadata.title.as_deref());
    let description = lang.metadata.description.as_deref().or(lang
        .base_image
        .metadata
        .description
        .as_deref());

    write_svg_root_start(
        writer,
        &lang.base_image,
        "data-qwen-code-language",
        &extra_attrs,
        title,
        description,
    )?;
    for element in &lang.text_elements {
        write_language_text_element(writer, element)?;
    }
    for glyph in &lang.glyph_paths {
        write_glyph_path(writer, glyph)?;
    }
    for font in &lang.font_faces {
        write_font_face(writer, font)?;
    }
    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}
