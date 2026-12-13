//! Explicit real-compiler integration gate. No tool discovery, mock or implicit
//! fallback. The caller supplies a trusted executable with the portable
//! diagnostic argv contract, and independently records its source/artifact identity.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

#[test]
#[ignore = "requires an explicitly qualified real compiler adapter"]
fn real_portable_backend() {
    let compiler =
        std::env::var_os("ATTO_PORTABLE_COMPILER").expect("ATTO_PORTABLE_COMPILER is required");
    assert!(Path::new(&compiler).is_absolute());
    assert!(Path::new(&compiler).is_file());
    let tmp = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("valid.atto", "pub fnc main(): int { return 7; }\n"),
        (
            "invalid.atto",
            "pub fnc main(): int { return missing_name; }\n",
        ),
        (
            "unicode.atto",
            "// café\npub fnc main(): int { return missing_name; }\n",
        ),
        ("unsupported.atto", "pub fnc main(): int { return 1+2; }\n"),
    ] {
        fs::write(tmp.path().join(name), source).unwrap();
    }
    let check = |files: &[&str], expected: i32| {
        let out = Command::new(env!("CARGO_BIN_EXE_atto"))
            .current_dir(tmp.path())
            .args([
                "check",
                "--format=json",
                "--diagnostic-profile=portable-jsonl-v1",
                "--compiler",
            ])
            .arg(&compiler)
            .args(files)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(expected), "{files:?}: {out:?}");
        assert!(out.stderr.is_empty(), "{files:?}: {out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        report["diagnostics"]
            .as_array()
            .expect("diagnostic array")
            .clone()
    };
    assert!(check(&["valid.atto"], 0).is_empty());
    for (name, line) in [("invalid.atto", 1u64), ("unicode.atto", 2)] {
        let diagnostics = check(&[name], 1);
        assert_eq!(diagnostics.len(), 1);
        let d = &diagnostics[0];
        assert_eq!(d["code"], "ATTO-E-NAME-UNRESOLVED");
        assert_eq!(d["range"]["start"]["line"].as_u64(), Some(line));
        let start = d["range"]["start"]["column"].as_u64().unwrap();
        let end = d["range"]["end"]["column"].as_u64().unwrap();
        assert_eq!(start, 30);
        assert_eq!(end, 42);
    }
    for name in ["unsupported.atto", "absent.atto"] {
        let diagnostics = check(&[name], 2);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0]["code"], "ATTO-E-BACKEND-NO-VERDICT");
    }
    let mixed = check(&["invalid.atto", "absent.atto"], 2);
    assert_eq!(mixed.len(), 2);
    assert_eq!(mixed[0]["code"], "ATTO-E-NAME-UNRESOLVED");
    assert_eq!(mixed[1]["code"], "ATTO-E-BACKEND-NO-VERDICT");
    let mut actual: Vec<_> = fs::read_dir(tmp.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    actual.sort();
    let expected: Vec<_> = [
        "invalid.atto",
        "unicode.atto",
        "unsupported.atto",
        "valid.atto",
    ]
    .into_iter()
    .map(std::ffi::OsString::from)
    .collect();
    assert_eq!(actual, expected, "check must not emit a guest artifact");
}
