//! Unified edit-operation contract shared by the CLI (`--ops-file`/`--ops-json`)
//! and the MCP `edit_svg` tool.
//!
//! The CLI and the MCP server deserialize the exact same `EditOperation`
//! enum, so both interfaces accept identical JSON payloads and execute them
//! through [`apply_operations`].

use std::collections::HashSet;

pub use crate::geometry::BooleanOpKind;
use crate::parser::parse_path_data;
use crate::types::{
    AnimatedAttribute, Animation, AnimationTiming, AnimationValues, BandBin, BandWindow, CodeAudio,
    CodeImage, CodeVideo, CosineBin, CosineWindow, EasingFunction, Element, ElementId, FillMode,
    Layer, Paint, PathData, PlaybackDirection, QwenSvgDocument, RepeatCount, Style, Transform,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A single edit operation, tagged by `type` in JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EditOperation {
    AddPath {
        layer_id: String,
        path_data: String,
        style: Option<StyleParams>,
    },
    RemovePath {
        element_id: String,
    },
    UpdatePath {
        element_id: String,
        path_data: String,
    },
    SetFill {
        element_id: String,
        fill: PaintParams,
    },
    SetStroke {
        element_id: String,
        stroke: PaintParams,
    },
    SetOpacity {
        element_id: String,
        opacity: f32,
    },
    SetTransform {
        element_id: String,
        transform: TransformParams,
    },
    Group {
        element_ids: Vec<String>,
        group_id: String,
    },
    Ungroup {
        group_id: String,
    },
    AddLayer {
        name: String,
    },
    RemoveLayer {
        layer_id: String,
    },
    AddAnimation {
        target_id: String,
        animation: AnimationParams,
    },
    AddText {
        layer_id: String,
        text: TextParams,
    },
    BooleanOp {
        left_id: String,
        right_id: String,
        operation: BooleanOpKind,
    },
    SimplifyPath {
        element_id: String,
        /// Max deviation tolerance in SVG user units (default 1.0).
        tolerance: Option<f32>,
    },
    AddCosineWindow {
        window: CosineWindowParams,
    },
    AddBandWindow {
        window: BandWindowParams,
    },
}

/// Inline style payload for edit operations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct StyleParams {
    pub fill: Option<PaintParams>,
    pub stroke: Option<PaintParams>,
    pub stroke_width: Option<f32>,
    pub opacity: Option<f32>,
}

/// Paint reference: solid color, gradient/pattern id, or none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PaintParams {
    Color { color: String },
    GradientRef { id: String },
    PatternRef { id: String },
    None,
}

/// Affine transform as a 6-element matrix `[a, b, c, d, e, f]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct TransformParams {
    pub matrix: [f32; 6],
}

/// SMIL animation payload for `add_animation`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct AnimationParams {
    pub attribute: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub values: Option<Vec<String>>,
    pub begin: f32,
    pub dur: f32,
    pub repeat_count: String,
    pub fill: String,
}

/// Text payload for `add_text`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct TextParams {
    pub x: f32,
    pub y: f32,
    pub content: String,
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
    pub style: Option<StyleParams>,
}

/// Cosine audio window payload for `add_cosine_window`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CosineWindowParams {
    pub at_seconds: f32,
    pub gain_offset_db: f32,
    pub bins: Vec<CosineBinParams>,
}

/// Single cosine bin: frequency index and quantized coefficient.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CosineBinParams {
    pub index: u32,
    pub coefficient: i16,
}

/// Band audio window payload for `add_band_window`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct BandWindowParams {
    pub at_seconds: f32,
    pub gain_db: f32,
    pub envelope: Vec<BandBinParams>,
}

/// Single band bin: frequency index and energy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct BandBinParams {
    pub index: u32,
    pub energy: f32,
}

/// Result of applying a batch of edit operations.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct EditOutcome {
    /// Number of operations successfully applied.
    pub applied: usize,
    /// Per-operation failures, in batch order.
    pub failures: Vec<EditFailure>,
    /// Ids generated by the batch (e.g. `path-N` from `add_path`,
    /// `layer-N` from `add_layer`), in creation order.
    pub created_ids: Vec<String>,
}

/// A single failed operation inside a batch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct EditFailure {
    /// Position of the operation in the submitted batch.
    pub index: usize,
    /// Snake-case operation tag (e.g. `set_fill`).
    pub operation: String,
    pub message: String,
}

fn operation_tag(operation: &EditOperation) -> &'static str {
    match operation {
        EditOperation::AddPath { .. } => "add_path",
        EditOperation::RemovePath { .. } => "remove_path",
        EditOperation::UpdatePath { .. } => "update_path",
        EditOperation::SetFill { .. } => "set_fill",
        EditOperation::SetStroke { .. } => "set_stroke",
        EditOperation::SetOpacity { .. } => "set_opacity",
        EditOperation::SetTransform { .. } => "set_transform",
        EditOperation::Group { .. } => "group",
        EditOperation::Ungroup { .. } => "ungroup",
        EditOperation::AddLayer { .. } => "add_layer",
        EditOperation::RemoveLayer { .. } => "remove_layer",
        EditOperation::AddAnimation { .. } => "add_animation",
        EditOperation::AddText { .. } => "add_text",
        EditOperation::BooleanOp { .. } => "boolean_op",
        EditOperation::SimplifyPath { .. } => "simplify_path",
        EditOperation::AddCosineWindow { .. } => "add_cosine_window",
        EditOperation::AddBandWindow { .. } => "add_band_window",
    }
}

