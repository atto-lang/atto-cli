//! Consumer for `atto-compiler-diagnostics-v2` (atto-spec
//! `language/structured-compiler-diagnostics-v1.md`, version 2 section).
//!
//! The editor must show exactly what the compiler reported (atto-spec#1062,
//! SIP-I1). Every identity field is therefore checked against values this
//! client computed independently; any mismatch, malformed report or
//! transport failure becomes an `ATTO-E-BACKEND-NO-VERDICT` diagnostic.
//! Nothing is guessed, renumbered or upgraded.

use crate::{join_output, no_verdict, CheckResult, CompilerClientError, CompilerCommand};
use oreslang_protocol::{Diagnostic, DiagnosticRange, DiagnosticSeverity};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;

pub const SCHEMA_V2: &str = "atto-compiler-diagnostics-v2";
const MAX_UNIT_BYTES: usize = 512;

pub(crate) fn is_valid_git_sha(sha: &str) -> bool {
    (sha.len() == 40 || sha.len() == 64)
        && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && sha.bytes().any(|b| b != b'0')
}

/// The logical unit is the file name: a single relative segment that the
/// producer's unit rules accept (no separators, colon, backslash or controls).
fn logical_unit(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= MAX_UNIT_BYTES
        && !name.chars().any(|c| c == '/' || c == '\\' || c == ':' || c.is_control());
    ok.then(|| name.to_owned())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn check_file_v2(
    command: &CompilerCommand,
    absolute: &Path,
    cwd: &Path,
    compiler_git_sha: &str,
) -> Result<CheckResult, CompilerClientError> {
    let verdict_unavailable = |reason: &str, exit_code: Option<i32>, raw: String| CheckResult {
        success: false,
        exit_code,
        diagnostics: vec![no_verdict(absolute, reason)],
        raw_output: raw,
    };

    let Some(unit) = logical_unit(absolute) else {
        return Ok(verdict_unavailable(
            "file name is not a valid diagnostics-v2 logical unit",
            None,
            String::new(),
        ));
    };
    let source = match std::fs::read(absolute) {
        Ok(bytes) => bytes,
        Err(error) => {
            return Ok(verdict_unavailable(
                &format!("cannot read source for diagnostics-v2: {error}"),
                None,
                String::new(),
            ))
        }
    };

    let output = Command::new(&command.program)
        .args(&command.prefix_args)
        .arg("--diagnostics-v2")
        .arg(absolute)
        .arg(&unit)
        .arg(compiler_git_sha)
        .current_dir(cwd)
        .output()
        .map_err(|source| CompilerClientError::Spawn {
            command: command.display(),
            source,
        })?;

    let raw_output = join_output(&output.stdout, &output.stderr);
    let exit_code = output.status.code();
    let stdout = String::from_utf8_lossy(&output.stdout);

    match interpret_report(
        stdout.trim(),
        exit_code,
        &unit,
        &sha256_hex(&source),
        compiler_git_sha,
        &String::from_utf8_lossy(&source),
        absolute,
    ) {
        Ok((accepted, diagnostics)) => Ok(CheckResult {
            success: accepted,
            exit_code,
            diagnostics,
            raw_output,
        }),
        Err(reason) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(|line| format!(" ({line})"))
                .unwrap_or_default();
            Ok(verdict_unavailable(
                &format!("diagnostics-v2 report not admitted: {reason}{detail}"),
                exit_code,
                raw_output,
            ))
        }
    }
}

/// Validate one report and map it to client diagnostics.
///
/// Returns `(accepted, diagnostics)` or the reason the report is not admitted.
pub(crate) fn interpret_report(
    report: &str,
    exit_code: Option<i32>,
    expected_unit: &str,
    expected_source_sha256: &str,
    expected_git_sha: &str,
    source_text: &str,
    path: &Path,
) -> Result<(bool, Vec<Diagnostic>), String> {
    match exit_code {
        Some(0) | Some(1) => {}
        Some(2) => return Err("compiler reported an invalid request or transport failure (exit 2)".into()),
        Some(code) => return Err(format!("unexpected compiler exit code {code}")),
        None => return Err("compiler terminated without an exit code".into()),
    }

    let value: Value =
        serde_json::from_str(report).map_err(|e| format!("stdout is not one JSON object: {e}"))?;
    let field = |name: &str| value.get(name).and_then(Value::as_str);

    if field("schema") != Some(SCHEMA_V2) {
        return Err(format!("schema is not {SCHEMA_V2}"));
    }
    if field("unit") != Some(expected_unit) {
        return Err("unit does not match the requested unit".into());
    }
    if field("source_sha256") != Some(expected_source_sha256) {
        return Err("source_sha256 does not match the bytes on disk (file changed during check?)".into());
    }
    if field("compiler_git_sha") != Some(expected_git_sha) {
        return Err("compiler_git_sha does not match the declared value".into());
    }
    for required in ["compiler", "compiler_version", "backend", "target"] {
        if field(required).map_or(true, str::is_empty) {
            return Err(format!("missing {required}"));
        }
    }
    if field("profile_compliance") != Some("NOT_VERIFIED") {
        return Err("profile_compliance must be NOT_VERIFIED".into());
    }

    let diagnostics = value
        .get("diagnostics")
        .and_then(Value::as_array)
        .ok_or("diagnostics is not an array")?;
    let accepted = match (field("outcome"), exit_code, diagnostics.len()) {
        (Some("accepted"), Some(0), 0) => true,
        (Some("rejected"), Some(1), 1) => false,
        (outcome, code, n) => {
            return Err(format!(
                "outcome {outcome:?} inconsistent with exit {code:?} and {n} diagnostic(s)"
            ))
        }
    };

    let source_name = field("compiler").unwrap_or("atto").to_owned();
    let mut mapped = Vec::with_capacity(diagnostics.len());
    for entry in diagnostics {
        mapped.push(map_diagnostic(entry, source_text, path, &source_name)?);
    }
    Ok((accepted, mapped))
}

