//! LSP level 1 (atto-spec#1062): editor diagnostics come from the compiler's
//! structured `--diagnostics-v2` report, keep the compiler's code, severity
//! and position, and fail closed when the report cannot be admitted.
//!
//! The hermetic tests replay a report captured from atto-source.rs `attoc`.
//! Set `ATTO_TEST_ATTOC=/path/to/attoc` to also run the same session against
//! the real compiler (conformance case SIP-01).
#![cfg(unix)]

use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TYPE_SOURCE: &str = "pub fnc main(): int { return true; }";
const UNICODE_SOURCE: &str = "pub fnc main(): int {\n  val string s = \"😀😀\"; return nope;\n}";
// Captured from atto-source.rs attoc (PR #2295 head 2b802c2), unit `main.atto`.
const TYPE_REPORT: &str = r#"{"schema":"atto-compiler-diagnostics-v2","unit":"main.atto","source_sha256":"0572db632b2662e0deb24f84cce045af83453fca338ad50f051be9eb27f44ff9","compiler":"atto-source.rs","compiler_version":"0.2.0","compiler_git_sha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","backend":"wasm","target":"wasm32-browser","outcome":"rejected","diagnostics":[{"code":"E_TYPE","severity":"error","message":"return value has type bool but expected int","position":{"line":1,"col":30},"precision":"compiler_reported_start","expected":"int","actual":"bool","fixes":[],"rule":null}],"profile_compliance":"NOT_VERIFIED"}"#;

fn temp_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    // A per-process counter: clock readings alone collide between parallel tests.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("atto-lsp-v2-{}-{nanos}-{n}", std::process::id()));
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// A compiler that records its arguments and replays a fixed report.
fn replay_compiler(dir: &Path, report: &str, exit_code: i32) -> PathBuf {
    let report_path = dir.join("report.json");
    fs::write(&report_path, report).expect("report");
    let script = dir.join("fake-attoc");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\ncat '{}'\nexit {exit_code}\n",
            dir.join("args.txt").display(),
            report_path.display()
        ),
    )
    .expect("script");
    let mut perms = fs::metadata(&script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).expect("chmod");
    script
}

struct Lsp {
    child: Child,
    messages: mpsc::Receiver<Value>,
}

impl Lsp {
    fn start(compiler: &Path, protocol: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_oreslang"))
            .arg("lsp")
            .arg("--stdio")
            .arg("--compiler")
            .arg(compiler)
            .env("ATTO_COMPILER_DIAGNOSTICS", protocol)
            .env("ATTO_COMPILER_GIT_SHA", SHA)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn lsp");
        let stdout = child.stdout.take().expect("stdout");
        let (tx, messages) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut length = None;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    let line = line.trim_end();
                    if line.is_empty() {
                        break;
                    }
                    if let Some(v) = line.strip_prefix("Content-Length: ") {
                        length = v.parse::<usize>().ok();
                    }
                }
                let mut body = vec![0; length.expect("content length")];
                if reader.read_exact(&mut body).is_err() {
                    return;
                }
                if tx.send(serde_json::from_slice(&body).expect("json")).is_err() {
                    return;
                }
            }
        });
        let mut lsp = Self { child, messages };
        lsp.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}));
        lsp.wait_for(|m| m["id"] == 1);
        lsp.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
        lsp
    }

    fn send(&mut self, message: Value) {
        let body = message.to_string();
        let stdin = self.child.stdin.as_mut().expect("stdin");
        write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write");
        stdin.flush().expect("flush");
    }

    fn wait_for(&self, predicate: impl Fn(&Value) -> bool) -> Value {
        loop {
            let message = self
                .messages
                .recv_timeout(Duration::from_secs(20))
                .expect("LSP message before timeout");
            if predicate(&message) {
                return message;
            }
        }
    }

    fn diagnostics_for(&mut self, path: &Path, text: &str) -> Vec<Value> {
        let uri = format!("file://{}", path.display());
        self.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument":{"uri":uri,"languageId":"atto","version":1,"text":text}}}));
        let published = self.wait_for(|m| {
            m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == uri
        });
        published["params"]["diagnostics"].as_array().cloned().unwrap_or_default()
    }

    fn stop(mut self) {
        self.send(json!({"jsonrpc":"2.0","id":99,"method":"shutdown"}));
        self.wait_for(|m| m["id"] == 99);
        self.send(json!({"jsonrpc":"2.0","method":"exit"}));
        let status = self.child.wait().expect("wait");
        assert_eq!(status.code(), Some(0));
    }
}

fn write_source(dir: &Path, text: &str) -> PathBuf {
    let path = dir.join("main.atto");
    fs::write(&path, text).expect("source");
    path
}

