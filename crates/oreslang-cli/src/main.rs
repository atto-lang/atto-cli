mod borrow_check;
mod doctor_inventory;
mod portable_check;
mod workspace_plan;

use clap::{Args, Parser, Subcommand, ValueEnum};
use oreslang_cli::backend::{
    self, compiler_command, permissioned_compiler_command, profiled_permissioned_compiler_command,
    BackendArgs, BuildProfileArgs, PermissionArgs, RunArgs,
};
use oreslang_cli::components::{self, Component};
use oreslang_cli::coverage_build;
use oreslang_compiler_client::{CompilerClient, BACKEND_NO_VERDICT};
use oreslang_protocol::{CheckReport, Diagnostic, DiagnosticSeverity, DIAGNOSTIC_PROTOCOL_VERSION};
use serde::Serialize;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(
    name = "oreslang",
    version,
    about = "AttoLang developer tooling and editor frontend"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Parse, resolve, and type-check AttoLang without executing guest code.
    Check(CheckArgs),
    /// Analyze a resolved v1 dependency graph without executing guest code.
    DependencyCheck {
        graph: PathBuf,
        #[command(flatten)]
        lints: oreslang_cli::cycles::Options,
    },
    /// Independently verify compiler-exported typed borrow CFG with the canonical Rust oracle.
    BorrowCheck(borrow_check::BorrowCheckArgs),
    /// Execute an AttoLang program with explicit host-I/O permissions.
    Run(RunArgs),
    /// Compile the supported function-coverage Wasm profile (experimental).
    Build(coverage_build::BuildArgs),
    /// Execute native AttoLang test suites with race or fuzz orchestration.
    Test(TestArgs),
    /// Scaffold AttoLang source files.
    Gen(ExtensionArgs),
    /// Change actor code in a running process, or preview an actor upgrade.
    Deploy(DeployArgs),
    /// Collect, inspect, and enforce compiler-native coverage via the coverage extension.
    Coverage(ExtensionArgs),
    /// Query compiler-native static and runtime semantic indexes.
    Index(ExtensionArgs),
    /// Inspect offline diagnostic captures using the separately installed debugger.
    Debugger(ExtensionArgs),
    /// Manage project environments with the standalone environment manager.
    #[command(visible_alias = "venv")]
    Env(ExtensionArgs),
    /// Delegate an explicit development environment command.
    Develop(ExtensionArgs),
    /// Delegate live debugging to atto-debug.
    Debug(ExtensionArgs),
    /// Format Atto source using the standalone Rust formatter.
    #[command(visible_alias = "fmt")]
    Format(ExtensionArgs),
    /// Run the static analyzer preview (issue #10) through ores-analyze.
    Analyze(ExtensionArgs),
    /// Run the profiler preview through atto-profiler.
    Profile(ExtensionArgs),
    /// Compare saved event traces using atto-replay.
    Replay(ExtensionArgs),
    /// List command ownership and component installation routes.
    Commands(CommandCatalogArgs),
    /// Run the AttoLang language server.
    Lsp(LspArgs),
    /// Show the compiler backend that the CLI will use.
    Doctor(DoctorArgs),
    /// Inspect or preinstall components from this release's toolchain.
    #[command(visible_alias = "component")]
    Toolchain(ToolchainArgs),
    /// Print the AttoLang CLI version.
    Version,
    /// Preview affected units from explicitly supplied normalized workspace graphs.
    WorkspacePlan(workspace_plan::PlanArgs),
}

#[derive(Debug, Args)]
struct CommandCatalogArgs {
    /// Emit the versioned route inventory without launching or installing components.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct DeployArgs {
    #[command(subcommand)]
    command: DeployCommand,
}

#[derive(Debug, Subcommand)]
enum DeployCommand {
    /// Print the order in which the actor types of a new source can switch, or
    /// report the restart scope of an upgrade from a supervisor snapshot.
    Plan(DeployPlanArgs),
    /// Carry out the plan for a new source in running processes.
    #[command(disable_help_flag = true)]
    Release(ExtensionArgs),
    /// Compile an actor into an image that a running process can load.
    #[command(disable_help_flag = true)]
    Build(ExtensionArgs),
    /// Show each actor cohort's versions and traffic share.
    #[command(disable_help_flag = true)]
    Inspect(ExtensionArgs),
    /// Load a new version into the running process, without traffic.
    #[command(disable_help_flag = true)]
    Stage(ExtensionArgs),
    /// Set the new version's share of the cohort's actors.
    #[command(disable_help_flag = true)]
    Traffic(ExtensionArgs),
    /// Let the process raise the traffic by itself, then promote or roll back.
    #[command(disable_help_flag = true)]
    Canary(ExtensionArgs),
    /// Send every actor back to the current version.
    #[command(disable_help_flag = true)]
    Rollback(ExtensionArgs),
    /// Make the new version current.
    #[command(disable_help_flag = true)]
    Promote(ExtensionArgs),
    /// Drop the new version.
    #[command(disable_help_flag = true)]
    Abort(ExtensionArgs),
    /// Show what an earlier operation did.
    #[command(disable_help_flag = true)]
    Receipt(ExtensionArgs),
    /// Print which actor types of a new source differ from what processes run.
    #[command(disable_help_flag = true)]
    Changed(ExtensionArgs),
    /// Run a new version on copies of live messages, and count what differs.
    #[command(disable_help_flag = true)]
    Compare(ExtensionArgs),
    /// Write a new private key that signs images, and print its public key.
    #[command(disable_help_flag = true)]
    Keygen(ExtensionArgs),
    /// Print the signature of an image for one cohort.
    #[command(disable_help_flag = true)]
    Sign(ExtensionArgs),
}

