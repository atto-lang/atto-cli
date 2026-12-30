use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tempfile::NamedTempFile;

#[path = "gen/schema.rs"]
mod schema;

enum Template {
    /// Export one scalar Schema IR record to a JSON Schema and identity envelope.
    SchemaJson {
        document: PathBuf,
    },
    /// Import a closed scalar JSON Schema into canonical Schema IR (stdout only).
    SchemaIr {
        document: PathBuf,
        identity: PathBuf,
    },
    Module(Target),
    Actor {
        target: Target,
        serial: bool,
    },
}

const KINDS: [&str; 4] = ["module", "actor", "schema-ir", "schema-json"];

struct Target {
    name: String,
    dir: PathBuf,
    dry_run: bool,
    check: bool,
}

// The generator is the first narrow migration; the remaining launcher commands
// still use their existing parser until independently qualified.
fn parse_template() -> Result<Option<Template>, Box<dyn std::error::Error>> {
    let mut argv: Vec<String> = std::env::args_os()
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "arguments must be valid UTF-8")
        })
        .collect::<Result<_, _>>()?;
    argv[0] = "atto-gen".to_owned();

    // The contract is embedded in the binary, not discovered in the project.
    let mut contract = NamedTempFile::new()?;
    contract.write_all(include_bytes!("atto-gen.cli-flags.toml"))?;
    contract.flush()?;
    let path = contract.path().to_str().ok_or("invalid schema path")?;
    let parser = flags2env::BundledFlags2Env::new();
    parser
        .audit_config(Some(path))
        .map_err(|_| "invalid built-in flag schema")?;

    if argv.len() == 2 && matches!(argv[1].as_str(), "--version" | "-V") {
        println!("atto-gen {}", env!("CARGO_PKG_VERSION"));
        return Ok(None);
    }
    if argv.get(1).is_some_and(|arg| arg == "help") && argv.len() <= 3 {
        argv.remove(1);
        argv.push("--help".into());
    }
    if argv.last().is_some_and(|arg| arg == "-h") && argv.len() <= 3 {
        *argv.last_mut().unwrap() = "--help".into();
    }
    if argv.last().is_some_and(|arg| arg == "--help") && argv.len() <= 3 {
        if argv.len() == 3 && !KINDS.contains(&argv[1].as_str()) {
            return Err("unknown generator command".into());
        }
        print!(
            "{}",
            parser.help_table_for_argv("atto-gen", &argv, 0, Some(path))?
        );
        println!("Usage: atto gen module NAME [OPTIONS] | atto gen actor NAME [OPTIONS]");
        println!(
            "       atto gen schema-ir DOCUMENT --identity FILE | atto gen schema-json DOCUMENT"
        );
        return Ok(None);
    }
    let kind = argv
        .get(1)
        .ok_or("expected module, actor, schema-ir or schema-json")?;
    if !KINDS.contains(&kind.as_str()) {
        return Err("expected module, actor, schema-ir or schema-json".into());
    }
    // Keep the strict consumer contract. The native library alone decides
    // option values; this guard rejects its opt-in permissive parsing modes.
    if argv.iter().skip(2).any(|a| {
        matches!(
            a.split('=').next().unwrap_or(""),
            "--allow-unknown" | "--no-allow-unknown" | "--allow-hidden" | "--no-allow-hidden"
        )
    }) || ["FLAGS2ENV_ALLOW_UNKNOWN", "FLAGS2ENV_ALLOW_HIDDEN"]
        .iter()
        .any(|k| std::env::var_os(k).is_some())
    {
        return Err("permissive parser options are unavailable".into());
    }
    // Preserve the old single-occurrence option grammar. The library
    // still parses all values; this admission guard prevents ambiguous
    // repeated options and value-bearing forms of switch-only options.
    let mut seen = std::collections::BTreeSet::new();
    let mut operands = argv.iter().skip(2);
    while let Some(arg) = operands.next() {
        if arg == "--" {
            break;
        }
        let (key, inline) = match arg.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (arg.as_str(), None),
        };
        match key {
            "--dir" | "--dry-run" | "--check" | "--serial" | "--identity" => {
                if !seen.insert(key) {
                    return Err("generator options may occur only once".into());
                }
            }
            _ => continue,
        }
        if matches!(key, "--dir" | "--identity") {
            let value = inline.or_else(|| operands.next().map(String::as_str));
            if value.map_or(true, |v| {
                v.is_empty() || (inline.is_none() && v.starts_with('-'))
            }) {
                return Err(format!("{key} requires a nonempty path value").into());
            }
        } else if inline.is_some() {
            return Err("generator switches do not take explicit values".into());
        }
    }
    let parsed = parser
        .parse_structured(&argv, Some(path))
        .map_err(|_| "could not parse generator arguments")?;
    if !parsed.errors.is_empty() || !parsed.unknown_options.is_empty() {
        return Err(parsed.redacted_diagnostic_summary().into());
    }
    if parsed.command != *kind || parsed.extras.len() != 1 {
        return Err("expected exactly one generator name or document".into());
    }
    let values = &parsed.provided_flags;
    if kind.starts_with("schema-") {
        // Schema interchange writes only to stdout; scaffold options would be ignored.
        if ["DIR", "DRY_RUN", "CHECK", "SERIAL"]
            .iter()
            .any(|flag| values.contains_key(&format!("ATTO_GEN_{flag}")))
        {
            return Err("scaffold options do not apply to schema commands".into());
        }
        let document = PathBuf::from(&parsed.extras[0]);
        let identity = values.get("ATTO_GEN_IDENTITY").map(PathBuf::from);
        return match (kind.as_str(), identity) {
            ("schema-ir", Some(identity)) => Ok(Some(Template::SchemaIr { document, identity })),
            ("schema-ir", None) => Err("schema-ir requires --identity FILE".into()),
            (_, None) => Ok(Some(Template::SchemaJson { document })),
            (_, Some(_)) => Err("--identity applies only to schema-ir".into()),
        };
    }
    let name = validate_name(&parsed.extras[0])?;
    let dry_run = values.get("ATTO_GEN_DRY_RUN").is_some_and(|v| v == "true");
    let check = values.get("ATTO_GEN_CHECK").is_some_and(|v| v == "true");
    if dry_run && check {
        return Err("--check and --dry-run conflict".into());
    }
    let dir = values
        .get("ATTO_GEN_DIR")
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let target = Target {
        name,
        dir,
        dry_run,
        check,
    };
    if kind == "module" {
        if values.contains_key("ATTO_GEN_SERIAL") {
            return Err("--serial applies only to actor".into());
        }
        Ok(Some(Template::Module(target)))
    } else {
        let serial = values.get("ATTO_GEN_SERIAL").is_some_and(|v| v == "true");
        Ok(Some(Template::Actor { target, serial }))
    }
}

