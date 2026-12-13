use std::process::Command;

#[test]
fn rust_inventory_preserves_legacy_report_shape_and_no_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .env("PATH", dir.path())
        .args([
            "doctor",
            "--inventory",
            "--json",
            "--require",
            "rust",
            "--require",
            "rust",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["missing_required"], serde_json::json!(["rust"]));
    assert!(!value["backends"]["rust"]["all_tools_found"]
        .as_bool()
        .unwrap());
    assert!(!String::from_utf8_lossy(&out.stdout).contains(&dir.path().display().to_string()));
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