/// `plan` has two owners: atto-deploy compares two sources, and atto-topology
/// reads a supervisor snapshot.
#[derive(Debug, Args)]
struct DeployPlanArgs {
    /// The source that processes run now.
    #[arg(long, value_name = "OLD.atto", allow_hyphen_values = true)]
    from: Option<OsString>,
    /// The new source.
    #[arg(long, value_name = "NEW.atto", allow_hyphen_values = true)]
    source: Option<OsString>,
    /// The compiler that reads both sources.
    #[arg(long, value_name = "COMPILER", allow_hyphen_values = true)]
    compiler: Option<OsString>,
    /// Fetch current supervisor inventory from the control plane.
    #[arg(long, requires = "input")]
    live: bool,
    /// A supervisor snapshot, instead of two sources.
    #[arg(value_name = "INPUT.json", required_unless_present_any = ["from", "source"],
          conflicts_with_all = ["from", "source", "compiler"])]
    input: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct ToolchainArgs {
    #[command(subcommand)]
    action: ToolchainAction,
}

#[derive(Debug, Subcommand)]
enum ToolchainAction {
    /// List the exact component versions in this release.
    List,
    /// Download and verify components and their pinned dependencies.
    Install {
        #[arg(required = true, num_args = 1.., value_enum)]
        components: Vec<Component>,
    },
    /// Verify cached components and dependencies without downloading or installing.
    Verify {
        #[arg(value_enum)]
        components: Vec<Component>,
    },
    /// Import a previously downloaded, release-pinned component archive.
    Import {
        #[arg(value_enum)]
        component: Component,
        archive: PathBuf,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum OutputFormat {
    Human,
    Json,
    Jsonl,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum DiagnosticProfile {
    PortableJsonlV1,
}

#[derive(Debug, Args)]
struct CheckArgs {
    #[command(flatten)]
    lints: oreslang_cli::cycles::Options,
    /// AttoLang source files to check (.atto canonical; .ores remains compatible).
    #[arg(required = true, value_name = "FILE")]
    files: Vec<PathBuf>,

    /// Diagnostic output format.
    #[arg(long, value_enum, default_value_t = OutputFormat::Human)]
    format: OutputFormat,

    /// Opt in to a restricted compiler diagnostic transport; not a full check.
    #[arg(long, value_enum)]
    diagnostic_profile: Option<DiagnosticProfile>,

    #[command(flatten)]
    permissions: PermissionArgs,

    #[command(flatten)]
    profile: BuildProfileArgs,

    #[command(flatten)]
    backend: BackendArgs,
}

/// Forward the test CLI's versioned options without duplicating its parser.
/// Installation of oreslang-test is explicit and kept separate from the
/// main compiler and runtime distribution.
#[derive(Debug, Args)]
struct TestArgs {
    #[arg(num_args = 0.., trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<OsString>,
}

/// Each extension owns its parser and receives native OS arguments verbatim.
#[derive(Debug, Args)]
struct ExtensionArgs {
    #[arg(num_args = 0.., trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<OsString>,
}

#[derive(Debug, Args)]
struct LspArgs {
    /// Serve Language Server Protocol messages over stdin/stdout.
    #[arg(long)]
    stdio: bool,

    #[command(flatten)]
    permissions: PermissionArgs,

    #[command(flatten)]
    backend: BackendArgs,
}

#[derive(Debug, Args)]
struct DoctorArgs {
    /// Inspect prerequisite tool availability without executing any tool.
    #[arg(long)]
    inventory: bool,
    /// Emit the source-free inventory as versioned JSON.
    #[arg(long)]
    json: bool,
    /// Require a backend's prerequisite tools (repeatable; implies inventory).
    #[arg(long, value_enum)]
    require: Vec<doctor_inventory::Backend>,

    #[command(flatten)]
    backend: BackendArgs,
}

#[derive(Serialize)]
struct JsonLineDiagnostic<'a> {
    version: u32,
    diagnostic: &'a Diagnostic,
}

// One parser for both binary names. Only the help/usage display name changes;
// the compiler transport, permissions and diagnostic protocol are shared.
fn parse_cli() -> Cli {
    use clap::{CommandFactory, FromArgMatches};

    let argv = std::env::args_os().collect::<Vec<_>>();
    let is_atto = argv
        .first()
        .and_then(|name| {
            std::path::Path::new(name)
                .file_stem()
                .map(|stem| stem == OsStr::new("atto"))
        })
        .unwrap_or(false);
    let mut command = Cli::command();
    if is_atto {
        command = command.name("atto");
    }
    let matches = command.get_matches_from(argv);
    return Cli::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
}

fn main() -> ExitCode {
    // Forward help and version to extensions that own their command trees.
    let mut raw = std::env::args_os().skip(1);
    match raw.next().as_deref().and_then(OsStr::to_str) {
        Some("env" | "venv") => {
            return environment(ExtensionArgs {
                args: raw.collect(),
            })
        }
        Some("develop") => {
            return develop(ExtensionArgs {
                args: raw.collect(),
            })
        }
        Some("test") => {
            return test(TestArgs {
                args: raw.collect(),
            })
        }
        Some("index") => {
            return extension(
                ExtensionArgs {
                    args: raw.collect(),
                },
                Component::Index,
                "ATTO_INDEX_CLI",
                "ATTO_INDEX_DISPATCH_ACTIVE",
            )
        }
        Some("coverage") => {
            return coverage(ExtensionArgs {
                args: raw.collect(),
            })
        }
        Some("debug") => {
            return extension(
                ExtensionArgs {
                    args: raw.collect(),
                },
                Component::Debug,
                "ATTO_DEBUG_CLI",
                "ATTO_DEBUG_DISPATCH_ACTIVE",
            );
        }
        Some("format" | "fmt") => {
            return extension(
                ExtensionArgs {
                    args: raw.collect(),
                },
                Component::Format,
                "ATTO_FORMAT_CLI",
                "ATTO_FORMAT_DISPATCH_ACTIVE",
            );
        }
        Some("analyze") => {
            return analyze(ExtensionArgs {
                args: raw.collect(),
            })
        }
        Some("profile") => {
            return profile(ExtensionArgs {
                args: raw.collect(),
            })
        }
        Some("replay") => {
            return extension(
                ExtensionArgs {
                    args: raw.collect(),
                },
                Component::Replay,
                "ATTO_REPLAY_CLI",
                "ATTO_REPLAY_DISPATCH_ACTIVE",
            );
        }
        Some("debugger") => {
            return debugger(ExtensionArgs {
                args: raw.collect(),
            })
        }
        Some("gen") => {
            return gen(ExtensionArgs {
                args: raw.collect(),
            })
        }
        _ => {}
    }

    return match parse_cli().command {
        Command::Check(args) => check(args),
        Command::DependencyCheck { graph, lints } => {
            if oreslang_cli::cycles::resolved(&graph, &lints) {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Command::BorrowCheck(args) => borrow_check::run(args),
        Command::Run(args) => {
            let needs_compiler = args.backend.compiler.is_none()
                && std::env::var_os("ORESLANG_COMPILER").is_none()
                && std::env::var_os("ORESLANG_COMPILER_JAR").is_none();
            dispatch_build_or_run(Component::Run, needs_compiler, || backend::run(args, None))
        }
        Command::Build(args) => {
            dispatch_build_or_run(Component::Build, args.needs_compiler(), || {
                coverage_build::run(args, None)
            })
        }
        Command::Test(args) => test(args),
        Command::Gen(args) => gen(args),
        Command::Deploy(args) => deploy(args),
        Command::Coverage(args) => coverage(args),
        Command::Index(args) => extension(
            args,
            Component::Index,
            "ATTO_INDEX_CLI",
            "ATTO_INDEX_DISPATCH_ACTIVE",
        ),
        Command::Debugger(args) => debugger(args),
        Command::Env(args) => environment(args),
        Command::Develop(args) => develop(args),
        Command::Debug(args) => extension(
            args,
            Component::Debug,
            "ATTO_DEBUG_CLI",
            "ATTO_DEBUG_DISPATCH_ACTIVE",
        ),
        Command::Format(args) => extension(
            args,
            Component::Format,
            "ATTO_FORMAT_CLI",
            "ATTO_FORMAT_DISPATCH_ACTIVE",
        ),
        Command::Analyze(args) => analyze(args),
        Command::Profile(args) => profile(args),
        Command::Replay(args) => extension(
            args,
            Component::Replay,
            "ATTO_REPLAY_CLI",
            "ATTO_REPLAY_DISPATCH_ACTIVE",
        ),
        Command::Commands(args) => command_catalog(args),
        Command::Lsp(args) => lsp(args),
        Command::Doctor(args) => doctor(args),
        Command::Toolchain(args) => toolchain(args),
        Command::Version => version(),
        Command::WorkspacePlan(args) => workspace_plan::run(args),
    };
}

// This inventory describes ownership, not release admission. The actual
// pinned catalog remains the authority for downloadable packages.
const COMMAND_ROUTES: &[(&str, &str, &str)] = &[
    ("build", "atto-build", "managed or built-in compatibility"),
    ("run", "atto-run", "managed or built-in compatibility"),
    ("index", "atto-index", "managed or local"),
    ("debug", "atto-debug", "managed or local"),
    ("debugger", "atto-debugger", "managed or local"),
    ("env", "atto-env", "local; venv alias"),
    ("develop", "atto-env", "local; forwards develop"),
    (
        "test",
        "atto-test",
        "managed or local; legacy oreslang-test fallback",
    ),
    ("gen", "atto-gen", "managed or local"),
    ("coverage", "atto-coverage", "managed or local"),
    ("format", "atto-format", "managed or local; fmt alias"),
    ("replay", "atto-replay", "managed or local"),
    (
        "analyze",
        "ores-analyze",
        "local; analyzer preview, issue #10",
    ),
    (
        "profile",
        "atto-profiler",
        "local; profiler preview, no CLI target yet",
    ),
    (
        "deploy",
        "atto-deploy",
        "local; plan uses the atto-topology planning adapter",
    ),
    ("check", "atto", "built-in"),
    ("borrow-check", "atto", "built-in orchestration"),
    ("dependency-check", "atto", "built-in diagnostics"),
    ("lsp", "atto", "built-in"),
    ("doctor", "atto", "built-in"),
    ("toolchain", "atto", "built-in list/install/import"),
    ("commands", "atto", "built-in inventory"),
    ("version", "atto", "built-in"),
    ("workspace-plan", "atto", "built-in unverified preview"),
    ("help", "atto", "built-in"),
];

fn command_catalog(args: CommandCatalogArgs) -> ExitCode {
    if args.json {
        let routes: Vec<_> = COMMAND_ROUTES
            .iter()
            .map(|&(command, executable, route)| {
                serde_json::json!({
                    "command": command,
                    "executable": executable,
                    "route": route,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({
                "schema": "atto.command-routes.v1",
                "evidence": "launcher inventory only; not release admission",
                "routes": routes,
            })
        );
    } else {
        for (command, binary, route) in COMMAND_ROUTES {
            println!("atto {command}\t{binary}\t{route}");
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod command_catalog_tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn catalog_covers_the_rust_parser_and_component_names() {
        let parser = Cli::command();
        let mut names: Vec<_> = parser.get_subcommands().map(|s| s.get_name()).collect();
        if !names.contains(&"help") {
            names.push("help");
        }
        names.sort_unstable();
        let mut catalog: Vec<_> = COMMAND_ROUTES.iter().map(|row| row.0).collect();
        catalog.sort_unstable();
        assert_eq!(names, catalog);
        for (command, binary, _) in COMMAND_ROUTES {
            if let Some(component) = Component::value_variants()
                .iter()
                .find(|c| c.name() == *command)
            {
                assert_eq!(
                    component.binary(),
                    format!("{binary}{}", std::env::consts::EXE_SUFFIX)
                );
            }
        }
    }
}

fn toolchain(args: ToolchainArgs) -> ExitCode {
    let result = components::Catalog::embedded().and_then(|catalog| {
        let catalog = catalog.ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "this launcher was built without a managed component catalog",
            )
        })?;
        match args.action {
            ToolchainAction::List => {
                for (component, version) in catalog.versions() {
                    println!("{} {version}", component.name());
                }
                Ok(())
            }
            ToolchainAction::Install { components } => catalog.preinstall(&components),
            ToolchainAction::Verify { components } => catalog.verify(&components),
            ToolchainAction::Import { component, archive } => catalog.import(component, &archive),
        }
    });
    if let Err(error) = result {
        eprintln!("atto toolchain: {error}");
        return ExitCode::from(2);
    }
    return ExitCode::SUCCESS;
}

fn dispatch_build_or_run(
    component: Component,
    needs_compiler: bool,
    built_in: impl FnOnce() -> ExitCode,
) -> ExitCode {
    let args = std::env::args_os().skip(2).collect::<Vec<_>>();
    if let Some(status) = managed(component, &args, needs_compiler, |child| {
        child.env_remove(components::COMPILER_ENV);
    }) {
        return status;
    }
    return built_in();
}

fn managed(
    component: Component,
    args: &[OsString],
    needs_compiler: bool,
    prepare: impl FnOnce(&mut std::process::Command),
) -> Option<ExitCode> {
    let resolved = components::Catalog::embedded().and_then(|catalog| match catalog {
        Some(catalog) => catalog.resolve(component, needs_compiler),
        None => Ok(None),
    });
    let tool = component.name();
    let resolved = match resolved {
        Ok(Some(resolved)) => resolved,
        Ok(None) => return None,
        Err(error) => {
            eprintln!("atto {tool}: cannot install component: {error}");
            return Some(ExitCode::from(2));
        }
    };
    let mut child = std::process::Command::new(resolved.executable);
    child.args(args);
    prepare(&mut child);
    if let Some(compiler) = resolved.compiler {
        let variable = if component == Component::Index {
            "ATTOC"
        } else {
            components::COMPILER_ENV
        };
        child.env(variable, compiler);
    }
    return Some(match child.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status.code().unwrap_or(2).clamp(1, u8::MAX as i32) as u8),
        Err(error) => {
            eprintln!("atto {tool}: cannot launch component: {error}");
            ExitCode::from(2)
        }
    });
}

fn check(args: CheckArgs) -> ExitCode {
    if !oreslang_cli::cycles::preflight(
        &args.files,
        &args.lints,
        args.permissions.restricts_source_scan(),
    ) {
        return ExitCode::from(1);
    }
    if args.diagnostic_profile == Some(DiagnosticProfile::PortableJsonlV1) {
        return portable_check_profile(args);
    }
    let client = CompilerClient::new(profiled_permissioned_compiler_command(
        &args.backend,
        &args.permissions,
        &args.profile,
    ));
    let mut diagnostics = Vec::new();
    let mut failed = false;
    let mut no_verdict = false;

    for file in &args.files {
        match client.check_file(file) {
            Ok(result) => {
                let has_error = result.diagnostics.iter().any(|item| {
                    item.severity == DiagnosticSeverity::Error
                        && item.code.as_deref() != Some(BACKEND_NO_VERDICT)
                });
                failed |= !result.success || has_error;
                let abnormal = !result.success && result.exit_code != Some(1);
                if abnormal || (!result.success && !has_error) {
                    no_verdict = true;
                    if !result
                        .diagnostics
                        .iter()
                        .any(|item| item.code.as_deref() == Some(BACKEND_NO_VERDICT))
                    {
                        let mut diagnostic = Diagnostic::error(
                            file.clone(),
                            1,
                            1,
                            format!(
                                "compiler did not produce a check verdict (exit {:?})",
                                result.exit_code
                            ),
                        );
                        diagnostic.code = Some(BACKEND_NO_VERDICT.to_owned());
                        diagnostics.push(diagnostic);
                    }
                }
                diagnostics.extend(result.diagnostics);
            }
            Err(error) => {
                no_verdict = true;
                let mut diagnostic = Diagnostic::error(file.clone(), 1, 1, error.to_string());
                diagnostic.code = Some(BACKEND_NO_VERDICT.to_owned());
                diagnostics.push(diagnostic);
            }
        }
    }

    emit(&diagnostics, args.format);

    if no_verdict {
        ExitCode::from(2)
    } else if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn test(args: TestArgs) -> ExitCode {
    // One test engine, not a second CLI parser. Canonical override wins;
    // legacy override remains accepted. Never fall back from a broken explicit
    // path: doing so could silently execute a different test implementation.
    let configured =
        std::env::var_os("ATTO_TEST_CLI").or_else(|| std::env::var_os("ORESLANG_TEST_CLI"));
    if configured.is_none() {
        if let Some(status) = managed(Component::Test, &args.args, false, set_test_runner) {
            return status;
        }
    }
    let executables = configured.clone().map_or_else(
        || vec![OsString::from("atto-test"), OsString::from("oreslang-test")],
        |path| vec![path],
    );
    for executable in executables {
        let mut command = std::process::Command::new(&executable);
        command.args(&args.args);
        set_test_runner(&mut command);
        match command.status() {
            Ok(status) if status.success() => return ExitCode::SUCCESS,
            Ok(status) => {
                // A runner killed by a signal (OOM killer, CI cancellation)
                // produced no verdict. Exit 1 means "finding observed", so
                // report it as inconclusive (2), matching atto-test's own
                // exit conventions, rather than as a test failure.
                return ExitCode::from(status.code().unwrap_or(2).clamp(1, u8::MAX as i32) as u8);
            }
            Err(error) if configured.is_none() && error.kind() == std::io::ErrorKind::NotFound => {
                continue;
            }
            Err(error) => {
                eprintln!(
                    "atto test: failed to start AttoLang test executable {:?}: {error}; install atto-test or set ATTO_TEST_CLI (legacy: ORESLANG_TEST_CLI)",
                    executable
                );
                return ExitCode::from(2);
            }
        }
    }
    eprintln!("atto test: no atto-test or oreslang-test executable found on PATH; install atto-test or set ATTO_TEST_CLI");
    ExitCode::from(2)
}

fn set_test_runner(child: &mut std::process::Command) {
    if std::env::var_os("ORESLANG_TEST_RUNNER").is_none() {
        if let Ok(current) = std::env::current_exe() {
            child.env("ORESLANG_TEST_RUNNER", current);
        }
    }
}

fn deploy(args: DeployArgs) -> ExitCode {
    let (verb, forwarded) = match args.command {
        DeployCommand::Plan(plan) => match plan.input {
            Some(input) => return deploy_plan(plan.live, input),
            None => {
                let options = [
                    ("--from", plan.from),
                    ("--source", plan.source),
                    ("--compiler", plan.compiler),
                ];
                let given = options
                    .into_iter()
                    .filter_map(|(name, value)| Some([name.into(), value?]));
                (
                    "plan",
                    ExtensionArgs {
                        args: given.flatten().collect(),
                    },
                )
            }
        },
        DeployCommand::Release(forwarded) => ("release", forwarded),
        DeployCommand::Build(forwarded) => ("build", forwarded),
        DeployCommand::Inspect(forwarded) => ("inspect", forwarded),
        DeployCommand::Stage(forwarded) => ("stage", forwarded),
        DeployCommand::Traffic(forwarded) => ("traffic", forwarded),
        DeployCommand::Canary(forwarded) => ("canary", forwarded),
        DeployCommand::Rollback(forwarded) => ("rollback", forwarded),
        DeployCommand::Promote(forwarded) => ("promote", forwarded),
        DeployCommand::Abort(forwarded) => ("abort", forwarded),
        DeployCommand::Receipt(forwarded) => ("receipt", forwarded),
        DeployCommand::Changed(forwarded) => ("changed", forwarded),
        DeployCommand::Compare(forwarded) => ("compare", forwarded),
        DeployCommand::Keygen(forwarded) => ("keygen", forwarded),
        DeployCommand::Sign(forwarded) => ("sign", forwarded),
    };
    // atto-deploy owns the options and the exit statuses: 3 means the change
    // may have run, so the status must reach the caller unchanged.
    let mut arguments = vec![OsString::from(verb)];
    arguments.extend(forwarded.args);
    local_extension(
        arguments,
        &format!("deploy {verb}"),
        "deploy",
        &format!("atto-deploy{}", std::env::consts::EXE_SUFFIX),
        "ATTO_DEPLOY_CLI",
        "ATTO_DEPLOY_DISPATCH_ACTIVE",
    )
}

fn deploy_plan(live: bool, input: PathBuf) -> ExitCode {
    let action = if live {
        "upgrade-plan-live"
    } else {
        "upgrade-plan"
    };
    local_extension(
        vec![OsString::from(action), input.into_os_string()],
        "deploy plan",
        "topology",
        &format!("atto-topology{}", std::env::consts::EXE_SUFFIX),
        "ATTO_TOPOLOGY_CLI",
        "ATTO_TOPOLOGY_DISPATCH_ACTIVE",
    )
}

fn gen(args: ExtensionArgs) -> ExitCode {
    extension(
        args,
        Component::Gen,
        "ATTO_GEN_CLI",
        "ATTO_GEN_DISPATCH_ACTIVE",
    )
}

fn environment(args: ExtensionArgs) -> ExitCode {
    local_extension(
        args.args,
        "env",
        "env",
        &format!("atto-env{}", std::env::consts::EXE_SUFFIX),
        "ATTO_ENV_CLI",
        "ATTO_ENV_DISPATCH_ACTIVE",
    )
}

fn develop(mut args: ExtensionArgs) -> ExitCode {
    args.args.insert(0, OsString::from("develop"));
    environment(args)
}

fn debugger(args: ExtensionArgs) -> ExitCode {
    extension(
        args,
        Component::Debugger,
        "ATTO_DEBUGGER_CLI",
        "ATTO_DEBUGGER_DISPATCH_ACTIVE",
    )
}

fn coverage(args: ExtensionArgs) -> ExitCode {
    extension(
        args,
        Component::Coverage,
        "ATTO_COVERAGE_CLI",
        "ATTO_COVERAGE_DISPATCH_ACTIVE",
    )
}

fn extension(
    args: ExtensionArgs,
    component: Component,
    override_env: &str,
    active_env: &str,
) -> ExitCode {
    // Separate executable, not a shell or sourced project script. Keep its
    // command parser authoritative and preserve stdio (including MCP).
    let tool = component.name();
    if std::env::var_os(active_env).is_some() {
        eprintln!("atto {tool}: recursive extension dispatch refused");
        return ExitCode::from(2);
    }
    let configured = std::env::var_os(override_env);
    if configured.is_none() {
        let needs_compiler = component == Component::Index
            && std::env::var_os("ATTOC").is_none()
            && index_needs_compiler(&args.args);
        if let Some(status) = managed(component, &args.args, needs_compiler, |child| {
            child.env(active_env, "1");
        }) {
            return status;
        }
    }
    local_extension(
        args.args,
        tool,
        tool,
        &component.binary(),
        override_env,
        active_env,
    )
}

fn local_extension(
    args: Vec<OsString>,
    command_name: &str,
    tool: &str,
    binary: &str,
    override_env: &str,
    active_env: &str,
) -> ExitCode {
    // Separate executable, not a shell or sourced project script. Keep its
    // command parser authoritative and preserve stdio (including MCP).
    if std::env::var_os(active_env).is_some() {
        eprintln!("atto {command_name}: recursive extension dispatch refused");
        return ExitCode::from(2);
    }
    let configured = std::env::var_os(override_env);
    let mut candidates = Vec::<OsString>::new();
    if let Some(path) = configured.as_ref() {
        if path.is_empty() {
            eprintln!("atto {command_name}: {override_env} must not be empty");
            return ExitCode::from(2);
        }
        candidates.push(path.clone());
    } else {
        let name = binary.to_owned();
        if let Ok(current) = std::env::current_exe() {
            if let Some(dir) = current.parent() {
                candidates.push(dir.join(&name).into_os_string());
            }
        }
        candidates.push(name.into());
    }
    for executable in candidates {
        let mut command = std::process::Command::new(&executable);
        command.args(&args).env(active_env, "1");
        match command.status() {
            Ok(status) if status.success() => return ExitCode::SUCCESS,
            Ok(status) => {
                return ExitCode::from(status.code().unwrap_or(2).clamp(1, u8::MAX as i32) as u8);
            }
            Err(error) if configured.is_none() && error.kind() == std::io::ErrorKind::NotFound => {
                continue
            }
            Err(error) => {
                eprintln!("atto {command_name}: cannot launch {tool} extension: {error}");
                return ExitCode::from(2);
            }
        }
    }
    eprintln!("atto {command_name}: {tool} extension not installed; install the matching toolchain component or set {override_env}");
    ExitCode::from(2)
}

/// Local-only preview route for the static analyzer (issue #10). No managed
/// component catalog entry yet; the `ores-analyze` binary must be installed
/// next to the launcher or on PATH, or selected via `ATTO_ANALYZE_CLI`.
fn analyze(args: ExtensionArgs) -> ExitCode {
    local_extension(
        args.args,
        "analyze",
        "ores-analyze",
        &format!("ores-analyze{}", std::env::consts::EXE_SUFFIX),
        "ATTO_ANALYZE_CLI",
        "ATTO_ANALYZE_DISPATCH_ACTIVE",
    )
}

/// Local-only preview route for the profiler. No managed component catalog
/// entry yet; the `atto-profiler` binary must be installed next to the
/// launcher or on PATH, or selected via `ATTO_PROFILER_CLI`.
fn profile(args: ExtensionArgs) -> ExitCode {
    local_extension(
        args.args,
        "profile",
        "atto-profiler",
        &format!("atto-profiler{}", std::env::consts::EXE_SUFFIX),
        "ATTO_PROFILER_CLI",
        "ATTO_PROFILER_DISPATCH_ACTIVE",
    )
}

fn index_needs_compiler(args: &[OsString]) -> bool {
    let subcommand = args.first().and_then(|arg| arg.to_str());
    let has = |flag: &str| args.iter().skip(1).any(|arg| arg == flag);
    if has("--attoc") {
        return false;
    }
    return match subcommand {
        Some("update") => true,
        Some("pr") => {
            let git_flags = args
                .get(1)
                .and_then(|arg| arg.to_str())
                .is_some_and(|arg| arg.starts_with("--"));
            git_flags && (has("--pr") || (has("--base") && has("--head")))
        }
        Some("serve") => has("--mcp") && (has("--auto-refresh") || has("--allow-pr")),
        _ => false,
    };
}

fn lsp(args: LspArgs) -> ExitCode {
    if !args.stdio {
        eprintln!("oreslang lsp currently requires --stdio");
        return ExitCode::from(2);
    }

    let command = permissioned_compiler_command(&args.backend, &args.permissions);
    match oreslang_lsp::run_stdio(command) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code.clamp(0, u8::MAX as i32) as u8),
        Err(error) => {
            eprintln!("oreslang lsp: {error}");
            ExitCode::FAILURE
        }
    }
}

fn version() -> ExitCode {
    println!("oreslang {}", env!("CARGO_PKG_VERSION"));
    ExitCode::SUCCESS
}

fn doctor(args: DoctorArgs) -> ExitCode {
    if args.inventory || args.json || !args.require.is_empty() {
        return doctor_inventory::run(args.json, &args.require);
    }
    let command = compiler_command(&args.backend);
    println!("oreslang {}", env!("CARGO_PKG_VERSION"));
    println!("diagnostic protocol: v{DIAGNOSTIC_PROTOCOL_VERSION}");
    println!("compiler backend: {}", command.display());
    println!("public editor command: atto check <file.atto> (legacy: oreslang check <file.ores>)");
    println!("runtime command: atto run <file.atto> (legacy: oreslang run <file.ores>)");
    println!("deep borrow diagnostic: atto borrow-check <file.atto>");
    println!(
        "deep borrow status: experimental; requires external exporter and canonical Rust checker"
    );
    println!("language server: atto lsp --stdio (legacy: oreslang lsp --stdio)");
    println!("permissions: Deno-style --allow-*/--deny-*; runtime enforcement is always active");
    println!("build profiles: --release | --strict-aot | --hard-rt; --freestanding is orthogonal");
    println!("runtime reflection: forbidden by the build-profile v1 contract");
    ExitCode::SUCCESS
}

fn emit(diagnostics: &[Diagnostic], format: OutputFormat) {
    match format {
        OutputFormat::Human => {
            for item in diagnostics {
                let start = &item.range.start;
                match &item.code {
                    Some(code) => println!(
                        "{}:{}:{}: {}[{}]: {}",
                        item.path.display(),
                        start.line,
                        start.column,
                        item.severity,
                        code,
                        item.message
                    ),
                    None => println!(
                        "{}:{}:{}: {}: {}",
                        item.path.display(),
                        start.line,
                        start.column,
                        item.severity,
                        item.message
                    ),
                }
            }
        }
        OutputFormat::Json => {
            let report = CheckReport::new(diagnostics.to_vec());
            println!(
                "{}",
                serde_json::to_string(&report).expect("diagnostic report must serialize")
            );
        }
        OutputFormat::Jsonl => {
            for diagnostic in diagnostics {
                println!(
                    "{}",
                    serde_json::to_string(&JsonLineDiagnostic {
                        version: DIAGNOSTIC_PROTOCOL_VERSION,
                        diagnostic,
                    })
                    .expect("diagnostic must serialize")
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oreslang_cli::backend::validate_compiler_arg;

    #[test]
    fn index_selects_the_compiler_only_for_source_operations() {
        let needs = |args: &[&str]| {
            index_needs_compiler(&args.iter().map(OsString::from).collect::<Vec<_>>())
        };
        assert!(needs(&["update", "."]));
        assert!(needs(&["pr", "--base", "main", "--head", "HEAD"]));
        assert!(needs(&["pr", "--pr", "42"]));
        assert!(needs(&["serve", "--mcp", "--auto-refresh"]));
        assert!(needs(&["serve", "--mcp", "--allow-pr"]));
        assert!(!needs(&["pr", "snapshot", "snapshot.sqlite"]));
        assert!(!needs(&["pr", "candidate", "candidate.sqlite"]));
        assert!(!needs(&["pr", "--help"]));
        assert!(!needs(&["serve", "--mcp"]));
        assert!(!needs(&["update", "--attoc", "/custom/attoc"]));
    }

    #[test]
    fn permission_flags_never_take_grants_from_ambient_environment() {
        use clap::CommandFactory;

        // Examine Clap's parsed metadata rather than changing process env.
        // This is concurrency-safe when Rust tests run in parallel and
        // prevents accidental reintroduction of #[arg(env = ...)] grants.
        let cli = Cli::command();
        let mut checked = 0;
        for subcommand in cli.get_subcommands() {
            if !["check", "run", "lsp"].contains(&subcommand.get_name()) {
                continue;
            }
            for argument in subcommand.get_arguments() {
                let name = argument.get_id().to_string();
                let is_permission = name == "allow_all"
                    || name == "no_prompt"
                    || name == "permission_check"
                    || name.starts_with("allow_")
                    || name.starts_with("deny_");
                if is_permission {
                    assert!(
                        argument.get_env().is_none(),
                        "permission option {name} on {} must require explicit argv",
                        subcommand.get_name()
                    );
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 3 * 19, "all permission flags must be audited");
    }

    #[test]
    fn scheduler_policy_cannot_bypass_typed_admission_via_raw_prefix() {
        for raw in [
            "--scheduler-mode=3",
            "--scheduler-mode",
            "--scheduler-threads=8",
            "--scheduler-quantum=1",
            "--scheduler-queue-bound=1",
            "--scheduler-seed=0",
            "--scheduler-backlog=catch-up",
            "--scheduler-max-catch-up=2",
            "--clock-mode",
            "--clock-mode=virtual",
            "--time-scale",
            "--time-scale=2/1",
            "--deadline-miss",
            "--deadline-miss=panic",
        ] {
            assert!(validate_compiler_arg(raw).is_err(), "must reject {raw}");
        }
        assert!(validate_compiler_arg("--internal").is_ok());
        assert!(Cli::try_parse_from([
            "atto",
            "run",
            "--compiler-arg=--scheduler-mode=3",
            "demo.atto"
        ])
        .is_err());
    }

    #[test]
    fn explicit_compiler_override_wins() {
        let args = BackendArgs {
            compiler: Some(OsString::from("custom-compiler")),
            compiler_args: vec![OsString::from("--internal")],
        };

        let command = compiler_command(&args);
        assert_eq!(command.program, OsString::from("custom-compiler"));
        assert_eq!(command.prefix_args, vec![OsString::from("--internal")]);
    }

    #[test]
    fn test_launcher_accepts_empty_and_mode_arguments() {
        for args in [
            vec![],
            vec!["--fuzz", "--seed", "42", "--cases", "2000"],
            vec!["--race"],
            vec!["--race", "--trace", "tests/traces/ordered.jsonl"],
        ] {
            let argv = ["atto", "test"].into_iter().chain(args.iter().copied());
            let cli = Cli::try_parse_from(argv).expect("test runner arguments should parse");
            let Command::Test(parsed) = cli.command else {
                panic!("expected test command");
            };
            let expected: Vec<OsString> = args.into_iter().map(OsString::from).collect();
            assert_eq!(parsed.args, expected);
        }
    }

    #[test]
    fn bare_scope_does_not_consume_source_file() {
        let cli = Cli::try_parse_from(["oreslang", "check", "--allow-read", "demo.ores"])
            .expect("permission CLI should parse");

        let Command::Check(args) = cli.command else {
            panic!("expected check command");
        };
        assert_eq!(args.permissions.allow_read.as_deref(), Some("*"));
        assert_eq!(args.files, vec![PathBuf::from("demo.ores")]);
    }

    #[test]
    fn check_accepts_canonical_atto_source_path() {
        let cli = Cli::try_parse_from(["atto", "check", "demo.atto"])
            .expect("AttoLang source path should parse");

        let Command::Check(args) = cli.command else {
            panic!("expected check command");
        };
        assert_eq!(args.files, vec![PathBuf::from("demo.atto")]);
    }

    #[test]
    fn run_accepts_canonical_atto_source_path() {
        let cli = Cli::try_parse_from(["atto", "run", "demo.atto"])
            .expect("AttoLang source path should parse");

        let Command::Run(args) = cli.command else {
            panic!("expected run command");
        };
        assert_eq!(args.file, PathBuf::from("demo.atto"));
    }

    #[test]
    fn legacy_ores_source_paths_remain_accepted() {
        let check = Cli::try_parse_from(["oreslang", "check", "demo.ores"])
            .expect("legacy Ores source path should remain compatible");
        let Command::Check(args) = check.command else {
            panic!("expected check command");
        };
        assert_eq!(args.files, vec![PathBuf::from("demo.ores")]);

        let run = Cli::try_parse_from(["oreslang", "run", "demo.ores"])
            .expect("legacy Ores source path should remain compatible");
        let Command::Run(args) = run.command else {
            panic!("expected run command");
        };
        assert_eq!(args.file, PathBuf::from("demo.ores"));
    }

    #[test]
    fn source_extensions_are_independent_of_cli_alias() {
        for (binary, source) in [("atto", "demo.ores"), ("oreslang", "demo.atto")] {
            let check = Cli::try_parse_from([binary, "check", source])
                .expect("both source extensions must work with either CLI alias");
            let Command::Check(args) = check.command else {
                panic!("expected check command");
            };
            assert_eq!(args.files, vec![PathBuf::from(source)]);

            let run = Cli::try_parse_from([binary, "run", source])
                .expect("both source extensions must work with either CLI alias");
            let Command::Run(args) = run.command else {
                panic!("expected run command");
            };
            assert_eq!(args.file, PathBuf::from(source));
        }
    }

    #[test]
    fn canonical_atto_source_survives_bare_permission_flags() {
        let check = Cli::try_parse_from(["atto", "check", "--allow-read", "demo.atto"])
            .expect("bare permission must not consume canonical source path");
        let Command::Check(args) = check.command else {
            panic!("expected check command");
        };
        assert_eq!(args.permissions.allow_read.as_deref(), Some("*"));
        assert_eq!(args.files, vec![PathBuf::from("demo.atto")]);

        let run = Cli::try_parse_from(["atto", "run", "--allow-net", "demo.atto"])
            .expect("bare permission must not consume canonical source path");
        let Command::Run(args) = run.command else {
            panic!("expected run command");
        };
        assert_eq!(args.permissions.allow_net.as_deref(), Some("*"));
        assert_eq!(args.file, PathBuf::from("demo.atto"));
    }

    #[test]
    fn run_accepts_bare_permission_without_swallowing_source() {
        let cli = Cli::try_parse_from(["oreslang", "run", "--allow-net", "demo.ores"])
            .expect("run permission CLI should parse");

        let Command::Run(args) = cli.command else {
            panic!("expected run command");
        };
        assert_eq!(args.permissions.allow_net.as_deref(), Some("*"));
        assert_eq!(args.file, PathBuf::from("demo.ores"));
    }

    #[test]
    fn scoped_permissions_forward_to_compiler_backend() {
        let cli = Cli::try_parse_from([
            "oreslang",
            "check",
            "--permission-check=compile",
            "--allow-read=./data,/tmp/shared",
            "--deny-read=./data/secrets",
            "--allow-net=api.example.com:443",
            "demo.ores",
        ])
        .expect("permission CLI should parse");

        let Command::Check(args) = cli.command else {
            panic!("expected check command");
        };
        let forwarded = args.permissions.backend_args();
        let rendered: Vec<_> = forwarded
            .iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();

        assert!(rendered.contains(&"--permission-check=compile".to_owned()));
        assert!(rendered.contains(&"--allow-read=./data,/tmp/shared".to_owned()));
        assert!(rendered.contains(&"--deny-read=./data/secrets".to_owned()));
        assert!(rendered.contains(&"--allow-net=api.example.com:443".to_owned()));
    }
}

// Explicit profile selection only. It does not change normal permissioned
// check, run, LSP or managed compiler dispatch and never retries legacy mode.
fn portable_check_profile(args: CheckArgs) -> ExitCode {
    let mut diagnostics = Vec::new();
    let mut verdict = 0u8;
    let permitted = args.profile.backend_args().is_empty()
        && args.permissions.backend_args() == [OsString::from("--permission-check=runtime")]
        && args.backend.compiler_args.is_empty()
        && args
            .backend
            .compiler
            .as_ref()
            .is_some_and(|p| std::path::Path::new(p).is_absolute());
    if !permitted {
        for file in args.files {
            diagnostics.push(portable_check::no_verdict(file,
                "portable-jsonl-v1 requires an explicit absolute compiler executable, no prefix arguments, and the default runtime-only check policy with no additional permissions or build profile"));
        }
        emit(&diagnostics, args.format);
        return ExitCode::from(2);
    }
    let compiler = compiler_command(&args.backend);
    for file in args.files {
        let (code, diagnostic) = portable_check::check(&compiler.program, &file);
        verdict = verdict.max(code);
        if let Some(item) = diagnostic {
            diagnostics.push(item);
        }
    }
    emit(&diagnostics, args.format);
    ExitCode::from(verdict)
}
