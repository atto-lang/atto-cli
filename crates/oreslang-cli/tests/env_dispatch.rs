use std::process::Command;
fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_atto"));
    cmd.env_remove("ATTO_ENV_CLI")
        .env_remove("ATTO_ENV_DISPATCH_ACTIVE");
    cmd
}
#[test]
fn empty_override_fails_closed() {
    let out = cli()
        .env("ATTO_ENV_CLI", "")
        .args(["env", "--help"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("ATTO_ENV_CLI must not be empty"));
}
#[test]
fn recursion_refused_before_launch() {
    let out = cli()
        .env("ATTO_ENV_DISPATCH_ACTIVE", "1")
        .args(["env", "list"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("recursive extension dispatch refused"));
}
#[cfg(unix)]
#[test]
fn preserves_literal_arguments_and_child_status() {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let dir = loop {
        let p = std::env::temp_dir().join(format!(
            "atto-env-dispatch-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&p) {
            Ok(()) => break Temp(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("{e}"),
        }
    };
    let exe = dir.0.join("extension with spaces");
    fs::write(&exe, "#!/bin/sh\nprintf '<%s>\\n' \"$@\"\nexit 17\n").unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    let out = cli()
        .env("ATTO_ENV_CLI", &exe)
        .args(["env", "--help", "--", "", "a b"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(17));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "<--help>\n<-->\n<>\n<a b>\n"
    );
    assert!(out.stderr.is_empty());
    let out = cli()
        .env("ATTO_ENV_CLI", &exe)
        .args(["venv", "--help", "--", "", "a b"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(17));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "<--help>\n<-->\n<>\n<a b>\n"
    );
    let out = cli()
        .env("ATTO_ENV_CLI", &exe)
        .args(["develop", "--command", "/absolute/path", "--", "", "a b"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(17));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "<develop>\n<--command>\n</absolute/path>\n<-->\n<>\n<a b>\n"
    );
    assert!(out.stderr.is_empty());
    let out = cli()
        .env("ATTO_ENV_CLI", dir.0.join("nonexistent"))
        .args(["env", "list"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot launch env extension"));
}

#[test]
fn aliases_share_override_and_recursion_policy() {
    for command in ["venv", "develop"] {
        let out = cli()
            .env("ATTO_ENV_CLI", "")
            .args([command, "--help"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&out.stderr).contains("ATTO_ENV_CLI must not be empty"));
        let out = cli()
            .env("ATTO_ENV_DISPATCH_ACTIVE", "1")
            .args([command, "--help"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("recursive extension dispatch refused")
        );
    }
}

#[test]
fn environment_routes_are_listed_without_starting_the_component() {
    let output = cli()
        .env("ATTO_ENV_CLI", "")
        .args(["commands", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let routes = report["routes"].as_array().unwrap();
    for command in ["env", "develop"] {
        assert!(routes
            .iter()
            .any(|r| r["command"] == command && r["executable"] == "atto-env"));
    }
}
