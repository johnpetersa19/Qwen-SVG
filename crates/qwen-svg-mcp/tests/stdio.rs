//! End-to-end tests for the qwen-svg-mcp executable over stdio.
//!
//! The rmcp stdio transport speaks newline-delimited JSON-RPC 2.0, so each
//! request is one line on stdin and each response one line on stdout.

use std::process::Stdio;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::time::{timeout, Duration};

struct Server {
    child: Child,
    stdin: tokio::process::ChildStdin,
    reader: BufReader<tokio::process::ChildStdout>,
}

impl Server {
    async fn spawn(root: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qwen-svg-mcp"))
            .arg("--root")
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("qwen-svg-mcp should spawn");
        let stdin = child.stdin.take().expect("stdin should be piped");
        let stdout = child.stdout.take().expect("stdout should be piped");
        Self {
            child,
            stdin,
            reader: BufReader::new(stdout),
        }
    }

    async fn send(&mut self, value: &Value) {
        let line = format!("{value}\n");
        self.stdin
            .write_all(line.as_bytes())
            .await
            .expect("write should succeed");
        self.stdin.flush().await.expect("flush should succeed");
    }

    async fn read_response(&mut self, id: i64) -> Value {
        let deadline = Duration::from_secs(30);
        loop {
            let mut line = String::new();
            timeout(deadline, self.reader.read_line(&mut line))
                .await
                .expect("response should arrive in time")
                .expect("stdout should not close");
            let message: Value = serde_json::from_str(line.trim())
                .unwrap_or_else(|error| panic!("response should be JSON: {error}; line: {line}"));
            if message.get("id") == Some(&json!(id)) {
                return message;
            }
            // Notifications and other ids are skipped.
        }
    }

    async fn shutdown(mut self) {
        let _ = self.child.kill().await;
    }
}

async fn initialize(server: &mut Server) {
    server
        .send(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "e2e-test", "version": "0.1.0" }
            }
        }))
        .await;
    let response = server.read_response(1).await;
    assert!(
        response.get("result").is_some(),
        "initialize should succeed"
    );

    server
        .send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await;
}

fn result_content(response: &Value) -> Value {
    let result = response
        .get("result")
        .unwrap_or_else(|| panic!("tools/call should return a result, got: {response}"));
    let content = result
        .get("content")
        .and_then(|content| content.as_array())
        .expect("result should have content");
    let text = content[0]
        .get("text")
        .and_then(|text| text.as_str())
        .expect("first content item should be text");
    serde_json::from_str(text).expect("tool result should be valid JSON")
}

#[tokio::test]
async fn full_stdio_session_with_sandbox() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let mut server = Server::spawn(directory.path()).await;
    initialize(&mut server).await;

    // tools/list exposes all four tools.
    server
        .send(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))
        .await;
    let response = server.read_response(2).await;
    let names: Vec<&str> = response["result"]["tools"]
        .as_array()
        .expect("tools should be an array")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "create_svg",
            "validate_svg",
            "edit_svg",
            "render_svg",
            "extract_svg"
        ]
    );

    // create_svg inside the sandbox.
    server
        .send(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "create_svg",
                "arguments": { "type": "image", "output": "created.svg", "width": 320, "height": 240 }
            }
        }))
        .await;
    let response = server.read_response(3).await;
    let created = result_content(&response);
    assert_eq!(created["success"], json!(true));
    assert!(directory.path().join("created.svg").exists());

    // edit_svg applies operations and reports created ids.
    server
        .send(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "edit_svg",
                "arguments": {
                    "file": "created.svg",
                    "operations": [
                        { "type": "add_path", "layer_id": "layer-1", "path_data": "M 0 0 L 10 10" },
                        { "type": "add_layer", "name": "Extra" }
                    ]
                }
            }
        }))
        .await;
    let response = server.read_response(4).await;
    let edited = result_content(&response);
    assert_eq!(edited["applied"], json!(2));
    assert_eq!(edited["total"], json!(2));
    assert_eq!(edited["success"], json!(true));
    let created_ids = edited["createdIds"].as_array().expect("createdIds array");
    assert_eq!(created_ids.len(), 2);
    assert!(created_ids[0].as_str().expect("id").starts_with("path-"));
    assert!(created_ids[1].as_str().expect("id").starts_with("layer-"));

    // render_svg writes a real PNG inside the sandbox.
    server
        .send(&json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "render_svg",
                "arguments": {
                    "file": "created.svg",
                    "output": "rendered.png",
                    "format": "png",
                    "background": "ffffff"
                }
            }
        }))
        .await;
    let response = server.read_response(5).await;
    let rendered = result_content(&response);
    assert_eq!(rendered["success"], json!(true));
    assert_eq!(rendered["width"], json!(320));
    assert_eq!(rendered["height"], json!(240));
    let png = std::fs::read(directory.path().join("rendered.png")).expect("PNG should exist");
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]));

    // extract_svg writes JSON component files inside the sandbox.
    server
        .send(&json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "extract_svg",
                "arguments": {
                    "file": "created.svg",
                    "outputDir": "extracted",
                    "what": "all"
                }
            }
        }))
        .await;
    let response = server.read_response(7).await;
    let extracted = result_content(&response);
    assert_eq!(extracted["success"], json!(true));
    assert!(directory.path().join("extracted/paths.json").exists());
    assert!(directory.path().join("extracted/layers.json").exists());

    // create_svg + render_svg wav inside the sandbox.
    server
        .send(&json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "tools/call",
            "params": {
                "name": "create_svg",
                "arguments": { "type": "audio", "output": "tone.svg" }
            }
        }))
        .await;
    let response = server.read_response(8).await;
    assert_eq!(result_content(&response)["success"], json!(true));

    server
        .send(&json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "tools/call",
            "params": {
                "name": "render_svg",
                "arguments": { "file": "tone.svg", "output": "tone.wav", "format": "wav" }
            }
        }))
        .await;
    let response = server.read_response(9).await;
    let wav_res = result_content(&response);
    assert_eq!(wav_res["success"], json!(true));
    let wav = std::fs::read(directory.path().join("tone.wav")).expect("WAV should exist");
    assert_eq!(&wav[0..4], b"RIFF");

    // Path traversal is rejected by the sandbox.
    server
        .send(&json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "validate_svg",
                "arguments": { "file": "../outside.svg" }
            }
        }))
        .await;
    let response = server.read_response(6).await;
    assert!(
        response.get("error").is_some(),
        "path traversal should be rejected: {response}"
    );

    server.shutdown().await;
}
