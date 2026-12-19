//! Semantic validation for Qwen-SVG documents.

use std::collections::HashSet;

use crate::types::{CodeAudio, CodeImage, CodeVideo, Element, Paint, QwenSvgDocument, Style};

/// Result of validating a parsed Qwen-SVG document.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ValidationReport {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl ValidationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }

    fn error(&mut self, message: impl Into<String>) {
        self.errors.push(message.into());
    }
}

/// Validates a parsed document.
///
/// Basic structural checks always run. When `strict` is enabled, additional
/// checks cover duplicate identifiers, unresolved references and animation
/// targets.
pub fn validate_document(doc: &QwenSvgDocument, strict: bool) -> ValidationReport {
    let mut report = ValidationReport::default();

    match doc {
        QwenSvgDocument::Image(image) => validate_image(image, "image", strict, &mut report),
        QwenSvgDocument::Video(video) => validate_video(video, "video", strict, &mut report),
        QwenSvgDocument::Language(language) => {
            validate_image(&language.base_image, "language", strict, &mut report);
        }
        QwenSvgDocument::Audio(audio) => validate_audio(audio, "audio", &mut report),
        QwenSvgDocument::MultiModal {
            images,
            videos,
            languages,
            audios,
        } => {
            for (index, image) in images.iter().enumerate() {
                validate_image(image, &format!("images[{index}]"), strict, &mut report);
            }
            for (index, video) in videos.iter().enumerate() {
                validate_video(video, &format!("videos[{index}]"), strict, &mut report);
            }
            for (index, language) in languages.iter().enumerate() {
                validate_image(
                    &language.base_image,
                    &format!("languages[{index}]"),
                    strict,
                    &mut report,
                );
            }
            for (index, audio) in audios.iter().enumerate() {
                validate_audio(audio, &format!("audios[{index}]"), &mut report);
            }
        }
    }

    report
}

fn validate_video(video: &CodeVideo, prefix: &str, strict: bool, report: &mut ValidationReport) {
    validate_image(&video.base_image, prefix, strict, report);

    if video.timeline.fps == 0 {
        report.error(format!("{prefix}: timeline.fps must be greater than zero"));
    }
    if !video.timeline.duration.is_finite() || video.timeline.duration <= 0.0 {
        report.error(format!(
            "{prefix}: timeline.duration must be greater than zero"
        ));
    }

    if strict && !video.animations.is_empty() {
        let ids = collect_image_ids(&video.base_image);
        for animation in &video.animations {
            let target = animation.target.0.trim_start_matches('#');
            if target.is_empty() {
                report.error(format!(
                    "{prefix}: animation {} has an empty target",
                    animation.id
                ));
            } else if !ids.contains(target) {
                report.error(format!(
                    "{prefix}: animation {} targets unknown element '{}'",
                    animation.id, animation.target
                ));
            }
        }
    }
}

fn validate_image(image: &CodeImage, prefix: &str, strict: bool, report: &mut ValidationReport) {
    if !image.width.is_finite() || image.width <= 0.0 {
        report.error(format!("{prefix}: width must be greater than zero"));
    }
    if !image.height.is_finite() || image.height <= 0.0 {
        report.error(format!("{prefix}: height must be greater than zero"));
    }
    if !image.view_box.width.is_finite() || image.view_box.width <= 0.0 {
        report.error(format!("{prefix}: viewBox width must be greater than zero"));
    }
    if !image.view_box.height.is_finite() || image.view_box.height <= 0.0 {
        report.error(format!(
            "{prefix}: viewBox height must be greater than zero"
        ));
    }

    if !strict {
        return;
    }

    let mut defined: HashSet<&str> = HashSet::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut duplicates: Vec<&str> = Vec::new();

    for gradient in image.defs.linear_gradients.keys() {
        record_id(gradient.0.as_str(), &mut seen, &mut duplicates);
        defined.insert(gradient.0.as_str());
    }
    for gradient in image.defs.radial_gradients.keys() {
        record_id(gradient.0.as_str(), &mut seen, &mut duplicates);
        defined.insert(gradient.0.as_str());
    }
    for clip in image.defs.clip_paths.keys() {
        record_id(clip.0.as_str(), &mut seen, &mut duplicates);
        defined.insert(clip.0.as_str());
    }
    for mask in image.defs.masks.keys() {
        record_id(mask.0.as_str(), &mut seen, &mut duplicates);
        defined.insert(mask.0.as_str());
    }
    for filter in image.defs.filters.keys() {
        record_id(filter.0.as_str(), &mut seen, &mut duplicates);
        defined.insert(filter.0.as_str());
    }
    for pattern in image.defs.patterns.keys() {
        record_id(pattern.0.as_str(), &mut seen, &mut duplicates);
        defined.insert(pattern.0.as_str());
    }
    for layer in &image.layers {
        record_id(layer.id.0.as_str(), &mut seen, &mut duplicates);
        defined.insert(layer.id.0.as_str());
        for element in &layer.elements {
            collect_element_ids(element, &mut seen, &mut duplicates, &mut defined);
        }
    }

    for id in duplicates {
        report.error(format!("{prefix}: duplicate element id '{id}'"));
    }

    for layer in &image.layers {
        for element in &layer.elements {
            validate_element_references(
                element,
                &image.defs.linear_gradients,
                &image.defs.radial_gradients,
                &image.defs.patterns,
                &defined,
                prefix,
                report,
            );
        }
    }
}

