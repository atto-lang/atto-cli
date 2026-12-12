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
        ("--check", "fixture compiler rejected scaffold"),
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
