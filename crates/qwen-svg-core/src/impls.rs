//! Inherent impls for core types that belong with parsing/serialization.

use crate::types::*;

impl QwenSvgDocument {
    pub fn into_image(self) -> Option<CodeImage> {
        match self {
            QwenSvgDocument::Image(img) => Some(img),
            QwenSvgDocument::Video(vid) => Some(vid.base_image),
            QwenSvgDocument::Language(lang) => Some(lang.base_image),
            _ => None,
        }
    }
}

impl Default for CodeAudio {
    fn default() -> Self {
        Self {
            sample_rate: 16000,
            window_ms: 64.0,
            hop_ms: 32.0,
            cosines: Vec::new(),
            bands: Vec::new(),
            decoder_js: String::new(),
            metadata: AudioMetadata::default(),
        }
    }
}
