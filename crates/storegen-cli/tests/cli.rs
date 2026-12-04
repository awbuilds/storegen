// SPDX-License-Identifier: MIT
//! End-to-end CLI tests. These exercise the real headless Rune renderer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::*;

fn storegen() -> Command {
    Command::cargo_bin("storegen").expect("binary exists")
}

#[test]
fn version_is_zero_eight_zero() {
    storegen()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("0.8.0"));
}

#[test]
fn init_render_validate_and_check() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("store-assets");
    storegen()
        .args(["init", "CLI Test", "--dir"])
        .arg(&project)
        .args(["--package", "dev.storegen.clitest"])
        .assert()
        .success();
    assert!(project.join("project.toml").is_file());

    storegen()
        .args(["render", "--project"])
        .arg(&project)
        .assert()
        .success();
    let first = project.join("out/android/phone/en-US/01-home.png");
    assert!(first.is_file());
    let before = std::fs::read(&first).unwrap();

    storegen()
        .args(["validate", "--project"])
        .arg(&project)
        .arg("--strict")
        .assert()
        .success()
        .stdout(predicate::str::contains("0 error(s), 0 warning(s)"));

    storegen()
        .args(["render", "--project"])
        .arg(&project)
        .arg("--check")
        .assert()
        .success()
        .stdout(predicate::str::contains("passed"));
    assert_eq!(before, std::fs::read(&first).unwrap());
}

#[test]
fn validate_reports_corrupt_output_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("store-assets");
    storegen()
        .args(["init", "Broken", "--dir"])
        .arg(&project)
        .assert()
        .success();
    storegen()
        .args(["render", "--project"])
        .arg(&project)
        .assert()
        .success();
    std::fs::write(
        project.join("out/android/phone/en-US/01-home.png"),
        b"not a png",
    )
    .unwrap();
    storegen()
        .args(["validate", "--project"])
        .arg(&project)
        .arg("--strict")
        .assert()
        .failure()
        .stderr(predicate::str::contains("validation failed"))
        .stderr(predicate::str::contains("internal panic").not());
}

#[test]
fn check_does_not_rewrite_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("store-assets");
    storegen()
        .args(["init", "Check", "--dir"])
        .arg(&project)
        .assert()
        .success();
    storegen()
        .args(["render", "--project"])
        .arg(&project)
        .assert()
        .success();
    let output = project.join("out/android/phone/en-US/01-home.png");
    std::fs::write(&output, b"intentionally stale").unwrap();
    storegen()
        .args(["render", "--project"])
        .arg(&project)
        .arg("--check")
        .assert()
        .failure();
    assert_eq!(std::fs::read(&output).unwrap(), b"intentionally stale");
}
#[test]
fn malformed_project_is_a_clean_error() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("bad");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("project.toml"), "this is not toml").unwrap();
    storegen()
        .args(["validate", "--project"])
        .arg(&project)
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("could not parse")
                .or(predicate::str::contains("invalid project")),
        );
}

#[test]
fn json_output_is_machine_readable() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("store-assets");
    storegen()
        .args(["init", "JSON Test", "--dir"])
        .arg(&project)
        .arg("--json")
        .assert()
        .success()
        .stdout(predicate::str::contains("\"ok\":true"));
    storegen()
        .args(["render", "--project"])
        .arg(&project)
        .arg("--json")
        .assert()
        .success()
        .stdout(predicate::str::contains("\"rendered\""));
    let _ = Path::new(&project);
}

#[test]
fn merge_manifest_preserves_other_assets() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("store-assets");
    storegen()
        .args(["init", "Merge", "--dir"])
        .arg(&project)
        .assert()
        .success();
    storegen()
        .args(["render", "--project"])
        .arg(&project)
        .assert()
        .success();
    let manifest_path = project.join("out/manifest.json");
    let before: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    assert_eq!(before["outputs"].as_array().unwrap().len(), 3);
    storegen()
        .args(["render", "--project"])
        .arg(&project)
        .args(["--only", "home", "--merge-manifest", "--force"])
        .assert()
        .success();
    let after: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    assert_eq!(after["outputs"].as_array().unwrap().len(), 3);
    assert!(
        after["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|output| output["slide"] == "home")
    );
}

#[test]
fn capture_from_a_file_writes_the_slide_and_reports_json() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("store-assets");
    storegen()
        .args(["init", "Capture Test", "--dir"])
        .arg(&project)
        .assert()
        .success();
    let shot = dir.path().join("shot.png");
    std::fs::write(&shot, storegen_core::imageinfo::tiny_png(64, 128, false)).unwrap();
    let output = storegen()
        .args(["capture", "--project"])
        .arg(&project)
        .args(["--only", "home", "--locale", "en-US", "--from"])
        .arg(&shot)
        .arg("--json")
        .assert()
        .success()
        .get_output()
        .clone();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.trim().lines().count(), 1);
    let value: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(value["capture"]["slide"], "home");
    assert_eq!(value["capture"]["width"], 64);
    assert!(
        project
            .join("screenshots/android/phone/en-US/home.png")
            .is_file()
    );
}

#[test]
fn capture_rejects_an_unknown_slide_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("store-assets");
    storegen()
        .args(["init", "Capture Test", "--dir"])
        .arg(&project)
        .assert()
        .success();
    let shot = dir.path().join("shot.png");
    std::fs::write(&shot, storegen_core::imageinfo::tiny_png(8, 8, false)).unwrap();
    storegen()
        .args(["capture", "--project"])
        .arg(&project)
        .args(["--only", "missing", "--from"])
        .arg(&shot)
        .assert()
        .failure()
        .stderr(predicate::str::contains("does not match"));
}

#[test]
fn failed_render_check_emits_one_json_object() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("store-assets");
    storegen()
        .args(["init", "Check Test", "--dir"])
        .arg(&project)
        .assert()
        .success();
    storegen()
        .args(["render", "--project"])
        .arg(&project)
        .assert()
        .success();
    std::fs::write(
        project.join("out/android/phone/en-US/01-home.png"),
        b"not a png",
    )
    .unwrap();
    let output = storegen()
        .args(["render", "--project"])
        .arg(&project)
        .args(["--check", "--json"])
        .assert()
        .failure()
        .get_output()
        .clone();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.trim().lines().count(), 1);
    let value: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(value["ok"], false);
}
