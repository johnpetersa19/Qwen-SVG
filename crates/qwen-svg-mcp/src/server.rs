//! MCP server implementation.

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// Maximum SVG input file size accepted by MCP tools (16 MiB).
const MAX_SVG_BYTES: u64 = 16 * 1024 * 1024;

use anyhow::Result;
use qwen_svg_core::edit::apply_operations;
use qwen_svg_core::extract::{extract_assets, ExtractKind};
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
    CreateSvgParams, CreateSvgResult, EditSvgParams, EditSvgResult, ExtractSvgParams,
    ExtractSvgResult, RenderSvgParams, RenderSvgResult, ValidateSvgParams, ValidateSvgResult,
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

        // Verify the target itself (or its deepest existing ancestor when
        // creating a new file) so symlinks inside the root cannot escape it.
        let mut probe = resolved.as_path();
        loop {
            if probe.exists() || probe.symlink_metadata().is_ok() {
                let canonical = probe.canonicalize().map_err(|error| {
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
                let suffix = resolved
                    .strip_prefix(probe)
                    .unwrap_or_else(|_| Path::new(""));
                if suffix.as_os_str().is_empty() {
                    return Ok(canonical);
                }
                return Ok(canonical.join(suffix));
            }
            match probe.parent() {
                Some(parent) => probe = parent,
                None => return Ok(resolved),
            }
        }
    }

    async fn read_svg_bounded(&self, path: &Path, display: &str) -> Result<String, McpError> {
        let meta = tokio::fs::metadata(path).await.map_err(|error| {
            McpError::internal_error(
                format!("failed to stat {display}: {error}"),
                Some(serde_json::json!({ "file": display })),
            )
        })?;
        if meta.len() > MAX_SVG_BYTES {
            return Err(McpError::invalid_params(
                format!(
                    "file '{display}' exceeds maximum allowed size ({} > {MAX_SVG_BYTES} bytes)",
                    meta.len()
                ),
                Some(serde_json::json!({ "file": display })),
            ));
        }
        tokio::fs::read_to_string(path).await.map_err(|error| {
            McpError::internal_error(
                format!("failed to read {display}: {error}"),
                Some(serde_json::json!({ "file": display })),
            )
        })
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
        let content = self.read_svg_bounded(&resolved, &params.file).await?;
        let strict = params.strict.unwrap_or(false);
        let file = params.file;

        tokio::task::spawn_blocking(move || match parse_qwen_svg(&content) {
            Ok(document) => {
                let report = validate_document(&document, strict);
                ValidateSvgResult {
                    file,
                    valid: report.is_valid(),
                    doc_type: document.kind_name().to_string(),
                    errors: report.errors,
                    warnings: report.warnings,
                }
            }
            Err(error) => ValidateSvgResult {
                file,
                valid: false,
                doc_type: "unknown".to_string(),
                errors: vec![error.to_string()],
                warnings: vec![],
            },
        })
        .await
        .map_err(|error| McpError::internal_error(format!("validation task failed: {error}"), None))
    }

    /// Applies a batch of edit operations to a document on the filesystem.
    async fn edit_svg(&self, params: EditSvgParams) -> Result<EditSvgResult, McpError> {
        let path = self.resolve_path(&params.file)?;
        let content = self.read_svg_bounded(&path, &params.file).await?;
        let file = params.file;
        let file_for_task = file.clone();
        let operations = params.operations;
        let total = operations.len();

        let (outcome, serialized) = tokio::task::spawn_blocking(move || {
            let mut document = parse_qwen_svg(&content).map_err(|error| {
                McpError::invalid_params(
                    format!("failed to parse {file_for_task}: {error}"),
                    Some(serde_json::json!({ "file": file_for_task })),
                )
            })?;
            let outcome = apply_operations(&mut document, &operations);
            let serialized = (outcome.applied > 0).then(|| document_to_svg(&document));
            Ok::<_, McpError>((outcome, serialized))
        })
        .await
        .map_err(|error| McpError::internal_error(format!("edit task failed: {error}"), None))??;
        let success = outcome.failures.is_empty();
        if let Some(svg) = serialized {
            tokio::fs::write(&path, svg).await.map_err(|error| {
                McpError::internal_error(
                    format!("failed to write {file}: {error}"),
                    Some(serde_json::json!({ "file": file })),
                )
            })?;
        }

        Ok(EditSvgResult {
            file,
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

    /// Renders a document on the filesystem to PNG, MP4, WebM, or WAV.
    async fn render_svg(&self, params: RenderSvgParams) -> Result<RenderSvgResult, McpError> {
        let format = params.format.trim().to_ascii_lowercase();
        let input = self.resolve_path(&params.file)?;
        let output = self.resolve_path(&params.output)?;
        let content = self.read_svg_bounded(&input, &params.file).await?;

        let render_options = RenderOptions {
            scale: params.scale.unwrap_or(1.0),
            width: params.width,
            height: params.height,
            background: params
                .background
                .as_deref()
                .map(parse_hex_background)
                .transpose()?,
        };
        let file_for_task = params.file.clone();

        match format.as_str() {
            "png" => {
                let png = tokio::task::spawn_blocking(move || {
                    let document = parse_qwen_svg(&content).map_err(|error| {
                        McpError::invalid_params(
                            format!("failed to parse {file_for_task}: {error}"),
                            Some(serde_json::json!({ "file": file_for_task })),
                        )
                    })?;
                    render_png(&document, &render_options).map_err(|error| {
                        McpError::internal_error(
                            format!("failed to render {file_for_task}: {error}"),
                            Some(serde_json::json!({ "file": file_for_task })),
                        )
                    })
                })
                .await
                .map_err(|error| {
                    McpError::internal_error(format!("render task failed: {error}"), None)
                })??;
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
            "mp4" | "webm" => {
                let default_codec = if format == "webm" { "vp9" } else { "h264" };
                let export_options = qwen_svg_core::video_export::VideoExportOptions {
                    fps: params.fps.unwrap_or(30),
                    codec: params.codec.unwrap_or_else(|| default_codec.to_string()),
                    crf: params.crf.unwrap_or(23),
                    render: render_options,
                };
                let output_path = output.clone();
                let format_for_task = format.clone();
                let (width, height) = tokio::task::spawn_blocking(move || {
                    let document = parse_qwen_svg(&content).map_err(|error| {
                        McpError::invalid_params(
                            format!("failed to parse {file_for_task}: {error}"),
                            Some(serde_json::json!({ "file": file_for_task })),
                        )
                    })?;
                    let video = match &document {
                        qwen_svg_core::QwenSvgDocument::Video(v) => v,
                        qwen_svg_core::QwenSvgDocument::MultiModal { videos, .. }
                            if !videos.is_empty() =>
                        {
                            &videos[0]
                        }
                        _ => {
                            return Err(McpError::invalid_params(
                                format!(
                                    "rendering to {format_for_task} requires a CodeVideo document"
                                ),
                                None,
                            ));
                        }
                    };
                    qwen_svg_core::video_export::export_video_with_ffmpeg(
                        video,
                        &output_path,
                        &export_options,
                    )
                    .map_err(|error| {
                        McpError::internal_error(format!("failed to export video: {error}"), None)
                    })?;
                    Ok::<_, McpError>((
                        video.base_image.width.round().max(1.0) as u32,
                        video.base_image.height.round().max(1.0) as u32,
                    ))
                })
                .await
                .map_err(|error| {
                    McpError::internal_error(format!("video render task failed: {error}"), None)
                })??;

                Ok(RenderSvgResult {
                    output: params.output,
                    format,
                    width,
                    height,
                    success: true,
                })
            }
            "wav" => {
                let wav = tokio::task::spawn_blocking(move || {
                    let document = parse_qwen_svg(&content).map_err(|error| {
                        McpError::invalid_params(
                            format!("failed to parse {file_for_task}: {error}"),
                            Some(serde_json::json!({ "file": file_for_task })),
                        )
                    })?;
                    let audio = match &document {
                        qwen_svg_core::QwenSvgDocument::Audio(a) => a,
                        qwen_svg_core::QwenSvgDocument::MultiModal { audios, .. }
                            if !audios.is_empty() =>
                        {
                            &audios[0]
                        }
                        _ => {
                            return Err(McpError::invalid_params(
                                "rendering to wav requires a CodeAudio document",
                                None,
                            ));
                        }
                    };
                    qwen_svg_core::audio::render_wav(audio).map_err(|error| {
                        McpError::internal_error(format!("failed to render wav: {error}"), None)
                    })
                })
                .await
                .map_err(|error| {
                    McpError::internal_error(format!("audio render task failed: {error}"), None)
                })??;
                tokio::fs::write(&output, &wav).await.map_err(|error| {
                    McpError::internal_error(
                        format!("failed to write {}: {error}", params.output),
                        Some(serde_json::json!({ "output": params.output })),
                    )
                })?;

                Ok(RenderSvgResult {
                    output: params.output,
                    format: "wav".to_string(),
                    width: 0,
                    height: 0,
                    success: true,
                })
            }
            "gif" => {
                let fps = params.fps.unwrap_or(15);
                let output_path = output.clone();
                let (width, height) = tokio::task::spawn_blocking(move || {
                    let document = parse_qwen_svg(&content).map_err(|error| {
                        McpError::invalid_params(
                            format!("failed to parse {file_for_task}: {error}"),
                            Some(serde_json::json!({ "file": file_for_task })),
                        )
                    })?;
                    let video = match &document {
                        qwen_svg_core::QwenSvgDocument::Video(v) => v,
                        qwen_svg_core::QwenSvgDocument::MultiModal { videos, .. }
                            if !videos.is_empty() =>
                        {
                            &videos[0]
                        }
                        _ => {
                            return Err(McpError::invalid_params(
                                "rendering to gif requires a CodeVideo document",
                                None,
                            ));
                        }
                    };
                    qwen_svg_core::video_export::export_gif_with_ffmpeg(
                        video,
                        &output_path,
                        fps,
                        &render_options,
                    )
                    .map_err(|error| {
                        McpError::internal_error(format!("failed to export gif: {error}"), None)
                    })?;
                    Ok::<_, McpError>((
                        video.base_image.width.round().max(1.0) as u32,
                        video.base_image.height.round().max(1.0) as u32,
                    ))
                })
                .await
                .map_err(|error| {
                    McpError::internal_error(format!("gif render task failed: {error}"), None)
                })??;

                Ok(RenderSvgResult {
                    output: params.output,
                    format: "gif".to_string(),
                    width,
                    height,
                    success: true,
                })
            }
            "mp3" => {
                let output_path = output.clone();
                tokio::task::spawn_blocking(move || {
                    let document = parse_qwen_svg(&content).map_err(|error| {
                        McpError::invalid_params(
                            format!("failed to parse {file_for_task}: {error}"),
                            Some(serde_json::json!({ "file": file_for_task })),
                        )
                    })?;
                    let audio = match &document {
                        qwen_svg_core::QwenSvgDocument::Audio(a) => a,
                        qwen_svg_core::QwenSvgDocument::MultiModal { audios, .. }
                            if !audios.is_empty() =>
                        {
                            &audios[0]
                        }
                        _ => {
                            return Err(McpError::invalid_params(
                                "rendering to mp3 requires a CodeAudio document",
                                None,
                            ));
                        }
                    };
                    qwen_svg_core::audio::export_mp3_with_ffmpeg(audio, &output_path).map_err(
                        |error| {
                            McpError::internal_error(format!("failed to export mp3: {error}"), None)
                        },
                    )
                })
                .await
                .map_err(|error| {
                    McpError::internal_error(format!("mp3 render task failed: {error}"), None)
                })??;

                Ok(RenderSvgResult {
                    output: params.output,
                    format: "mp3".to_string(),
                    width: 0,
                    height: 0,
                    success: true,
                })
            }
            other => Err(McpError::invalid_params(
                format!("format '{other}' is not supported; use png, mp4, webm, gif, wav, or mp3"),
                Some(serde_json::json!({ "format": other })),
            )),
        }
    }

    /// Extracts components from a Qwen-SVG document into JSON files.
    async fn extract_svg(&self, params: ExtractSvgParams) -> Result<ExtractSvgResult, McpError> {
        let kind = match params.what.to_ascii_lowercase().as_str() {
            "all" => ExtractKind::All,
            "paths" => ExtractKind::Paths,
            "gradients" => ExtractKind::Gradients,
            "text" => ExtractKind::Text,
            "animations" => ExtractKind::Animations,
            "audio" => ExtractKind::Audio,
            "fonts" => ExtractKind::Fonts,
            "layers" => ExtractKind::Layers,
            other => {
                return Err(McpError::invalid_params(
                    format!("unsupported extract category '{other}'"),
                    Some(serde_json::json!({ "what": other })),
                ));
            }
        };

        let input = self.resolve_path(&params.file)?;
        let output_dir = self.resolve_path(&params.output_dir)?;
        let content = self.read_svg_bounded(&input, &params.file).await?;
        let file_for_task = params.file.clone();

        let files: Vec<(&'static str, String)> = tokio::task::spawn_blocking(move || {
            let document = parse_qwen_svg(&content).map_err(|error| {
                McpError::invalid_params(
                    format!("failed to parse {file_for_task}: {error}"),
                    Some(serde_json::json!({ "file": file_for_task })),
                )
            })?;
            let assets = extract_assets(&document, kind);
            let mut out = Vec::new();
            let push_json = |name: &'static str,
                             json: serde_json::Result<String>,
                             out: &mut Vec<(&'static str, String)>| {
                json.map(|s| out.push((name, s)))
                    .map_err(|error| McpError::internal_error(error.to_string(), None))
            };
            if let Some(paths) = &assets.paths {
                push_json("paths.json", serde_json::to_string_pretty(paths), &mut out)?;
            }
            if let Some(gradients) = &assets.gradients {
                push_json(
                    "gradients.json",
                    serde_json::to_string_pretty(gradients),
                    &mut out,
                )?;
            }
            if let Some(text) = &assets.text {
                push_json("text.json", serde_json::to_string_pretty(text), &mut out)?;
            }
            if let Some(animations) = &assets.animations {
                push_json(
                    "animations.json",
                    serde_json::to_string_pretty(animations),
                    &mut out,
                )?;
            }
            if let Some(audios) = &assets.audios {
                push_json("audio.json", serde_json::to_string_pretty(audios), &mut out)?;
            }
            if let Some(fonts) = &assets.fonts {
                push_json("fonts.json", serde_json::to_string_pretty(fonts), &mut out)?;
            }
            if let Some(layers) = &assets.layers {
                push_json(
                    "layers.json",
                    serde_json::to_string_pretty(layers),
                    &mut out,
                )?;
            }
            Ok::<_, McpError>(out)
        })
        .await
        .map_err(|error| {
            McpError::internal_error(format!("extract task failed: {error}"), None)
        })??;

        tokio::fs::create_dir_all(&output_dir)
            .await
            .map_err(|error| {
                McpError::internal_error(
                    format!("failed to create {}: {error}", params.output_dir),
                    Some(serde_json::json!({ "output_dir": params.output_dir })),
                )
            })?;

        let mut extracted = Vec::with_capacity(files.len());
        for (name, body) in files {
            tokio::fs::write(output_dir.join(name), body)
                .await
                .map_err(|error| {
                    McpError::internal_error(
                        format!("failed to write {name}: {error}"),
                        Some(serde_json::json!({ "file": name })),
                    )
                })?;
            extracted.push(name.to_string());
        }

        Ok(ExtractSvgResult {
            output_dir: params.output_dir,
            extracted,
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
        static TOOLS: OnceLock<Vec<Tool>> = OnceLock::new();
        let tools = TOOLS.get_or_init(|| {
            vec![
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
                    "Render a Qwen-SVG document to PNG, MP4, WebM, GIF, WAV, or MP3 on the local filesystem.",
                    input_schema::<RenderSvgParams>(),
                ),
                Tool::new(
                    "extract_svg",
                    "Extract components (paths, gradients, text, animations, audio, fonts, layers, or all) from a Qwen-SVG document to JSON files.",
                    input_schema::<ExtractSvgParams>(),
                ),
            ]
        });
        Ok(ListToolsResult::with_all_items(tools.clone()))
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
            "extract_svg" => {
                let params: ExtractSvgParams = parse_arguments(&request)?;
                let result = self.extract_svg(params).await?;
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
        let pair = std::str::from_utf8(chunk).expect("hex digits are valid UTF-8");
        bytes[index] = u8::from_str_radix(pair, 16)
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

    #[cfg(unix)]
    #[tokio::test]
    async fn sandbox_rejects_symlink_parent_for_new_file() {
        let root = tempfile::tempdir().expect("root tempdir");
        let outside = tempfile::tempdir().expect("outside tempdir");
        let link = root.path().join("escape");
        std::os::unix::fs::symlink(outside.path(), &link).expect("symlink should be created");

        let server = McpServer::new().with_root(root.path().to_path_buf());
        let error = server
            .resolve_path("escape/new.svg")
            .expect_err("symlink parent escape must be rejected");
        assert!(error.to_string().contains("sandbox"));
    }

    #[test]
    fn tool_schemas_are_json_objects() {
        let schema = input_schema::<CreateSvgParams>();
        assert_eq!(schema.get("type").and_then(Value::as_str), Some("object"));
        assert!(schema.contains_key("properties"));
    }
}
