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
    ];
    let paths: Vec<_> = cases
        .iter()
        .map(|(name, source)| {
            let p = root.join(name);
            fs::write(&p, source).unwrap();
            p
        })
        .collect();
    let mut worlds = 0;
    // All ordered nonempty batches of length 1 through 3, including repeats.
    // Independent reference: maximum per-file outcome under 0 < 1 < 2.
    for len in 1..=3u32 {
        for mut ordinal in 0..3usize.pow(len) {
            let mut expected = 0;
            let mut indices = Vec::new();
            let mut diagnostic_codes = Vec::new();
            for _ in 0..len {
                let index = ordinal % 3;
                ordinal /= 3;
                expected = expected.max(index as i32);
                indices.push(index);
                match index {
                    1 => diagnostic_codes.push("ATTO-E-NAME-UNRESOLVED"),
                    2 => diagnostic_codes.push("ATTO-E-BACKEND-NO-VERDICT"),
                    _ => (),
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
                .args(indices.iter().map(|&index| &paths[index]))
                .current_dir(&root)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(expected), "{indices:?}: {out:?}");
            let report: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(report["ok"], expected == 0);
            let actual: Vec<_> = report["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d["code"].as_str().unwrap())
                .collect();
            assert_eq!(actual, diagnostic_codes, "{indices:?}");
            for (p, (_, source)) in paths.iter().zip(cases.iter()) {
                assert_eq!(fs::read_to_string(p).unwrap(), *source);
            }
            assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
            worlds += 1;
        }
    }
    assert_eq!(worlds, 39);
    println!("PORTABLE_BATCH_REFINEMENT_PASS {worlds}");
}
