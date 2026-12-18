//! Unified edit-operation contract shared by the CLI (`--ops-file`/`--ops-json`)
//! and the MCP `edit_svg` tool.
//!
//! The CLI and the MCP server deserialize the exact same `EditOperation`
//! enum, so both interfaces accept identical JSON payloads. Execution of the
//! operations against a parsed document lands with the vector-editing phase
//! (see ROTEIRO_CLI_TOOL_RUST.md, Fase 3); for now callers can validate and
//! round-trip the operations without applying them.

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
