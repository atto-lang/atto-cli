//! Backend-local check argument planning only, not semantic or execution parity.
//! Executable identity, capability receipts, and invocation belong to the caller.
use std::ffi::{OsStr, OsString};
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CheckScope {
    BackendLocal,
    ScalarV1,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterError {
    Unsupported,
    InvalidSourcePath,
}

/// Return arguments for a source-audited backend entry point, never a shell command.
/// This API makes no claims about which language features the check validates.
pub fn check_args(
    backend: &str,
    scope: CheckScope,
    source: &Path,
) -> Result<Vec<OsString>, AdapterError> {
    if !source.is_absolute()
        || !matches!(
            source.extension().and_then(OsStr::to_str),
            Some("atto" | "ores")
        )
    {
        return Err(AdapterError::InvalidSourcePath);
    }
    let flags: &[&str] = match (backend, scope) {
        ("java" | "llvm" | "rust", CheckScope::BackendLocal) => &["--check"],
        ("forge" | "cranelift" | "net", CheckScope::BackendLocal) => &["check"],
        ("js", CheckScope::ScalarV1) => &["--atto-scalar-v1", "--check"],
        _ => return Err(AdapterError::Unsupported),
    };
    let mut args: Vec<OsString> = flags.iter().map(|flag| OsString::from(*flag)).collect();
    args.push(source.as_os_str().to_owned());
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_backend_routes_are_explicit() {
        let source = std::env::current_dir()
            .unwrap()
            .join("source with spaces.atto");
        for backend in ["java", "llvm", "rust"] {
            let result = check_args(backend, CheckScope::BackendLocal, &source).unwrap();
            assert_eq!(
                result,
                vec![OsString::from("--check"), source.as_os_str().to_owned()]
            );
        }
        for backend in ["forge", "cranelift", "net"] {
            let result = check_args(backend, CheckScope::BackendLocal, &source).unwrap();
            assert_eq!(
                result,
                vec![OsString::from("check"), source.as_os_str().to_owned()]
            );
        }
        let result = check_args("js", CheckScope::ScalarV1, &source).unwrap();
        assert_eq!(
            result,
            vec![
                OsString::from("--atto-scalar-v1"),
                OsString::from("--check"),
                source.as_os_str().to_owned(),
            ]
        );
        for backend in ["js", "wasm", "hdl", "realtime", "atto", "unknown", "auto"] {
            assert_eq!(
                check_args(backend, CheckScope::BackendLocal, &source),
                Err(AdapterError::Unsupported)
            );
        }
        assert_eq!(
            check_args("llvm", CheckScope::ScalarV1, &source),
            Err(AdapterError::Unsupported)
        );
        assert_eq!(
            check_args("llvm", CheckScope::BackendLocal, Path::new("--check.atto")),
            Err(AdapterError::InvalidSourcePath)
        );
        assert_eq!(
            check_args(
                "llvm",
                CheckScope::BackendLocal,
                &source.with_extension("txt")
            ),
            Err(AdapterError::InvalidSourcePath)
        );
    }
}
