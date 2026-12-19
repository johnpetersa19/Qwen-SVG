//! MCP server implementation.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use qwen_svg_core::edit::apply_operations;
use qwen_svg_core::{
    create_document, document_to_svg, parse_qwen_svg, render_png, validate_create_options,
    validate_document, CreateDocumentOptions, DocumentKind, RenderOptions,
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

use crate::tools::{
    CreateSvgParams, CreateSvgResult, EditSvgParams, EditSvgResult, RenderSvgParams,
    RenderSvgResult, ValidateSvgParams, ValidateSvgResult,
};

/// Qwen-SVG MCP server.
#[derive(Debug, Default)]
pub struct McpServer {
    /// Optional sandbox root; when set, every tool path must resolve inside it.
    root: Option<PathBuf>,
}

impl McpServer {
    /// Creates a new server instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Restricts every tool path to resolve inside the sandbox root passed here.
    pub fn with_root(mut self, root: PathBuf) -> Self {
        self.root = Some(root);
        self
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

    /// Resolves a raw path against the sandbox root, rejecting path traversal.
    ///
    /// The target is rebuilt component-by-component from the canonical root,
    /// so parent components cannot escape; existing paths are canonicalized to
    /// also catch symlinks pointing outside the root.
    fn resolve_path(&self, raw: &str) -> Result<PathBuf, McpError> {
        let requested = Path::new(raw);
        let Some(root) = &self.root else {
            return Ok(requested.to_path_buf());
        };
        let root = root.canonicalize().map_err(|error| {
            McpError::internal_error(format!("sandbox root is not accessible: {error}"), None)
        })?;

        if requested.is_absolute() {
            return Err(McpError::invalid_params(
                format!(
                    "absolute path '{raw}' is not allowed; use a path relative to the sandbox root"
                ),
                Some(serde_json::json!({ "path": raw })),
            ));
        }

        let mut resolved = root.clone();
        for component in requested.components() {
            match component {
                Component::CurDir => {}
                Component::Normal(name) => resolved.push(name),
                Component::ParentDir => {
                    // A parent component must never climb above the root.
                    if !resolved.pop() || !resolved.starts_with(&root) {
                        return Err(McpError::invalid_params(
                            format!("path '{raw}' escapes the sandbox root"),
                            Some(serde_json::json!({ "path": raw })),
                        ));
                    }
                }
                Component::RootDir | Component::Prefix(_) => {
                    return Err(McpError::invalid_params(
                        format!(
                            "absolute path '{raw}' is not allowed; use a path relative to the sandbox root"
                        ),
                        Some(serde_json::json!({ "path": raw })),
                    ));
                }
            }
        }

        if resolved.exists() {
            let canonical = resolved.canonicalize().map_err(|error| {
                McpError::internal_error(
                    format!("failed to resolve '{raw}': {error}"),
                    Some(serde_json::json!({ "path": raw })),
                )
            })?;
            if !canonical.starts_with(&root) {
                return Err(McpError::invalid_params(
                    format!("path '{raw}' escapes the sandbox root"),
                    Some(serde_json::json!({ "path": raw })),
                ));
            }
            return Ok(canonical);
        }

        Ok(resolved)
    }

    /// Creates a document on the filesystem.
    async fn create_svg(&self, params: CreateSvgParams) -> Result<CreateSvgResult, McpError> {
        let output_path = self.resolve_path(&params.output)?;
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

        tokio::fs::write(&output_path, document_to_svg(&document))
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

    /// Validates a document on the filesystem.
    async fn validate_svg(&self, params: ValidateSvgParams) -> Result<ValidateSvgResult, McpError> {
        let resolved = self.resolve_path(&params.file)?;
        let content = tokio::fs::read_to_string(&resolved)
            .await
            .map_err(|error| {
                McpError::internal_error(
                    format!("failed to read {}: {error}", params.file),
                    Some(serde_json::json!({ "file": params.file })),
                )
            })?;

        Ok(match parse_qwen_svg(&content) {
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
        })
    }

    /// Applies a batch of edit operations to a document on the filesystem.
    async fn edit_svg(&self, params: EditSvgParams) -> Result<EditSvgResult, McpError> {
        let path = self.resolve_path(&params.file)?;
        let content = tokio::fs::read_to_string(&path).await.map_err(|error| {
            McpError::internal_error(
                format!("failed to read {}: {error}", params.file),
                Some(serde_json::json!({ "file": params.file })),
            )
        })?;
        let mut document = parse_qwen_svg(&content).map_err(|error| {
            McpError::invalid_params(
                format!("failed to parse {}: {error}", params.file),
                Some(serde_json::json!({ "file": params.file })),
            )
        })?;

        let total = params.operations.len();
        let outcome = apply_operations(&mut document, &params.operations);
        let success = outcome.failures.is_empty();
        if outcome.applied > 0 {
            tokio::fs::write(&path, document_to_svg(&document))
                .await
                .map_err(|error| {
                    McpError::internal_error(
                        format!("failed to write {}: {error}", params.file),
                        Some(serde_json::json!({ "file": params.file })),
                    )
                })?;
        }

        Ok(EditSvgResult {
            file: params.file,
            applied: outcome.applied,
            total,
            created_ids: outcome.created_ids,
            failures: outcome
                .failures
                .into_iter()
                .map(|failure| crate::tools::EditFailureSummary {
                    index: failure.index,
                    operation: failure.operation,
                    message: failure.message,
                })
                .collect(),
            success,
        })
    }

    /// Renders a document on the filesystem to a PNG image.
    async fn render_svg(&self, params: RenderSvgParams) -> Result<RenderSvgResult, McpError> {
        if !params.format.eq_ignore_ascii_case("png") {
            return Err(McpError::invalid_params(
                format!(
                    "format '{}' is not implemented yet; only png is supported",
                    params.format
                ),
                Some(serde_json::json!({ "format": params.format })),
            ));
        }

        let input = self.resolve_path(&params.file)?;
        let output = self.resolve_path(&params.output)?;
        let content = tokio::fs::read_to_string(&input).await.map_err(|error| {
            McpError::internal_error(
                format!("failed to read {}: {error}", params.file),
                Some(serde_json::json!({ "file": params.file })),
            )
        })?;
        let document = parse_qwen_svg(&content).map_err(|error| {
            McpError::invalid_params(
                format!("failed to parse {}: {error}", params.file),
                Some(serde_json::json!({ "file": params.file })),
            )
        })?;

        let options = RenderOptions {
            scale: params.scale.unwrap_or(1.0),
            width: params.width,
            height: params.height,
            background: params
                .background
                .as_deref()
                .map(parse_hex_background)
                .transpose()?,
        };
        let png = render_png(&document, &options).map_err(|error| {
            McpError::internal_error(
                format!("failed to render {}: {error}", params.file),
                Some(serde_json::json!({ "file": params.file })),
            )
        })?;
        let (width, height) = png_dimensions(&png);
        tokio::fs::write(&output, &png).await.map_err(|error| {
            McpError::internal_error(
                format!("failed to write {}: {error}", params.output),
                Some(serde_json::json!({ "output": params.output })),
            )
        })?;

        Ok(RenderSvgResult {
            output: params.output,
            format: "png".to_string(),
            width,
            height,
            success: true,
        })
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
                "Create, edit, render and validate Qwen-SVG documents locally without consuming image-model API tokens."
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
            Tool::new(
                "edit_svg",
                "Apply a batch of edit operations (same contract as the CLI --ops-json) to a Qwen-SVG document on the local filesystem.",
                input_schema::<EditSvgParams>(),
            ),
            Tool::new(
                "render_svg",
                "Render a Qwen-SVG document to a PNG image on the local filesystem.",
                input_schema::<RenderSvgParams>(),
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
                let result = self.create_svg(params).await?;
                Ok(CallToolResult::success(vec![Content::json(result)?]))
            }
            "validate_svg" => {
                let params: ValidateSvgParams = parse_arguments(&request)?;
                let result = self.validate_svg(params).await?;
                Ok(CallToolResult::success(vec![Content::json(result)?]))
            }
            "edit_svg" => {
                let params: EditSvgParams = parse_arguments(&request)?;
                let result = self.edit_svg(params).await?;
                Ok(CallToolResult::success(vec![Content::json(result)?]))
            }
            "render_svg" => {
                let params: RenderSvgParams = parse_arguments(&request)?;
                let result = self.render_svg(params).await?;
                Ok(CallToolResult::success(vec![Content::json(result)?]))
            }
            name => Err(McpError::invalid_params(
                format!("Unknown tool: {name}"),
                Some(serde_json::json!({ "tool": name })),
            )),
        }
    }
}

/// Parses 6-hex-digit colors (with optional leading hash) into RGB bytes.
fn parse_hex_background(value: &str) -> Result<[u8; 3], McpError> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(McpError::invalid_params(
            format!("invalid background color '{value}'; expected 6 hex digits (e.g. ffffff)"),
            Some(serde_json::json!({ "background": value })),
        ));
    }
    let mut bytes = [0u8; 3];
    for (index, chunk) in hex.as_bytes().chunks(2).enumerate() {
        let value = std::str::from_utf8(chunk)
            .expect("hex digits are valid UTF-8")
            .to_ascii_lowercase();
        bytes[index] = u8::from_str_radix(&value, 16)
            .map_err(|error| McpError::invalid_params(error.to_string(), None))?;
    }
    Ok(bytes)
}

