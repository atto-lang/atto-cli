#![cfg(unix)]
#[path = "support/function_coverage.rs"]
mod function_coverage;

use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn executable(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}
#[test]
fn build_refuses_uninstrumented_and_preserves_existing_output() {
    let dir = std::env::temp_dir().join(format!("atto-coverage-build-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let source = dir.join("source file.atto");
    fs::write(&source, "fnc main() -> int { return 42; }").unwrap();
    let compiler = dir.join("compiler");
    let output = dir.join("output.wasm");
    executable(&compiler, "#!/bin/sh\n[ \"$1\" = --coverage=functions ] || exit 9\nprintf '\\000asm\\001\\000\\000\\000'\n");
    let run = |mode: &str| {
        Command::new(env!("CARGO_BIN_EXE_atto"))
            .args(["build", mode, "--compiler"])
            .arg(&compiler)
            .arg("-o")
            .arg(&output)
            .arg(&source)
            .output()
            .unwrap()
    };
    assert!(!run("--coverage=functions").status.success());
    assert!(!output.exists());
    assert!(!run("--coverage=full").status.success());
    assert!(!output.exists());
    fs::write(&output, b"preserve").unwrap();
    assert!(!run("--coverage=functions").status.success());
    assert_eq!(fs::read(&output).unwrap(), b"preserve");
    fs::remove_file(&output).unwrap();
    executable(&compiler, "#!/bin/sh\nexit 7\n");
    assert!(!run("--coverage=functions").status.success());
    assert!(!output.exists());
    assert!(fs::read_dir(&dir).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".atto-build-")));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn build_publishes_exact_valid_fixture_and_never_executes_guest() {
    let dir = std::env::temp_dir().join(format!("atto-build-positive-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let source = dir.join("source.atto");
    fs::write(&source, "fnc main() -> int { return 42; }").unwrap();
    let compiler = dir.join("compiler");
    let output = dir.join("artifact.wasm");
    let fixture = dir.join("source.atto.wasm");
    let bytes = function_coverage::function_coverage_wasm();
    fs::write(&fixture, &bytes).unwrap();
    executable(
        &compiler,
        "#!/bin/sh\n[ \"$1\" = --coverage=functions ] || exit 9\ncat \"$2.wasm\"\n",
    );
    let status = Command::new(env!("CARGO_BIN_EXE_atto"))
        .args(["build", "--coverage=functions", "--compiler"])
        .arg(&compiler)
        .arg("-o")
        .arg(&output)
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(fs::read(&output).unwrap(), bytes);
    fs::remove_file(&output).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_atto-build"))
        .arg("--coverage=functions")
        .arg("-o")
        .arg(&output)
        .arg(&source)
        .env("ATTO_MANAGED_COMPILER", &compiler)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(fs::read(&output).unwrap(), bytes);
    fs::remove_dir_all(dir).unwrap();
}
