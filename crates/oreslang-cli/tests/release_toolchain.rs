#[path = "support/component_case.rs"]
mod component_case;

use component_case::{
    assert_components, assert_ok, assert_refused, component_cache, isolated_command,
};
use oreslang_cli::components::{Catalog, Component};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TARGET: &str = env!("ATTO_COMPONENT_TARGET");
const EMBEDDED_CATALOG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/component-catalog.json"));

#[derive(Deserialize)]
struct ReleaseInventory {
    components: Vec<ReleasePackage>,
}

#[derive(Deserialize)]
struct ReleasePackage {
    component: Component,
    compiler: Option<Component>,
}

impl ReleasePackage {
    fn required_components(&self) -> Vec<Component> {
        let mut required = vec![self.component];
        required.extend(self.compiler);
        return required;
    }
}

struct CleanCase {
    workspace: PathBuf,
    cache: PathBuf,
}

impl CleanCase {
    fn new(root: &Path, name: &str) -> Self {
        let workspace = root.join(name);
        fs::create_dir(&workspace).unwrap();
        let cache = workspace.join("empty cache");
        return Self { workspace, cache };
    }

    fn atto(&self, offline: bool) -> Command {
        return isolated_command(
            Path::new(env!("CARGO_BIN_EXE_atto")),
            &self.workspace,
            &self.cache,
            offline,
        );
    }

    fn install(&self, component: Component, offline: bool) -> Output {
        return self
            .atto(offline)
            .args(["toolchain", "install", component.name()])
            .output()
            .unwrap();
    }

    fn import(&self, archive_dir: &Path, component: Component) {
        let archive = archive_dir.join(format!("{}.zip", component.name()));
        assert_ok(
            self.atto(true)
                .args(["toolchain", "import", component.name()])
                .arg(&archive)
                .output()
                .unwrap_or_else(|error| panic!("could not import {}: {error}", archive.display())),
        );
    }

    fn assert_cache(&self, components: &[Component]) {
        let names: Vec<_> = components
            .iter()
            .map(|component| component.name())
            .collect();
        assert_components(&component_cache(&self.cache), &names);
    }
}

fn qualify_installation(root: &Path, package: &ReleasePackage, archives: Option<&Path>) {
    let case = CleanCase::new(root, package.component.name());
    assert_refused(
        case.install(package.component, true),
        "missing from the offline cache",
    );
    assert!(!case.cache.exists());

    let expected = package.required_components();
    if let Some(archives) = archives {
        for &component in &expected {
            case.import(archives, component);
        }
    } else {
        assert_ok(case.install(package.component, false));
    }
    case.assert_cache(&expected);

    let warm = assert_ok(case.install(package.component, true));
    assert!(warm.stdout.is_empty() && warm.stderr.is_empty(), "{warm:?}");
    case.assert_cache(&expected);
    println!(
        "{} installed in isolation on {TARGET}",
        package.component.name()
    );
}

fn qualify_index(root: &Path, archives: Option<&Path>) {
    let case = CleanCase::new(root, "index-mcp");
    let init = case.workspace.join("initialize.jsonl");
    fs::write(
        &init,
        concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"#,
            r#""protocolVersion":"2025-06-18","capabilities":{},"#,
            r#""clientInfo":{"name":"release-qualification","version":"1"}}}"#,
            "\n",
        ),
    )
    .unwrap();
    if let Some(archives) = archives {
        case.import(archives, Component::Index);
    }
    let initialize = |offline| {
        let response = assert_ok(
            case.atto(offline)
                .args(["index", "serve", "--mcp", "--db", "clean index.sqlite"])
                .stdin(File::open(&init).unwrap())
                .output()
                .unwrap(),
        );
        let message: Value = serde_json::from_slice(&response.stdout).unwrap();
        assert_eq!(message["jsonrpc"], "2.0");
        assert_eq!(message["id"], 1);
        assert_eq!(message["result"]["serverInfo"]["name"], "atto-index");
        case.assert_cache(&[Component::Index]);
        return message;
    };
    let first_response = initialize(archives.is_some());
    assert_eq!(initialize(true), first_response);
    println!("index MCP initialized and repeated offline on {TARGET}");
}

fn qualify_build(root: &Path, package: &ReleasePackage, archives: Option<&Path>) {
    let case = CleanCase::new(root, "build-wasm");
    let source = "proof project.atto";
    fs::write(
        case.workspace.join(source),
        "fnc helper() -> int { return 42; } fnc main() -> int { return helper(); }",
    )
    .unwrap();
    let expected = package.required_components();
    if let Some(archives) = archives {
        for &component in &expected {
            case.import(archives, component);
        }
    }
    let compile = |offline, output| {
        assert_ok(
            case.atto(offline)
                .args(["build", source, "--coverage=functions", "-o", output])
                .output()
                .unwrap(),
        );
        case.assert_cache(&expected);
        let wasm = fs::read(case.workspace.join(output)).unwrap();
        assert!(wasm.starts_with(b"\0asm\x01\0\0\0") && wasm.len() > 8);
        return wasm;
    };
    let first = compile(archives.is_some(), "first build.wasm");
    assert_eq!(compile(true, "offline build.wasm"), first);
    println!("build produced identical function-coverage Wasm offline on {TARGET}");
}

