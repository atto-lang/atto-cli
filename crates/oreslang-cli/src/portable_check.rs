//! Opt-in portable diagnostic transport. The operator supplies a trusted
//! compiler executable; this is not a sandbox or full-language check.
use oreslang_compiler_client::BACKEND_NO_VERDICT;
use oreslang_protocol::{Diagnostic, DiagnosticRange, Position};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::{
    ffi::OsStr,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

const SOURCE_LIMIT: u64 = 256 * 1024;
const RECORD_LIMIT: usize = 64 * 1024;

fn required_option<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Wire {
    schema_version: u32,
    code: String,
    severity: String,
    phase: String,
    message: String,
    #[serde(deserialize_with = "required_option")]
    subject: Option<String>,
    #[serde(deserialize_with = "required_option")]
    primary: Option<Primary>,
    related: Vec<Value>,
    fixes: Vec<Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Primary {
    file: String,
    start_byte: usize,
    end_byte: usize,
}

fn identifier(s: &str) -> bool {
    let mut b = s.bytes();
    s.len() <= 128
        && b.next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn read_source(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > SOURCE_LIMIT {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(SOURCE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > SOURCE_LIMIT
        || bytes.contains(&0)
        || bytes.starts_with(&[0xef, 0xbb, 0xbf])
    {
        return None;
    }
    String::from_utf8(bytes).ok()
}

pub(crate) fn no_verdict(path: PathBuf, reason: &str) -> Diagnostic {
    let mut d = Diagnostic::error(path, 1, 1, reason);
    d.code = Some(BACKEND_NO_VERDICT.to_owned());
    d
}

fn position(source: &str, offset: usize) -> Option<Position> {
    let prefix = source.get(..offset)?;
    let line = prefix.bytes().filter(|&c| c == b'\n').count() + 1;
    let column = prefix.rsplit('\n').next()?.encode_utf16().count() + 1;
    Some(Position::new(
        u32::try_from(line).ok()?,
        u32::try_from(column).ok()?,
    ))
}

/// An accepted backend exit is evidence for this restricted profile only.
/// Unknown, extra, malformed or inconsistent records cannot become a verdict.
fn interpret(
    path: &Path,
    source: &str,
    status: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> Result<Option<Diagnostic>, &'static str> {
    if !stdout.is_empty() || stderr.len() > RECORD_LIMIT {
        return Err("portable diagnostic output outside profile");
    }
    if status == Some(0) && stderr.is_empty() {
        return Ok(None);
    }
    let line = stderr
        .strip_suffix(b"\n")
        .ok_or("missing complete portable diagnostic")?;
    if line.contains(&b'\n') {
        return Err("expected exactly one portable diagnostic");
    }
    let record: Wire = serde_json::from_slice(line).map_err(|_| "malformed portable diagnostic")?;
    if record.schema_version != 1
        || record.severity != "error"
        || !record.related.is_empty()
        || !record.fixes.is_empty()
    {
        return Err("unsupported portable diagnostic schema");
    }
    if status == Some(2) && record.subject.is_none() && record.primary.is_none() {
        return Err(match (record.code.as_str(), record.phase.as_str()) {
            ("ATTO-E-CAPABILITY-UNSUPPORTED", "capability") => {
                "ATTO-E-CAPABILITY-UNSUPPORTED: portable check profile unavailable"
            }
            ("ATTO-E-IO", "io") => "ATTO-E-IO: portable check input unavailable",
            ("ATTO-E-INTERNAL", "internal") => "ATTO-E-INTERNAL: portable check backend failed",
            _ => "unrecognized portable no-verdict diagnostic",
        });
    }
    if status != Some(1) || record.code != "ATTO-E-NAME-UNRESOLVED" || record.phase != "resolve" {
        return Err("portable diagnostic does not establish a source rejection");
    }
    let subject = record
        .subject
        .ok_or("missing portable diagnostic subject")?;
    let span = record.primary.ok_or("missing portable primary range")?;
    if !identifier(&subject)
        || path.file_name().and_then(OsStr::to_str) != Some(span.file.as_str())
        || span.end_byte.checked_sub(span.start_byte) != Some(subject.len())
        || source.get(span.start_byte..span.end_byte) != Some(subject.as_str())
        || record.message != format!("Cannot resolve name '{subject}'.")
    {
        return Err("portable diagnostic does not match source bytes");
    }
    let start = position(source, span.start_byte).ok_or("invalid portable start offset")?;
    let end = position(source, span.end_byte).ok_or("invalid portable end offset")?;
    let mut diagnostic =
        Diagnostic::error(path.to_path_buf(), start.line, start.column, record.message);
    diagnostic.range = DiagnosticRange { start, end };
    diagnostic.code = Some(record.code);
    Ok(Some(diagnostic))
}

pub(crate) fn check(program: &OsStr, path: &Path) -> (u8, Option<Diagnostic>) {
    let fail = |message: &str| (2, Some(no_verdict(path.to_path_buf(), message)));
    let absolute = match std::env::current_dir() {
        Ok(cwd) => cwd.join(path),
        Err(_) => return fail("cannot resolve source directory"),
    };
    if absolute.extension().and_then(OsStr::to_str) != Some("atto")
        || !absolute
            .file_stem()
            .and_then(OsStr::to_str)
            .is_some_and(identifier)
    {
        return fail("portable check requires an ASCII identifier .atto filename");
    }
    let source = match read_source(&absolute) {
        Some(s) => s,
        None => return fail("portable source unavailable or outside byte profile"),
    };
    // Same trusted child process boundary as legacy check. No automatic
    // fallback, no arbitrary prefix arguments and no guest execution request.
    let output = match Command::new(program)
        .args(["--diagnostic-format=jsonl", "--check"])
        .arg(&absolute)
        .current_dir(absolute.parent().unwrap_or(Path::new(".")))
        .output()
    {
        Ok(o) => o,
        Err(_) => return fail("portable compiler did not start"),
    };
    if read_source(&absolute).as_deref() != Some(source.as_str()) {
        return fail("portable source changed during check");
    }
    match interpret(
        &absolute,
        &source,
        output.status.code(),
        &output.stdout,
        &output.stderr,
    ) {
        Ok(None) => (0, None),
        Ok(Some(d)) => (1, Some(d)),
        Err(reason) => fail(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str = "// café\npub fnc main(): int { return missing; }\n";
    fn wire() -> Value {
        let start = SOURCE.find("missing").unwrap();
        serde_json::json!({"schemaVersion":1,"code":"ATTO-E-NAME-UNRESOLVED","severity":"error","phase":"resolve",
            "message":"Cannot resolve name 'missing'.","subject":"missing",
            "primary":{"file":"sample.atto","startByte":start,"endByte":start+7},"related":[],"fixes":[]})
    }
    fn encode(v: &Value) -> Vec<u8> {
        format!("{v}\n").into_bytes()
    }
    #[test]
    fn exact_wire_and_failure_matrix() {
        let p = Path::new("sample.atto");
        let v = wire();
        let bytes = encode(&v);
        let d = interpret(p, SOURCE, Some(1), b"", &bytes).unwrap().unwrap();
        assert_eq!(d.code.as_deref(), Some("ATTO-E-NAME-UNRESOLVED"));
        assert_eq!(d.range.start.line, 2);
        assert_eq!(d.range.end.column - d.range.start.column, 7);
        for exit in [None, Some(0), Some(2), Some(127)] {
            assert!(interpret(p, SOURCE, exit, b"", &bytes).is_err());
        }
        assert!(interpret(p, SOURCE, Some(0), b"", b"").unwrap().is_none());
        assert!(interpret(p, SOURCE, Some(1), b"", b"").is_err());
        assert!(interpret(p, SOURCE, Some(1), b"noise", &bytes).is_err());
        for field in ["schemaVersion", "subject", "primary", "related", "fixes"] {
            let mut bad = v.clone();
            bad.as_object_mut().unwrap().remove(field);
            assert!(interpret(p, SOURCE, Some(1), b"", &encode(&bad)).is_err());
        }
        let mut wrong = v.clone();
        wrong["primary"]["file"] = serde_json::json!("other.atto");
        assert!(interpret(p, SOURCE, Some(1), b"", &encode(&wrong)).is_err());
        let mut wrong = v.clone();
        wrong["primary"]["startByte"] = serde_json::json!(1);
        assert!(interpret(p, SOURCE, Some(1), b"", &encode(&wrong)).is_err());
        let mut wrong = v.clone();
        wrong["subject"] = serde_json::json!("other");
        assert!(interpret(p, SOURCE, Some(1), b"", &encode(&wrong)).is_err());
    }

    #[test]
    fn bounded_unicode_coordinate_reference() {
        // Compare the production byte-to-position mapping to a streaming
        // reference cursor at every character boundary of a bounded corpus.
        // CR is a column; LF starts a new line. Supplementary characters
        // consume two UTF-16 code units. EOF is a legal boundary.
        let alphabet = ['a', 'é', '中', '😀', '\r', '\n'];
        let mut worlds = 0usize;
        let mut boundaries = 0usize;
        for len in 0..=5u32 {
            for mut n in 0..alphabet.len().pow(len) {
                let mut source = String::new();
                for _ in 0..len {
                    source.push(alphabet[n % alphabet.len()]);
                    n /= alphabet.len();
                }
                let mut cursor = 0usize;
                let (mut line, mut column) = (1u32, 1u32);
                for c in source.chars() {
                    let got = position(&source, cursor).unwrap();
                    assert_eq!((got.line, got.column), (line, column));
                    boundaries += 1;
                    for interior in 1..c.len_utf8() {
                        assert!(position(&source, cursor + interior).is_none());
                    }
                    cursor += c.len_utf8();
                    if c == '\n' {
                        line += 1;
                        column = 1;
                    } else {
                        column += if u32::from(c) > 0xffff { 2 } else { 1 };
                    }
                }
                let got = position(&source, cursor).unwrap();
                assert_eq!((got.line, got.column), (line, column));
                boundaries += 1;
                assert!(position(&source, cursor + 1).is_none());
                worlds += 1;
            }
        }
        assert_eq!(worlds, 9331);
        assert_eq!(boundaries, 54121);
    }
}
