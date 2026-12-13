#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn delegated_commands_forward_native_arguments_and_exit_status() {
    let dir = tempfile::tempdir().unwrap();
    let tool = dir.path().join("component");
    fs::write(&tool, "#!/bin/sh\nprintf '<%s>\\n' \"$@\"\nexit 7\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o700)).unwrap();
    for command in ["debug", "format", "replay", "index", "coverage", "test"] {
        let env = format!("ATTO_{}_CLI", command.to_ascii_uppercase());
        let output = Command::new(env!("CARGO_BIN_EXE_atto"))
            .env(&env, &tool)
            .args([command, "--help", "--", "", "a b"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(7), "{command}: {output:?}");
        assert_eq!(output.stdout, b"<--help>\n<-->\n<>\n<a b>\n");
        let missing = Command::new(env!("CARGO_BIN_EXE_atto"))
            .env(&env, dir.path().join("missing"))
            .arg(command)
            .output()
            .unwrap();
        assert_eq!(missing.status.code(), Some(2), "{command}");
    }
}

#[test]
fn recursion_and_empty_explicit_override_refuse_new_extensions() {
    for command in ["debug", "format", "replay"] {
        let prefix = format!("ATTO_{}", command.to_ascii_uppercase());
        for (key, value) in [
            (format!("{prefix}_CLI"), ""),
            (format!("{prefix}_DISPATCH_ACTIVE"), "1"),
        ] {
            let out = Command::new(env!("CARGO_BIN_EXE_atto"))
                .env(key, value)
                .arg(command)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(2), "{command}");
        }
    }
}

#[test]
fn catalog_json_matches_text_inventory_without_starting_components() {
    let dir = tempfile::tempdir().unwrap();
    let mut cli = Command::new(env!("CARGO_BIN_EXE_atto"));
    cli.env("ATTO_DEBUG_CLI", dir.path().join("missing"))
        .env("ATTO_COMPONENTS_OFFLINE", "1")
        .arg("commands");
    let text = cli.output().unwrap();
    let json = cli.arg("--json").output().unwrap();
    assert!(text.status.success());
    assert!(json.status.success());
    assert!(json.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["schema"], "atto.command-routes.v1");
    let expected: Vec<_> = String::from_utf8(text.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    let actual: Vec<_> = report["routes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "atto {}\t{}\t{}",
                row["command"].as_str().unwrap(),
                row["executable"].as_str().unwrap(),
                row["route"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(actual, expected);
    assert!(actual
        .iter()
        .any(|row| row.starts_with("atto debug\tatto-debug\t")));
}
