use oreslang_cli::{components::COMPILER_ENV, coverage_build};
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use tempfile::NamedTempFile;

fn parse() -> Result<Option<coverage_build::BuildArgs>, Box<dyn std::error::Error>> {
    let mut argv: Vec<String> = std::env::args_os()
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "arguments must be valid UTF-8")
        })
        .collect::<Result<_, _>>()?;
    argv[0] = "atto-build".to_owned();

    let mut contract = NamedTempFile::new()?;
    contract.write_all(include_bytes!("atto-build.cli-flags.toml"))?;
    contract.flush()?;
    let path = contract.path().to_str().ok_or("invalid schema path")?;
    let parser = flags2env::BundledFlags2Env::new();
    parser
        .audit_config(Some(path))
        .map_err(|_| "invalid built-in flag schema")?;
    if argv.len() == 2 && matches!(argv[1].as_str(), "--version" | "-V") {
        println!("atto-build {}", env!("CARGO_PKG_VERSION"));
        return Ok(None);
    }
    if argv.len() == 2 && matches!(argv[1].as_str(), "--help" | "-h") {
        argv[1] = "--help".into();
        print!(
            "{}",
            parser.help_table_for_argv("atto-build", &argv, 0, Some(path))?
        );
        println!("Usage: atto-build --coverage=functions -o WASM [--compiler PROGRAM] FILE");
        return Ok(None);
    }

    if ["FLAGS2ENV_ALLOW_UNKNOWN", "FLAGS2ENV_ALLOW_HIDDEN"]
        .iter()
        .any(|k| std::env::var_os(k).is_some())
    {
        return Err("permissive parser options are unavailable".into());
    }
    // Admission guard only: reject ambiguous repeated options and permissive
    // controls. All option values and positionals come from flags-2-env.
    let mut seen = std::collections::BTreeSet::new();
    let mut args = argv.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--" {
            break;
        }
        let (key, inline) = match arg.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (arg.as_str(), None),
        };
        let canonical = match key {
            "--allow" | "--warn" | "--deny" | "--forbid" | "--dependency-graph" => key,
            "--deny-warnings" | "--explain-dependencies" => {
                if inline.is_some() || !seen.insert(key) {
                    return Err("expected one boolean dependency flag".into());
                }
                continue;
            }
            "--coverage" => "coverage",
            "--output" | "-o" => "output",
            "--compiler" => "compiler",
            "--allow-unknown" | "--no-allow-unknown" | "--allow-hidden" | "--no-allow-hidden" => {
                return Err("permissive parser options are unavailable".into())
            }
            _ if key.starts_with("-o") && !key.starts_with("--") => {
                // The structured parser owns short-option values too; only
                // track their occurrence here, including attached forms.
                if !seen.insert("output") {
                    return Err("build options may occur only once".into());
                }
                continue;
            }
            _ => continue,
        };
        if !seen.insert(canonical) {
            return Err("build options may occur only once".into());
        }
        let value = inline.or_else(|| args.next().map(String::as_str));
        if value.map_or(true, |v| {
            v.is_empty() || (inline.is_none() && v.starts_with('-'))
        }) {
            return Err("build option requires a nonempty value".into());
        }
    }
    let parsed = parser
        .parse_structured(&argv, Some(path))
        .map_err(|_| "could not parse build arguments")?;
    if !parsed.errors.is_empty() || !parsed.unknown_options.is_empty() {
        return Err(parsed.redacted_diagnostic_summary().into());
    }
    if parsed.extras.len() != 1 {
        return Err("expected exactly one source file".into());
    }
    let values = &parsed.provided_flags;
    if values.get("ATTO_BUILD_COVERAGE").map(String::as_str) != Some("functions") {
        return Err("explicit --coverage=functions is required".into());
    }
    let output = values
        .get("ATTO_BUILD_OUTPUT")
        .filter(|v| !v.is_empty())
        .ok_or("explicit --output is required")?;
    let compiler = values.get("ATTO_BUILD_COMPILER").map(OsString::from);
    let mut build = coverage_build::BuildArgs::function_coverage(
        PathBuf::from(&parsed.extras[0]),
        PathBuf::from(output),
        compiler,
    );
    build.lints = oreslang_cli::cycles::Options {
        allow: values.get("ATTO_BUILD_ALLOW").cloned(),
        warn: values.get("ATTO_BUILD_WARN").cloned(),
        deny: values.get("ATTO_BUILD_DENY").cloned(),
        forbid: values.get("ATTO_BUILD_FORBID").cloned(),
        dependency_graph: values.get("ATTO_BUILD_DEPENDENCY_GRAPH").cloned(),
        deny_warnings: values.contains_key("ATTO_BUILD_DENY_WARNINGS"),
        explain_dependencies: values.contains_key("ATTO_BUILD_EXPLAIN_DEPENDENCIES"),
    };
    Ok(Some(build))
}

fn main() -> ExitCode {
    match parse() {
        Ok(Some(args)) => coverage_build::run(args, std::env::var_os(COMPILER_ENV)),
        Ok(None) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("atto build: {error}");
            ExitCode::from(2)
        }
    }
}
