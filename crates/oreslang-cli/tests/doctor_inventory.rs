use std::process::Command;

#[test]
fn json_inventory_on_empty_path_is_source_free_and_fails_required_backend() {
    let output = Command::new(env!("CARGO_BIN_EXE_atto"))
        .args(["doctor", "--json", "--require", "rust", "--require", "rust"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["missing_required"], serde_json::json!(["rust"]));
    assert_eq!(report["backends"]["rust"]["tools_found"]["cargo"], false);
    assert_eq!(report["backends"]["rust"]["tools_found"]["rustc"], false);
}

#[test]
fn inventory_without_requirements_is_successful_and_unknown_backend_is_rejected() {
    let output = Command::new(env!("CARGO_BIN_EXE_atto"))
        .args(["doctor", "--inventory"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("no compiler/build or guest execution")
    );
    let invalid = Command::new(env!("CARGO_BIN_EXE_atto"))
        .args(["doctor", "--require", "unknown"])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
}

#[test]
fn ordinary_doctor_remains_a_rust_builtin() {
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .arg("doctor")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("compiler backend:"));
}

#[test]
fn inventory_does_not_reveal_path_entries() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .env("PATH", dir.path())
        .args(["doctor", "--inventory", "--json", "--require", "rust"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&out.stdout).contains(&dir.path().display().to_string()));
}
