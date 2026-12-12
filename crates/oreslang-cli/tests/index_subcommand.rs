use std::process::Command;

#[test]
fn missing_index_extension_is_inconclusive() {
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .arg("index")
        .env("ATTO_INDEX_CLI", "/intentionally-missing-atto-index")
        .env_remove("ATTO_INDEX_DISPATCH_ACTIVE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot launch index extension"));
}

#[cfg(unix)]
#[test]
fn index_preserves_opaque_args_and_exit() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = std::env::temp_dir().join(format!("atto-index-dispatch-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let script = dir.join("runner");
    fs::write(&script, "#!/bin/sh\nprintf '%s\\n' \"$@\"\nexit 7\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .args(["index", "serve", "--port", "7402", "--db", "a b.sqlite"])
        .env("ATTO_INDEX_CLI", &script)
        .env_remove("ATTO_INDEX_DISPATCH_ACTIVE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "serve\n--port\n7402\n--db\na b.sqlite\n"
    );
    fs::write(&script, "#!/bin/sh\nkill -TERM $$\n").unwrap();
    let direct = Command::new(&script).status().unwrap();
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(
        direct.signal(),
        Some(15),
        "fixture must actually terminate by signal"
    );
    let out = Command::new(env!("CARGO_BIN_EXE_atto"))
        .arg("index")
        .env("ATTO_INDEX_CLI", &script)
        .env_remove("ATTO_INDEX_DISPATCH_ACTIVE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    fs::remove_dir_all(dir).unwrap();
}
