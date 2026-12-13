use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn gen(workspace: &Path, args: &[&str]) -> Output {
    return Command::new(env!("CARGO_BIN_EXE_atto"))
        .current_dir(workspace)
        .env_remove("ATTO_GEN_CLI")
        .env_remove("ATTO_GEN_DISPATCH_ACTIVE")
        .args(["gen"])
        .args(args)
        .output()
        .unwrap();
}

#[test]
fn atto_gen_forwards_help_and_generates_both_actor_modes() {
    let project = tempfile::tempdir().unwrap();
    let help = gen(project.path(), &["--help"]);
    assert!(help.status.success(), "{help:?}");
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(help.contains("module") && help.contains("actor"), "{help}");

    let concurrent = gen(project.path(), &["actor", "Counter"]);
    assert!(concurrent.status.success(), "{concurrent:?}");
    let source = fs::read_to_string(project.path().join("Counter.atto")).unwrap();
    assert!(source.starts_with("define actor Counter as\n"));
    assert!(source.contains("receive(ActorMail<int> message): void"));

    let serial = gen(
        project.path(),
        &[
            "actor",
            "SerialCounter",
            "--serial",
            "--dir",
            "actor examples",
        ],
    );
    assert!(serial.status.success(), "{serial:?}");
    let source =
        fs::read_to_string(project.path().join("actor examples/SerialCounter.atto")).unwrap();
    assert!(source.starts_with("define serial actor SerialCounter as\n"));
}

#[test]
fn atto_gen_rejects_invalid_paths_before_writing_files() {
    let project = tempfile::tempdir().unwrap();
    for name in ["../outside", "broken-name", "7billing", "COM1"] {
        let result = gen(project.path(), &["module", name, "--dir", "generated"]);
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        assert!(result.stdout.is_empty(), "{result:?}");
        assert!(!project.path().join("generated").exists());
    }
}

#[test]
fn preview_is_deterministic_and_never_creates_directories() {
    let project = tempfile::tempdir().unwrap();
    for (kind, extra) in [
        ("module", &[][..]),
        ("actor", &[][..]),
        ("actor", &["--serial"][..]),
    ] {
        let mut args = vec![kind, "Example", "--dir", "generated"];
        args.extend_from_slice(extra);
        let mut preview_args = args.clone();
        preview_args.push("--dry-run");
        let first = gen(project.path(), &preview_args);
        let second = gen(project.path(), &preview_args);
        assert!(first.status.success() && second.status.success());
        assert_eq!(first.stdout, second.stdout);
        assert!(!project.path().join("generated").exists());
        let written = gen(project.path(), &args);
        assert!(written.status.success(), "{written:?}");
        let path = project.path().join("generated/Example.atto");
        assert_eq!(fs::read(&path).unwrap(), first.stdout);
        fs::remove_dir_all(project.path().join("generated")).unwrap();
    }
}

#[test]
fn regeneration_check_detects_drift_without_overwriting() {
    let project = tempfile::tempdir().unwrap();
    let args = ["actor", "Worker", "--dir", "src"];
    let check = ["actor", "Worker", "--dir", "src", "--check"];
    let missing = gen(project.path(), &check);
    assert_eq!(missing.status.code(), Some(2));
    assert!(!project.path().join("src").exists());
    assert!(gen(project.path(), &args).status.success());
    assert!(gen(project.path(), &check).status.success());
    let path = project.path().join("src/Worker.atto");
    let edited = b"// manually edited\n";
    fs::write(&path, edited).unwrap();
    assert_eq!(gen(project.path(), &check).status.code(), Some(2));
    assert_eq!(gen(project.path(), &args).status.code(), Some(2));
    assert_eq!(fs::read(&path).unwrap(), edited);
    let preview = gen(
        project.path(),
        &["actor", "Worker", "--dir", "src", "--dry-run"],
    );
    assert!(preview.status.success());
    assert_ne!(preview.stdout, edited);
    assert_eq!(fs::read(&path).unwrap(), edited);
    let conflicting = gen(
        project.path(),
        &["actor", "Worker", "--dir", "src", "--check", "--dry-run"],
    );
    assert_eq!(conflicting.status.code(), Some(2));
    assert_eq!(fs::read(&path).unwrap(), edited);
}

#[test]
fn bundled_parser_uses_embedded_schema_and_explicit_arguments() {
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join(".cli-flags.toml"),
        "not the installed schema",
    )
    .unwrap();
    let direct = Command::new(env!("CARGO_BIN_EXE_atto-gen"))
        .current_dir(project.path())
        .env("ATTO_GEN_DIR", "ambient-dir")
        .env("ATTO_GEN_SERIAL", "true")
        .args(["actor", "Example", "--dry-run"])
        .output()
        .unwrap();
    assert!(direct.status.success(), "{direct:?}");
    assert!(String::from_utf8_lossy(&direct.stdout).starts_with("define actor Example as"));
    assert!(!project.path().join("ambient-dir").exists());
    assert_eq!(
        direct.stdout,
        gen(project.path(), &["actor", "Example", "--dry-run"]).stdout
    );
    for args in [
        &["module", "Example", "--serial"][..],
        &["module", "Example", "--bogus"][..],
        &["module", "Example", "--dir"][..],
        &["module", "Example", "--dir", "--dry-run"][..],
        &["module", "Example", "--dir", "--"][..],
        &["module", "Example", "--dir="][..],
        &["unknown", "module", "Example"][..],
        &["module", "Example", "--dry-run", "--dry-run"][..],
        &["actor", "Example", "--serial=false"][..],
        &["module", "Example", "--dir=first", "--dir=second"][..],
        &["actor", "Example", "--serial", "--serial"][..],
        &["module", "Example", "--check=true"][..],
    ] {
        let result = gen(project.path(), args);
        assert_eq!(result.status.code(), Some(2), "{args:?}: {result:?}");
        assert!(result.stdout.is_empty());
    }
    assert_eq!(fs::read_dir(project.path()).unwrap().count(), 1);
}
