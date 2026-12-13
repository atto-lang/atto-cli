#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn delegated_commands_forward_native_arguments_and_exit_status() {
    let dir = tempfile::tempdir().unwrap();
    let tool = dir.path().join("component");
    fs::write(
        &tool,
        "#!/bin/sh\nprintf '<%s>\\n' \"$@\"\nexit 7\n",
    )
    .unwrap();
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
