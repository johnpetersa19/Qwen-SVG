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
