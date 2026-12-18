//! Construction of the supported Qwen-SVG document variants.

use crate::types::{
    CodeAudio, CodeImage, CodeLanguage, CodeVideo, ElementId, Layer, QwenSvgDocument, ViewBox,
};

/// Kind of Qwen-SVG document to create.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    /// Static vector image.
    Image,
    /// Animated vector document.
    Video,
    /// Text and calligraphy document.
    Text,
    /// Audio synthesis document.
    Audio,
    /// Document containing multiple modalities.
    Multimodal,
}

/// Options used to create a new Qwen-SVG document.
#[derive(Debug, Clone, PartialEq)]
pub struct CreateDocumentOptions {
    /// Document variant.
    pub kind: DocumentKind,
    /// Canvas width in pixels.
    pub width: u32,
    /// Canvas height in pixels.
    pub height: u32,
    /// Optional title metadata.
    pub title: Option<String>,
    /// Optional description metadata.
    pub description: Option<String>,
    /// Video duration in seconds.
    pub duration: f32,
    /// Video frames per second.
    pub fps: u32,
    /// Audio sample rate in Hz.
    pub sample_rate: u32,
    /// Audio analysis window size in milliseconds.
    pub window_ms: f32,
    /// Audio analysis hop size in milliseconds.
    pub hop_ms: f32,
}

impl Default for CreateDocumentOptions {
    fn default() -> Self {
        Self {
            kind: DocumentKind::Image,
            width: 512,
            height: 512,
            title: None,
            description: None,
            duration: 5.0,
            fps: 30,
            sample_rate: 16_000,
            window_ms: 64.0,
            hop_ms: 32.0,
        }
    }
}

/// Creates a document from normalized creation options.
pub fn create_document(options: &CreateDocumentOptions) -> QwenSvgDocument {
    match options.kind {
        DocumentKind::Image => QwenSvgDocument::Image(create_image(options)),
        DocumentKind::Video => {
            let mut video = CodeVideo {
                base_image: create_image(options),
                ..CodeVideo::default()
            };
            video.timeline.fps = options.fps;
            video.timeline.duration = options.duration;
            video.metadata.title = options.title.clone();
            video.metadata.description = options.description.clone();
            QwenSvgDocument::Video(video)
        }
        DocumentKind::Text => {
            let mut language = CodeLanguage {
                base_image: create_image(options),
                ..CodeLanguage::default()
            };
            if let Some(title) = &options.title {
                language.metadata.primary_language = Some(title.clone());
            }
            QwenSvgDocument::Language(language)
        }
        DocumentKind::Audio => {
            let mut audio = CodeAudio {
                sample_rate: options.sample_rate,
                window_ms: options.window_ms,
                hop_ms: options.hop_ms,
                ..CodeAudio::default()
            };
            audio.metadata.title = options.title.clone();
            QwenSvgDocument::Audio(audio)
        }
        DocumentKind::Multimodal => QwenSvgDocument::MultiModal {
            images: vec![create_image(options)],
            videos: vec![],
            languages: vec![],
            audios: vec![],
        },
    }
}

fn create_image(options: &CreateDocumentOptions) -> CodeImage {
    let mut image = CodeImage {
        width: options.width as f32,
        height: options.height as f32,
        view_box: ViewBox {
            x: 0.0,
            y: 0.0,
            width: options.width as f32,
            height: options.height as f32,
        },
        ..CodeImage::default()
    };
    image.metadata.title = options.title.clone();
    image.metadata.description = options.description.clone();
    image.layers = vec![Layer {
        id: ElementId::new("layer-1"),
        name: "Background".to_string(),
        visible: true,
        locked: false,
        opacity: 1.0,
        elements: vec![],
    }];
    image
}