#[test]
fn publishes_compiler_code_and_position_from_v2_report() {
    let dir = temp_dir();
    let compiler = replay_compiler(&dir, TYPE_REPORT, 1);
    let source = write_source(&dir, TYPE_SOURCE);
    let mut lsp = Lsp::start(&compiler, "v2");
    let diagnostics = lsp.diagnostics_for(&source, TYPE_SOURCE);
    lsp.stop();

    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let d = &diagnostics[0];
    assert_eq!(d["code"], "E_TYPE");
    assert_eq!(d["severity"], 1);
    assert_eq!(d["range"]["start"], json!({"line": 0, "character": 29}));
    assert_eq!(d["message"], "return value has type bool but expected int");
    assert_eq!(d["source"], "atto-source.rs");

    let args = fs::read_to_string(dir.join("args.txt")).expect("args");
    let args: Vec<&str> = args.lines().collect();
    let at = args.iter().position(|a| *a == "--diagnostics-v2").expect("v2 flag");
    assert_eq!(&args[at + 2..at + 4], &["main.atto", SHA]);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn report_for_different_bytes_is_no_verdict_not_a_squiggle() {
    let dir = temp_dir();
    let compiler = replay_compiler(&dir, TYPE_REPORT, 1);
    // The file on disk differs from the bytes the report was produced for.
    let text = "pub fnc main(): int { return false; }";
    let source = write_source(&dir, text);
    let mut lsp = Lsp::start(&compiler, "v2");
    let diagnostics = lsp.diagnostics_for(&source, text);
    lsp.stop();

    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0]["code"], "ATTO-E-BACKEND-NO-VERDICT", "{diagnostics:?}");
    assert!(diagnostics[0]["message"].as_str().unwrap().contains("source_sha256"));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn v2_without_declared_sha_fails_closed() {
    let dir = temp_dir();
    let compiler = replay_compiler(&dir, TYPE_REPORT, 1);
    let source = write_source(&dir, TYPE_SOURCE);
    let output = Command::new(env!("CARGO_BIN_EXE_oreslang"))
        .arg("check")
        .arg(&source)
        .arg("--compiler")
        .arg(&compiler)
        .env("ATTO_COMPILER_DIAGNOSTICS", "v2")
        .env_remove("ATTO_COMPILER_GIT_SHA")
        .output()
        .expect("check");
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.status.success());
    assert!(combined.contains("ATTO_COMPILER_GIT_SHA"), "{combined}");
    assert!(!dir.join("args.txt").exists(), "compiler must not run when misconfigured");
    fs::remove_dir_all(dir).ok();
}

/// SIP-01 against the real compiler: LSP diagnostics equal `attoc --diagnostics-v2`.
#[test]
fn real_attoc_parity_when_available() {
    let Some(attoc) = std::env::var_os("ATTO_TEST_ATTOC").map(PathBuf::from) else {
        eprintln!("ATTO_TEST_ATTOC not set; real-compiler parity NOT_EXECUTED");
        return;
    };
    let cases: &[(&str, &str, u64, u64)] = &[
        (TYPE_SOURCE, "E_TYPE", 0, 29),
        ("pub fnc main(): int { return missing; }", "E_UNBOUND", 0, 29),
        // Scalar column 31 is UTF-16 character 32 (0-based) after two emoji.
        (UNICODE_SOURCE, "E_UNBOUND", 1, 32),
    ];
    for (text, code, line, character) in cases {
        let dir = temp_dir();
        let source = write_source(&dir, text);
        let direct = Command::new(&attoc)
            .arg("--diagnostics-v2")
            .arg(&source)
            .arg("main.atto")
            .arg(SHA)
            .output()
            .expect("run attoc");
        let report: Value = serde_json::from_slice(&direct.stdout).expect("attoc json");
        assert_eq!(report["diagnostics"][0]["code"], *code, "{report}");

        let mut lsp = Lsp::start(&attoc, "v2");
        let diagnostics = lsp.diagnostics_for(&source, text);
        lsp.stop();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0]["code"], report["diagnostics"][0]["code"], "{diagnostics:?}");
        assert_eq!(diagnostics[0]["message"], report["diagnostics"][0]["message"]);
        assert_eq!(
            diagnostics[0]["range"]["start"],
            json!({"line": line, "character": character}),
            "{text}"
        );
        fs::remove_dir_all(dir).ok();
    }

    let dir = temp_dir();
    let ok = "pub fnc main(): int { return 42; }";
    let source = write_source(&dir, ok);
    let mut lsp = Lsp::start(&attoc, "v2");
    assert!(lsp.diagnostics_for(&source, ok).is_empty());
    lsp.stop();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn v2_refuses_flags_its_transport_cannot_carry() {
    let dir = temp_dir();
    let compiler = replay_compiler(&dir, TYPE_REPORT, 1);
    let source = write_source(&dir, TYPE_SOURCE);
    for flag in ["--permission-check=compile", "--strict-aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_oreslang"))
            .arg("check")
            .arg(&source)
            .arg("--compiler")
            .arg(&compiler)
            .arg(flag)
            .env("ATTO_COMPILER_DIAGNOSTICS", "v2")
            .env("ATTO_COMPILER_GIT_SHA", SHA)
            .output()
            .expect("check");
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!output.status.success(), "{flag}");
        assert!(combined.contains("does not carry permission or build-profile flags"), "{flag}: {combined}");
        assert!(!dir.join("args.txt").exists(), "{flag}: compiler must not run");
    }
    fs::remove_dir_all(dir).ok();
}
