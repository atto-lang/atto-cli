use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

fn atto(workspace: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_atto"));
    command
        .current_dir(workspace)
        .env_remove("ATTO_GEN_CLI")
        .env_remove("ATTO_GEN_DISPATCH_ACTIVE")
        .env_remove("ATTO_INDEX_DISPATCH_ACTIVE");
    command
}

fn config(workspace: &Path, endpoint: &str) {
    fs::write(
        workspace.join(".atto.ai.toml"),
        format!(
            "default_model = \"local\"\n[models.local]\nendpoint = \"{endpoint}\"\nmodel = \"fixture\"\ntimeout_seconds = 5\nmax_tokens = 256\n"
        ),
    )
    .unwrap();
}

fn reply(content: &str, stop: &str) -> Value {
    json!({"choices": [{"finish_reason": stop, "message": {"role": "assistant", "content": content}}]})
}

fn model(response: Value, status: String) -> (String, Receiver<(String, Value)>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let endpoint = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    listener.set_nonblocking(true).unwrap();
    let (sent, captured) = mpsc::channel();
    thread::spawn(move || {
        let start = Instant::now();
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        start.elapsed() < Duration::from_secs(10),
                        "no model request"
                    );
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("{error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream);
        let mut headers = String::new();
        let mut length = None;
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if line == "\r\n" {
                break;
            }
            if let Some((key, value)) = line.split_once(':') {
                if key.eq_ignore_ascii_case("content-length") {
                    length = Some(value.trim().parse::<usize>().unwrap());
                }
            }
            headers.push_str(&line);
        }
        let mut request = vec![0; length.unwrap()];
        reader.read_exact(&mut request).unwrap();
        let _ = sent.send((headers, serde_json::from_slice(&request).unwrap()));
        let payload = response.to_string();
        write!(
            reader.get_mut(),
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        )
        .unwrap();
    });
    (endpoint, captured)
}

#[test]
fn existing_file_and_unconfirmed_remote_endpoint_fail_before_network() {
    let project = tempfile::tempdir().unwrap();
    let path = project.path();
    fs::write(path.join("hello.atto"), "original").unwrap();
    let result = atto(path)
        .args(["gen", "program", "hello", "--ai", "Return 42."])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&result.stderr).contains("already exists"));
    assert_eq!(
        fs::read_to_string(path.join("hello.atto")).unwrap(),
        "original"
    );

    config(path, "https://example.invalid/v1/chat/completions");
    let result = atto(path)
        .args(["gen", "program", "new", "--ai", "Return 42."])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&result.stderr).contains("--ai-endpoint"));
    assert!(!path.join("new.atto").exists());
}

