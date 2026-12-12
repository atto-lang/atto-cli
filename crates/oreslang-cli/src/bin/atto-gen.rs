use clap::{Args, Parser, Subcommand};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use tempfile::NamedTempFile;

const PROGRAM: &str = "fnc main(): int {\n  return 0;\n}\n";

#[derive(Parser)]
#[command(
    name = "atto-gen",
    bin_name = "atto gen",
    version,
    about = "Scaffold AttoLang source files"
)]
struct Cli {
    /// Print the source without creating a project file.
    #[arg(long, global = true)]
    stdout: bool,
    /// Check the scaffold with attoc before publishing it.
    #[arg(long, global = true)]
    check: bool,
    /// Enable checking with this compiler (otherwise use ATTOC or attoc on PATH).
    #[arg(long, global = true, value_name = "EXECUTABLE")]
    compiler: Option<OsString>,
    #[command(subcommand)]
    template: Template,
}

#[derive(Subcommand)]
enum Template {
    /// Create a runnable program with a minimal entry point.
    Program {
        #[command(flatten)]
        target: Target,
        /// Check and write the program, then print its AttoIndex facts as JSONL.
        #[arg(long, conflicts_with = "stdout")]
        index_facts: bool,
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
    /// Source file name without the .atto suffix.
    #[arg(value_parser = validate_name)]
    name: String,
    /// Directory in which to create the .atto file.
    #[arg(long, default_value = ".")]
    dir: PathBuf,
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
    Ok(())
}

fn index_unit(path: &Path) -> Result<String, String> {
    let mut parts = Vec::new();
    for component in path.components() {
        if component == Component::CurDir {
            continue;
        }
        let part = match component {
            Component::Normal(part) => part.to_str(),
            _ => None,
        }
        .filter(|part| !part.contains([':', '\\']) && !part.chars().any(char::is_control))
        .ok_or("--index-facts requires a UTF-8 path relative to the workspace, without '..'")?;
        parts.push(part);
    }
    Ok(parts.join("/"))
}

fn check_source(
    compiler: OsString,
    filename: &str,
    source: &str,
    entry: &str,
    unit: Option<&str>,
) -> Result<Option<String>, String> {
    let scratch = tempfile::tempdir().map_err(|error| format!("could not stage check: {error}"))?;
    let staged = scratch.path().join(filename);
    fs::write(&staged, format!("{source}{entry}"))
        .map_err(|error| format!("could not stage {filename}: {error}"))?;
    let facts_path = scratch.path().join("facts.jsonl");
    let mut command = Command::new(&compiler);
    command.arg("--check").arg(&staged).stdin(Stdio::null());
    if let Some(unit) = unit {
        command
            .arg("--index")
            .arg(&facts_path)
            .arg("--index-unit")
            .arg(unit);
    }
    let output = command
        .output()
        .map_err(|error| format!("could not start compiler {compiler:?}: {error}"))?;
    // Keep the compiler's diagnostics off stdout, which can carry source or JSONL.
    let mut stderr = io::stderr().lock();
    let _ = stderr.write_all(&output.stdout);
    let _ = stderr.write_all(&output.stderr);
    if !output.status.success() {
        return Err(format!(
            "compiler check of {filename} failed ({})",
            output.status
        ));
    }
    unit.map(|unit| read_facts(&facts_path, unit, source))
        .transpose()
}

fn read_facts(path: &Path, unit: &str, source: &str) -> Result<String, String> {
    let facts = fs::read_to_string(path)
        .map_err(|error| format!("compiler did not produce readable index facts: {error}"))?;
    let header: Value = serde_json::from_str(facts.lines().next().unwrap_or_default())
        .map_err(|error| format!("invalid compiler index facts header: {error}"))?;
    let digest = format!("{:x}", Sha256::digest(source.as_bytes()));
    if header["kind"] != "unit"
        || header["schema"] != "atto-index-facts-v1"
        || header["unit"] != unit
        || header["outcome"] != "accepted"
        || header["source_sha256"] != digest
    {
        return Err(format!(
            "compiler index facts do not identify accepted source {unit}"
        ));
    }
    Ok(facts)
}

fn run(cli: Cli) -> Result<(), String> {
    let (target, source, entry, index_facts) = match cli.template {
        Template::Program {
            target,
            index_facts,
        } => (target, PROGRAM.to_owned(), String::new(), index_facts),
        Template::Module(target) => {
            let name = declaration_name(&target.name);
            let source = format!(
                "define module {name} as\n  pub fnc identity(int value): int {{\n    return value;\n  }}\nend\n"
            );
            let entry = format!("\nfnc main(): int {{\n  return {name}.identity(0);\n}}\n");
            (target, source, entry, false)
        }
        Template::Actor { target, serial } => {
            let name = declaration_name(&target.name);
            let mode = if serial { "serial " } else { "" };
            let source = format!(
                "define {mode}actor {name} as\n  receive(ActorMail<int> message): void {{\n    return;\n  }}\nend\n"
            );
            let entry = format!(
                "\nfnc main(): int {{\n  val worker = spawn {name}();\n  worker.send(0);\n  return 0;\n}}\n"
            );
            (target, source, entry, false)
        }
    };
    let filename = format!("{}.atto", target.name);
    let path = target.dir.join(&filename);
    let unit = index_facts.then(|| index_unit(&path)).transpose()?;
    let facts = if cli.check || cli.compiler.is_some() || index_facts {
        let compiler = cli
            .compiler
            .or_else(|| std::env::var_os("ATTOC"))
            .unwrap_or_else(|| OsString::from("attoc"));
        check_source(compiler, &filename, &source, &entry, unit.as_deref())?
    } else {
        None
    };
    let mut stdout = io::stdout().lock();
    if cli.stdout {
        return stdout
            .write_all(source.as_bytes())
            .and_then(|_| stdout.flush())
            .map_err(|error| format!("could not print source: {error}"));
    }
    write_source(&target.dir, &path, &source).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            format!("{} already exists", path.display())
        } else {
            format!("could not create {}: {error}", path.display())
        }
    })?;
    let printed = match facts {
        Some(facts) => stdout.write_all(facts.as_bytes()),
        None => writeln!(stdout, "{}", path.display()),
    };
    printed.and_then(|_| stdout.flush()).map_err(|error| {
        format!(
            "created {} but could not write stdout: {error}",
            path.display()
        )
    })
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("atto gen: {error}");
            ExitCode::from(2)
        }
    }
}