fn validate_audio(audio: &CodeAudio, prefix: &str, report: &mut ValidationReport) {
    if audio.sample_rate == 0 {
        report.error(format!("{prefix}: sample_rate must be greater than zero"));
    }
    if !audio.window_ms.is_finite() || audio.window_ms <= 0.0 {
        report.error(format!("{prefix}: window_ms must be greater than zero"));
    }
    if !audio.hop_ms.is_finite() || audio.hop_ms <= 0.0 {
        report.error(format!("{prefix}: hop_ms must be greater than zero"));
    }
    if audio.hop_ms > audio.window_ms {
        report.error(format!(
            "{prefix}: hop_ms must not exceed window_ms ({} > {})",
            audio.hop_ms, audio.window_ms
        ));
    }
    if let Some(duration) = audio.metadata.duration {
        if !duration.is_finite() || duration < 0.0 {
            report.error(format!("{prefix}: duration must not be negative"));
        }
    }
}

fn collect_image_ids(image: &CodeImage) -> HashSet<&str> {
    let mut ids = HashSet::new();
    for layer in &image.layers {
        ids.insert(layer.id.0.as_str());
        for element in &layer.elements {
            collect_element_ids_simple(element, &mut ids);
        }
    }
    ids
}

fn collect_element_ids_simple<'a>(element: &'a Element, ids: &mut HashSet<&'a str>) {
    ids.insert(element_id(element).0.as_str());
    if let Element::Group { children, .. } = element {
        for child in children {
            collect_element_ids_simple(child, ids);
        }
    }
}

fn collect_element_ids<'a>(
    element: &'a Element,
    seen: &mut HashSet<&'a str>,
    duplicates: &mut Vec<&'a str>,
    defined: &mut HashSet<&'a str>,
) {
    let id = element_id(element).0.as_str();
    record_id(id, seen, duplicates);
    defined.insert(id);

    if let Element::Group { children, .. } = element {
        for child in children {
            collect_element_ids(child, seen, duplicates, defined);
        }
    }
}

fn record_id<'a>(id: &'a str, seen: &mut HashSet<&'a str>, duplicates: &mut Vec<&'a str>) {
    if !seen.insert(id) {
        duplicates.push(id);
    }
}

fn validate_element_references(
    element: &Element,
    linear: &std::collections::HashMap<crate::types::ElementId, crate::types::LinearGradient>,
    radial: &std::collections::HashMap<crate::types::ElementId, crate::types::RadialGradient>,
    patterns: &std::collections::HashMap<crate::types::ElementId, crate::types::Pattern>,
    defined: &HashSet<&str>,
    prefix: &str,
    report: &mut ValidationReport,
) {
    validate_style_references(
        element_style(element),
        linear,
        radial,
        patterns,
        defined,
        prefix,
        report,
    );

    match element {
        Element::Use { id, href, .. } | Element::TextPath { id, href, .. } => {
            if let Some(target) = reference_id(href) {
                if !defined.contains(target) {
                    report.error(format!(
                        "{prefix}: element '{}' references unknown id '{}'",
                        id, target
                    ));
                }
            }
        }
        Element::Group { children, .. } => {
            for child in children {
                validate_element_references(
                    child, linear, radial, patterns, defined, prefix, report,
                );
            }
        }
        _ => {}
    }
}

fn validate_style_references(
    style: &Style,
    linear: &std::collections::HashMap<crate::types::ElementId, crate::types::LinearGradient>,
    radial: &std::collections::HashMap<crate::types::ElementId, crate::types::RadialGradient>,
    patterns: &std::collections::HashMap<crate::types::ElementId, crate::types::Pattern>,
    defined: &HashSet<&str>,
    prefix: &str,
    report: &mut ValidationReport,
) {
    for paint in [&style.fill, &style.stroke] {
        match paint {
            Paint::GradientRef(id) => {
                if !linear.contains_key(&crate::types::ElementId::new(id.clone()))
                    && !radial.contains_key(&crate::types::ElementId::new(id.clone()))
                {
                    report.error(format!("{prefix}: unresolved gradient reference '#{id}'"));
                }
            }
            Paint::PatternRef(id)
                if !patterns.contains_key(&crate::types::ElementId::new(id.clone())) =>
            {
                report.error(format!("{prefix}: unresolved pattern reference '#{id}'"));
            }
            _ => {}
        }
    }
    for value in [
        style.clip_path.as_deref(),
        style.mask.as_deref(),
        style.filter.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(id) = reference_id(value) {
            if !defined.contains(id) {
                report.error(format!("{prefix}: unresolved reference '#{id}'"));
            }
        }
    }
}

fn reference_id(value: &str) -> Option<&str> {
    let value = value.trim();
    let inner = value
        .strip_prefix("url(#")
        .and_then(|rest| rest.strip_suffix(')'))
        .or_else(|| value.strip_prefix('#'))?;
    if inner.is_empty() {
        None
    } else {
        Some(inner)
    }
}

pub(crate) fn element_id(element: &Element) -> &crate::types::ElementId {
    match element {
        Element::Path { id, .. }
        | Element::Rect { id, .. }
        | Element::Circle { id, .. }
        | Element::Ellipse { id, .. }
        | Element::Polygon { id, .. }
        | Element::Polyline { id, .. }
        | Element::Line { id, .. }
        | Element::Group { id, .. }
        | Element::Text { id, .. }
        | Element::TSpan { id, .. }
        | Element::TextPath { id, .. }
        | Element::Use { id, .. }
        | Element::Image { id, .. } => id,
    }
}

fn element_style(element: &Element) -> &Style {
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