fn qualify_gen(root: &Path, archives: Option<&Path>) {
    let case = CleanCase::new(root, "gen-source");
    if let Some(archives) = archives {
        case.import(archives, Component::Gen);
    }
    let generate = |offline, dir| {
        assert_ok(
            case.atto(offline)
                .args(["gen", "module", "billing", "--dir", dir])
                .output()
                .unwrap(),
        );
        case.assert_cache(&[Component::Gen]);
        let source = fs::read_to_string(case.workspace.join(dir).join("billing.atto")).unwrap();
        assert!(source.starts_with("define module Billing as\n"));
        return source;
    };
    let first = generate(archives.is_some(), "first");
    assert_eq!(generate(true, "offline"), first);
    println!("gen produced identical source offline on {TARGET}");
}

fn qualify_env(root: &Path, archives: Option<&Path>) {
    let case = CleanCase::new(root, "env-lock");
    if let Some(archives) = archives {
        case.import(archives, Component::Env);
    }
    let invoke = |offline, args: &[&str]| case.atto(offline).args(args).output().unwrap();
    assert_ok(invoke(
        archives.is_some(),
        &["env", "init", "release-check"],
    ));
    assert_ok(invoke(true, &["venv", "create"]));
    assert_ok(invoke(true, &["env", "lock"]));
    assert_ok(invoke(true, &["venv", "verify-lock"]));
    let program = env!("CARGO_BIN_EXE_atto");
    let develop = || invoke(true, &["develop", "--command", program, "version"]);
    let version = assert_ok(invoke(true, &["version"]));
    assert_eq!(assert_ok(develop()).stdout, version.stdout);
    fs::write(case.workspace.join("atto.env.lock"), b"modified\n").unwrap();
    assert_refused(develop(), "lock snapshot does not match manifest");
    case.assert_cache(&[Component::Env]);
    println!("env aliases shared one package and rejected a changed lock on {TARGET}");
}

fn qualify_analyzer(root: &Path, archives: Option<&Path>) {
    let case = CleanCase::new(root, "analyzer-preview");
    if let Some(archives) = archives {
        case.import(archives, Component::Analyze);
    }
    let source = "lint input.atto";
    fs::write(case.workspace.join(source), "unsafe /* ignored unsafe */\n").unwrap();
    let lint = |offline| {
        case.atto(offline)
            .args(["analyze", "--lint-preview", source])
            .output()
            .unwrap()
    };
    let first = lint(archives.is_some());
    assert_eq!(first.status.code(), Some(1), "{first:?}");
    let report: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(report["advisory_only"], true);
    assert_eq!(report["compiler_certified"], false);
    assert_eq!(report["findings"].as_array().unwrap().len(), 1);
    let repeated = lint(true);
    assert_eq!(repeated.status, first.status);
    assert_eq!(repeated.stdout, first.stdout);
    case.assert_cache(&[Component::Analyze]);
    println!("analyze preserved its advisory finding and exit status on {TARGET}");
}

fn qualify_profiler(root: &Path, archives: Option<&Path>) {
    let case = CleanCase::new(root, "profile-trace");
    if let Some(archives) = archives {
        case.import(archives, Component::Profile);
    }
    let trace_file = "work trace.json";
    let trace = json!({
        "complete": true,
        "dropped": 0,
        "segments": [
            {"id": 1, "work_ns": 4, "predecessors": []},
            {"id": 2, "work_ns": 7, "predecessors": [1]},
            {"id": 3, "work_ns": 3, "predecessors": [1]}
        ]
    });
    fs::write(case.workspace.join(trace_file), trace.to_string()).unwrap();
    let analyze = |offline| {
        let output = assert_ok(
            case.atto(offline)
                .args(["profile", "analyze", trace_file])
                .output()
                .unwrap(),
        );
        return serde_json::from_slice::<Value>(&output.stdout).unwrap();
    };
    let first = analyze(archives.is_some());
    assert_eq!(first["total_work_ns"], 14);
    assert_eq!(first["critical_path_work_ns"], 11);
    assert_eq!(first["critical_path"], json!([1, 2]));
    assert_eq!(analyze(true), first);
    case.assert_cache(&[Component::Profile]);
    println!("profile computed the same critical path offline on {TARGET}");
}

#[test]
#[ignore = "requires a built-in release catalog and published artifacts or approved local ZIPs"]
fn qualify_release_toolchain() {
    let catalog = Catalog::embedded()
        .expect("validate candidate catalog")
        .expect("set ATTO_COMPONENT_CATALOG at build time");
    let inventory: ReleaseInventory = serde_json::from_slice(EMBEDDED_CATALOG).unwrap();
    assert!(!inventory.components.is_empty(), "empty release catalog");
    let archives = std::env::var_os("ATTO_QUALIFICATION_ARCHIVES")
        .map(|path| fs::canonicalize(path).expect("resolve qualification archive directory"));
    let root = tempfile::tempdir().unwrap();
    let setup = CleanCase::new(root.path(), "catalog");
    let listed = assert_ok(
        setup
            .atto(true)
            .args(["toolchain", "list"])
            .output()
            .unwrap(),
    );
    let expected: String = catalog
        .versions()
        .map(|(component, version)| format!("{} {version}\n", component.name()))
        .collect();
    assert_eq!(
        String::from_utf8(listed.stdout)
            .unwrap()
            .replace("\r\n", "\n"),
        expected
    );
    assert!(!setup.cache.exists());

    for package in &inventory.components {
        qualify_installation(root.path(), package, archives.as_deref());
        match package.component {
            Component::Index => qualify_index(root.path(), archives.as_deref()),
            Component::Build => qualify_build(root.path(), package, archives.as_deref()),
            Component::Gen => qualify_gen(root.path(), archives.as_deref()),
            Component::Env => qualify_env(root.path(), archives.as_deref()),
            Component::Analyze => qualify_analyzer(root.path(), archives.as_deref()),
            Component::Profile => qualify_profiler(root.path(), archives.as_deref()),
            _ => {}
        }
    }
}
