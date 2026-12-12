use clap::{Args, Parser, Subcommand};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tempfile::NamedTempFile;

#[path = "gen/schema.rs"]
mod schema;

#[derive(Parser)]
#[command(
    name = "atto-gen",
    bin_name = "atto gen",
    version,
    about = "Scaffold AttoLang source files"
)]
struct Cli {
    #[command(subcommand)]
    template: Template,
}

#[derive(Subcommand)]
enum Template {
    /// Export one scalar Schema IR record to a JSON Schema and identity envelope.
    SchemaJson { document: PathBuf },
    /// Import a closed scalar JSON Schema into canonical Schema IR (stdout only).
    SchemaIr {
        /// Local JSON Schema 2020-12 document.
        document: PathBuf,
        /// Explicit stable object and field identities.
        #[arg(long)]
        identity: PathBuf,
    },
    /// Create a named module with an example public function.
    Module(Target),
    /// Create an actor with a starter integer message handler.
    Actor {
        #[command(flatten)]
        target: Target,
        /// Receive one message at a time.
        #[arg(long)]
        serial: bool,
    },
}

#[derive(Args)]
struct Target {
    /// Name for the source file, with its first letter capitalized in the declaration.
    #[arg(value_parser = validate_name)]
    name: String,
    /// Directory in which to create the .atto file.
    #[arg(long, default_value = ".")]
    dir: PathBuf,
    /// Print the exact generated source without creating files or directories.
    #[arg(long, conflicts_with = "check")]
    dry_run: bool,
    /// Verify an existing generated file byte-for-byte without modifying it.
    #[arg(long)]
    check: bool,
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
    let (target, source) = match Cli::parse().template {
        Template::SchemaJson { document } => return schema::run_export(&document),
        Template::SchemaIr { document, identity } => {
            return schema::run(&document, &identity);
        }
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
