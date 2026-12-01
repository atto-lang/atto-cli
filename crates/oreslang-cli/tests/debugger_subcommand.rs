use std::process::Command;

#[test]
fn explicit_missing_debugger_is_inconclusive() {
    let dir = std::env::temp_dir().join(format!("atto-missing-debugger-{}", std::process::id()));
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .arg("debugger")
        .env("ATTO_DEBUGGER_CLI", dir.join("missing"))
        .env_remove("ATTO_DEBUGGER_DISPATCH_ACTIVE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot launch debugger extension"));
}

#[test]
fn recursive_debugger_dispatch_is_refused() {
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .arg("debugger")
        .env("ATTO_DEBUGGER_DISPATCH_ACTIVE", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("recursive"));
}

#[cfg(unix)]
#[test]
fn forwards_raw_args_stdio_and_child_status() {
    use std::{fs, io::Write, os::unix::fs::PermissionsExt, process::Stdio};
    let dir = std::env::temp_dir().join(format!("atto-debugger-dispatch-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let script = dir.join("runner");
    fs::write(&script, "#!/bin/sh\nprintf 'COUNT:%s\\n' \"$#\"\nfor arg in \"$@\"; do printf 'ARG:%s\\n' \"$arg\"; done\ncat\nprintf 'stderr\\n' >&2\nexit 7\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    for (args, expected) in [
        (vec![], "COUNT:0\n"),
        (vec!["--help"], "COUNT:1\nARG:--help\n"),
        (vec!["--version"], "COUNT:1\nARG:--version\n"),
        (
            vec!["summarize", "--", "a b.tsv", ""],
            "COUNT:4\nARG:summarize\nARG:--\nARG:a b.tsv\nARG:\n",
        ),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_atto"))
            .arg("debugger")
            .args(args)
            .env("ATTO_DEBUGGER_CLI", &script)
            .env_remove("ATTO_DEBUGGER_DISPATCH_ACTIVE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"sample capture\n")
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(7));
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            format!("{expected}sample capture\n")
        );
        assert_eq!(out.stderr, b"stderr\n");
    }
    fs::remove_dir_all(dir).unwrap();
}