/// Applies a batch of edit operations to a document, reporting per-operation
/// failures instead of aborting the batch.
///
/// Element/layer operations require an image-like document (image, video or
/// language); audio documents only accept window operations. For multimodal
/// documents, audio window operations target the first audio track and
/// layer/element operations target the first visual section (image, video,
/// or language). Successfully applied operations mutate the document in place.
pub fn apply_operations(
    document: &mut QwenSvgDocument,
    operations: &[EditOperation],
) -> EditOutcome {
    match document {
        QwenSvgDocument::Audio(audio) => apply_audio_operations(audio, operations),
        QwenSvgDocument::MultiModal {
            images,
            videos,
            languages,
            audios,
        } => {
            let mut outcome = EditOutcome::default();
            for (index, operation) in operations.iter().enumerate() {
                let result = match operation {
                    EditOperation::AddCosineWindow { .. } | EditOperation::AddBandWindow { .. } => {
                        match audios.first_mut() {
                            Some(audio) => apply_audio_operation(audio, operation),
                            None => Err("multimodal document has no audio track".to_string()),
                        }
                    }
                    EditOperation::AddAnimation {
                        target_id,
                        animation,
                    } => match videos.first_mut() {
                        Some(video) => apply_add_animation(video, target_id, animation),
                        None => Err("multimodal document has no video section".to_string()),
                    },
                    _ => match first_visual_mut(images, videos, languages) {
                        Some(image) => apply_layer_operation(image, operation),
                        None => Err("multimodal document has no visual section".to_string()),
                    },
                };
                record_outcome(&mut outcome, index, operation, result);
            }
            outcome
        }
        QwenSvgDocument::Video(video) => {
            let mut outcome = EditOutcome::default();
            for (index, operation) in operations.iter().enumerate() {
                let result = match operation {
                    EditOperation::AddAnimation {
                        target_id,
                        animation,
                    } => apply_add_animation(video, target_id, animation),
                    _ => apply_layer_operation(&mut video.base_image, operation),
                };
                record_outcome(&mut outcome, index, operation, result);
            }
            outcome
        }
        QwenSvgDocument::Image(_) | QwenSvgDocument::Language(_) => {
            let image = match document {
                QwenSvgDocument::Image(image) => image,
                QwenSvgDocument::Language(language) => &mut language.base_image,
                _ => unreachable!("matched above"),
            };
            apply_layer_operations(image, operations)
        }
    }
}

fn first_visual_mut<'a>(
    images: &'a mut [CodeImage],
    videos: &'a mut [crate::types::CodeVideo],
    languages: &'a mut [crate::types::CodeLanguage],
) -> Option<&'a mut CodeImage> {
    images
        .first_mut()
        .or_else(|| videos.first_mut().map(|video| &mut video.base_image))
        .or_else(|| {
            languages
                .first_mut()
                .map(|language| &mut language.base_image)
        })
}

fn record_outcome(
    outcome: &mut EditOutcome,
    index: usize,
    operation: &EditOperation,
    result: LayerOpResult,
) {
    match result {
        Ok(Some(created_id)) => {
            outcome.applied += 1;
            outcome.created_ids.push(created_id);
        }
        Ok(None) => outcome.applied += 1,
        Err(message) => outcome.failures.push(EditFailure {
            index,
            operation: operation_tag(operation).to_string(),
            message,
        }),
    }
}

fn apply_layer_operations(image: &mut CodeImage, operations: &[EditOperation]) -> EditOutcome {
    let mut outcome = EditOutcome::default();
    for (index, operation) in operations.iter().enumerate() {
        let result = apply_layer_operation(image, operation);
        record_outcome(&mut outcome, index, operation, result);
    }
    outcome
}

type LayerOpResult = Result<Option<String>, String>;

