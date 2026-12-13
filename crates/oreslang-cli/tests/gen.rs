use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn gen(workspace: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_atto"))
        .current_dir(workspace)
        .env_remove("ATTO_GEN_CLI")
        .env_remove("ATTO_GEN_DISPATCH_ACTIVE")
        .args(["gen"])
        .args(args)
        .output()
        .unwrap()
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
fn program_preview_matches_written_source_and_never_overwrites() {
    let project = tempfile::tempdir().unwrap();
    let args = ["program", "hello", "--dir", "source files"];
    let preview = gen(project.path(), &[&["--stdout"], args.as_slice()].concat());
    assert!(preview.status.success(), "{preview:?}");
    assert!(preview.stdout.starts_with(b"fnc main()"));
    let directory = project.path().join("source files");
    assert!(!directory.exists());

    let written = gen(project.path(), &args);
    assert!(written.status.success(), "{written:?}");
    let source = directory.join("hello.atto");
    assert_eq!(fs::read(&source).unwrap(), preview.stdout);
    fs::write(&source, b"user changes").unwrap();
    let retry = gen(project.path(), &args);
    assert_eq!(retry.status.code(), Some(2), "{retry:?}");
    assert!(retry.stdout.is_empty(), "{retry:?}");
    assert_eq!(fs::read(source).unwrap(), b"user changes");
}

#[test]
fn verification_failures_leave_the_destination_untouched() {
    let project = tempfile::tempdir().unwrap();
    let missing_compiler = project.path().join("missing compiler");
    let missing_compiler = missing_compiler.to_str().unwrap();
    let cases = [
        vec!["module", "ledger", "--compiler", missing_compiler],
        vec!["program", "hello", "--stdout", "--index-facts"],
        vec!["program", "hello", "--dir", "../outside", "--index-facts"],
        vec!["actor", "Worker", "--index-facts"],
    ];
    for args in cases {
        let result = gen(project.path(), &args);
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        assert!(result.stdout.is_empty(), "{result:?}");
        assert_eq!(
            fs::read_dir(project.path()).unwrap().count(),
            0,
            "{result:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn compiler_rejection_and_unbound_facts_never_publish() {
    use std::os::unix::fs::PermissionsExt;

    let project = tempfile::tempdir().unwrap();
    let compiler = project.path().join("fixture compiler");
    let fixture = r#"#!/bin/sh
if [ "$#" = 2 ]; then
    echo 'fixture compiler rejected scaffold'
    exit 1
fi
[ "$1" = --check ] && [ -f "$2" ] && [ "$3" = --index ] && [ "$5" = --index-unit ] || exit 3
printf '{"kind":"unit","schema":"atto-index-facts-v1","unit":"%s","outcome":"accepted","source_sha256":"wrong"}\n' "$6" > "$4"
"#;
    fs::write(&compiler, fixture).unwrap();
    fs::set_permissions(&compiler, fs::Permissions::from_mode(0o700)).unwrap();

    for (flag, diagnostic) in [
        ("--compiler-check", "fixture compiler rejected scaffold"),
        (
            "--index-facts",
            "compiler index facts do not identify accepted source",
        ),
    ] {
        let result = gen(
            project.path(),
            &[
                "program",
                "hello",
                "--dir",
                "src",
                "--compiler",
                "./fixture compiler",
                flag,
            ],
        );
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        assert!(result.stdout.is_empty(), "{result:?}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(diagnostic),
            "{result:?}"
        );
        assert!(!project.path().join("src").exists(), "{result:?}");
    }
}

#[test]
fn replacement_checkpoints_exact_bytes_without_a_vcs() {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("hello.atto");
    let original = b"// Work in progress\r\nfnc main(): int { return 17; }";
    fs::write(&path, original).unwrap();
    let result = gen(project.path(), &["program", "hello", "--replace"]);
    assert!(result.status.success(), "{result:?}");
    assert_ne!(fs::read(&path).unwrap(), original);
    let checkpoints: Vec<_> = fs::read_dir(project.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    assert_eq!(checkpoints.len(), 1);
    assert_eq!(fs::read(checkpoints[0].join("original")).unwrap(), original);
    assert!(String::from_utf8_lossy(&result.stderr).contains("original saved at"));
}

#[cfg(unix)]
#[test]
fn replacement_refuses_symlinks_and_edits_made_during_checking() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("hello.atto");
    let other = project.path().join("untouched");
    fs::write(&other, "original").unwrap();
    symlink(&other, &path).unwrap();
    let result = gen(project.path(), &["program", "hello", "--replace"]);
    assert_eq!(result.status.code(), Some(2), "{result:?}");
    assert!(path.symlink_metadata().unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&other).unwrap(), "original");

    fs::remove_file(&path).unwrap();
    fs::write(&path, "original").unwrap();
    let compiler = project.path().join("fixture");
    fs::write(
        &compiler,
        "#!/bin/sh\nprintf 'concurrent edit' > hello.atto\n",
    )
    .unwrap();
    fs::set_permissions(&compiler, fs::Permissions::from_mode(0o700)).unwrap();
    let result = gen(
        project.path(),
        &["program", "hello", "--replace", "--compiler", "./fixture"],
    );
    assert_eq!(result.status.code(), Some(2), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stderr).contains("changed during generation"));
    assert_eq!(fs::read_to_string(path).unwrap(), "concurrent edit");
    assert_eq!(fs::read_dir(project.path()).unwrap().count(), 3);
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
