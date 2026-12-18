//! Core types for Qwen-SVG representation
//!
//! This module defines the unified data structures for CodeImage, CodeVideo,
//! CodeLanguage, and CodeAudio as described in the Qwen-SVG paper.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use ts_rs::TS;

/// ViewBox for SVG coordinate system
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ViewBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Default for ViewBox {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 512.0,
            height: 512.0,
        }
    }
}

/// 2D Affine transform matrix [a, b, c, d, e, f]
#[derive(Debug, Clone, Copy, PartialEq, TS, JsonSchema)]
#[ts(export)]
pub struct Transform(pub [f32; 6]);

impl Serialize for Transform {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Transform {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        <[f32; 6]>::deserialize(deserializer).map(Self)
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    }
}

impl Transform {
    pub fn identity() -> Self {
        Self::default()
    }
    pub fn translate(tx: f32, ty: f32) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, tx, ty])
    }
    pub fn scale(sx: f32, sy: f32) -> Self {
        Self([sx, 0.0, 0.0, sy, 0.0, 0.0])
    }
    pub fn rotate(angle_rad: f32) -> Self {
        let c = angle_rad.cos();
        let s = angle_rad.sin();
        Self([c, s, -s, c, 0.0, 0.0])
    }
    pub fn multiply(&self, other: &Self) -> Self {
        let [a1, b1, c1, d1, e1, f1] = self.0;
        let [a2, b2, c2, d2, e2, f2] = other.0;
        Self([
            a1 * a2 + c1 * b2,
            b1 * a2 + d1 * b2,
            a1 * c2 + c1 * d2,
            b1 * c2 + d1 * d2,
            a1 * e2 + c1 * f2 + e1,
            b1 * e2 + d1 * f2 + f1,
        ])
    }
}

/// Color representation (supports RGB, RGBA, named colors, currentColor)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(untagged)]
pub enum Color {
    Named(String), // "red", "currentColor", etc.
    Rgb(u8, u8, u8),
    Rgba(u8, u8, u8, f32),
    Hex(String), // "#ff0000" or "#f00"
    #[default]
    None,
}

impl Color {
    pub fn to_css(&self) -> String {
        match self {
            Color::Named(s) => s.clone(),
            Color::Rgb(r, g, b) => format!("rgb({r},{g},{b})"),
            Color::Rgba(r, g, b, a) => format!("rgba({r},{g},{b},{a})"),
            Color::Hex(s) => s.clone(),
            Color::None => "none".to_string(),
        }
    }
}

/// Paint server reference (gradient, pattern, solid color)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Paint {
    Color(Color),
    GradientRef(String), // url(#gradient-id)
    PatternRef(String),  // url(#pattern-id)
    #[default]
    None,
}

/// Style properties for SVG elements
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase", default)]
pub struct Style {
    pub fill: Paint,
    pub stroke: Paint,
    pub stroke_width: f32,
    pub stroke_linecap: LineCap,
    pub stroke_linejoin: LineJoin,
    pub stroke_dasharray: Vec<f32>,
    pub stroke_dashoffset: f32,
    pub opacity: f32,
    pub fill_opacity: f32,
    pub stroke_opacity: f32,
    pub transform: Transform,
    pub clip_path: Option<String>,
    pub mask: Option<String>,
    pub filter: Option<String>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            fill: Paint::None,
            stroke: Paint::None,
            stroke_width: 1.0,
            stroke_linecap: LineCap::Butt,
            stroke_linejoin: LineJoin::Miter,
            stroke_dasharray: Vec::new(),
            stroke_dashoffset: 0.0,
            opacity: 1.0,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            transform: Transform::identity(),
            clip_path: None,
            mask: None,
            filter: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// Unique element identifier
#[derive(Debug, Clone, PartialEq, Eq, Hash, TS, JsonSchema)]
#[ts(export)]
pub struct ElementId(pub String);

impl Serialize for ElementId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ElementId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        String::deserialize(deserializer).map(Self)
    }
}

impl ElementId {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }
    pub fn generate(prefix: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        Self(format!("{prefix}-{n}"))
    }
}

impl std::fmt::Display for ElementId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<String> for ElementId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl From<&str> for ElementId {
    fn from(s: &str) -> Self {
        Self(s.to_string())
    }
}

/// Gradient stop
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct GradientStop {
    pub offset: f32, // 0.0 to 1.0
    pub color: Color,
    pub opacity: f32,
}

/// Linear gradient definition
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct LinearGradient {
    pub id: ElementId,
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub stops: Vec<GradientStop>,
    pub spread_method: SpreadMethod,
    pub gradient_transform: Transform,
    pub gradient_units: GradientUnits,
}

