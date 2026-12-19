//! Component extraction for Qwen-SVG documents.
//!
//! Shared by the CLI `extract` command and the MCP `extract_svg` tool.

use serde::{Deserialize, Serialize};

use crate::types::{
    Animation, CodeAudio, CodeImage, CodeLanguage, CodeVideo, Element, FontFace, GlyphPath,
    KeyframeRule, Layer, LinearGradient, QwenSvgDocument, RadialGradient, TextElement,
};

/// Component category to extract from a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractKind {
    All,
    Paths,
    Gradients,
    Text,
    Animations,
    Audio,
    Fonts,
    Layers,
}

/// Extracted vector path summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedPath {
    pub id: String,
    pub d: String,
}

/// Extracted gradient collection.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedGradients {
    pub linear: Vec<LinearGradient>,
    pub radial: Vec<RadialGradient>,
}

/// Extracted text and glyph-path collection.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedText {
    pub elements: Vec<TextElement>,
    pub glyphs: Vec<GlyphPath>,
}

/// Extracted animation collection.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedAnimations {
    pub animations: Vec<Animation>,
    pub keyframes: Vec<KeyframeRule>,
}

/// Extracted components returned by [`extract_assets`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedAssets {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paths: Option<Vec<ExtractedPath>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradients: Option<ExtractedGradients>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<ExtractedText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animations: Option<ExtractedAnimations>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audios: Option<Vec<CodeAudio>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fonts: Option<Vec<FontFace>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layers: Option<Vec<Layer>>,
}

/// Extracts requested components from any Qwen-SVG document variant.
pub fn extract_assets(document: &QwenSvgDocument, kind: ExtractKind) -> ExtractedAssets {
    let want = |target: ExtractKind| kind == ExtractKind::All || kind == target;
    let mut assets = ExtractedAssets::default();

    let mut paths = Vec::new();
    let mut gradients = ExtractedGradients::default();
    let mut text = ExtractedText::default();
    let mut animations = ExtractedAnimations::default();
    let mut audios = Vec::new();
    let mut fonts = Vec::new();
    let mut layers = Vec::new();

    match document {
        QwenSvgDocument::Image(img) => {
            collect_image(
                img,
                &mut paths,
                &mut gradients,
                &mut layers,
                want(ExtractKind::Paths),
                want(ExtractKind::Gradients),
                want(ExtractKind::Layers),
            );
        }
        QwenSvgDocument::Video(video) => {
            collect_video(
                video,
                &mut paths,
                &mut gradients,
                &mut animations,
                &mut layers,
                &want,
            );
        }
        QwenSvgDocument::Language(lang) => {
            collect_language(
                lang,
                &mut paths,
                &mut gradients,
                &mut text,
                &mut fonts,
                &mut layers,
                &want,
            );
        }
        QwenSvgDocument::Audio(audio) => {
            if want(ExtractKind::Audio) {
                audios.push(audio.clone());
            }
        }
        QwenSvgDocument::MultiModal {
            images,
            videos,
            languages,
            audios: audio_list,
        } => {
            for img in images {
                collect_image(
                    img,
                    &mut paths,
                    &mut gradients,
                    &mut layers,
                    want(ExtractKind::Paths),
                    want(ExtractKind::Gradients),
                    want(ExtractKind::Layers),
                );
            }
            for video in videos {
                collect_video(
                    video,
                    &mut paths,
                    &mut gradients,
                    &mut animations,
                    &mut layers,
                    &want,
                );
            }
            for lang in languages {
                collect_language(
                    lang,
                    &mut paths,
                    &mut gradients,
                    &mut text,
                    &mut fonts,
                    &mut layers,
                    &want,
                );
            }
            if want(ExtractKind::Audio) {
                audios.extend(audio_list.iter().cloned());
            }
        }
    }

    if want(ExtractKind::Paths) && !paths.is_empty() {
        assets.paths = Some(paths);
    }
    if want(ExtractKind::Gradients)
        && (!gradients.linear.is_empty() || !gradients.radial.is_empty())
    {
        assets.gradients = Some(gradients);
    }
    if want(ExtractKind::Text) && (!text.elements.is_empty() || !text.glyphs.is_empty()) {
        assets.text = Some(text);
    }
    if want(ExtractKind::Animations)
        && (!animations.animations.is_empty() || !animations.keyframes.is_empty())
    {
        assets.animations = Some(animations);
    }
    if want(ExtractKind::Audio) && !audios.is_empty() {
        assets.audios = Some(audios);
    }
    if want(ExtractKind::Fonts) && !fonts.is_empty() {
        assets.fonts = Some(fonts);
    }
    if want(ExtractKind::Layers) && !layers.is_empty() {
        assets.layers = Some(layers);
    }

    assets
}