fn validate_name(value: &str) -> Result<String, String> {
    let mut bytes = value.bytes();
    if !bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        || !bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err("use an ASCII letter followed by letters, digits, or underscores".into());
    }
    let lower = value.to_ascii_lowercase();
    if matches!(lower.as_str(), "con" | "prn" | "aux" | "nul")
        || matches!(
            lower.as_bytes(),
            [b'c', b'o', b'm', b'1'..=b'9'] | [b'l', b'p', b't', b'1'..=b'9']
        )
    {
        return Err("this name is reserved on Windows".into());
    }
    return Ok(value.into());
}

fn declaration_name(name: &str) -> String {
    let mut declaration = name.to_owned();
    declaration[..1].make_ascii_uppercase();
    return declaration;
}

fn write_source(directory: &Path, path: &Path, source: &str) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let mut staging = NamedTempFile::new_in(directory)?;
    staging.write_all(source.as_bytes())?;
    staging
        .persist_noclobber(path)
        .map_err(|error| error.error)?;
    return Ok(());
}

fn main() -> ExitCode {
    let template = match parse_template() {
        Ok(Some(template)) => template,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("atto gen: {error}");
            return ExitCode::from(2);
        }
    };
    let (target, source) = match template {
        Template::SchemaJson { document } => return schema::run_export(&document),
        Template::SchemaIr { document, identity } => return schema::run(&document, &identity),
        Template::Module(target) => {
            let name = declaration_name(&target.name);
            let source = format!(
                "define module {name} as\n  pub fnc identity(int value): int {{\n    return value;\n  }}\nend\n"
            );
            (target, source)
        }
        Template::Actor { target, serial } => {
            let name = declaration_name(&target.name);
            let mode = if serial { "serial " } else { "" };
            let source = format!(
                "define {mode}actor {name} as\n  receive(ActorMail<int> message): void {{\n    return;\n  }}\nend\n"
            );
            (target, source)
        }
    };
    let path = target.dir.join(format!("{}.atto", target.name));
    if target.dry_run {
        if let Err(error) = io::stdout().lock().write_all(source.as_bytes()) {
            eprintln!("atto gen: could not write preview: {error}");
            return ExitCode::from(2);
        }
        return ExitCode::SUCCESS;
    }
    if target.check {
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => {
                eprintln!("atto gen: {} is not a regular file", path.display());
                return ExitCode::from(2);
            }
            Err(error) => {
                eprintln!("atto gen: could not inspect {}: {error}", path.display());
                return ExitCode::from(2);
            }
        }
        match fs::read(&path) {
            Ok(existing) if existing == source.as_bytes() => return ExitCode::SUCCESS,
            Ok(_) => eprintln!("atto gen: {} differs from generated source", path.display()),
            Err(error) => eprintln!("atto gen: could not read {}: {error}", path.display()),
        }
        return ExitCode::from(2);
    }
    if let Err(error) = write_source(&target.dir, &path, &source) {
        if error.kind() == io::ErrorKind::AlreadyExists {
            eprintln!("atto gen: {} already exists", path.display());
        } else {
            eprintln!("atto gen: could not create {}: {error}", path.display());
        }
        return ExitCode::from(2);
    }
    println!("{}", path.display());
    return ExitCode::SUCCESS;
}
