use std::path::Path;
use std::process::Command;

#[test]
fn missing_topology_extension_is_inconclusive() {
    let output = Command::new(env!("CARGO_BIN_EXE_atto"))
        .args(["deploy", "plan", "input.json"])
        .env(
            "ATTO_TOPOLOGY_CLI",
            Path::new(env!("CARGO_BIN_EXE_atto")).join("missing"),
        )
        .env_remove("ATTO_TOPOLOGY_DISPATCH_ACTIVE")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot launch topology extension"));
}

#[cfg(unix)]
#[test]
fn delegates_only_the_read_only_plan_with_the_exact_path_and_result() {
    use std::{fs, os::unix::fs::PermissionsExt};

    let dir = std::env::temp_dir().join(format!("atto-deploy-plan-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let script = dir.join("atto-topology");
    fs::write(&script, "#!/bin/sh\nprintf '%s\\n' \"$@\"\nexit 7\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();

    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_atto"))
            .args(args)
            .env("ATTO_TOPOLOGY_CLI", &script)
            .env_remove("ATTO_TOPOLOGY_DISPATCH_ACTIVE")
            .output()
            .unwrap()
    };
    let output = invoke(&["deploy", "plan", "--", "-a b.json"]);
    assert_eq!(output.status.code(), Some(7));
    assert_eq!(output.stdout, b"upgrade-plan\n-a b.json\n");

    let live = invoke(&["deploy", "plan", "--live", "--", "-a b.json"]);
    assert_eq!(live.status.code(), Some(7));
    assert_eq!(live.stdout, b"upgrade-plan-live\n-a b.json\n");

    let rejected = invoke(&["deploy", "apply", "input.json"]);
    assert_eq!(rejected.status.code(), Some(2));
    assert!(rejected.stdout.is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missing_deploy_extension_changes_nothing() {
    let output = Command::new(env!("CARGO_BIN_EXE_atto"))
        .args(["deploy", "promote", "--cohort", "quotes"])
        .env(
            "ATTO_DEPLOY_CLI",
            Path::new(env!("CARGO_BIN_EXE_atto")).join("missing"),
        )
        .env_remove("ATTO_DEPLOY_DISPATCH_ACTIVE")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot launch deploy extension"));
}

#[cfg(unix)]
#[test]
fn forwards_every_live_command_with_its_arguments_and_exit_status() {
    use std::{fs, os::unix::fs::PermissionsExt};

    let dir = std::env::temp_dir().join(format!("atto-deploy-live-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let script = dir.join("atto-deploy");
    // 3 is atto-deploy's "no reply, the change may have run".
    fs::write(&script, "#!/bin/sh\nprintf '%s\\n' \"$@\"\nexit 3\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();

    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_atto"))
            .arg("deploy")
            .args(args)
            .env("ATTO_DEPLOY_CLI", &script)
            .env_remove("ATTO_DEPLOY_DISPATCH_ACTIVE")
            .output()
            .unwrap()
    };
    for verb in [
        "build", "inspect", "stage", "traffic", "canary", "rollback", "promote", "abort",
        "receipt", "changed", "keygen", "sign",
    ] {
        for tail in [
            &[][..],
            &["--help"][..],
            &["--cohort", "a b", "--image", "-v2.so", "--percent", "12.5"][..],
        ] {
            let output = invoke(&[&[verb], tail].concat());
            let expected: String = [&[verb], tail]
                .concat()
                .iter()
                .map(|argument| format!("{argument}\n"))
                .collect();
            assert_eq!(output.status.code(), Some(3), "{verb} {tail:?}");
            assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        }
    }

    // A verb the launcher does not know never reaches the extension.
    let rejected = invoke(&["apply", "--cohort", "quotes"]);
    assert_eq!(rejected.status.code(), Some(2));
    assert!(rejected.stdout.is_empty());
    fs::remove_dir_all(dir).unwrap();
}
