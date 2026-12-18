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

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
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
    AddCosineWindow {
        window: CosineWindowParams,
    },
    AddBandWindow {
        window: BandWindowParams,
    },
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StyleParams {
    pub fill: Option<PaintParams>,
    pub stroke: Option<PaintParams>,
    pub stroke_width: Option<f32>,
    pub opacity: Option<f32>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PaintParams {
    Color { color: String },
    GradientRef { id: String },
    PatternRef { id: String },
    None,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TransformParams {
    pub matrix: [f32; 6],
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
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

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TextParams {
    pub x: f32,
    pub y: f32,
    pub content: String,
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
    pub style: Option<StyleParams>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CosineWindowParams {
    pub at_seconds: f32,
    pub gain_offset_db: f32,
    pub bins: Vec<CosineBinParams>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CosineBinParams {
    pub index: u32,
    pub coefficient: i16,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BandWindowParams {
    pub at_seconds: f32,
    pub gain_db: f32,
    pub envelope: Vec<BandBinParams>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BandBinParams {
    pub index: u32,
    pub energy: f32,
}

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
