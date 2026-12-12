use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "attoc-plan-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn registry(&self, data: &str) -> PathBuf {
        let path = self.0.join("registry.json");
        fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn candidate(backend: &str, rank: u32, digest: &str) -> Value {
    json!({
        "backend": backend, "rank": rank, "digest": digest,
        "target": "linux", "arch": "amd64", "abi": "gnu", "emit": "exe",
        "installed_claim": true, "evidence_claim": true, "release": true,
        "guest_aot": true, "host_aot": true, "guest_zero_gc": true,
        "host_zero_gc": true, "hard_rt": true
    })
}

fn registry() -> Value {
    json!({
        "schema_version": 1,
        "candidates": [candidate("llvm", 1, &"a".repeat(64)), candidate("forge", 2, &"b".repeat(64))]
    })
}

fn plan(path: &Path, more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_attoc"))
        .arg("plan")
        .arg("--preview-registry")
        .arg(path)
        .args([
            "--target=linux",
            "--arch=amd64",
            "--abi=gnu",
            "--emit=exe",
            "--profile=strict-aot",
            "--scope=host",
            "--gc=none",
        ])
        .args(more)
        .output()
        .unwrap()
}

fn rejected(output: Output, reason: &str) {
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let result: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(result["reason"], reason);
    assert_eq!(result["execution_authorized"], false);
}

#[test]
fn preview_never_authorizes_execution() {
    let f = Fixture::new();
    let path = f.registry(&registry().to_string());
    let output = plan(&path, &[]);
    assert!(output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["status"], "UNVERIFIED_PREVIEW");
    assert_eq!(value["candidate"]["backend"], "llvm");
    assert_eq!(value["qualification_verified"], false);
    assert_eq!(value["execution_authorized"], false);
    let output = plan(&path, &["--backend=forge"]);
    assert!(output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["candidate"]["backend"], "forge");
    assert_eq!(value["execution_authorized"], false);
}

#[test]
fn malformed_registry_and_no_downgrade() {
    let f = Fixture::new();
    let mut data = registry();
    data["candidates"][0]["host_zero_gc"] = json!(false);
    let path = f.registry(&data.to_string());
    rejected(
        plan(&path, &["--backend=llvm"]),
        "no-matching-preview-candidate",
    );
    rejected(plan(&path, &["--backend=unknown"]), "invalid-request");
    rejected(
        plan(
            &path,
            &[
                "--backend=forge",
                "--pin=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            ],
        ),
        "no-matching-preview-candidate",
    );
    let mut data = registry();
    data["schema_version"] = json!(2);
    rejected(
        plan(&f.registry(&data.to_string()), &[]),
        "unsupported-registry-version",
    );
    let mut data = registry();
    data["candidates"][0]["executable"] = json!("/tmp/untrusted");
    rejected(
        plan(&f.registry(&data.to_string()), &[]),
        "invalid-registry-json",
    );
    let duplicate = registry().to_string().replacen(
        "\"schema_version\":1",
        "\"schema_version\":1,\"schema_version\":1",
        1,
    );
    rejected(plan(&f.registry(&duplicate), &[]), "invalid-registry-json");
    rejected(
        plan(&f.registry(&" ".repeat(1024 * 1024 + 1)), &[]),
        "registry-not-bounded-regular-file",
    );
    let mut data = registry();
    data["candidates"][0]["rank"] = json!(2);
    rejected(
        plan(&f.registry(&data.to_string()), &[]),
        "ambiguous-registry",
    );
}

#[test]
fn compilation_and_raw_commands_are_not_available() {
    for args in [
        vec!["main.atto", "--target=linux"],
        vec!["compile", "main.atto"],
        vec!["--compiler", "/tmp/compiler"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_attoc"))
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn bound_route_is_preview_only_and_creates_no_output() {
    let f = Fixture::new();
    let mut data = registry();
    data["candidates"][0]["emit"] = json!("llvm-ir");
    data["candidates"][1]["emit"] = json!("llvm-ir");
    let path = f.registry(&data.to_string());
    let source = std::fs::canonicalize(&f.0)
        .unwrap()
        .join("source with spaces.atto");
    let output = std::fs::canonicalize(&f.0).unwrap().join("guest.ll");
    let run = |profile: &str, backend: &str| {
        Command::new(env!("CARGO_BIN_EXE_attoc"))
            .arg("plan")
            .arg("--preview-registry")
            .arg(&path)
            .args([
                "--target=linux",
                "--arch=amd64",
                "--abi=gnu",
                "--emit=llvm-ir",
                "--scope=guest",
                "--gc=allowed",
                "--profile",
                profile,
                "--backend",
                backend,
            ])
            .arg("--source")
            .arg(&source)
            .arg("--staging-output")
            .arg(&output)
            .output()
            .unwrap()
    };
    let result = run("dev", "llvm");
    assert!(result.status.success(), "{:?}", result);
    let v: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(v["execution_authorized"], false);
    assert_eq!(v["qualification_verified"], false);
    assert_eq!(v["route"]["backend"], "llvm");
    assert_eq!(v["route"]["transport"], "stdout");
    assert_eq!(v["route"]["args"][0], "--target=x86_64-unknown-linux-gnu");
    assert_eq!(v["route"]["args"][1], source.to_str().unwrap());
    assert!(!source.exists());
    assert!(!output.exists());
    rejected(run("strict-aot", "llvm"), "unsupported-route-policy");
    rejected(run("dev", "forge"), "unsupported-route");
}