fn collect_image(
    img: &CodeImage,
    paths: &mut Vec<ExtractedPath>,
    gradients: &mut ExtractedGradients,
    layers: &mut Vec<Layer>,
    want_paths: bool,
    want_gradients: bool,
    want_layers: bool,
) {
    if want_gradients {
        gradients
            .linear
            .extend(img.defs.linear_gradients.values().cloned());
        gradients
            .radial
            .extend(img.defs.radial_gradients.values().cloned());
    }
    for layer in &img.layers {
        if want_paths {
            for element in &layer.elements {
                collect_paths(element, paths);
            }
        }
        if want_layers {
            layers.push(layer.clone());
        }
    }
}

fn collect_video(
    video: &CodeVideo,
    paths: &mut Vec<ExtractedPath>,
    gradients: &mut ExtractedGradients,
    animations: &mut ExtractedAnimations,
    layers: &mut Vec<Layer>,
    want: &impl Fn(ExtractKind) -> bool,
) {
    collect_image(
        &video.base_image,
        paths,
        gradients,
        layers,
        want(ExtractKind::Paths),
        want(ExtractKind::Gradients),
        want(ExtractKind::Layers),
    );
    if want(ExtractKind::Animations) {
        animations
            .animations
            .extend(video.animations.iter().cloned());
        animations.keyframes.extend(video.keyframes.iter().cloned());
    }
}

fn collect_language(
    lang: &CodeLanguage,
    paths: &mut Vec<ExtractedPath>,
    gradients: &mut ExtractedGradients,
    text: &mut ExtractedText,
    fonts: &mut Vec<FontFace>,
    layers: &mut Vec<Layer>,
    want: &impl Fn(ExtractKind) -> bool,
) {
    collect_image(
        &lang.base_image,
        paths,
        gradients,
        layers,
        want(ExtractKind::Paths),
        want(ExtractKind::Gradients),
        want(ExtractKind::Layers),
    );
    if want(ExtractKind::Text) {
        text.elements.extend(lang.text_elements.iter().cloned());
        text.glyphs.extend(lang.glyph_paths.iter().cloned());
    }
    if want(ExtractKind::Fonts) {
        fonts.extend(lang.font_faces.iter().cloned());
    }
}

fn collect_paths(element: &Element, out: &mut Vec<ExtractedPath>) {
    match element {
        Element::Path { id, data, .. } => out.push(ExtractedPath {
            id: id.0.clone(),
            d: data.to_string(),
        }),
        Element::Group { children, .. } => {
            for child in children {
                collect_paths(child, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{create_document, CreateDocumentOptions, DocumentKind};
    use crate::edit::{apply_operations, EditOperation};

    #[test]
    fn extracts_paths_and_layers_from_image() {
        let mut doc = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Image,
            width: 200,
            height: 200,
            ..CreateDocumentOptions::default()
        });
        apply_operations(
            &mut doc,
            &[EditOperation::AddPath {
                layer_id: "layer-1".to_string(),
                path_data: "M 0 0 L 50 50 Z".to_string(),
                style: None,
            }],
        );

        let paths_only = extract_assets(&doc, ExtractKind::Paths);
        assert_eq!(paths_only.paths.as_ref().map(Vec::len), Some(1));
        assert!(paths_only.layers.is_none());

        let all = extract_assets(&doc, ExtractKind::All);
        assert_eq!(all.paths.as_ref().map(Vec::len), Some(1));
        assert_eq!(all.layers.as_ref().map(Vec::len), Some(1));
        assert!(all.audios.is_none());
    }

    #[test]
    fn extracts_audio_from_multimodal_document() {
        let mut doc = create_document(&CreateDocumentOptions {
            kind: DocumentKind::Multimodal,
            width: 100,
            height: 100,
            ..CreateDocumentOptions::default()
        });
        if let QwenSvgDocument::MultiModal { audios, .. } = &mut doc {
            audios.push(CodeAudio::default());
        }

        let audio = extract_assets(&doc, ExtractKind::Audio);
        assert_eq!(audio.audios.as_ref().map(Vec::len), Some(1));
        assert!(audio.paths.is_none());
    }
}
