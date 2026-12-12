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