fn map_diagnostic(
    entry: &Value,
    source_text: &str,
    path: &Path,
    source_name: &str,
) -> Result<Diagnostic, String> {
    let code = entry
        .get("code")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .ok_or("diagnostic without code")?;
    let message = entry
        .get("message")
        .and_then(Value::as_str)
        .ok_or("diagnostic without message")?;
    let severity = match entry.get("severity").and_then(Value::as_str) {
        Some("error") => DiagnosticSeverity::Error,
        Some("warning") => DiagnosticSeverity::Warning,
        Some("info") => DiagnosticSeverity::Info,
        Some("hint") => DiagnosticSeverity::Hint,
        other => return Err(format!("unsupported severity {other:?}")),
    };
    let position = entry.get("position").ok_or("diagnostic without position")?;
    let line = position
        .get("line")
        .and_then(Value::as_u64)
        .filter(|&l| l >= 1)
        .ok_or("position.line must be >= 1")?;
    let col = position
        .get("col")
        .and_then(Value::as_u64)
        .filter(|&c| c >= 1)
        .ok_or("position.col must be >= 1")?;
    let utf16_column = scalar_column_to_utf16(source_text, line, col)
        .ok_or("position is outside the source")?;

    let line = u32::try_from(line).map_err(|_| "line out of range")?;
    let mut diagnostic = Diagnostic::error(path.to_path_buf(), line, utf16_column, message);
    diagnostic.range = DiagnosticRange::point(line, utf16_column);
    diagnostic.severity = severity;
    diagnostic.code = Some(code.to_owned());
    diagnostic.source = source_name.to_owned();
    Ok(diagnostic)
}

