//! Qwen-SVG Core Library
//!
//! Core types, SVG parsing, and serialization for Qwen-SVG format.

pub mod audio;
pub mod compose;
pub mod diff;
pub mod document;
pub mod edit;
pub mod extract;
pub mod geometry;
mod impls;
pub mod parser;
pub mod render;
pub mod serializer;
pub mod text;
pub mod types;
pub mod validation;
pub mod video;
pub mod video_export;

pub use document::{create_document, validate_create_options, CreateDocumentOptions, DocumentKind};
pub use parser::{parse_path_data, parse_qwen_svg, path_data_to_string, ParseError, Result};
pub use render::{render_png, render_svg_png, RenderError, RenderOptions};
pub use serializer::document_to_svg;
pub use types::*;
pub use validation::{validate_document, ValidationReport};
