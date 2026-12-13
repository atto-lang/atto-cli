//! Real Rust executable checks with no interpreter on PATH, not a hermetic release test.
use std::{fs, path::Path, process::Command};

fn command(binary: &str, work: &Path, path: &Path) -> Command {
    let mut cmd = Command::new(binary);
    cmd.current_dir(work)
        .env("PATH", path)
        .env_remove("ATTO_GEN_DISPATCH_ACTIVE")
        .env_remove("ATTO_GEN_CLI");
    cmd
}

#[test]
fn generator_direct_and_both_launcher_aliases_agree_without_path_tools() {
    let temp = tempfile::tempdir().unwrap();
    let empty = temp.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let direct = env!("CARGO_BIN_EXE_atto-gen");
    let mut expected = None;
    for (i, binary) in [
        direct,
        env!("CARGO_BIN_EXE_atto"),
        env!("CARGO_BIN_EXE_oreslang"),
    ]
    .iter()
    .enumerate()
    {
        let work = temp.path().join(format!("case-{i}"));
        fs::create_dir(&work).unwrap();
        let invoke = |args: &[&str]| {
            let mut cmd = command(binary, &work, &empty);
            if i != 0 {
                cmd.env("ATTO_GEN_CLI", direct).arg("gen");
            }
            cmd.args(args).output().unwrap()
        };
        let preview = invoke(&["actor", "Worker", "--dir", "src", "--dry-run"]);
        assert!(preview.status.success(), "{preview:?}");
        assert!(!work.join("src").exists());
        assert!(invoke(&["actor", "Worker", "--dir", "src"])
            .status
            .success());
        let path = work.join("src/Worker.atto");
        let bytes = fs::read(&path).unwrap();
        assert_eq!(bytes, preview.stdout);
        if let Some(ref reference) = expected {
            assert_eq!(&bytes, reference);
        } else {
            expected = Some(bytes.clone());
        }
        assert!(invoke(&["actor", "Worker", "--dir", "src", "--check"])
            .status
            .success());
        assert_eq!(
            invoke(&["actor", "Worker", "--dir", "src"]).status.code(),
            Some(2)
        );
        assert_eq!(
            invoke(&["module", "../outside", "--dir", "src"])
                .status
                .code(),
            Some(2)
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read_dir(work.join("src")).unwrap().count(), 1);
    }
}

#[cfg(unix)]
#[test]
fn interpreter_dependent_fixture_fails_without_falling_back_to_real_generator() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let empty = temp.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let script = temp.path().join("legacy-generator");
    fs::write(
        &script,
        "#!/usr/bin/env python3\nprint('unexpected legacy execution')\n",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let output = command(env!("CARGO_BIN_EXE_atto"), temp.path(), &empty)
        .env("ATTO_GEN_CLI", &script)
        .args(["gen", "module", "Worker"])
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(!temp.path().join("Worker.atto").exists());
}

#[test]
fn launcher_catalog_and_doctor_do_not_need_path_tools() {
    let temp = tempfile::tempdir().unwrap();
    for binary in [env!("CARGO_BIN_EXE_atto"), env!("CARGO_BIN_EXE_oreslang")] {
        let report = command(binary, temp.path(), temp.path())
            .args(["commands", "--json"])
            .output()
            .unwrap();
        assert!(report.status.success(), "{report:?}");
        let report: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
        assert_eq!(report["schema"], "atto.command-routes.v1");
        let inventory = command(binary, temp.path(), temp.path())
            .args(["doctor", "--inventory", "--json"])
            .output()
            .unwrap();
        assert!(inventory.status.success(), "{inventory:?}");
        let inventory: serde_json::Value = serde_json::from_slice(&inventory.stdout).unwrap();
        assert_eq!(inventory["schema_version"], 1);
    }
}
