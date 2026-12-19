//! Multi-document composition for Qwen-SVG documents.
//!
//! Combines multiple Qwen-SVG documents into a single document according to a
//! [`ComposeMode`], resolving duplicate layer/element identifiers when merging
//! into a shared visual canvas.

use std::collections::HashSet;

use crate::types::{
    CodeAudio, CodeImage, CodeLanguage, CodeVideo, Element, ElementId, Layer, QwenSvgDocument,
    Style, Transform, ViewBox,
};

/// Composition strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeMode {
    /// Stack visual layers onto a shared canvas (mixed modalities become `MultiModal`).
    Overlay,
    /// Place visual documents side by side horizontally.
    Sequence,
    /// Arrange visual documents in a balanced grid.
    Grid,
    /// Preserve every input modality inside a single `MultiModal` document.
    Timeline,
}

/// Composition errors.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ComposeError {
    #[error("compose requires at least one input document")]
    EmptyInput,
}

/// Composes one or more Qwen-SVG documents according to `mode`.
pub fn compose_documents(
    documents: &[QwenSvgDocument],
    mode: ComposeMode,
) -> Result<QwenSvgDocument, ComposeError> {
    if documents.is_empty() {
        return Err(ComposeError::EmptyInput);
    }

    match mode {
        ComposeMode::Timeline => Ok(compose_multimodal(documents)),
        ComposeMode::Overlay => {
            if documents
                .iter()
                .all(|doc| matches!(doc, QwenSvgDocument::Image(_)))
            {
                let images: Vec<&CodeImage> = documents
                    .iter()
                    .filter_map(|doc| match doc {
                        QwenSvgDocument::Image(img) => Some(img),
                        _ => None,
                    })
                    .collect();
                Ok(QwenSvgDocument::Image(compose_images_overlay(&images)))
            } else {
                Ok(compose_multimodal(documents))
            }
        }
        ComposeMode::Sequence | ComposeMode::Grid => {
            let visuals: Vec<CodeImage> =
                documents.iter().filter_map(extract_visual_clone).collect();
            if visuals.is_empty() {
                return Ok(compose_multimodal(documents));
            }
            let image = if mode == ComposeMode::Sequence {
                compose_images_sequence(&visuals)
            } else {
                compose_images_grid(&visuals)
            };
            Ok(QwenSvgDocument::Image(image))
        }
    }
}

fn compose_multimodal(documents: &[QwenSvgDocument]) -> QwenSvgDocument {
    let mut images: Vec<CodeImage> = Vec::new();
    let mut videos: Vec<CodeVideo> = Vec::new();
    let mut languages: Vec<CodeLanguage> = Vec::new();
    let mut audios: Vec<CodeAudio> = Vec::new();

    for doc in documents {
        match doc {
            QwenSvgDocument::Image(img) => images.push(img.clone()),
            QwenSvgDocument::Video(video) => videos.push(video.clone()),
            QwenSvgDocument::Language(lang) => languages.push(lang.clone()),
            QwenSvgDocument::Audio(audio) => audios.push(audio.clone()),
            QwenSvgDocument::MultiModal {
                images: imgs,
                videos: vids,
                languages: langs,
                audios: auds,
            } => {
                images.extend(imgs.iter().cloned());
                videos.extend(vids.iter().cloned());
                languages.extend(langs.iter().cloned());
                audios.extend(auds.iter().cloned());
            }
        }
    }

    QwenSvgDocument::MultiModal {
        images,
        videos,
        languages,
        audios,
    }
}

fn extract_visual_clone(doc: &QwenSvgDocument) -> Option<CodeImage> {
    match doc {
        QwenSvgDocument::Image(img) => Some(img.clone()),
        QwenSvgDocument::Video(video) => Some(video.base_image.clone()),
        QwenSvgDocument::Language(lang) => Some(lang.base_image.clone()),
        QwenSvgDocument::Audio(_) => None,
        QwenSvgDocument::MultiModal {
            images,
            videos,
            languages,
            ..
        } => images
            .first()
            .cloned()
            .or_else(|| videos.first().map(|v| v.base_image.clone()))
            .or_else(|| languages.first().map(|l| l.base_image.clone())),
    }
}