fn apply_layer_operation(image: &mut CodeImage, operation: &EditOperation) -> LayerOpResult {
    match operation {
        EditOperation::AddPath {
            layer_id,
            path_data,
            style,
        } => {
            let data = parse_path_data(path_data).map_err(|error| error.to_string())?;
            let resolved_style = style_from_params(style.as_ref())?;
            let id = generate_unique_id(image, "path");
            let created_id = id.0.clone();
            let layer = find_layer_mut(&mut image.layers, layer_id)
                .ok_or_else(|| format!("layer '{layer_id}' not found"))?;
            layer.elements.push(Element::Path {
                id,
                data,
                style: resolved_style,
            });
            Ok(Some(created_id))
        }
        EditOperation::RemovePath { element_id } => {
            if remove_element_by_id(&mut image.layers, element_id).is_some() {
                Ok(None)
            } else {
                Err(format!("element '{element_id}' not found"))
            }
        }
        EditOperation::UpdatePath {
            element_id,
            path_data,
        } => {
            let data = parse_path_data(path_data).map_err(|error| error.to_string())?;
            match with_element_in_layers(&mut image.layers, element_id)? {
                Element::Path { data: existing, .. } => {
                    *existing = data;
                    Ok(None)
                }
                _ => Err(format!("element '{element_id}' is not a path")),
            }
        }
        EditOperation::SetFill { element_id, fill } => {
            let paint = paint_from_params(fill)
                .map_err(|message| format!("invalid fill for element '{element_id}': {message}"))?;
            with_element_style(&mut image.layers, element_id, move |style| {
                style.fill = paint;
            })?;
            Ok(None)
        }
        EditOperation::SetStroke { element_id, stroke } => {
            let paint = paint_from_params(stroke).map_err(|message| {
                format!("invalid stroke for element '{element_id}': {message}")
            })?;
            with_element_style(&mut image.layers, element_id, move |style| {
                style.stroke = paint;
            })?;
            Ok(None)
        }
        EditOperation::SetOpacity {
            element_id,
            opacity,
        } => {
            validate_opacity(*opacity)?;
            with_element_style(&mut image.layers, element_id, |style| {
                style.opacity = *opacity;
            })?;
            Ok(None)
        }
        EditOperation::SetTransform {
            element_id,
            transform,
        } => {
            let matrix = transform.matrix;
            with_element_style(&mut image.layers, element_id, move |style| {
                style.transform = Transform(matrix);
            })?;
            Ok(None)
        }
        EditOperation::Group {
            element_ids,
            group_id,
        } => {
            if image.layers.is_empty() {
                return Err("document has no layers".to_string());
            }
            if id_exists_in_image(image, group_id) {
                return Err(format!("element id '{group_id}' already exists"));
            }
            let mut unique_ids = HashSet::with_capacity(element_ids.len());
            for id in element_ids {
                if !unique_ids.insert(id.as_str()) {
                    return Err(format!("duplicate element id '{id}' in group operation"));
                }
                if !element_exists_in_layers(&image.layers, id) {
                    return Err(format!("element '{id}' not found"));
                }
            }
            for id in element_ids {
                if has_selected_ancestor(&image.layers, id, &unique_ids) {
                    return Err(format!(
                        "element '{id}' is nested inside another element being grouped"
                    ));
                }
            }
            let mut children = Vec::with_capacity(element_ids.len());
            for id in element_ids {
                let element = remove_element_by_id(&mut image.layers, id)
                    .ok_or_else(|| format!("element '{id}' disappeared during grouping"))?;
                children.push(element);
            }
            let target = image
                .layers
                .first_mut()
                .ok_or_else(|| "document has no layers".to_string())?;
            target.elements.push(Element::Group {
                id: ElementId::new(group_id.clone()),
                children,
                style: Style::default(),
            });
            Ok(None)
        }
        EditOperation::Ungroup { group_id } => {
            for layer in &mut image.layers {
                if ungroup_in(&mut layer.elements, group_id) {
                    return Ok(None);
                }
            }
            Err(format!("group '{group_id}' not found"))
        }
        EditOperation::AddLayer { name } => {
            let id = generate_unique_id(image, "layer");
            let created_id = id.0.clone();
            image.layers.push(Layer {
                id,
                name: name.clone(),
                visible: true,
                locked: false,
                opacity: 1.0,
                elements: Vec::new(),
            });
            Ok(Some(created_id))
        }
        EditOperation::RemoveLayer { layer_id } => {
            let position = image
                .layers
                .iter()
                .position(|layer| layer.id.0 == *layer_id)
                .ok_or_else(|| format!("layer '{layer_id}' not found"))?;
            image.layers.remove(position);
            Ok(None)
        }
        EditOperation::BooleanOp {
            left_id,
            right_id,
            operation,
        } => {
            if left_id == right_id {
                return Err(format!(
                    "boolean_op requires distinct elements (got '{left_id}' for both sides)"
                ));
            }
            let left = read_path_data(&image.layers, left_id)?;
            let right = read_path_data(&image.layers, right_id)?;
            let combined = crate::geometry::boolean_op(&left, &right, *operation)
                .map_err(|error| error.to_string())?;

            // The result replaces the left element; the right one is consumed.
            let left_element = with_element_in_layers(&mut image.layers, left_id)?;
            match left_element {
                Element::Path { data, .. } => *data = combined,
                _ => return Err(format!("element '{left_id}' is not a path")),
            }
            remove_element_by_id(&mut image.layers, right_id);
            Ok(None)
        }
        EditOperation::SimplifyPath {
            element_id,
            tolerance,
        } => {
            let data = read_path_data(&image.layers, element_id)?;
            let simplified = crate::geometry::simplify_path(&data, tolerance.unwrap_or(1.0));
            let element = with_element_in_layers(&mut image.layers, element_id)?;
            match element {
                Element::Path { data: existing, .. } => *existing = simplified,
                _ => return Err(format!("element '{element_id}' is not a path")),
            }
            Ok(None)
        }
        EditOperation::AddAnimation { .. } => {
            Err("add_animation requires a video document".to_string())
        }
        EditOperation::AddText { layer_id, text } => {
            if let Some(size) = text.font_size {
                if !size.is_finite() || size <= 0.0 {
                    return Err(format!(
                        "font_size must be finite and greater than zero (got {size})"
                    ));
                }
            }
            let resolved_style = style_from_params(text.style.as_ref())?;
            let id = generate_unique_id(image, "text");
            let created_id = id.0.clone();
            let layer = find_layer_mut(&mut image.layers, layer_id)
                .ok_or_else(|| format!("layer '{layer_id}' not found"))?;
            layer.elements.push(Element::Text {
                id,
                x: text.x,
                y: text.y,
                content: text.content.clone(),
                style: resolved_style,
                font_family: text.font_family.clone(),
                font_size: text.font_size,
                font_weight: None,
                text_anchor: None,
                dominant_baseline: None,
            });
            Ok(Some(created_id))
        }
        EditOperation::AddCosineWindow { .. } | EditOperation::AddBandWindow { .. } => {
            Err("audio windows require an audio document".to_string())
        }
    }
}

fn apply_add_animation(
    video: &mut CodeVideo,
    target_id: &str,
    params: &AnimationParams,
) -> LayerOpResult {
    if !params.dur.is_finite() || params.dur <= 0.0 {
        return Err(format!(
            "animation duration must be finite and greater than zero (got {})",
            params.dur
        ));
    }
    let attribute = match params.attribute.trim().to_ascii_lowercase().as_str() {
        "transform" => AnimatedAttribute::Transform,
        "opacity" => AnimatedAttribute::Opacity,
        "fill" => AnimatedAttribute::Fill,
        "stroke" => AnimatedAttribute::Stroke,
        "x" => AnimatedAttribute::X,
        "y" => AnimatedAttribute::Y,
        "width" => AnimatedAttribute::Width,
        "height" => AnimatedAttribute::Height,
        "d" => AnimatedAttribute::D,
        "offset-distance" | "offset_distance" => AnimatedAttribute::OffsetDistance,
        "offset-rotate" | "offset_rotate" => AnimatedAttribute::OffsetRotate,
        other => AnimatedAttribute::Custom(other.to_string()),
    };
    let values = if let Some(list) = &params.values {
        if list.is_empty() {
            return Err("animation values list must not be empty".to_string());
        }
        AnimationValues::Values {
            values: list.clone(),
        }
    } else if let (Some(from), Some(to)) = (&params.from, &params.to) {
        AnimationValues::FromTo {
            from: from.clone(),
            to: to.clone(),
        }
    } else {
        return Err("animation requires either 'values' or both 'from' and 'to'".to_string());
    };
    let repeat_count = if params.repeat_count.eq_ignore_ascii_case("indefinite") {
        RepeatCount::Indefinite
    } else {
        let count: u32 = params.repeat_count.parse().map_err(|_| {
            format!(
                "invalid repeat_count '{}' (expected integer or 'indefinite')",
                params.repeat_count
            )
        })?;
        RepeatCount::Count(count)
    };
    let fill = match params.fill.trim().to_ascii_lowercase().as_str() {
        "forwards" | "freeze" => FillMode::Forwards,
        "backwards" => FillMode::Backwards,
        "both" => FillMode::Both,
        "remove" => FillMode::Remove,
        _ => FillMode::None,
    };
    let id = generate_unique_id(&video.base_image, "anim");
    let created_id = id.0.clone();
    video.animations.push(Animation {
        id,
        target: ElementId::new(target_id.to_string()),
        attribute,
        values,
        timing: AnimationTiming {
            begin: params.begin,
            dur: params.dur,
            end: None,
            repeat_count,
            fill,
            easing: EasingFunction::Linear,
            direction: PlaybackDirection::Normal,
        },
    });
    Ok(Some(created_id))
}

