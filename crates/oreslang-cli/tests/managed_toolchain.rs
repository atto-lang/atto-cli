#[path = "support/component_case.rs"]
mod component_case;
#[path = "support/function_coverage.rs"]
mod function_coverage;

use component_case::{
    assert_components, assert_ok, assert_refused, component_cache, isolated_command,
};
use oreslang_cli::components::{assemble_catalog, Component};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use zip::write::SimpleFileOptions;

const TARGET: &str = env!("ATTO_COMPONENT_TARGET");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const PACKAGES: [(Component, &str, Option<Component>); 9] = [
    (
        Component::Index,
        "atto-index",
        Some(Component::WasmCompiler),
    ),
    (
        Component::Build,
        "atto-build",
        Some(Component::WasmCompiler),
    ),
    (Component::Run, "atto-run", Some(Component::Runtime)),
    (Component::Gen, "atto-gen", None),
    (Component::Env, "atto-env", None),
    (Component::Analyze, "ores-analyze", None),
    (Component::Profile, "atto-profiler", None),
    (Component::WasmCompiler, "fixture-compiler", None),
    (Component::Runtime, "fixture-runtime", None),
];

struct ReleaseFixture {
    launcher: PathBuf,
    helper: PathBuf,
    root: tempfile::TempDir,
}

impl ReleaseFixture {
    fn prepare() -> Self {
        let root = tempfile::tempdir().unwrap();
        let helper = root
            .path()
            .join(format!("fixture{}", std::env::consts::EXE_SUFFIX));
        assert_ok(
            Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
                .args(["--edition", "2021"])
                .arg(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("tests/fixtures/managed_toolchain_backend.rs"),
                )
                .arg("-o")
                .arg(&helper)
                .output()
                .unwrap(),
        );

        let mut inventory = Vec::new();
        for (component, name, compiler) in PACKAGES {
            let inputs = match component {
                Component::Build => Path::new(env!("CARGO_BIN_EXE_atto-build")),
                Component::Run => Path::new(env!("CARGO_BIN_EXE_atto-run")),
                Component::Gen => Path::new(env!("CARGO_BIN_EXE_atto-gen")),
                _ => &helper,
            };
            let archive = archive_path(root.path(), component);
            write_archive(&archive, component, name, &fs::read(inputs).unwrap());
            inventory.push(json!({
                "component": component, "version": VERSION,
                "archive": archive, "zed": true, "compiler": compiler,
            }));
        }
        let inventory_file = root.path().join("inventory.json");
        fs::write(&inventory_file, serde_json::to_vec(&inventory).unwrap()).unwrap();
        let catalog_file = root.path().join("catalog.json");
        fs::write(&catalog_file, assemble_catalog(&inventory_file).unwrap()).unwrap();

        // Build the ordinary launcher as release CI would, with pinned artifact
        // bytes embedded. A separate target directory avoids locking parent Cargo.
        let target_dir = root.path().join("launcher target");
        assert_ok(
            Command::new(env!("CARGO"))
                .current_dir(env!("CARGO_MANIFEST_DIR"))
                .args([
                    "build",
                    "--locked",
                    "--offline",
                    "--bin",
                    "atto",
                    "--target",
                    TARGET,
                    "--target-dir",
                ])
                .arg(&target_dir)
                .env("ATTO_COMPONENT_CATALOG", &catalog_file)
                .output()
                .unwrap(),
        );
        let launcher = target_dir
            .join(TARGET)
            .join("debug")
            .join(format!("atto{}", std::env::consts::EXE_SUFFIX));
        return Self {
            launcher,
            helper,
            root,
        };
    }

    fn command(&self, case: &str) -> Command {
        return isolated_command(
            &self.launcher,
            self.root.path(),
            &self.root.path().join(case),
            true,
        );
    }

    fn import(&self, case: &str, component: Component, archive: &Path) -> Command {
        let mut command = self.command(case);
        command
            .args(["toolchain", "import", component.name()])
            .arg(archive);
        return command;
    }

    fn install(&self, case: &str, component: Component) {
        let archive = archive_path(self.root.path(), component);
        assert_ok(self.import(case, component, &archive).output().unwrap());
    }

    fn cache(&self, case: &str) -> PathBuf {
        return component_cache(&self.root.path().join(case));
    }
}

fn archive_path(root: &Path, component: Component) -> PathBuf {
    return root.join(format!("{}.zip", component.name()));
}

