//! Source-free prerequisite inventory. No compiler or guest code is executed.
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::ExitCode;

const EVIDENCE: &str = "PATH lookup only; no compiler/build or guest execution performed";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, clap::ValueEnum)]
pub enum Backend {
    Forge,
    Java,
    Llvm,
    Net,
    Rust,
    Wasm,
}

impl Backend {
    const ALL: [Self; 6] = [
        Self::Forge,
        Self::Java,
        Self::Llvm,
        Self::Net,
        Self::Rust,
        Self::Wasm,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Forge => "forge",
            Self::Java => "java",
            Self::Llvm => "llvm",
            Self::Net => "net",
            Self::Rust => "rust",
            Self::Wasm => "wasm",
        }
    }

    fn tools(self) -> &'static [&'static str] {
        match self {
            Self::Forge => &["c++", "cmake"],
            Self::Java => &["java", "javac"],
            Self::Llvm => &["clang", "cmake"],
            Self::Net => &["dotnet"],
            Self::Rust => &["cargo", "rustc"],
            Self::Wasm => &["node"],
        }
    }
}

#[derive(Serialize)]
struct Status {
    tools_found: BTreeMap<&'static str, bool>,
    all_tools_found: bool,
}

#[derive(Serialize)]
struct Report {
    schema_version: u32,
    evidence: &'static str,
    backends: BTreeMap<&'static str, Status>,
    missing_required: BTreeSet<&'static str>,
}

fn inventory(required: &[Backend], found: impl Fn(&str) -> bool) -> Report {
    let mut backends = BTreeMap::new();
    for backend in Backend::ALL {
        let tools_found: BTreeMap<_, _> = backend
            .tools()
            .iter()
            .map(|&tool| (tool, found(tool)))
            .collect();
        let all_tools_found = tools_found.values().all(|&present| present);
        backends.insert(
            backend.name(),
            Status {
                tools_found,
                all_tools_found,
            },
        );
    }
    let missing_required = required
        .iter()
        .map(|backend| backend.name())
        .filter(|name| !backends[*name].all_tools_found)
        .collect();
    Report {
        schema_version: 1,
        evidence: EVIDENCE,
        backends,
        missing_required,
    }
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(path: &Path) -> bool {
    path.is_file()
}

fn on_path(tool: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    #[cfg(windows)]
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    std::env::split_paths(&paths)
        .filter(|dir| !dir.as_os_str().is_empty())
        .any(|dir| {
            #[cfg(windows)]
            {
                extensions
                    .split(';')
                    .filter(|ext| !ext.is_empty())
                    .any(|ext| executable(&dir.join(format!("{tool}{ext}"))))
            }
            #[cfg(not(windows))]
            {
                executable(&dir.join(tool))
            }
        })
}

pub fn run(json: bool, required: &[Backend]) -> ExitCode {
    let report = inventory(required, on_path);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("inventory report must serialize")
        );
    } else {
        for (backend, status) in &report.backends {
            let found = status
                .tools_found
                .iter()
                .map(|(name, ok)| format!("{name}={}", if *ok { "found" } else { "missing" }))
                .collect::<Vec<_>>()
                .join(", ");
            println!("{backend}: {found}");
        }
        if !report.missing_required.is_empty() {
            println!(
                "Missing requested toolchains: {}",
                report
                    .missing_required
                    .iter()
                    .copied()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        println!("{}", report.evidence);
    }
    if report.missing_required.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_only_availability_and_preserves_schema() {
        let report = inventory(&[Backend::Rust, Backend::Wasm], |tool| {
            matches!(tool, "cargo" | "rustc" | "node")
        });
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["evidence"], EVIDENCE);
        assert_eq!(value["backends"]["rust"]["all_tools_found"], true);
        assert_eq!(value["backends"]["wasm"]["all_tools_found"], true);
        assert_eq!(value["backends"]["java"]["all_tools_found"], false);
        assert_eq!(value["missing_required"], serde_json::json!([]));
    }

    #[test]
    fn required_missing_is_deduplicated_and_ordered() {
        let report = inventory(
            &[Backend::Java, Backend::Forge, Backend::Java, Backend::Rust],
            |tool| matches!(tool, "cargo" | "rustc"),
        );
        assert_eq!(
            report.missing_required.into_iter().collect::<Vec<_>>(),
            vec!["forge", "java"]
        );
    }

    #[test]
    fn no_required_tools_is_not_a_compiler_verdict() {
        let report = inventory(&[], |_| false);
        assert!(report.missing_required.is_empty());
        assert!(report
            .backends
            .values()
            .all(|status| !status.all_tools_found));
        assert!(report
            .evidence
            .contains("no compiler/build or guest execution"));
    }
}