#[test]
fn rejects_incomplete_responses_scaffold_escape_and_redirects() {
    let project = tempfile::tempdir().unwrap();
    let path = project.path();
    let redirect = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    redirect.set_nonblocking(true).unwrap();
    for (response, status, diagnostic) in [
        (
            reply("return 1;", "length"),
            "200 OK".into(),
            "complete text",
        ),
        (
            reply("return 1; } fnc extra(): int { return 0;", "stop"),
            "200 OK".into(),
            "closes the scaffold",
        ),
        (
            json!({}),
            format!(
                "302 Found\r\nLocation: http://{}/unexpected",
                redirect.local_addr().unwrap()
            ),
            "HTTP 302",
        ),
    ] {
        let (endpoint, request) = model(response, status);
        config(path, &endpoint);
        let result = atto(path)
            .args(["gen", "program", "hello", "--ai", "Return 42."])
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(diagnostic),
            "{result:?}"
        );
        let (headers, request) = request.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(headers.starts_with("POST /v1/chat/completions HTTP/1.1"));
        assert_eq!(request["model"], "fixture");
        assert_eq!(request["max_tokens"], 256);
        assert!(request.get("tools").is_none());
        assert!(!path.join("hello.atto").exists());
    }
    assert!(
        matches!(redirect.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
}

#[test]
#[ignore = "requires ATTO_GEN_TEST_COMPILER and ATTO_GEN_TEST_INDEX executables"]
fn checked_ai_generation_with_real_index_and_compiler() {
    let compiler = std::env::var_os("ATTO_GEN_TEST_COMPILER").unwrap();
    let index = std::env::var_os("ATTO_GEN_TEST_INDEX").unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = project.path();
    fs::write(
        path.join("helper.atto"),
        "fnc seed(): int { return 21; }\nfnc main(): int { return seed(); }\n",
    )
    .unwrap();
    let cli = || {
        let mut command = atto(path);
        command
            .env("ATTOC", &compiler)
            .env("ATTO_INDEX_CLI", &index);
        command
    };
    let updated = cli().args(["index", "update", "."]).output().unwrap();
    assert!(updated.status.success(), "{updated:?}");

    let (endpoint, request) = model(reply("return 42; // a brace: }", "stop"), "200 OK".into());
    config(path, &endpoint);
    let args = [
        "gen",
        "program",
        "hello",
        "--ai",
        "Return double the seed value.",
        "--context",
        "helper.atto::seed/0",
    ];
    let result = cli()
        .env("ATTO_GEN_FIXTURE_KEY", "test-secret")
        .args(args)
        .args(["--ai-key-env", "ATTO_GEN_FIXTURE_KEY", "--index-facts"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let source = fs::read_to_string(path.join("hello.atto")).unwrap();
    assert!(source.contains("return 42;"));
    let (headers, request) = request.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(headers
        .to_ascii_lowercase()
        .contains("authorization: bearer test-secret"));
    let input = request["messages"][1]["content"].as_str().unwrap();
    assert!(!input.contains("test-secret"));
    let input: Value = serde_json::from_str(input).unwrap();
    assert!(input["scaffold"]
        .as_str()
        .unwrap()
        .contains("IMPLEMENT HERE"));
    assert_eq!(
        input["indexed_context"][0]["target"]["key"],
        "helper.atto::seed/0"
    );
    assert!(input["indexed_context"][0]["sections"]["target"]["source"]
        .to_string()
        .contains("return 21"));
    fs::write(path.join("facts.jsonl"), result.stdout).unwrap();
    let ingested = cli()
        .args(["index", "ingest", "facts.jsonl", "--source", "hello.atto"])
        .output()
        .unwrap();
    assert!(ingested.status.success(), "{ingested:?}");

    let updated = cli().args(["index", "update", "."]).output().unwrap();
    assert!(updated.status.success(), "{updated:?}");
    let ambiguous = cli()
        .args([
            "gen",
            "program",
            "again",
            "--ai",
            "Return 0.",
            "--context",
            "main",
        ])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&ambiguous.stderr).contains("exactly one"),
        "{ambiguous:?}"
    );
    fs::write(path.join("helper.atto"), "fnc main(): int { return 0; }\n").unwrap();
    let stale = cli()
        .args([
            "gen",
            "program",
            "again",
            "--ai",
            "Return 0.",
            "--context",
            "helper.atto::seed/0",
        ])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&stale.stderr).contains("stale"),
        "{stale:?}"
    );
    assert!(!path.join("again.atto").exists());

    let (endpoint, _) = model(reply("return no_such_symbol;", "stop"), "200 OK".into());
    config(path, &endpoint);
    let rejected = cli()
        .args([
            "gen",
            "program",
            "hello",
            "--replace",
            "--ai",
            "Return a value.",
        ])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&rejected.stderr).contains("compiler check"),
        "{rejected:?}"
    );
    assert_eq!(fs::read_to_string(path.join("hello.atto")).unwrap(), source);

    let (endpoint, _) = model(reply("return 43;", "stop"), "200 OK".into());
    config(path, &endpoint);
    let replaced = cli()
        .args(["gen", "program", "hello", "--replace", "--ai", "Return 43."])
        .output()
        .unwrap();
    assert!(replaced.status.success(), "{replaced:?}");
    let checkpoint = fs::read_dir(path)
        .unwrap()
        .map(|entry| entry.unwrap())
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".atto-gen-backup-")
        })
        .unwrap();
    assert_eq!(
        fs::read_to_string(checkpoint.path().join("original")).unwrap(),
        source
    );
    assert!(fs::read_to_string(path.join("hello.atto"))
        .unwrap()
        .contains("return 43;"));
}

#[cfg(unix)]
#[test]
fn mismatched_index_context_stays_local() {
    use std::os::unix::fs::PermissionsExt;

    let project = tempfile::tempdir().unwrap();
    let path = project.path();
    let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    server.set_nonblocking(true).unwrap();
    config(
        path,
        &format!(
            "http://{}/v1/chat/completions",
            server.local_addr().unwrap()
        ),
    );
    let index = path.join("index fixture");
    fs::write(
        &index,
        r#"#!/bin/sh
case "$1" in
    resolve) printf '%s\n' '{"total":1,"matches":[{"kind":"function","key":"a.atto::a/0"}],"snapshot":{"generation":"1"}}' ;;
    context) printf '%s\n' '{"target":{"kind":"function","key":"b.atto::b/0"},"sections":{"target":{}},"snapshot":{"generation":"1"}}' ;;
    status) printf '%s\n' '{"freshness":{"fresh":true},"snapshot":{"generation":"1"}}' ;;
    *) exit 2 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&index, fs::Permissions::from_mode(0o700)).unwrap();
    let result = atto(path)
        .env("ATTO_INDEX_CLI", &index)
        .args([
            "gen",
            "program",
            "hello",
            "--ai",
            "Return 42.",
            "--context",
            "a.atto::a/0",
        ])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2), "{result:?}");
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("identifies a different target"),
        "{result:?}"
    );
    assert!(
        matches!(server.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    assert!(!path.join("hello.atto").exists());
}
