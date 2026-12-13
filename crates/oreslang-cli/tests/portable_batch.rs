//! Model-based integration tests for the real launcher batch adapter.
//! Backend supplied by an explicit, qualified test environment.
use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

#[test]
#[ignore = "requires an actual trusted compiler with portable-jsonl-v1"]
fn portable_batch_refines_verdict_join() {
    let compiler = PathBuf::from(
        std::env::var_os("ATTO_PORTABLE_TEST_COMPILER").expect("explicit compiler is required"),
    );
    assert!(compiler.is_absolute() && compiler.is_file());
    let root = std::env::temp_dir().join(format!("atto-batch-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let cases = [
        ("accepted.atto", "pub fnc main(): int { return 7; }\n"),
        ("rejected.atto", "pub fnc main(): int { return missing; }\n"),
        (
            "unsupported.atto",
            "pub fnc main(): int { return 7 + 1; }\n",
        ),
        (
            "unicode.atto",
            "// café\npub fnc main(): int { return missing; }\n",
        ),
    ];
    let paths: Vec<_> = cases
        .iter()
        .map(|(name, source)| {
            let p = root.join(name);
            fs::write(&p, source).unwrap();
            p
        })
        .collect();
    let absent = root.join("absent.atto");
    let mut worlds = 0;
    // All ordered nonempty batches of length 1 through 3, including repeats.
    // Distinguish absent and unsupported inputs, and ASCII and Unicode spans.
    // Independent reference: maximum per-file outcome under 0 < 1 < 2.
    let verdicts = [0, 1, 2, 1, 2];
    let all_paths: Vec<_> = paths.iter().chain(std::iter::once(&absent)).collect();
    for len in 1..=3u32 {
        for mut ordinal in 0..5usize.pow(len) {
            let mut expected = 0;
            let mut indices = Vec::new();
            let mut expected_diagnostics = Vec::new();
            for _ in 0..len {
                let index = ordinal % 5;
                ordinal /= 5;
                expected = expected.max(verdicts[index]);
                indices.push(index);
                if verdicts[index] != 0 {
                    expected_diagnostics.push(index);
                }
            }
            let out = Command::new(env!("CARGO_BIN_EXE_atto"))
                .args([
                    "check",
                    "--format=json",
                    "--diagnostic-profile=portable-jsonl-v1",
                    "--compiler",
                ])
                .arg(&compiler)
                .args(indices.iter().map(|&index| all_paths[index]))
                .current_dir(&root)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(expected), "{indices:?}: {out:?}");
            assert!(out.stderr.is_empty(), "{indices:?}: {out:?}");
            let report: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(report["version"], 1);
            assert_eq!(report["ok"], expected == 0);
            let actual = report["diagnostics"].as_array().unwrap();
            assert_eq!(actual.len(), expected_diagnostics.len(), "{indices:?}");
            for (d, index) in actual.iter().zip(expected_diagnostics) {
                assert_eq!(d["severity"], "error");
                assert_eq!(
                    PathBuf::from(d["path"].as_str().unwrap()),
                    *all_paths[index],
                    "{indices:?}"
                );
                if verdicts[index] == 1 {
                    assert_eq!(d["code"], "ATTO-E-NAME-UNRESOLVED");
                    let line = if index == 3 { 2 } else { 1 };
                    assert_eq!(d["range"]["start"]["line"], line);
                    assert_eq!(d["range"]["end"]["line"], line);
                    assert_eq!(d["range"]["start"]["column"], 30);
                    assert_eq!(d["range"]["end"]["column"], 37);
                } else {
                    assert_eq!(d["code"], "ATTO-E-BACKEND-NO-VERDICT");
                }
            }
            for (p, (_, source)) in paths.iter().zip(cases.iter()) {
                assert_eq!(fs::read_to_string(p).unwrap(), *source);
            }
            assert!(!absent.exists());
            assert_eq!(fs::read_dir(&root).unwrap().count(), 4);
            worlds += 1;
        }
    }
    assert_eq!(worlds, 155);
    println!("PORTABLE_BATCH_REFINEMENT_PASS {worlds}");
}