fn write_archive(path: &Path, component: Component, name: &str, executable: &[u8]) {
    let binary = component.binary();
    let entry = Path::new(&binary).file_stem().unwrap().to_str().unwrap();
    let member = format!("bin/{binary}");
    let repository = "https://github.com/atto-lang/atto-cli";
    let manifest = format!(
        r#"[package]
org = "atto-lang"
name = "{name}"
version = "{VERSION}"
description = "Atto managed toolchain test fixture"
license = "MIT"

[package.repository]
vcs = "git"
url = "{repository}"

[bin]
"{entry}" = "{member}"
"#
    );
    let descriptor = json!({
        "schema": "zpkg.binary-artifact/v1",
        "package": {"org": "atto-lang", "name": name, "version": VERSION},
        "platform": {"target": TARGET, "os": std::env::consts::OS, "arch": std::env::consts::ARCH},
        "format": "zip",
        "package_manifest": ".zpkg.toml",
        "expanded_size": manifest.len() + executable.len(),
        "source": {"repository": repository, "vcs_tag": format!("v{VERSION}")},
        "entrypoints": {(entry): member},
        "files": [
            {
                "path": ".zpkg.toml",
                "executable": false,
                "sha256": format!("{:x}", Sha256::digest(manifest.as_bytes())),
                "size": manifest.len(),
            },
            {
                "path": member,
                "executable": true,
                "sha256": format!("{:x}", Sha256::digest(executable)),
                "size": executable.len(),
            },
        ],
    });
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    zip.start_file("pkg/.zpkg-binary.json", SimpleFileOptions::default())
        .unwrap();
    serde_json::to_writer(&mut zip, &descriptor).unwrap();
    zip.start_file("pkg/.zpkg.toml", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(manifest.as_bytes()).unwrap();
    zip.start_file(
        format!("pkg/{member}"),
        SimpleFileOptions::default().unix_permissions(0o755),
    )
    .unwrap();
    zip.write_all(executable).unwrap();
    zip.finish().unwrap();
}

fn index_keeps_mcp_clean_and_fails_closed(release: &ReleaseFixture) {
    let case = "index";
    let args = ["index", "serve", "--mcp", "--repo", "proof project"];
    let archive = archive_path(release.root.path(), Component::Index);
    // Leave a usable sibling with the right name. A pin must take precedence.
    let sibling = release.launcher.with_file_name(Component::Index.binary());
    fs::copy(&release.helper, sibling).unwrap();

    assert_refused(
        release.command(case).args(args).output().unwrap(),
        "missing from the offline cache",
    );
    assert!(!release.cache(case).exists());
    let corrupt = release.root.path().join("corrupt.zip");
    let mut bytes = fs::read(&archive).unwrap();
    bytes[0] ^= 0xff;
    fs::write(&corrupt, bytes).unwrap();
    assert_refused(
        release
            .import(case, Component::Index, &corrupt)
            .output()
            .unwrap(),
        "pinned length or SHA-256",
    );
    assert!(!release.cache(case).exists());

    let spawn = || {
        release
            .import(case, Component::Index, &archive)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let first = spawn();
    let second = spawn();
    let results = [
        assert_ok(first.wait_with_output().unwrap()),
        assert_ok(second.wait_with_output().unwrap()),
    ];
    let installations = results
        .iter()
        .map(|result| {
            String::from_utf8_lossy(&result.stderr)
                .matches("atto: installing")
                .count()
        })
        .sum::<usize>();
    assert_eq!(installations, 1);
    assert_components(&release.cache(case), &["index"]);
    fs::remove_file(&archive).unwrap();

    let mut child = release
        .command(case)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = b"{\"jsonrpc\":\"2.0\",\"id\":41,\"method\":\"tools/list\"}\n";
    child.stdin.take().unwrap().write_all(request).unwrap();
    let result = assert_ok(child.wait_with_output().unwrap());
    assert_eq!(
        String::from_utf8_lossy(&result.stdout).trim_end(),
        r#"{"jsonrpc":"2.0","id":41,"result":{"tools":[]}}"#
    );
    assert_eq!(
        String::from_utf8_lossy(&result.stderr).trim_end(),
        "index fixture handled request 41"
    );

    let dir = fs::read_dir(release.cache(case).join("index"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        2,
        "cache should contain only the executable and lock"
    );
    let executable = dir.join(Component::Index.binary());
    let mut cached = fs::read(&executable).unwrap();
    cached[0] ^= 0xff;
    fs::write(&executable, cached).unwrap();
    assert_refused(
        release.command(case).args(args).output().unwrap(),
        "pinned length or SHA-256",
    );
}

fn build_and_run_select_their_pinned_backends(release: &ReleaseFixture) {
    let source = release.root.path().join("program with spaces.atto");
    fs::write(&source, "fnc main() -> int { return 42; }").unwrap();
    let module = function_coverage::function_coverage_wasm();
    fs::write(source.with_extension("wasm"), &module).unwrap();
    let output_file = release.root.path().join("compiled.wasm");

    release.install("build", Component::Build);
    let build = || {
        release
            .command("build")
            .args(["build", "--coverage=functions"])
            .arg(&source)
            .arg("-o")
            .arg(&output_file)
            .output()
            .unwrap()
    };
    assert_refused(build(), "missing from the offline cache");
    assert!(!output_file.exists());
    release.install("build", Component::WasmCompiler);
    assert_ok(build());
    assert_eq!(fs::read(&output_file).unwrap(), module);
    assert_refused(build(), "output already exists");
    assert_eq!(fs::read(&output_file).unwrap(), module);
    assert_components(&release.cache("build"), &["build", "wasm-compiler"]);

    release.install("run", Component::Run);
    let run = || {
        release
            .command("run")
            .args(["run", "--allow-read=./data"])
            .arg(&source)
            .output()
            .unwrap()
    };
    assert_refused(run(), "missing from the offline cache");
    release.install("run", Component::Runtime);
    let result = run();
    assert_eq!(result.status.code(), Some(17), "{result:?}");
    assert_eq!(
        String::from_utf8_lossy(&result.stdout).trim_end(),
        "runtime fixture received the pinned run"
    );
    assert_eq!(
        String::from_utf8_lossy(&result.stderr).trim_end(),
        "runtime fixture kept stderr separate"
    );
    assert_components(&release.cache("run"), &["run", "runtime"]);
}

fn gen_scaffolds_with_only_its_package_offline(release: &ReleaseFixture) {
    let case = "gen";
    let output_dir = release.root.path().join("generated sources");
    let gen = || {
        release
            .command(case)
            .args(["gen", "module", "billing", "--dir"])
            .arg(&output_dir)
            .output()
            .unwrap()
    };
    assert_refused(gen(), "missing from the offline cache");
    assert!(!output_dir.exists());
    release.install(case, Component::Gen);
    fs::remove_file(archive_path(release.root.path(), Component::Gen)).unwrap();

    assert_ok(gen());
    let source = output_dir.join("billing.atto");
    let initial_content = fs::read_to_string(&source).unwrap();
    assert!(initial_content.contains("define module Billing as"));
    assert_refused(gen(), "already exists");
    assert_eq!(fs::read_to_string(source).unwrap(), initial_content);
    assert_components(&release.cache(case), &["gen"]);
}

fn component_verification_is_read_only(release: &ReleaseFixture) {
    let case = "verify";
    let invoke = |args: &[&str]| release.command(case).args(args).output().unwrap();
    let legacy = assert_ok(invoke(&["toolchain", "list"]));
    let alias = assert_ok(invoke(&["component", "list"]));
    assert_eq!(legacy.stdout, alias.stdout);
    assert_refused(
        invoke(&["component", "verify", "gen"]),
        "missing from the offline cache",
    );
    assert!(!release.cache(case).exists());

    release.install(case, Component::Gen);
    assert_ok(invoke(&["component", "verify", "gen"]));
    assert_refused(
        invoke(&["toolchain", "verify"]),
        "missing from the offline cache",
    );
    assert_components(&release.cache(case), &["gen"]);

    release.install(case, Component::Build);
    assert_refused(
        invoke(&["component", "verify", "build"]),
        "missing from the offline cache",
    );
    assert_components(&release.cache(case), &["build", "gen"]);
    release.install(case, Component::WasmCompiler);
    assert_ok(invoke(&["component", "verify", "build"]));

    let entry = fs::read_dir(release.cache(case).join("gen"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join(Component::Gen.binary());
    fs::write(&entry, b"modified").unwrap();
    assert_refused(
        invoke(&["component", "verify", "gen"]),
        "invalid cached component",
    );
    assert_eq!(fs::read(entry).unwrap(), b"modified");
}

fn extension_providers_have_independent_caches(release: &ReleaseFixture) {
    let cases = [
        (Component::Env, ["venv", "list"], "list"),
        (Component::Analyze, ["analyze", "--help"], "--help"),
        (Component::Profile, ["profile", "--help"], "--help"),
    ];
    for (component, args, expected) in cases {
        let case = component.name();
        let invoke = || release.command(case).args(args).output().unwrap();
        assert_refused(invoke(), "missing from the offline cache");
        assert!(!release.cache(case).exists());
        release.install(case, component);
        fs::remove_file(archive_path(release.root.path(), component)).unwrap();
        let output = assert_ok(invoke());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim_end(),
            expected
        );
        assert!(output.stderr.is_empty());
        assert_components(&release.cache(case), &[case]);
    }

    let invoke_env = |args: &[&str]| {
        let output = assert_ok(release.command("env").args(args).output().unwrap());
        return String::from_utf8(output.stdout).unwrap();
    };
    assert_eq!(invoke_env(&["env", "list"]).trim_end(), "list");
    assert_eq!(
        invoke_env(&["develop", "--command", "absolute path", "--", "", "a b"]).trim_end(),
        "develop|--command|absolute path|--||a b"
    );
    assert_components(&release.cache("env"), &["env"]);
}

#[test]
#[ignore = "builds an ordinary launcher with a fixture release catalog"]
fn managed_toolchain_from_clean_cache() {
    let release = ReleaseFixture::prepare();
    index_keeps_mcp_clean_and_fails_closed(&release);
    build_and_run_select_their_pinned_backends(&release);
    component_verification_is_read_only(&release);
    gen_scaffolds_with_only_its_package_offline(&release);
    extension_providers_have_independent_caches(&release);
}
