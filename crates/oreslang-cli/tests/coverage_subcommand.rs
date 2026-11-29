use std::process::Command;

#[test]
fn explicit_missing_extension_is_inconclusive() {
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .arg("coverage")
        .env("ATTO_COVERAGE_CLI", "/intentionally-missing-atto-coverage")
        .env_remove("ATTO_COVERAGE_DISPATCH_ACTIVE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot launch coverage extension"));
}

#[test]
fn recursive_dispatch_is_denied() {
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .arg("coverage")
        .env("ATTO_COVERAGE_DISPATCH_ACTIVE", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("recursive"));
}

#[cfg(unix)]
#[test]
fn forwards_empty_and_opaque_args_preserves_exit_and_stdio() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = std::env::temp_dir().join(format!("atto-coverage-dispatch-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let script = dir.join("runner");
    fs::write(&script,"#!/bin/sh\nprintf 'COUNT:%s\\n' \"$#\"\nfor arg in \"$@\"; do printf 'ARG:%s\\n' \"$arg\"; done\nexit 7\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    for (args, expected) in [
        (vec![], "COUNT:0\n"),
        (
            vec!["summary", "a b.sqlite", "--literal", "$HOME; false"],
            "COUNT:4\nARG:summary\nARG:a b.sqlite\nARG:--literal\nARG:$HOME; false\n",
        ),
        (vec!["--full"], "COUNT:1\nARG:--full\n"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_atto"))
            .arg("coverage")
            .args(args)
            .env("ATTO_COVERAGE_CLI", &script)
            .env_remove("ATTO_COVERAGE_DISPATCH_ACTIVE")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(7), "{out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
    }
    fs::write(&script, "#!/bin/sh\nkill -TERM $$\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .arg("coverage")
        .env("ATTO_COVERAGE_CLI", &script)
        .env_remove("ATTO_COVERAGE_DISPATCH_ACTIVE")
        .output()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(out.status.code(), Some(2));
}
