//! Semantic AST diff between two Qwen-SVG documents.
//!
//! Compares modality, canvas geometry, layer/element identifiers, element
//! payloads, animation counts, and audio window counts without external deps.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::types::{CodeImage, Element, QwenSvgDocument};

/// Semantic difference summary produced by [`diff_documents`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentDiff {
    pub modality_changed: bool,
    pub canvas_changed: bool,
    pub added_layers: Vec<String>,
    pub removed_layers: Vec<String>,
    pub added_elements: Vec<String>,
    pub removed_elements: Vec<String>,
    pub modified_elements: Vec<String>,
    pub animation_count_delta: isize,
    pub audio_windows_delta: isize,
}

impl DocumentDiff {
    /// Returns `true` when no semantic differences were detected.
    pub fn is_empty(&self) -> bool {
        !self.modality_changed
            && !self.canvas_changed
            && self.added_layers.is_empty()
            && self.removed_layers.is_empty()
            && self.added_elements.is_empty()
            && self.removed_elements.is_empty()
            && self.modified_elements.is_empty()
            && self.animation_count_delta == 0
            && self.audio_windows_delta == 0
    }
}

/// Computes a semantic diff from `before` to `after`.
pub fn diff_documents(before: &QwenSvgDocument, after: &QwenSvgDocument) -> DocumentDiff {
    let mut diff = DocumentDiff {
        modality_changed: before.kind_name() != after.kind_name(),
        animation_count_delta: animation_count(after) as isize - animation_count(before) as isize,
        audio_windows_delta: audio_window_count(after) as isize
            - audio_window_count(before) as isize,
        ..DocumentDiff::default()
    };

    if let (Some(img_a), Some(img_b)) = (primary_image(before), primary_image(after)) {
        diff.canvas_changed = (img_a.width - img_b.width).abs() > f32::EPSILON
            || (img_a.height - img_b.height).abs() > f32::EPSILON
            || img_a.view_box != img_b.view_box;

        let layers_a: BTreeSet<&str> = img_a.layers.iter().map(|l| l.id.0.as_str()).collect();
        let layers_b: BTreeSet<&str> = img_b.layers.iter().map(|l| l.id.0.as_str()).collect();
        diff.removed_layers = layers_a
            .difference(&layers_b)
            .map(|id| (*id).to_string())
            .collect();
        diff.added_layers = layers_b
            .difference(&layers_a)
            .map(|id| (*id).to_string())
            .collect();

        let mut elems_a: BTreeMap<&str, &Element> = BTreeMap::new();
        let mut elems_b: BTreeMap<&str, &Element> = BTreeMap::new();
        collect_elements(img_a, &mut elems_a);
        collect_elements(img_b, &mut elems_b);

        for (id, elem_a) in &elems_a {
            match elems_b.get(id) {
                None => diff.removed_elements.push((*id).to_string()),
                Some(elem_b) if elem_a != elem_b => diff.modified_elements.push((*id).to_string()),
                _ => {}
            }
        }
        for id in elems_b.keys() {
            if !elems_a.contains_key(id) {
                diff.added_elements.push((*id).to_string());
            }
        }
    }

    diff
}

fn primary_image(doc: &QwenSvgDocument) -> Option<&CodeImage> {
    match doc {
        QwenSvgDocument::Image(img) => Some(img),
        QwenSvgDocument::Video(v) => Some(&v.base_image),
        QwenSvgDocument::Language(l) => Some(&l.base_image),
        QwenSvgDocument::Audio(_) => None,
        QwenSvgDocument::MultiModal {
            images,
            videos,
            languages,
            ..
        } => images
            .first()
            .or_else(|| videos.first().map(|v| &v.base_image))
            .or_else(|| languages.first().map(|l| &l.base_image)),
    }
}

fn animation_count(doc: &QwenSvgDocument) -> usize {
    match doc {
        QwenSvgDocument::Video(v) => v.animations.len() + v.keyframes.len(),
        QwenSvgDocument::MultiModal { videos, .. } => videos
            .iter()
            .map(|v| v.animations.len() + v.keyframes.len())
            .sum(),
        _ => 0,
    }
}

fn audio_window_count(doc: &QwenSvgDocument) -> usize {
    match doc {
        QwenSvgDocument::Audio(a) => a.cosines.len() + a.bands.len(),
        QwenSvgDocument::MultiModal { audios, .. } => {
            audios.iter().map(|a| a.cosines.len() + a.bands.len()).sum()
        }
        _ => 0,
    }
}

fn collect_elements<'a>(image: &'a CodeImage, map: &mut BTreeMap<&'a str, &'a Element>) {
    fn visit<'a>(elements: &'a [Element], map: &mut BTreeMap<&'a str, &'a Element>) {
        for element in elements {
            let id = crate::validation::element_id(element).0.as_str();
            map.insert(id, element);
            if let Element::Group { children, .. } = element {
                visit(children, map);
            }
        }
    }
    for layer in &image.layers {
        visit(&layer.elements, map);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{create_document, CreateDocumentOptions, DocumentKind};
    use crate::edit::{apply_operations, CosineBinParams, CosineWindowParams, EditOperation};

    #[test]
    fn identical_documents_have_empty_diff() {
        let doc = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: 320,
            height: 240,
            ..CreateDocumentOptions::default()
        });
        assert!(diff_documents(&doc, &doc).is_empty());
    }

    #[test]
    fn detects_added_removed_and_modified_elements() {
        let mut before = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: 320,
            height: 240,
            ..CreateDocumentOptions::default()
        });
        let added = apply_operations(
            &mut before,
            &[EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 0 0 L 10 10".to_string(),
                style: None,
            }],
        );
        let id = added.created_ids[0].clone();

        let mut after = before.clone();
        apply_operations(
            &mut after,
            &[
                EditOperation::SetOpacity {
                    element_id: id.clone(),
                    opacity: 0.5,
                },
                EditOperation::AddLayer {
                    name: "Extra".to_string(),
                },
            ],
        );

        let diff = diff_documents(&before, &after);
        assert!(!diff.is_empty());
        assert_eq!(diff.modified_elements, vec![id]);
        assert_eq!(diff.added_layers.len(), 1);
        assert!(diff.removed_elements.is_empty());
    }

    #[test]
    fn detects_modality_and_audio_deltas() {
        let img = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            ..CreateDocumentOptions::default()
        });
        let mut audio = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Audio,
            ..CreateDocumentOptions::default()
        });
        apply_operations(
            &mut audio,
            &[EditOperation::AddCosineWindow {
                window: CosineWindowParams {
                    at_seconds: 0.0,
                    gain_offset_db: 0.0,
                    bins: vec![CosineBinParams {
                        index: 10,
                        coefficient: 3,
                    }],
                },
            }],
        );

        let diff = diff_documents(&img, &audio);
        assert!(diff.modality_changed);
        assert_eq!(diff.audio_windows_delta, 1);
    }
}
