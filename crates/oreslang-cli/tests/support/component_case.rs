use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TARGET: &str = env!("ATTO_COMPONENT_TARGET");

pub fn isolated_command(launcher: &Path, workspace: &Path, cache: &Path, offline: bool) -> Command {
    let mut command = Command::new(launcher);
    command
        .current_dir(workspace)
        .env("XDG_CACHE_HOME", cache)
        .env("LOCALAPPDATA", cache)
        .env_remove("ATTO_COMPONENTS_OFFLINE");
    if offline {
        command.env("ATTO_COMPONENTS_OFFLINE", "1");
    }
    for name in [
        "ATTOC",
        "ATTO_ANALYZE_CLI",
        "ATTO_ANALYZE_DISPATCH_ACTIVE",
        "ATTO_COVERAGE_CLI",
        "ATTO_COVERAGE_DISPATCH_ACTIVE",
        "ATTO_DEBUGGER_CLI",
        "ATTO_DEBUGGER_DISPATCH_ACTIVE",
        "ATTO_ENV_CLI",
        "ATTO_ENV_DISPATCH_ACTIVE",
        "ATTO_GEN_CLI",
        "ATTO_GEN_DISPATCH_ACTIVE",
        "ATTO_INDEX_CLI",
        "ATTO_INDEX_DISPATCH_ACTIVE",
        "ATTO_MANAGED_COMPILER",
        "ATTO_PROFILER_CLI",
        "ATTO_PROFILER_DISPATCH_ACTIVE",
        "ATTO_TEST_CLI",
        "ORESLANG_COMPILER",
        "ORESLANG_COMPILER_JAR",
        "ORESLANG_TEST_CLI",
        "ORESLANG_TEST_RUNNER",
    ] {
        command.env_remove(name);
    }
    return command;
}

pub fn component_cache(cache: &Path) -> PathBuf {
    return cache.join("atto").join("components-v1").join(TARGET);
}

pub fn assert_ok(output: Output) -> Output {
    assert!(output.status.success(), "{output:?}");
    return output;
}

pub fn assert_refused(output: Output, reason: &str) {
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(reason),
        "{output:?}"
    );
}

pub fn assert_components(cache: &Path, expected: &[&str]) {
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    let mut actual: Vec<_> = fs::read_dir(cache)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    actual.sort_unstable();
    assert_eq!(actual, expected, "cache {}", cache.display());
}