fn apply_audio_operations(audio: &mut CodeAudio, operations: &[EditOperation]) -> EditOutcome {
    let mut outcome = EditOutcome::default();
    for (index, operation) in operations.iter().enumerate() {
        let result = apply_audio_operation(audio, operation);
        record_outcome(&mut outcome, index, operation, result);
    }
    outcome
}

fn apply_audio_operation(audio: &mut CodeAudio, operation: &EditOperation) -> LayerOpResult {
    match operation {
        EditOperation::AddCosineWindow { window } => {
            audio.cosines.push(CosineWindow {
                at_seconds: window.at_seconds,
                gain_offset_db: window.gain_offset_db,
                bins: window
                    .bins
                    .iter()
                    .map(|bin| CosineBin {
                        index: bin.index,
                        coefficient: bin.coefficient,
                    })
                    .collect(),
            });
            Ok(None)
        }
        EditOperation::AddBandWindow { window } => {
            audio.bands.push(BandWindow {
                at_seconds: window.at_seconds,
                gain_db: window.gain_db,
                envelope: window
                    .envelope
                    .iter()
                    .map(|bin| BandBin {
                        index: bin.index,
                        energy: bin.energy,
                    })
                    .collect(),
            });
            Ok(None)
        }
        _ => Err(format!(
            "{} requires an image-like document (image/video/language)",
            operation_tag(operation)
        )),
    }
}

fn find_layer_mut<'a>(layers: &'a mut [Layer], layer_id: &str) -> Option<&'a mut Layer> {
    layers.iter_mut().find(|layer| layer.id.0 == layer_id)
}

fn element_id(element: &Element) -> &str {
    crate::validation::element_id(element).0.as_str()
}

fn generate_unique_id(image: &CodeImage, prefix: &str) -> ElementId {
    loop {
        let candidate = ElementId::generate(prefix);
        if !id_exists_in_image(image, &candidate.0) {
            return candidate;
        }
    }
}

fn id_exists_in_image(image: &CodeImage, id: &str) -> bool {
    let key = ElementId::new(id);
    if image.defs.linear_gradients.contains_key(&key)
        || image.defs.radial_gradients.contains_key(&key)
        || image.defs.clip_paths.contains_key(&key)
        || image.defs.masks.contains_key(&key)
        || image.defs.filters.contains_key(&key)
        || image.defs.patterns.contains_key(&key)
    {
        return true;
    }
    image
        .layers
        .iter()
        .any(|layer| layer.id.0 == id || find_element_ref(&layer.elements, id).is_some())
}

fn element_exists_in_layers(layers: &[Layer], id: &str) -> bool {
    layers
        .iter()
        .any(|layer| find_element_ref(&layer.elements, id).is_some())
}

fn find_element_ref<'a>(elements: &'a [Element], id: &str) -> Option<&'a Element> {
    for element in elements {
        if element_id(element) == id {
            return Some(element);
        }
        if let Element::Group { children, .. } = element {
            if let Some(found) = find_element_ref(children, id) {
                return Some(found);
            }
        }
    }
    None
}

fn has_selected_ancestor(layers: &[Layer], target_id: &str, selected: &HashSet<&str>) -> bool {
    fn visit(elements: &[Element], target_id: &str, selected: &HashSet<&str>, under: bool) -> bool {
        for element in elements {
            let id = element_id(element);
            if id == target_id {
                return under;
            }
            if let Element::Group { children, .. } = element {
                let child_under = under || selected.contains(id);
                if visit(children, target_id, selected, child_under) {
                    return true;
                }
            }
        }
        false
    }
    layers
        .iter()
        .any(|layer| visit(&layer.elements, target_id, selected, false))
}

fn find_element_mut<'a>(elements: &'a mut [Element], id: &str) -> Option<&'a mut Element> {
    for element in elements {
        if element_id(element) == id {
            return Some(element);
        }
        if let Element::Group { children, .. } = element {
            if let Some(found) = find_element_mut(children, id) {
                return Some(found);
            }
        }
    }
    None
}

fn remove_element_by_id(layers: &mut [Layer], id: &str) -> Option<Element> {
    for layer in layers {
        if let Some(removed) = remove_in_elements(&mut layer.elements, id) {
            return Some(removed);
        }
    }
    None
}

fn remove_in_elements(elements: &mut Vec<Element>, id: &str) -> Option<Element> {
    if let Some(index) = elements
        .iter()
        .position(|element| element_id(element) == id)
    {
        return Some(elements.remove(index));
    }
    for element in elements.iter_mut() {
        if let Element::Group { children, .. } = element {
            if let Some(removed) = remove_in_elements(children, id) {
                return Some(removed);
            }
        }
    }
    None
}

fn with_element_in_layers<'a>(
    layers: &'a mut [Layer],
    id: &str,
) -> Result<&'a mut Element, String> {
    for layer in layers {
        if let Some(element) = find_element_mut(&mut layer.elements, id) {
            return Ok(element);
        }
    }
    Err(format!("element '{id}' not found"))
}

