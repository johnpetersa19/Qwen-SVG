//! End-to-end tests for the `qwen-svg` executable.

use std::process::Command;

#[test]
fn create_and_validate_image_use_distinct_output_arguments() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let output = directory.path().join("image.svg");

    let create = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["create", "image", "--output"])
        .arg(&output)
        .args(["--width", "320", "--height", "240"])
        .output()
        .expect("qwen-svg should execute");

    assert!(
        create.status.success(),
        "create failed: {}",
        String::from_utf8_lossy(&create.stderr)
    );
    assert!(output.exists());

    let validate = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .arg("validate")
        .arg(&output)
        .output()
        .expect("qwen-svg should execute");

    assert!(
        validate.status.success(),
        "validate failed: {}",
        String::from_utf8_lossy(&validate.stderr)
    );
    assert!(String::from_utf8_lossy(&validate.stdout).contains("Valid: 1/1"));
}

#[test]
fn machine_output_uses_output_format() {
    let output = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["--output-format", "json", "validate"])
        .output()
        .expect("qwen-svg should execute");

    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout)
        .trim_start()
        .starts_with('['));
}

#[test]
fn render_png_writes_a_real_image() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let svg = directory.path().join("image.svg");
    let png = directory.path().join("image.png");

    let create = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["create", "image", "--output"])
        .arg(&svg)
        .args(["--width", "320", "--height", "240"])
        .output()
        .expect("qwen-svg should execute");
    assert!(
        create.status.success(),
        "create failed: {}",
        String::from_utf8_lossy(&create.stderr)
    );

    let render = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["render"])
        .arg(&svg)
        .args(["--output"])
        .arg(&png)
        .args(["--format", "png", "--background", "ffffff"])
        .output()
        .expect("qwen-svg should execute");
    assert!(
        render.status.success(),
        "render failed: {}",
        String::from_utf8_lossy(&render.stderr)
    );

    let bytes = std::fs::read(&png).expect("rendered PNG should exist");
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]));
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    assert_eq!((width, height), (320, 240));
    assert!(String::from_utf8_lossy(&render.stdout).contains("320x240"));
}

#[test]
fn render_rejects_unimplemented_formats_without_writing_output() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let svg = directory.path().join("image.svg");
    let output = directory.path().join("image.jpg");

    let create = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["create", "image", "--output"])
        .arg(&svg)
        .output()
        .expect("qwen-svg should execute");
    assert!(create.status.success());

    let render = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["render"])
        .arg(&svg)
        .args(["--output"])
        .arg(&output)
        .args(["--format", "jpg"])
        .output()
        .expect("qwen-svg should execute");

    assert!(
        !render.status.success(),
        "jpg render should fail explicitly"
    );
    assert!(!output.exists(), "no placeholder file should be written");
    assert!(String::from_utf8_lossy(&render.stderr).contains("not implemented yet"));
}

#[test]
fn edit_applies_operations_and_reports_failures() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let svg = directory.path().join("image.svg");

    let create = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["create", "image", "--output"])
        .arg(&svg)
        .output()
        .expect("qwen-svg should execute");
    assert!(create.status.success());

    let edit = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["edit"])
        .arg(&svg)
        .args([
            "--ops-json",
            r#"[{"type":"add_layer","name":"Extra"},{"type":"set_opacity","element_id":"missing","opacity":0.5}]"#,
        ])
        .output()
        .expect("qwen-svg should execute");

    // A operação válida é aplicada e gravada; a inválida é reportada com exit != 0.
    assert!(!edit.status.success(), "failed ops should set exit code");
    let stdout = String::from_utf8_lossy(&edit.stdout);
    assert!(stdout.contains("Applied 1/2"));
    assert!(stdout.contains("set_opacity"));
    assert!(stdout.contains("not found"));

    let edited = std::fs::read_to_string(&svg).expect("edited SVG should exist");
    assert!(edited.contains("data-qwen-layer-name=\"Extra\""));
}

#[test]
fn edit_requires_operations() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let svg = directory.path().join("image.svg");

    let create = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["create", "image", "--output"])
        .arg(&svg)
        .output()
        .expect("qwen-svg should execute");
    assert!(create.status.success());

    let edit = Command::new(env!("CARGO_BIN_EXE_qwen-svg"))
        .args(["edit"])
        .arg(&svg)
        .output()
        .expect("qwen-svg should execute");

    assert!(!edit.status.success());
    assert!(String::from_utf8_lossy(&edit.stderr).contains("no edit operations specified"));
}