/// The producer reports 1-based columns in Unicode scalar values; the LSP
/// server advertises UTF-16 positions, as does the rest of this client.
/// A column one past the end of the line (end-of-line diagnostics) is allowed.
pub(crate) fn scalar_column_to_utf16(source: &str, line: u64, col: u64) -> Option<u32> {
    let text = source.split('\n').nth(usize::try_from(line - 1).ok()?)?;
    let text = text.strip_suffix('\r').unwrap_or(text);
    let scalars = usize::try_from(col - 1).ok()?;
    if scalars > text.chars().count() {
        return None;
    }
    let units: usize = text.chars().take(scalars).map(char::len_utf16).sum();
    u32::try_from(units + 1).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    // Captured from atto-source.rs attoc (PR #2295 head 2b802c2) on 2026-12-25,
    // with the unit argument `main.atto`.
    const TYPE_SOURCE: &str = "pub fnc main(): int { return true; }";
    const TYPE_REPORT: &str = r#"{"schema":"atto-compiler-diagnostics-v2","unit":"main.atto","source_sha256":"0572db632b2662e0deb24f84cce045af83453fca338ad50f051be9eb27f44ff9","compiler":"atto-source.rs","compiler_version":"0.2.0","compiler_git_sha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","backend":"wasm","target":"wasm32-browser","outcome":"rejected","diagnostics":[{"code":"E_TYPE","severity":"error","message":"return value has type bool but expected int","position":{"line":1,"col":30},"precision":"compiler_reported_start","expected":"int","actual":"bool","fixes":[],"rule":null}],"profile_compliance":"NOT_VERIFIED"}"#;
    const OK_SOURCE: &str = "pub fnc main(): int { return 42; }";
    const OK_REPORT: &str = r#"{"schema":"atto-compiler-diagnostics-v2","unit":"main.atto","source_sha256":"f54473f1dbfb61e3d44b5df17b63ff01cf835154b68eb23e177371d2ffd19289","compiler":"atto-source.rs","compiler_version":"0.2.0","compiler_git_sha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","backend":"wasm","target":"wasm32-browser","outcome":"accepted","diagnostics":[],"profile_compliance":"NOT_VERIFIED"}"#;

    fn interpret(report: &str, exit: i32, source: &str) -> Result<(bool, Vec<Diagnostic>), String> {
        interpret_report(
            report,
            Some(exit),
            "main.atto",
            &sha256_hex(source.as_bytes()),
            SHA,
            source,
            &PathBuf::from("/w/main.atto"),
        )
    }

    #[test]
    fn hashes_match_captured_reports() {
        assert_eq!(
            sha256_hex(TYPE_SOURCE.as_bytes()),
            "0572db632b2662e0deb24f84cce045af83453fca338ad50f051be9eb27f44ff9"
        );
        assert_eq!(
            sha256_hex(OK_SOURCE.as_bytes()),
            "f54473f1dbfb61e3d44b5df17b63ff01cf835154b68eb23e177371d2ffd19289"
        );
    }

    #[test]
    fn rejected_report_keeps_compiler_code_severity_and_position() {
        let (accepted, diagnostics) = interpret(TYPE_REPORT, 1, TYPE_SOURCE).unwrap();
        assert!(!accepted);
        assert_eq!(diagnostics.len(), 1);
        let d = &diagnostics[0];
        assert_eq!(d.code.as_deref(), Some("E_TYPE"));
        assert_eq!(d.severity, DiagnosticSeverity::Error);
        assert_eq!((d.range.start.line, d.range.start.column), (1, 30));
        assert_eq!(d.message, "return value has type bool but expected int");
        assert_eq!(d.source, "atto-source.rs");
    }

    #[test]
    fn accepted_report_has_no_diagnostics() {
        assert_eq!(interpret(OK_REPORT, 0, OK_SOURCE).unwrap(), (true, vec![]));
    }

    #[test]
    fn identity_mismatches_are_not_admitted() {
        // Wrong source bytes (file changed between hash and compile).
        assert!(interpret(TYPE_REPORT, 1, "pub fnc main(): int { return 1; }")
            .unwrap_err()
            .contains("source_sha256"));
        // Wrong unit.
        assert!(interpret(&TYPE_REPORT.replace("main.atto", "other.atto"), 1, TYPE_SOURCE)
            .unwrap_err()
            .contains("unit"));
        // Wrong declared SHA.
        assert!(interpret(&TYPE_REPORT.replace(SHA, &"b".repeat(40)), 1, TYPE_SOURCE)
            .unwrap_err()
            .contains("compiler_git_sha"));
        // Wrong schema.
        assert!(interpret(&TYPE_REPORT.replace("-v2", "-v1"), 1, TYPE_SOURCE)
            .unwrap_err()
            .contains("schema"));
        // A compliance claim is never accepted.
        assert!(interpret(&TYPE_REPORT.replace("NOT_VERIFIED", "PASSED"), 1, TYPE_SOURCE)
            .unwrap_err()
            .contains("profile_compliance"));
    }

    #[test]
    fn exit_code_must_agree_with_outcome() {
        assert!(interpret(TYPE_REPORT, 0, TYPE_SOURCE).is_err());
        assert!(interpret(OK_REPORT, 1, OK_SOURCE).is_err());
        assert!(interpret(OK_REPORT, 2, OK_SOURCE).unwrap_err().contains("exit 2"));
        assert!(interpret("not json", 1, TYPE_SOURCE).is_err());
    }

    #[test]
    fn scalar_columns_become_utf16_columns() {
        // Captured attoc case: `nope` is at scalar column 31 on line 2.
        let source = "pub fnc main(): int {\n  val string s = \"😀😀\"; return nope;\n}";
        assert_eq!(scalar_column_to_utf16(source, 2, 31), Some(33));
        assert_eq!(scalar_column_to_utf16(source, 1, 1), Some(1));
        // End-of-line is allowed; beyond it is not.
        assert_eq!(scalar_column_to_utf16("ab", 1, 3), Some(3));
        assert_eq!(scalar_column_to_utf16("ab", 1, 4), None);
        assert_eq!(scalar_column_to_utf16("ab", 2, 1), None);
        assert_eq!(scalar_column_to_utf16("ab\r\ncd", 1, 3), Some(3));
    }

    #[test]
    fn git_sha_validation() {
        assert!(is_valid_git_sha(SHA));
        assert!(is_valid_git_sha(&"f".repeat(64)));
        assert!(!is_valid_git_sha(&"0".repeat(40)));
        assert!(!is_valid_git_sha(&"A".repeat(40)));
        assert!(!is_valid_git_sha("main"));
    }

    #[test]
    fn protocol_selection_fails_closed() {
        use crate::DiagnosticsProtocol as P;
        assert_eq!(P::from_values(None, None), P::LegacyText);
        assert_eq!(
            P::from_values(Some("v2"), Some(SHA)),
            P::StructuredV2 { compiler_git_sha: SHA.into() }
        );
        assert!(matches!(P::from_values(Some("v2"), None), P::Misconfigured { .. }));
        assert!(matches!(P::from_values(Some("v2"), Some("main")), P::Misconfigured { .. }));
        assert!(matches!(P::from_values(Some("v9"), Some(SHA)), P::Misconfigured { .. }));
    }
}
