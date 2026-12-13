#[path = "atto_gen/ai.rs"]
mod ai;
#[path = "atto_gen/local_tool.rs"]
mod local_tool;
#[path = "atto_gen/publication.rs"]
mod publication;

use clap::{Args, Parser, Subcommand};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "atto-gen",
    bin_name = "atto gen",
    version,
    about = "Scaffold AttoLang source files"
)]
struct Cli {
    /// Print the source without creating a project file.
    #[arg(
        long,
        visible_alias = "stdout",
        global = true,
        conflicts_with = "check"
    )]
    dry_run: bool,
    /// Compare an existing file against the deterministic scaffold without modifying it.
    #[arg(long, global = true, conflicts_with_all = ["ai", "replace", "compiler", "compiler_check"])]
    check: bool,
    /// Check the scaffold with attoc before publishing it.
    #[arg(long, global = true)]
    compiler_check: bool,
    /// Enable checking with this compiler (otherwise use ATTOC or attoc on PATH).
    #[arg(long, global = true, value_name = "EXECUTABLE")]
    compiler: Option<OsString>,
    /// Replace an existing file after saving its original in a local checkpoint.
    #[arg(long, global = true, conflicts_with = "dry_run")]
    replace: bool,
    #[command(flatten)]
    ai: ai::AiArgs,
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
        #[arg(long, conflicts_with_all = ["dry_run", "check"])]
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
    cli: &Cli,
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
    let compiler = cli
        .compiler
        .clone()
        .or_else(|| std::env::var_os("ATTOC"))
        .unwrap_or_else(|| OsString::from("attoc"));
    let mut program = PathBuf::from(&compiler);
    if cli.ai.ai.is_some() && program.is_relative() && program.components().count() > 1 {
        program = std::env::current_dir()
            .map_err(|error| format!("could not find the workspace: {error}"))?
            .join(program);
    }
    let mut command = Command::new(&program);
    command.arg("--check");
    if cli.ai.ai.is_some() {
        command.current_dir(scratch.path()).arg(filename);
    } else {
        command.arg(&staged);
    }
    if let Some(key) = &cli.ai.ai_key_env {
        command.env_remove(key);
    }
    if let Some(unit) = unit {
        command
            .arg("--index")
            .arg(&facts_path)
            .arg("--index-unit")
            .arg(unit);
    }
    let output = local_tool::run(&mut command, 1024 * 1024, Duration::from_secs(60))
        .map_err(|error| format!("could not check with compiler {compiler:?}: {error}"))?;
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
    let facts = local_tool::read_file(path, 4 * 1024 * 1024)
        .map_err(|error| format!("compiler did not produce readable index facts: {error}"))?;
    let facts = String::from_utf8(facts).map_err(|_| "compiler index facts must be UTF-8")?;
    let mut lines = facts.lines();
    let header: Value = serde_json::from_str(lines.next().unwrap_or_default())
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
    let mut main = false;
    for line in lines.filter(|line| !line.trim().is_empty()) {
        let record: Value =
            serde_json::from_str(line).map_err(|_| "malformed compiler index fact")?;
        if !record["kind"]
            .as_str()
            .is_some_and(|kind| !kind.is_empty() && kind != "unit")
        {
            return Err("invalid compiler index fact kind".into());
        }
        main |= record["kind"] == "function" && record["qname"] == "main" && record["arity"] == 0;
    }
    if !main {
        return Err("compiler index facts are missing the program entry point".into());
    }
    Ok(facts)
}

struct Scaffold<'a> {
    target: &'a Target,
    before: String,
    body: &'static str,
    indent: &'static str,
    after: &'static str,
    entry: String,
    index_facts: bool,
}

impl Scaffold<'_> {
    fn render(&self, body: &str) -> String {
        let mut source = self.before.clone();
        for line in body.lines() {
            if !line.is_empty() {
                source.push_str(self.indent);
                source.push_str(line);
            }
            source.push('\n');
        }
        source.push_str(self.after);
        source
    }
}

fn scaffold(template: &Template) -> Scaffold<'_> {
    match template {
        Template::Program {
            target,
            index_facts,
        } => Scaffold {
            target,
            before: "fnc main(): int {\n".into(),
            body: "return 0;",
            indent: "  ",
            after: "}\n",
            entry: String::new(),
            index_facts: *index_facts,
        },
        Template::Module(target) => {
            let name = declaration_name(&target.name);
            Scaffold {
                target,
                before: format!("define module {name} as\n  pub fnc identity(int value): int {{\n"),
                body: "return value;",
                indent: "    ",
                after: "  }\nend\n",
                entry: format!("\nfnc main(): int {{\n  return {name}.identity(0);\n}}\n"),
                index_facts: false,
            }
        }
        Template::Actor { target, serial } => {
            let name = declaration_name(&target.name);
            let mode = if *serial { "serial " } else { "" };
            Scaffold {
                target,
                before: format!("define {mode}actor {name} as\n  receive(ActorMail<int> message): void {{\n"),
                body: "return;",
                indent: "    ",
                after: "  }\nend\n",
                entry: format!(
                    "\nfnc main(): int {{\n  val worker = spawn {name}();\n  worker.send(0);\n  return 0;\n}}\n"
                ),
                index_facts: false,
            }
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let scaffold = scaffold(&cli.template);
    let filename = format!("{}.atto", scaffold.target.name);
    let dir = &scaffold.target.dir;
    let path = dir.join(&filename);
    let unit = scaffold
        .index_facts
        .then(|| index_unit(&path))
        .transpose()?;
    if cli.check {
        return publication::check(&path, &scaffold.render(scaffold.body));
    }
    let original = if cli.dry_run {
        None
    } else {
        publication::preflight(&path, cli.replace)?
    };
    let source = if let Some(task) = &cli.ai.ai {
        let marked = scaffold.render("/* IMPLEMENT HERE */");
        scaffold.render(&ai::complete(&cli.ai, task, &marked)?)
    } else {
        scaffold.render(scaffold.body)
    };
    let facts = if cli.compiler_check
        || cli.compiler.is_some()
        || cli.ai.ai.is_some()
        || scaffold.index_facts
    {
        check_source(&cli, &filename, &source, &scaffold.entry, unit.as_deref())?
    } else {
        None
    };
    let mut stdout = io::stdout().lock();
    if cli.dry_run {
        return stdout
            .write_all(source.as_bytes())
            .and_then(|_| stdout.flush())
            .map_err(|error| format!("could not print source: {error}"));
    }
    if let Some(backup) = publication::write(dir, &path, &source, original)? {
        eprintln!("atto gen: original saved at {}", backup.display());
    }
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
