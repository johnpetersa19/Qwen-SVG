//! Qwen-SVG Core Library
//!
//! Core types, SVG parsing, and serialization for Qwen-SVG format.

pub mod document;
pub mod svg_parser;
pub mod types;

pub use document::{create_document, CreateDocumentOptions, DocumentKind};
pub use svg_parser::{
    document_to_svg, parse_path_data, parse_qwen_svg, path_data_to_string, ParseError, Result,
};
pub use types::*;