/// Reads width/height from the PNG IHDR chunk (bytes 16..24).
fn png_dimensions(png: &[u8]) -> (u32, u32) {
    if png.len() < 24 {
        return (0, 0);
    }
    let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    (width, height)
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

        let result = McpServer::new()
            .create_svg(params)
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

        let result = McpServer::new()
            .validate_svg(ValidateSvgParams {
                file: output.to_string_lossy().into_owned(),
                strict: Some(false),
            })
            .await
            .expect("validation should succeed");

        assert!(!result.valid);
        assert_eq!(result.doc_type, "unknown");
        assert!(!result.errors.is_empty());
    }

    #[tokio::test]
    async fn sandbox_rejects_path_traversal() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let server = McpServer::new().with_root(directory.path().to_path_buf());

        let result = server
            .validate_svg(ValidateSvgParams {
                file: "../outside.svg".to_string(),
                strict: Some(false),
            })
            .await;

        let error = result.expect_err("path traversal should be rejected");
        assert!(error.to_string().contains("sandbox"));
    }

    #[test]
    fn tool_schemas_are_json_objects() {
        let schema = input_schema::<CreateSvgParams>();
        assert_eq!(schema.get("type").and_then(Value::as_str), Some("object"));
        assert!(schema.contains_key("properties"));
    }
}
