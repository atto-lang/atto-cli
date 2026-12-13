//! Host tool inventory only. No compiler or detected tool is executed.
use std::{collections::BTreeMap, ffi::OsStr, path::Path, process::ExitCode};

use clap::ValueEnum;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, ValueEnum)]
pub(crate) enum Backend {
    Forge,
    Java,
    Llvm,
    Net,
    Rust,
    Wasm,
}

impl Backend {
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
struct ToolStatus {
    tools_found: BTreeMap<&'static str, bool>,
    all_tools_found: bool,
}

#[derive(Serialize)]
struct Inventory {
    schema_version: u32,
    evidence: &'static str,
    backends: BTreeMap<&'static str, ToolStatus>,
    missing_required: Vec<&'static str>,
}

fn inventory(required: &[Backend], mut found: impl FnMut(&str) -> bool) -> Inventory {
    let backends: BTreeMap<_, _> = Backend::value_variants()
        .iter()
        .map(|backend| {
            let tools_found: BTreeMap<_, _> = backend
                .tools()
                .iter()
                .map(|&tool| (tool, found(tool)))
                .collect();
            (
                backend.name(),
                ToolStatus {
                    all_tools_found: tools_found.values().all(|&value| value),
                    tools_found,
                },
            )
        })
        .collect();
    let mut missing_required: Vec<_> = required
        .iter()
        .map(|b| b.name())
        .filter(|name| !backends[name].all_tools_found)
        .collect();
    missing_required.sort_unstable();
    missing_required.dedup();
    Inventory {
        schema_version: 1,
        evidence: "PATH lookup only; no compiler/build or guest execution performed",
        backends,
        missing_required,
    }
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

fn available(name: &str, paths: Option<&OsStr>) -> bool {
    paths.is_some_and(|paths| {
        std::env::split_paths(paths).any(|dir| {
            if dir.as_os_str().is_empty() {
                return false;
            }
            executable(&dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
        })
    })
}

pub(crate) fn run(json: bool, required: &[Backend]) -> ExitCode {
    let paths = std::env::var_os("PATH");
    let report = inventory(required, |name| available(name, paths.as_deref()));
    if json {
        println!(
            "{}",
            serde_json::to_string(&report).expect("serialize inventory")
        );
    } else {
        for (name, status) in &report.backends {
            let tools = status
                .tools_found
                .iter()
                .map(|(name, found)| format!("{name}={}", if *found { "found" } else { "missing" }))
                .collect::<Vec<_>>()
                .join(", ");
            println!("{name}: {tools}");
        }
        if !report.missing_required.is_empty() {
            println!(
                "Missing requested toolchains: {}",
                report.missing_required.join(", ")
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
    fn source_free_inventory_is_deterministic_and_deduplicates_requirements() {
        let report = inventory(
            &[Backend::Rust, Backend::Wasm, Backend::Java, Backend::Java],
            |tool| matches!(tool, "cargo" | "rustc" | "node"),
        );
        assert!(report.backends["rust"].all_tools_found);
        assert!(report.backends["wasm"].all_tools_found);
        assert!(!report.backends["java"].all_tools_found);
        assert_eq!(report.missing_required, ["java"]);
        let value = serde_json::to_value(report).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert!(value["evidence"]
            .as_str()
            .unwrap()
            .contains("no compiler/build"));
    }
}