fn compose_images_overlay(images: &[&CodeImage]) -> CodeImage {
    let mut max_w = 0.0_f32;
    let mut max_h = 0.0_f32;
    let mut merged = CodeImage {
        layers: Vec::new(),
        ..CodeImage::default()
    };
    let mut used_ids: HashSet<String> = HashSet::new();

    for (doc_index, img) in images.iter().enumerate() {
        max_w = max_w.max(img.width);
        max_h = max_h.max(img.height);
        let prefix = format!("doc{doc_index}_");

        for (id, grad) in &img.defs.linear_gradients {
            let new_id = unique_id(&id.0, &prefix, &mut used_ids);
            merged
                .defs
                .linear_gradients
                .insert(ElementId::new(new_id), grad.clone());
        }
        for (id, grad) in &img.defs.radial_gradients {
            let new_id = unique_id(&id.0, &prefix, &mut used_ids);
            merged
                .defs
                .radial_gradients
                .insert(ElementId::new(new_id), grad.clone());
        }
        for layer in &img.layers {
            let mut cloned = layer.clone();
            cloned.id = ElementId::new(unique_id(&cloned.id.0, &prefix, &mut used_ids));
            for element in &mut cloned.elements {
                prefix_element_ids(element, &prefix, &mut used_ids);
            }
            merged.layers.push(cloned);
        }
    }

    merged.width = max_w.max(1.0);
    merged.height = max_h.max(1.0);
    merged.view_box = ViewBox {
        x: 0.0,
        y: 0.0,
        width: merged.width,
        height: merged.height,
    };
    merged
}

fn compose_images_sequence(images: &[CodeImage]) -> CodeImage {
    let mut cursor_x = 0.0_f32;
    let mut max_h = 0.0_f32;
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut layers = Vec::with_capacity(images.len());

    for (doc_index, img) in images.iter().enumerate() {
        let prefix = format!("doc{doc_index}_");
        layers.push(wrap_image_as_translated_layer(
            img,
            cursor_x,
            0.0,
            &prefix,
            &mut used_ids,
        ));
        cursor_x += img.width;
        max_h = max_h.max(img.height);
    }

    CodeImage {
        width: cursor_x.max(1.0),
        height: max_h.max(1.0),
        view_box: ViewBox {
            x: 0.0,
            y: 0.0,
            width: cursor_x.max(1.0),
            height: max_h.max(1.0),
        },
        layers,
        ..CodeImage::default()
    }
}

fn compose_images_grid(images: &[CodeImage]) -> CodeImage {
    let count = images.len();
    let cols = (count as f32).sqrt().ceil() as usize;
    let rows = count.div_ceil(cols);
    let cell_w = images.iter().map(|img| img.width).fold(0.0_f32, f32::max);
    let cell_h = images.iter().map(|img| img.height).fold(0.0_f32, f32::max);

    let mut used_ids: HashSet<String> = HashSet::new();
    let mut layers = Vec::with_capacity(count);

    for (doc_index, img) in images.iter().enumerate() {
        let col = doc_index % cols;
        let row = doc_index / cols;
        let prefix = format!("doc{doc_index}_");
        layers.push(wrap_image_as_translated_layer(
            img,
            col as f32 * cell_w,
            row as f32 * cell_h,
            &prefix,
            &mut used_ids,
        ));
    }

    let total_w = (cols as f32 * cell_w).max(1.0);
    let total_h = (rows as f32 * cell_h).max(1.0);

    CodeImage {
        width: total_w,
        height: total_h,
        view_box: ViewBox {
            x: 0.0,
            y: 0.0,
            width: total_w,
            height: total_h,
        },
        layers,
        ..CodeImage::default()
    }
}

