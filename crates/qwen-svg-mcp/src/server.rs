//! MCP server implementation.

use std::sync::Arc;

use anyhow::Result;
use qwen_svg_core::{
    create_document, document_to_svg, parse_qwen_svg, validate_create_options, validate_document,
    CreateDocumentOptions, DocumentKind,
};
use rmcp::{
    model::{
        CallToolRequestParam, CallToolResult, Content, Implementation, InitializeResult,
        ListToolsResult, PaginatedRequestParam, ProtocolVersion, ServerCapabilities, Tool,
    },
    service::RequestContext,
    Error as McpError, RoleServer, ServerHandler, ServiceExt,
};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::signal;
use tracing::info;

use crate::tools::{CreateSvgParams, CreateSvgResult, ValidateSvgParams, ValidateSvgResult};

/// Qwen-SVG MCP server.
#[derive(Debug, Default)]
pub struct McpServer;

impl McpServer {
    /// Creates a new server instance.
    pub fn new() -> Self {
        Self
    }

    /// Runs the server over standard input/output.
    pub async fn run_stdio(self) -> Result<()> {
        info!("Starting MCP server on stdio");

        let service = self.serve(rmcp::transport::stdio()).await?;
        let cancellation = service.cancellation_token();

        tokio::select! {
            result = service.waiting() => {
                result?;
            }
            _ = signal::ctrl_c() => {
                info!("Shutting down MCP server");
                cancellation.cancel();
            }
        }

        Ok(())
    }

    /// HTTP transport is reserved for a later phase.
    pub async fn run_http(self, _addr: std::net::SocketAddr) -> Result<()> {
        anyhow::bail!("HTTP transport is not implemented yet")
    }
}

impl ServerHandler for McpServer {
    fn get_info(&self) -> InitializeResult {
        InitializeResult {
            protocol_version: ProtocolVersion::default(),
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            server_info: Implementation {
                name: "qwen-svg".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            instructions: Some(
                "Create and validate Qwen-SVG documents locally without consuming image-model API tokens."
                    .to_string(),
            ),
        }
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParam>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(vec![
            Tool::new(
                "create_svg",
                "Create a Qwen-SVG document on the local filesystem.",
                input_schema::<CreateSvgParams>(),
            ),
            Tool::new(
                "validate_svg",
                "Parse and validate a Qwen-SVG document on the local filesystem.",
                input_schema::<ValidateSvgParams>(),
            ),
        ]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParam,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        match request.name.as_ref() {
            "create_svg" => {
                let params: CreateSvgParams = parse_arguments(&request)?;
                let result = create_svg(params).await?;
                Ok(CallToolResult::success(vec![Content::json(result)?]))
            }
            "validate_svg" => {
                let params: ValidateSvgParams = parse_arguments(&request)?;
                let result = validate_svg(params).await;
                Ok(CallToolResult::success(vec![Content::json(result)?]))
            }
            name => Err(McpError::invalid_params(
                format!("Unknown tool: {name}"),
                Some(serde_json::json!({ "tool": name })),
            )),
        }
    }
}

fn input_schema<T: JsonSchema>() -> Arc<rmcp::model::JsonObject> {
    let schema = schemars::schema_for!(T);
    let value = serde_json::to_value(schema)
        .expect("JSON schemas generated from static types must be serializable");
    Arc::new(value.as_object().cloned().unwrap_or_default())
}

fn parse_arguments<T: DeserializeOwned>(request: &CallToolRequestParam) -> Result<T, McpError> {
    let arguments = request.arguments.clone().unwrap_or_default();
    serde_json::from_value(Value::Object(arguments)).map_err(|error| {
        McpError::invalid_params(
            format!("Invalid tool arguments: {error}"),
            Some(serde_json::json!({ "reason": error.to_string() })),
        )
    })
}

async fn create_svg(params: CreateSvgParams) -> Result<CreateSvgResult, McpError> {
    let kind = match params.r#type.to_ascii_lowercase().as_str() {
        "image" => DocumentKind::Image,
        "video" => DocumentKind::Video,
        "text" | "language" => DocumentKind::Text,
        "audio" => DocumentKind::Audio,
        "multimodal" => DocumentKind::Multimodal,
        other => {
            return Err(McpError::invalid_params(
                format!("Unsupported document type: {other}"),
                Some(serde_json::json!({ "type": other })),
            ));
        }
    };

    let options = CreateDocumentOptions {
        kind,
        width: params.width,
        height: params.height,
        title: params.title,
        description: params.description,
        language: params.language,
        duration: params.duration,
        fps: params.fps,
        sample_rate: params.sample_rate,
        window_ms: params.window_ms,
        hop_ms: params.hop_ms,
    };
    validate_create_options(&options).map_err(|error| {
        McpError::invalid_params(error, Some(serde_json::json!({ "type": params.r#type })))
    })?;
    let document = create_document(&options);
    let doc_type = document.kind_name().to_string();

    tokio::fs::write(&params.output, document_to_svg(&document))
        .await
        .map_err(|error| {
            McpError::internal_error(
                format!("Failed to write {}: {error}", params.output),
                Some(serde_json::json!({ "file": params.output })),
            )
        })?;

    Ok(CreateSvgResult {
        file: params.output,
        r#type: doc_type,
        success: true,
    })
}

async fn validate_svg(params: ValidateSvgParams) -> ValidateSvgResult {
    let content = match tokio::fs::read_to_string(&params.file).await {
        Ok(content) => content,
        Err(error) => {
            return ValidateSvgResult {
                file: params.file,
                valid: false,
                doc_type: "unknown".to_string(),
                errors: vec![error.to_string()],
                warnings: vec![],
            };
        }
    };

    match parse_qwen_svg(&content) {
        Ok(document) => {
            let report = validate_document(&document, params.strict.unwrap_or(false));
            ValidateSvgResult {
                file: params.file,
                valid: report.is_valid(),
                doc_type: document.kind_name().to_string(),
                errors: report.errors,
                warnings: report.warnings,
            }
        }
        Err(error) => ValidateSvgResult {
            file: params.file,
            valid: false,
            doc_type: "unknown".to_string(),
            errors: vec![error.to_string()],
            warnings: vec![],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qwen_svg_core::QwenSvgDocument;

    #[tokio::test]
    async fn create_tool_writes_a_valid_document() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let output = directory.path().join("created.svg");
        let params: CreateSvgParams = serde_json::from_value(serde_json::json!({
            "type": "image",
            "output": output,
            "width": 320,
            "height": 240
        }))
        .expect("parameters should deserialize");

        let result = create_svg(params)
            .await
            .expect("document should be created");
        assert!(result.success);
        assert_eq!(result.r#type, "image");
        assert!(matches!(
            parse_qwen_svg(&std::fs::read_to_string(output).expect("file should exist")),
            Ok(QwenSvgDocument::Image(_))
        ));
    }

    #[tokio::test]
    async fn validate_tool_reports_invalid_documents() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let output = directory.path().join("invalid.svg");
        std::fs::write(&output, "<html />").expect("fixture should be written");

        let result = validate_svg(ValidateSvgParams {
            file: output.to_string_lossy().into_owned(),
            strict: Some(false),
        })
        .await;

        assert!(!result.valid);
        assert_eq!(result.doc_type, "unknown");
        assert!(!result.errors.is_empty());
    }

    #[test]
    fn tool_schemas_are_json_objects() {
        let schema = input_schema::<CreateSvgParams>();
        assert_eq!(schema.get("type").and_then(Value::as_str), Some("object"));
        assert!(schema.contains_key("properties"));
    }
}