fn with_element_style(
    layers: &mut [Layer],
    id: &str,
    apply: impl FnOnce(&mut Style),
) -> Result<(), String> {
    let element = with_element_in_layers(layers, id)?;
    apply(element_style_mut(element));
    Ok(())
}

fn element_style_mut(element: &mut Element) -> &mut Style {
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

/// Clones the path data of an existing path element without removing it.
fn read_path_data(layers: &[Layer], id: &str) -> Result<PathData, String> {
    let element = layers
        .iter()
        .find_map(|layer| find_element_ref(&layer.elements, id))
        .ok_or_else(|| format!("element '{id}' not found"))?;
    match element {
        Element::Path { data, .. } => Ok(data.clone()),
        _ => Err(format!("element '{id}' is not a path")),
    }
}

fn ungroup_in(elements: &mut Vec<Element>, group_id: &str) -> bool {
    for index in 0..elements.len() {
        let is_target = matches!(&elements[index], Element::Group { id, .. } if id.0 == group_id);
        if is_target {
            let children = match elements.remove(index) {
                Element::Group { children, .. } => children,
                _ => unreachable!("checked above"),
            };
            elements.splice(index..index, children);
            return true;
        }
        if let Element::Group { children, .. } = &mut elements[index] {
            if ungroup_in(children, group_id) {
                return true;
            }
        }
    }
    false
}

fn validate_opacity(opacity: f32) -> Result<(), String> {
    if !opacity.is_finite() || !(0.0..=1.0).contains(&opacity) {
        return Err(format!(
            "opacity must be finite and within [0.0, 1.0] (got {opacity})"
        ));
    }
    Ok(())
}

fn style_from_params(params: Option<&StyleParams>) -> Result<Style, String> {
    let mut style = Style::default();
    if let Some(params) = params {
        if let Some(fill) = &params.fill {
            style.fill =
                paint_from_params(fill).map_err(|message| format!("invalid fill: {message}"))?;
        }
        if let Some(stroke) = &params.stroke {
            style.stroke = paint_from_params(stroke)
                .map_err(|message| format!("invalid stroke: {message}"))?;
        }
        if let Some(stroke_width) = params.stroke_width {
            if !stroke_width.is_finite() || stroke_width < 0.0 {
                return Err(format!(
                    "stroke_width must be finite and non-negative (got {stroke_width})"
                ));
            }
            style.stroke_width = stroke_width;
        }
        if let Some(opacity) = params.opacity {
            validate_opacity(opacity)?;
            style.opacity = opacity;
        }
    }
    Ok(style)
}

fn paint_from_params(params: &PaintParams) -> Result<Paint, String> {
    match params {
        PaintParams::Color { color } => crate::parser::parse_color(color)
            .map(Paint::Color)
            .map_err(|error| error.to_string()),
        PaintParams::GradientRef { id } => Ok(Paint::GradientRef(id.clone())),
        PaintParams::PatternRef { id } => Ok(Paint::PatternRef(id.clone())),
        PaintParams::None => Ok(Paint::None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{create_document, CreateDocumentOptions, DocumentKind};
    use crate::parser::parse_qwen_svg;
    use crate::serializer::document_to_svg;
    use crate::types::{PathCommand, PathData};

    #[test]
    fn operations_round_trip_through_json() {
        let operations = vec![
            EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 0 0 L 10 10".to_string(),
                style: Some(StyleParams {
                    fill: Some(PaintParams::Color {
                        color: "#ff0000".to_string(),
                    }),
                    stroke: None,
                    stroke_width: Some(2.0),
                    opacity: Some(0.5),
                }),
            },
            EditOperation::SetOpacity {
                element_id: "rect-1".to_string(),
                opacity: 0.25,
            },
            EditOperation::Group {
                element_ids: vec!["rect-1".to_string(), "rect-2".to_string()],
                group_id: "group-1".to_string(),
            },
        ];

        let json = serde_json::to_string(&operations).expect("operations should serialize");
        let parsed: Vec<EditOperation> =
            serde_json::from_str(&json).expect("operations should deserialize");
        assert_eq!(parsed, operations);
    }

    #[test]
    fn operations_use_snake_case_type_tags() {
        let json = serde_json::to_value(EditOperation::RemoveLayer {
            layer_id: "layer-9".to_string(),
        })
        .expect("operation should serialize");
        assert_eq!(json["type"], "remove_layer");
        assert_eq!(json["layer_id"], "layer-9");
    }
    // ---- apply_operations ----

    fn image_document() -> QwenSvgDocument {
        create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: 512,
            height: 512,
            ..CreateDocumentOptions::default()
        })
    }

    fn add_rect(document: &mut QwenSvgDocument, id: &str) {
        let image = match document {
            QwenSvgDocument::Image(image) => image,
            _ => panic!("expected image document"),
        };
        image.layers[0].elements.push(Element::Rect {
            id: ElementId::new(id),
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 50.0,
            rx: None,
            ry: None,
            style: Style::default(),
        });
    }

    #[test]
    fn set_fill_and_opacity_mutate_element_style() {
        let mut document = image_document();
        add_rect(&mut document, "rect-1");

        let outcome = apply_operations(
            &mut document,
            &[
                EditOperation::SetFill {
                    element_id: "rect-1".to_string(),
                    fill: PaintParams::Color {
                        color: "#ff0000".to_string(),
                    },
                },
                EditOperation::SetOpacity {
                    element_id: "rect-1".to_string(),
                    opacity: 0.5,
                },
            ],
        );

        assert_eq!(outcome.applied, 2);
        assert!(outcome.failures.is_empty());
        assert!(outcome.created_ids.is_empty());

        let svg = document_to_svg(&document);
        assert!(svg.contains("fill=\"#ff0000\""));
        assert!(svg.contains("opacity=\"0.5\""));
    }

    #[test]
    fn set_transform_writes_matrix() {
        let mut document = image_document();
        add_rect(&mut document, "rect-1");

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::SetTransform {
                element_id: "rect-1".to_string(),
                transform: TransformParams {
                    matrix: [1.0, 0.0, 0.0, 1.0, 30.0, 40.0],
                },
            }],
        );

        assert_eq!(outcome.applied, 1);
        let svg = document_to_svg(&document);
        assert!(svg.contains("transform=\"matrix(1,0,0,1,30,40)\""));
    }

    #[test]
    fn update_path_replaces_path_data() {
        let mut document = image_document();
        let image = match &mut document {
            QwenSvgDocument::Image(image) => image,
            _ => unreachable!(),
        };
        image.layers[0].elements.push(Element::Path {
            id: ElementId::new("path-1"),
            data: parse_path_data("M 0 0 L 1 1").expect("path should parse"),
            style: Style::default(),
        });

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::UpdatePath {
                element_id: "path-1".to_string(),
                path_data: "M 5 5 L 10 10 L 20 10 Z".to_string(),
            }],
        );

        assert_eq!(outcome.applied, 1);
        let svg = document_to_svg(&document);
        assert!(svg.contains("d=\"M 5 5 L 10 10 L 20 10 Z\""));
    }

    #[test]
    fn add_and_remove_path_round_trip() {
        let mut document = image_document();

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 0 0 C 10 0 10 10 0 10 Z".to_string(),
                style: Some(StyleParams {
                    fill: Some(PaintParams::GradientRef {
                        id: "grad-1".to_string(),
                    }),
                    stroke: None,
                    stroke_width: Some(2.0),
                    opacity: None,
                }),
            }],
        );
        assert_eq!(outcome.applied, 1);

        assert_eq!(outcome.created_ids.len(), 1);
        let created_path_id = outcome.created_ids[0].clone();
        assert!(created_path_id.starts_with("path-"));

        let svg = document_to_svg(&document);
        assert!(svg.contains("url(#grad-1)"));
        assert!(svg.contains("stroke-width=\"2\""));

        let reparsed = parse_qwen_svg(&svg).expect("edited SVG should parse");
        let image = match &reparsed {
            QwenSvgDocument::Image(image) => image,
            _ => panic!("expected image document"),
        };
        assert_eq!(image.layers[0].elements.len(), 1);

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::RemovePath {
                element_id: created_path_id,
            }],
        );
        assert_eq!(outcome.applied, 1);
        let image = match &document {
            QwenSvgDocument::Image(image) => image,
            _ => unreachable!(),
        };
        assert!(image.layers[0].elements.is_empty());
    }

    #[test]
    fn group_and_ungroup_round_trip() {
        let mut document = image_document();
        add_rect(&mut document, "rect-1");
        add_rect(&mut document, "rect-2");

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::Group {
                element_ids: vec!["rect-1".to_string(), "rect-2".to_string()],
                group_id: "group-1".to_string(),
            }],
        );
        assert_eq!(outcome.applied, 1);

        {
            let image = match &document {
                QwenSvgDocument::Image(image) => image,
                _ => unreachable!(),
            };
            assert_eq!(image.layers[0].elements.len(), 1);
            assert!(matches!(
                &image.layers[0].elements[0],
                Element::Group { children, .. } if children.len() == 2
            ));
        }

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::Ungroup {
                group_id: "group-1".to_string(),
            }],
        );
        assert_eq!(outcome.applied, 1);

        let image = match &document {
            QwenSvgDocument::Image(image) => image,
            _ => unreachable!(),
        };
        assert_eq!(image.layers[0].elements.len(), 2);
    }

    #[test]
    fn add_and_remove_layer() {
        let mut document = image_document();

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::AddLayer {
                name: "Background".to_string(),
            }],
        );
        assert_eq!(outcome.applied, 1);
        assert_eq!(outcome.created_ids.len(), 1);
        assert_ne!(
            outcome.created_ids[0], "layer-1",
            "new layer id must not collide with existing layer-1"
        );
        let layer_id = outcome.created_ids[0].clone();

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::RemoveLayer {
                layer_id: layer_id.clone(),
            }],
        );
        assert_eq!(outcome.applied, 1);

        let image = match &document {
            QwenSvgDocument::Image(image) => image,
            _ => unreachable!(),
        };
        assert_eq!(image.layers.len(), 1);
    }

    #[test]
    fn failures_report_missing_elements_without_aborting_batch() {
        let mut document = image_document();
        add_rect(&mut document, "rect-1");

        let outcome = apply_operations(
            &mut document,
            &[
                EditOperation::SetOpacity {
                    element_id: "missing".to_string(),
                    opacity: 0.5,
                },
                EditOperation::SetOpacity {
                    element_id: "rect-1".to_string(),
                    opacity: 0.25,
                },
                EditOperation::UpdatePath {
                    element_id: "rect-1".to_string(),
                    path_data: "M 0 0".to_string(),
                },
            ],
        );

        assert_eq!(outcome.applied, 1);
        assert_eq!(outcome.failures.len(), 2);
        assert_eq!(outcome.failures[0].index, 0);
        assert_eq!(outcome.failures[0].operation, "set_opacity");
        assert!(outcome.failures[0].message.contains("not found"));
        assert_eq!(outcome.failures[1].index, 2);
        assert!(outcome.failures[1].message.contains("is not a path"));
    }

    #[test]
    fn boolean_op_unions_two_paths_and_consumes_right() {
        let mut document = image_document();
        let image = match &mut document {
            QwenSvgDocument::Image(image) => image,
            _ => unreachable!(),
        };
        image.layers[0].elements.push(Element::Path {
            id: ElementId::new("left"),
            data: parse_path_data("M 0 0 L 10 0 L 10 10 L 0 10 Z").expect("path should parse"),
            style: Style::default(),
        });
        image.layers[0].elements.push(Element::Path {
            id: ElementId::new("right"),
            data: parse_path_data("M 5 0 L 15 0 L 15 10 L 5 10 Z").expect("path should parse"),
            style: Style::default(),
        });

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::BooleanOp {
                left_id: "left".to_string(),
                right_id: "right".to_string(),
                operation: BooleanOpKind::Union,
            }],
        );

        assert_eq!(outcome.applied, 1, "failures: {:?}", outcome.failures);
        let image = match &document {
            QwenSvgDocument::Image(image) => image,
            _ => unreachable!(),
        };
        assert_eq!(
            image.layers[0].elements.len(),
            1,
            "right should be consumed"
        );
        match &image.layers[0].elements[0] {
            Element::Path { id, data, .. } => {
                assert_eq!(id.0, "left", "result keeps the left id");
                // The union spans the combined bounding box (0..15).
                let xs: Vec<f32> = data
                    .commands
                    .iter()
                    .filter_map(|command| match command {
                        PathCommand::Move { x, .. } => Some(*x),
                        PathCommand::Curve { x, .. } => Some(*x),
                        _ => None,
                    })
                    .collect();
                let max_x = xs.iter().cloned().fold(f32::MIN, f32::max);
                assert!(
                    (max_x - 15.0).abs() < 0.1,
                    "union should reach x=15, got {max_x}"
                );
            }
            _ => panic!("expected a path element"),
        }
    }

    #[test]
    fn simplify_path_reduces_commands() {
        let mut document = image_document();
        let image = match &mut document {
            QwenSvgDocument::Image(image) => image,
            _ => unreachable!(),
        };
        // Dense polyline with near-collinear points.
        let mut commands = vec![PathCommand::Move {
            x: 0.0,
            y: 0.0,
            relative: false,
        }];
        for index in 1..=30 {
            commands.push(PathCommand::Line {
                x: index as f32,
                y: (index as f32 * 0.05).sin(),
                relative: false,
            });
        }
        commands.push(PathCommand::Close);
        image.layers[0].elements.push(Element::Path {
            id: ElementId::new("dense"),
            data: PathData {
                commands,
                raw: None,
            },
            style: Style::default(),
        });

        let before = match &document {
            QwenSvgDocument::Image(image) => match &image.layers[0].elements[0] {
                Element::Path { data, .. } => data.commands.len(),
                _ => unreachable!(),
            },
            _ => unreachable!(),
        };

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::SimplifyPath {
                element_id: "dense".to_string(),
                tolerance: Some(0.5),
            }],
        );

        assert_eq!(outcome.applied, 1, "failures: {:?}", outcome.failures);
        let after = match &document {
            QwenSvgDocument::Image(image) => match &image.layers[0].elements[0] {
                Element::Path { data, .. } => data.commands.len(),
                _ => unreachable!(),
            },
            _ => unreachable!(),
        };
        assert!(
            after < before,
            "simplify should reduce commands: {after} vs {before}"
        );
    }

    #[test]
    fn audio_documents_accept_window_operations_only() {
        let mut document = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Audio,
            ..CreateDocumentOptions::default()
        });

        let outcome = apply_operations(
            &mut document,
            &[
                EditOperation::AddCosineWindow {
                    window: CosineWindowParams {
                        at_seconds: 0.5,
                        gain_offset_db: -3.0,
                        bins: vec![CosineBinParams {
                            index: 4,
                            coefficient: 1200,
                        }],
                    },
                },
                EditOperation::SetOpacity {
                    element_id: "rect-1".to_string(),
                    opacity: 0.5,
                },
            ],
        );

        assert_eq!(outcome.applied, 1);
        assert_eq!(outcome.failures.len(), 1);
        assert!(outcome.failures[0].message.contains("image-like document"));

        match &document {
            QwenSvgDocument::Audio(audio) => {
                assert_eq!(audio.cosines.len(), 1);
                assert_eq!(audio.cosines[0].bins[0].coefficient, 1200);
            }
            _ => panic!("expected audio document"),
        }
    }

    #[test]
    fn group_rejects_duplicates_and_collisions_without_mutating() {
        let mut document = image_document();
        let added = apply_operations(
            &mut document,
            &[EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 0 0 L 10 10 Z".to_string(),
                style: None,
            }],
        );
        let id = added.created_ids[0].clone();

        let dup = apply_operations(
            &mut document,
            &[EditOperation::Group {
                element_ids: vec![id.clone(), id.clone()],
                group_id: "g-dup".to_string(),
            }],
        );
        assert_eq!(dup.applied, 0);
        assert_eq!(dup.failures.len(), 1);
        assert!(matches!(
            &document,
            QwenSvgDocument::Image(img) if img.layers[0].elements.len() == 1
        ));

        let collision = apply_operations(
            &mut document,
            &[EditOperation::Group {
                element_ids: vec![id.clone()],
                group_id: "layer-1".to_string(),
            }],
        );
        assert_eq!(collision.applied, 0);
        assert_eq!(collision.failures.len(), 1);
    }

    #[test]
    fn boolean_op_rejects_same_element_without_deleting_it() {
        let mut document = image_document();
        let added = apply_operations(
            &mut document,
            &[EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 0 0 L 10 0 L 10 10 L 0 10 Z".to_string(),
                style: None,
            }],
        );
        let id = added.created_ids[0].clone();

        let outcome = apply_operations(
            &mut document,
            &[EditOperation::BooleanOp {
                left_id: id.clone(),
                right_id: id,
                operation: BooleanOpKind::Union,
            }],
        );
        assert_eq!(outcome.applied, 0);
        assert_eq!(outcome.failures.len(), 1);
        assert!(matches!(
            &document,
            QwenSvgDocument::Image(img) if img.layers[0].elements.len() == 1
        ));
    }

    #[test]
    fn add_path_rejects_invalid_color_and_set_opacity_rejects_out_of_range() {
        let mut document = image_document();
        let bad_color = apply_operations(
            &mut document,
            &[EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 0 0 L 5 5".to_string(),
                style: Some(StyleParams {
                    fill: Some(PaintParams::Color {
                        color: "#zz0000".to_string(),
                    }),
                    stroke: None,
                    stroke_width: None,
                    opacity: None,
                }),
            }],
        );
        assert_eq!(bad_color.applied, 0);
        assert_eq!(bad_color.failures.len(), 1);

        let added = apply_operations(
            &mut document,
            &[EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 0 0 L 5 5".to_string(),
                style: None,
            }],
        );
        let id = added.created_ids[0].clone();
        let bad_opacity = apply_operations(
            &mut document,
            &[
                EditOperation::SetOpacity {
                    element_id: id.clone(),
                    opacity: 1.5,
                },
                EditOperation::SetOpacity {
                    element_id: id,
                    opacity: f32::NAN,
                },
            ],
        );
        assert_eq!(bad_opacity.applied, 0);
        assert_eq!(bad_opacity.failures.len(), 2);
    }

    #[test]
    fn multimodal_edits_visual_and_audio_sections_independently() {
        let mut document = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Multimodal,
            width: 320,
            height: 240,
            ..CreateDocumentOptions::default()
        });
        if let QwenSvgDocument::MultiModal { audios, .. } = &mut document {
            audios.push(CodeAudio::default());
        }

        let outcome = apply_operations(
            &mut document,
            &[
                EditOperation::AddPath {
                    layer_id: "layer-1".to_string(),
                    path_data: "M 0 0 L 10 10 Z".to_string(),
                    style: None,
                },
                EditOperation::AddCosineWindow {
                    window: CosineWindowParams {
                        at_seconds: 0.25,
                        gain_offset_db: -6.0,
                        bins: vec![CosineBinParams {
                            index: 21,
                            coefficient: 6,
                        }],
                    },
                },
            ],
        );
        assert_eq!(outcome.applied, 2);
        assert!(outcome.failures.is_empty());
        assert_eq!(outcome.created_ids.len(), 1);

        match &document {
            QwenSvgDocument::MultiModal { images, audios, .. } => {
                assert_eq!(images[0].layers[0].elements.len(), 1);
                assert_eq!(audios[0].cosines.len(), 1);
                assert_eq!(audios[0].cosines[0].bins[0].index, 21);
            }
            _ => panic!("expected multimodal document"),
        }
    }

    #[test]
    fn multimodal_reports_missing_audio_or_visual_section() {
        let mut no_audio = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Multimodal,
            width: 100,
            height: 100,
            ..CreateDocumentOptions::default()
        });
        let outcome = apply_operations(
            &mut no_audio,
            &[
                EditOperation::AddPath {
                    layer_id: "layer-1".to_string(),
                    path_data: "M 0 0 L 10 10".to_string(),
                    style: None,
                },
                EditOperation::AddCosineWindow {
                    window: CosineWindowParams {
                        at_seconds: 0.0,
                        gain_offset_db: 0.0,
                        bins: vec![],
                    },
                },
            ],
        );
        assert_eq!(outcome.applied, 1);
        assert_eq!(outcome.failures.len(), 1);
        assert!(outcome.failures[0].message.contains("no audio track"));

        let mut empty = QwenSvgDocument::MultiModal {
            images: vec![],
            videos: vec![],
            languages: vec![],
            audios: vec![],
        };
        let empty_outcome = apply_operations(
            &mut empty,
            &[EditOperation::AddLayer {
                name: "Extra".to_string(),
            }],
        );
        assert_eq!(empty_outcome.applied, 0);
        assert_eq!(empty_outcome.failures.len(), 1);
        assert!(empty_outcome.failures[0]
            .message
            .contains("no visual section"));
    }

    #[test]
    fn add_text_inserts_element_and_validates_font_size() {
        let mut document = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Text,
            width: 400,
            height: 200,
            ..CreateDocumentOptions::default()
        });
        let outcome = apply_operations(
            &mut document,
            &[
                EditOperation::AddText {
                    layer_id: "layer-1".to_string(),
                    text: TextParams {
                        x: 20.0,
                        y: 60.0,
                        content: "Hello Qwen-SVG".to_string(),
                        font_family: Some("Instrument Serif".to_string()),
                        font_size: Some(24.0),
                        style: None,
                    },
                },
                EditOperation::AddText {
                    layer_id: "layer-1".to_string(),
                    text: TextParams {
                        x: 20.0,
                        y: 100.0,
                        content: "Bad".to_string(),
                        font_family: None,
                        font_size: Some(-5.0),
                        style: None,
                    },
                },
            ],
        );
        assert_eq!(outcome.applied, 1);
        assert_eq!(outcome.failures.len(), 1);
        assert!(outcome.created_ids[0].starts_with("text-"));
    }

    #[test]
    fn add_animation_targets_video_and_rejects_image() {
        let mut image = image_document();
        let img_res = apply_operations(
            &mut image,
            &[EditOperation::AddAnimation {
                target_id: "path-0".to_string(),
                animation: AnimationParams {
                    attribute: "opacity".to_string(),
                    from: Some("0".to_string()),
                    to: Some("1".to_string()),
                    values: None,
                    begin: 0.0,
                    dur: 1.5,
                    repeat_count: "1".to_string(),
                    fill: "forwards".to_string(),
                },
            }],
        );
        assert_eq!(img_res.applied, 0);
        assert_eq!(img_res.failures.len(), 1);

        let mut video = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Video,
            width: 128,
            height: 128,
            duration: 2.0,
            fps: 30,
            ..CreateDocumentOptions::default()
        });
        let vid_res = apply_operations(
            &mut video,
            &[EditOperation::AddAnimation {
                target_id: "path-0".to_string(),
                animation: AnimationParams {
                    attribute: "opacity".to_string(),
                    from: Some("0".to_string()),
                    to: Some("1".to_string()),
                    values: None,
                    begin: 0.0,
                    dur: 1.5,
                    repeat_count: "indefinite".to_string(),
                    fill: "forwards".to_string(),
                },
            }],
        );
        assert_eq!(vid_res.applied, 1);
        assert!(vid_res.created_ids[0].starts_with("anim-"));
        match &video {
            QwenSvgDocument::Video(v) => assert_eq!(v.animations.len(), 1),
            _ => panic!("expected video document"),
        }
    }
}