fn wrap_image_as_translated_layer(
    img: &CodeImage,
    dx: f32,
    dy: f32,
    prefix: &str,
    used_ids: &mut HashSet<String>,
) -> Layer {
    let mut children = Vec::new();
    for layer in &img.layers {
        for element in &layer.elements {
            let mut cloned = element.clone();
            prefix_element_ids(&mut cloned, prefix, used_ids);
            children.push(cloned);
        }
    }
    let group_id = unique_id("group", prefix, used_ids);
    let layer_id = unique_id("layer", prefix, used_ids);
    Layer {
        id: ElementId::new(layer_id),
        name: prefix.trim_end_matches('_').to_string(),
        visible: true,
        locked: false,
        opacity: 1.0,
        elements: vec![Element::Group {
            id: ElementId::new(group_id),
            children,
            style: Style {
                transform: Transform([1.0, 0.0, 0.0, 1.0, dx, dy]),
                ..Style::default()
            },
        }],
    }
}

fn unique_id(raw: &str, prefix: &str, used: &mut HashSet<String>) -> String {
    if used.insert(raw.to_string()) {
        return raw.to_string();
    }
    let mut candidate = format!("{prefix}{raw}");
    let mut counter = 1usize;
    while !used.insert(candidate.clone()) {
        candidate = format!("{prefix}{raw}_{counter}");
        counter += 1;
    }
    candidate
}

fn prefix_element_ids(element: &mut Element, prefix: &str, used: &mut HashSet<String>) {
    let current = crate::validation::element_id(element).0.clone();
    let next = unique_id(&current, prefix, used);
    set_element_id(element, ElementId::new(next));
    if let Element::Group { children, .. } = element {
        for child in children {
            prefix_element_ids(child, prefix, used);
        }
    }
}

fn set_element_id(element: &mut Element, new_id: ElementId) {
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
        | Element::Image { id, .. } => *id = new_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{create_document, CreateDocumentOptions, DocumentKind};
    use crate::edit::{apply_operations, EditOperation};

    fn make_image(w: u32, h: u32) -> QwenSvgDocument {
        let mut doc = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: w,
            height: h,
            ..CreateDocumentOptions::default()
        });
        apply_operations(
            &mut doc,
            &[EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 0 0 L 10 10 Z".to_string(),
                style: None,
            }],
        );
        doc
    }

    #[test]
    fn overlay_resolves_duplicate_layer_ids() {
        let a = make_image(100, 100);
        let b = make_image(200, 150);
        let composed = compose_documents(&[a, b], ComposeMode::Overlay).expect("should compose");

        match composed {
            QwenSvgDocument::Image(img) => {
                assert_eq!(img.width, 200.0);
                assert_eq!(img.height, 150.0);
                assert_eq!(img.layers.len(), 2);
                assert_ne!(img.layers[0].id, img.layers[1].id);
            }
            _ => panic!("expected image document"),
        }
    }

    #[test]
    fn sequence_and_grid_expand_canvas() {
        let a = make_image(100, 80);
        let b = make_image(120, 60);
        let c = make_image(100, 80);

        match compose_documents(&[a.clone(), b.clone()], ComposeMode::Sequence)
            .expect("sequence should succeed")
        {
            QwenSvgDocument::Image(img) => {
                assert_eq!(img.width, 220.0);
                assert_eq!(img.height, 80.0);
            }
            _ => panic!("expected image"),
        }

        match compose_documents(&[a, b, c], ComposeMode::Grid).expect("grid should succeed") {
            QwenSvgDocument::Image(img) => {
                assert_eq!(img.width, 240.0);
                assert_eq!(img.height, 160.0);
                assert_eq!(img.layers.len(), 3);
            }
            _ => panic!("expected image"),
        }
    }

    #[test]
    fn timeline_combines_modalities_and_rejects_empty() {
        assert_eq!(
            compose_documents(&[], ComposeMode::Overlay),
            Err(ComposeError::EmptyInput)
        );
        let img = make_image(64, 64);
        let audio = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Audio,
            ..CreateDocumentOptions::default()
        });
        match compose_documents(&[img, audio], ComposeMode::Timeline)
            .expect("timeline should succeed")
        {
            QwenSvgDocument::MultiModal { images, audios, .. } => {
                assert_eq!(images.len(), 1);
                assert_eq!(audios.len(), 1);
            }
            _ => panic!("expected multimodal document"),
        }
    }
}