/// Radial gradient definition
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct RadialGradient {
    pub id: ElementId,
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
    pub fx: Option<f32>,
    pub fy: Option<f32>,
    pub stops: Vec<GradientStop>,
    pub spread_method: SpreadMethod,
    pub gradient_transform: Transform,
    pub gradient_units: GradientUnits,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum SpreadMethod {
    #[default]
    Pad,
    Reflect,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum GradientUnits {
    #[default]
    ObjectBoundingBox,
    UserSpaceOnUse,
}

/// Definitions section (gradients, patterns, clipPaths, masks, filters)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "camelCase", default)]
pub struct Defs {
    pub linear_gradients: HashMap<ElementId, LinearGradient>,
    pub radial_gradients: HashMap<ElementId, RadialGradient>,
    pub clip_paths: HashMap<ElementId, ClipPath>,
    pub masks: HashMap<ElementId, Mask>,
    pub filters: HashMap<ElementId, Filter>,
    pub patterns: HashMap<ElementId, Pattern>,
}

/// ClipPath definition
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ClipPath {
    pub id: ElementId,
    pub clip_path_units: ClipPathUnits,
    pub elements: Vec<Element>,
}

/// Mask definition
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Mask {
    pub id: ElementId,
    pub mask_units: MaskUnits,
    pub mask_content_units: MaskContentUnits,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub elements: Vec<Element>,
}

/// Filter definition
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    pub id: ElementId,
    pub filter_units: FilterUnits,
    pub primitive_units: FilterPrimitiveUnits,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub primitives: Vec<FilterPrimitive>,
}

/// Pattern definition
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Pattern {
    pub id: ElementId,
    pub pattern_units: PatternUnits,
    pub pattern_content_units: PatternContentUnits,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum ClipPathUnits {
    #[default]
    UserSpaceOnUse,
    ObjectBoundingBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum MaskUnits {
    #[default]
    UserSpaceOnUse,
    ObjectBoundingBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum MaskContentUnits {
    #[default]
    UserSpaceOnUse,
    ObjectBoundingBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum FilterUnits {
    #[default]
    UserSpaceOnUse,
    ObjectBoundingBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum FilterPrimitiveUnits {
    #[default]
    UserSpaceOnUse,
    ObjectBoundingBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum PatternUnits {
    #[default]
    UserSpaceOnUse,
    ObjectBoundingBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum PatternContentUnits {
    #[default]
    UserSpaceOnUse,
    ObjectBoundingBox,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum FilterPrimitive {
    GaussianBlur {
        in_: String,
        std_deviation: f32,
        result: Option<String>,
    },
    Offset {
        in_: String,
        dx: f32,
        dy: f32,
        result: Option<String>,
    },
    Blend {
        in_: String,
        in2: String,
        mode: BlendMode,
        result: Option<String>,
    },
    // Add more as needed
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

/// Path command types for SVG path data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PathCommand {
    Move {
        x: f32,
        y: f32,
        relative: bool,
    },
    Line {
        x: f32,
        y: f32,
        relative: bool,
    },
    Horizontal {
        x: f32,
        relative: bool,
    },
    Vertical {
        y: f32,
        relative: bool,
    },
    Curve {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x: f32,
        y: f32,
        relative: bool,
    },
    SmoothCurve {
        x2: f32,
        y2: f32,
        x: f32,
        y: f32,
        relative: bool,
    },
    Quadratic {
        x1: f32,
        y1: f32,
        x: f32,
        y: f32,
        relative: bool,
    },
    SmoothQuadratic {
        x: f32,
        y: f32,
        relative: bool,
    },
    Arc {
        rx: f32,
        ry: f32,
        x_axis_rotation: f32,
        large_arc: bool,
        sweep: bool,
        x: f32,
        y: f32,
        relative: bool,
    },
    Close,
}

/// Parsed path data (more structured than raw string)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PathData {
    pub commands: Vec<PathCommand>,
    pub raw: Option<String>, // Original path string for round-trip
}

impl PathData {
    pub fn from_string(s: &str) -> Result<Self, crate::svg_parser::ParseError> {
        crate::svg_parser::parse_path_data(s)
    }
}

impl std::fmt::Display for PathData {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&crate::svg_parser::path_data_to_string(self))
    }
}

/// SVG Elements
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Element {
    Path {
        id: ElementId,
        data: PathData,
        style: Style,
    },
    Rect {
        id: ElementId,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        rx: Option<f32>,
        ry: Option<f32>,
        style: Style,
    },
    Circle {
        id: ElementId,
        cx: f32,
        cy: f32,
        r: f32,
        style: Style,
    },
    Ellipse {
        id: ElementId,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        style: Style,
    },
    Polygon {
        id: ElementId,
        points: Vec<(f32, f32)>,
        style: Style,
    },
    Polyline {
        id: ElementId,
        points: Vec<(f32, f32)>,
        style: Style,
    },
    Line {
        id: ElementId,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        style: Style,
    },
    Group {
        id: ElementId,
        children: Vec<Element>,
        style: Style,
    },
    Text {
        id: ElementId,
        x: f32,
        y: f32,
        content: String,
        style: Style,
        // Text-specific
        font_family: Option<String>,
        font_size: Option<f32>,
        font_weight: Option<String>,
        text_anchor: Option<TextAnchor>,
        dominant_baseline: Option<DominantBaseline>,
    },
    TSpan {
        id: ElementId,
        content: String,
        style: Style,
        dx: Option<f32>,
        dy: Option<f32>,
    },
    TextPath {
        id: ElementId,
        href: String, // url(#path-id)
        content: String,
        style: Style,
        start_offset: Option<f32>,
        method: Option<TextPathMethod>,
        spacing: Option<TextPathSpacing>,
    },
    Use {
        id: ElementId,
        href: String, // url(#element-id)
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        style: Style,
    },
    Image {
        id: ElementId,
        href: String,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        style: Style,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum TextAnchor {
    #[default]
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum DominantBaseline {
    #[default]
    Auto,
    TextBottom,
    Alphabetic,
    Ideographic,
    Middle,
    Central,
    Mathematical,
    Hanging,
    TextTop,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum TextPathMethod {
    #[default]
    Align,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum TextPathSpacing {
    #[default]
    Exact,
    Auto,
}

/// Layer for organizing elements (CodeImage concept)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub id: ElementId,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: f32,
    pub elements: Vec<Element>,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            id: ElementId::generate("layer"),
            name: "Layer".to_string(),
            visible: true,
            locked: false,
            opacity: 1.0,
            elements: Vec::new(),
        }
    }
}

/// ========================================================================
/// CodeImage - Vector graphics with paths, gradients, groups
/// ========================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CodeImage {
    pub width: f32,
    pub height: f32,
    pub view_box: ViewBox,
    pub layers: Vec<Layer>,
    pub defs: Defs,
    pub metadata: ImageMetadata,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ImageMetadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub creator: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
}

impl Default for CodeImage {
    fn default() -> Self {
        Self {
            width: 512.0,
            height: 512.0,
            view_box: ViewBox::default(),
            layers: vec![Layer::default()],
            defs: Defs::default(),
            metadata: ImageMetadata::default(),
        }
    }
}

/// ========================================================================
/// CodeVideo - Animation with SMIL and CSS keyframes
/// ========================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CodeVideo {
    pub base_image: CodeImage,
    pub animations: Vec<Animation>,
    pub keyframes: Vec<KeyframeRule>,
    pub timeline: Timeline,
    pub metadata: VideoMetadata,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Animation {
    pub id: ElementId,
    pub target: ElementId,            // Element to animate
    pub attribute: AnimatedAttribute, // What to animate
    pub values: AnimationValues,      // Key values
    pub timing: AnimationTiming,      // When and how
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum AnimatedAttribute {
    Transform,
    Opacity,
    Fill,
    Stroke,
    StrokeWidth,
    X,
    Y,
    Width,
    Height,
    Rx,
    Ry,
    Cx,
    Cy,
    R,
    Points,
    D,              // Path data
    OffsetDistance, // Motion path
    OffsetRotate,
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum AnimationValues {
    FromTo { from: String, to: String },
    Values { values: Vec<String> },
    Keyframes { keyframes_ref: String }, // Reference to KeyframeRule
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct AnimationTiming {
    pub begin: f32,       // Start time in seconds
    pub dur: f32,         // Duration in seconds
    pub end: Option<f32>, // End time (optional)
    pub repeat_count: RepeatCount,
    pub fill: FillMode,
    pub easing: EasingFunction,
    pub direction: PlaybackDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum RepeatCount {
    Count(u32),
    Indefinite,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum FillMode {
    None,
    Forwards,
    Backwards,
    Both,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackDirection {
    Normal,
    Reverse,
    Alternate,
    AlternateReverse,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum EasingFunction {
    Linear,
    Ease,
    EaseIn,
    EaseOut,
    EaseInOut,
    CubicBezier(f32, f32, f32, f32),
    Steps(u32, StepPosition),
    Custom(String), // For CSS custom easing
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum StepPosition {
    JumpStart,
    JumpEnd,
    JumpNone,
    JumpBoth,
    Start,
    End,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeRule {
    pub name: String,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Keyframe {
    pub offset: f32,                     // 0.0 to 1.0
    pub values: HashMap<String, String>, // CSS property -> value
    pub easing: Option<EasingFunction>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub fps: u32,
    pub duration: f32, // Total duration in seconds
    pub current_time: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct VideoMetadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub loop_video: bool,
    pub autoplay: bool,
}

/// ========================================================================
/// CodeLanguage - Multilingual text and calligraphy
/// ========================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CodeLanguage {
    pub base_image: CodeImage,
    pub text_elements: Vec<TextElement>,
    pub glyph_paths: Vec<GlyphPath>,
    pub font_faces: Vec<FontFace>,
    pub metadata: LanguageMetadata,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct TextElement {
    pub id: ElementId,
    pub content: String,
    pub language: Option<String>, // BCP 47 language tag
    pub direction: TextDirection,
    pub writing_mode: WritingMode,
    pub layout: TextLayout,
    pub style: Style,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum TextDirection {
    Ltr,
    Rtl,
    Ttb,
    Btt,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum WritingMode {
    HorizontalTb,
    VerticalRl,
    VerticalLr,
    SidewaysRl,
    SidewaysLr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct TextLayout {
    pub x: f32,
    pub y: f32,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub line_height: f32,
    pub letter_spacing: f32,
    pub word_spacing: f32,
    pub text_align: TextAlign,
    pub vertical_align: VerticalAlign,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum VerticalAlign {
    Top,
    Middle,
    Bottom,
    Baseline,
    TextTop,
    TextBottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct GlyphPath {
    pub id: ElementId,
    pub char: String,
    pub unicode: u32,
    pub ink_path: PathData,            // Outline path
    pub median_path: Option<PathData>, // Stroke centerline (for calligraphy)
    pub advance_width: f32,
    pub advance_height: f32,
    pub bounds: ViewBox,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct FontFace {
    pub id: ElementId,
    pub family: String,
    pub weight: FontWeight,
    pub style: FontStyle,
    pub stretch: FontStretch,
    pub src: FontSource,
    pub unicode_range: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum FontWeight {
    Thin,
    ExtraLight,
    Light,
    Normal,
    Medium,
    SemiBold,
    Bold,
    ExtraBold,
    Black,
    Weight(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum FontStyle {
    Normal,
    Italic,
    Oblique,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum FontStretch {
    UltraCondensed,
    ExtraCondensed,
    Condensed,
    SemiCondensed,
    Normal,
    SemiExpanded,
    Expanded,
    ExtraExpanded,
    UltraExpanded,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum FontSource {
    Local { name: String },
    Url { url: String, format: Option<String> },
    Data { data: Vec<u8>, format: String }, // Base64 encoded
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct LanguageMetadata {
    pub primary_language: Option<String>,
    pub languages: Vec<String>,
    pub has_calligraphy: bool,
    pub title: Option<String>,
    pub description: Option<String>,
}

/// ========================================================================
/// CodeAudio - Audio synthesis via cosine coefficients
/// ========================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CodeAudio {
    pub sample_rate: u32,
    pub window_ms: f32,
    pub hop_ms: f32,
    pub cosines: Vec<CosineWindow>,
    pub bands: Vec<BandWindow>,
    pub decoder_js: String, // Inline JavaScript decoder
    pub metadata: AudioMetadata,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CosineWindow {
    pub at_seconds: f32,
    pub gain_offset_db: f32,
    pub bins: Vec<CosineBin>, // (bin_index, quantized_coefficient)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CosineBin {
    pub index: u32,
    pub coefficient: i16, // Quantized coefficient
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct BandWindow {
    pub at_seconds: f32,
    pub gain_db: f32,
    pub envelope: Vec<BandBin>, // (bin_index, energy)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct BandBin {
    pub index: u32,
    pub energy: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema, Default)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct AudioMetadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub artist: Option<String>,
    pub duration: Option<f32>,
    pub channels: u8,
    pub bit_depth: u8,
}

/// ========================================================================
/// Unified Qwen-SVG Document (can contain any combination)
/// ========================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum QwenSvgDocument {
    Image(CodeImage),
    Video(CodeVideo),
    Language(CodeLanguage),
    Audio(CodeAudio),
    MultiModal {
        images: Vec<CodeImage>,
        videos: Vec<CodeVideo>,
        languages: Vec<CodeLanguage>,
        audios: Vec<CodeAudio>,
    },
}

impl QwenSvgDocument {
    /// Canonical lowercase name of the document modality.
    pub fn kind_name(&self) -> &'static str {
        match self {
            QwenSvgDocument::Image(_) => "image",
            QwenSvgDocument::Video(_) => "video",
            QwenSvgDocument::Language(_) => "language",
            QwenSvgDocument::Audio(_) => "audio",
            QwenSvgDocument::MultiModal { .. } => "multimodal",
        }
    }

    pub fn to_svg(&self) -> String {
        crate::svg_parser::document_to_svg(self)
    }

    pub fn from_svg(svg: &str) -> Result<Self, crate::svg_parser::ParseError> {
        crate::svg_parser::parse_qwen_svg(svg)
    }
}
