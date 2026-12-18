//! MCP Tools definitions

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Tool: Create a new Qwen-SVG document
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename_all = "camelCase")]
pub struct CreateSvgParams {
    /// Type of document to create
    pub r#type: String,

    /// Output file path
    pub output: String,

    /// Width in pixels
    #[serde(default = "default_width")]
    pub width: u32,

    /// Height in pixels
    #[serde(default = "default_height")]
    pub height: u32,

    /// Title/metadata
    pub title: Option<String>,

    /// Description
    pub description: Option<String>,

    /// Primary language (BCP 47) for text/language documents
    pub language: Option<String>,

    /// For video: duration in seconds
    #[serde(default = "default_duration")]
    pub duration: f32,

    /// For video: FPS
    #[serde(default = "default_fps")]
    pub fps: u32,

    /// For audio: sample rate
    #[serde(default = "default_sample_rate")]
    pub sample_rate: u32,

    /// For audio: window size in ms
    #[serde(default = "default_window_ms")]
    pub window_ms: f32,

    /// For audio: hop size in ms
    #[serde(default = "default_hop_ms")]
    pub hop_ms: f32,
}

fn default_width() -> u32 {
    512
}
fn default_height() -> u32 {
    512
}
fn default_duration() -> f32 {
    5.0
}
fn default_fps() -> u32 {
    30
}
fn default_sample_rate() -> u32 {
    16000
}
fn default_window_ms() -> f32 {
    64.0
}
fn default_hop_ms() -> f32 {
    32.0
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateSvgResult {
    pub file: String,
    pub r#type: String,
    pub success: bool,
}

/// Tool: Edit an existing Qwen-SVG document
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditSvgParams {
    /// Input file path
    pub file: String,

    /// Operations to perform
    pub operations: Vec<EditOperation>,
}

pub use qwen_svg_core::edit::{
    AnimationParams, BandBinParams, BandWindowParams, CosineBinParams, CosineWindowParams,
    EditOperation, PaintParams, StyleParams, TextParams, TransformParams,
};

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditSvgResult {
    pub file: String,
    pub operations_applied: usize,
    pub success: bool,
}

/// Tool: Validate a Qwen-SVG document
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ValidateSvgParams {
    pub file: String,
    pub strict: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ValidateSvgResult {
    pub file: String,
    pub valid: bool,
    pub doc_type: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Tool: Render Qwen-SVG to output format
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename_all = "camelCase")]
pub struct RenderSvgParams {
    pub file: String,
    pub output: String,

    pub format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub scale: Option<f32>,
    pub fps: Option<u32>,
    pub codec: Option<String>,
    pub crf: Option<u8>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RenderSvgResult {
    pub output: String,
    pub format: String,
    pub success: bool,
}

/// Tool: Extract components from Qwen-SVG
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename_all = "camelCase")]
pub struct ExtractSvgParams {
    pub file: String,
    pub output_dir: String,

    pub what: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExtractSvgResult {
    pub output_dir: String,
    pub extracted: Vec<String>,
    pub success: bool,
}

/// List of all available tools
pub const TOOLS: &[&str] = &["create_svg", "validate_svg"];
