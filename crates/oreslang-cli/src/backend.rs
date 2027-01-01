use clap::{Args, ValueEnum};
use oreslang_compiler_client::{CompilerCommand, DiagnosticsProtocol};
use std::{ffi::OsString, path::PathBuf, process::ExitCode};

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum PermissionCheck {
    /// Compile/type-check normally and enforce external I/O permissions when an operation executes.
    Runtime,
    /// Reject statically identifiable external-I/O calls whose coarse permission is absent.
    Compile,
}

impl PermissionCheck {
    fn backend_value(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::Compile => "compile",
        }
    }
}

/// Backend-neutral build-profile selectors.
///
/// These are first-class options so raw --compiler-arg cannot silently weaken
/// AOT/realtime policy. Backends must fail closed when a requested profile is
/// not yet provable.
#[derive(Clone, Debug, Default, Args)]
pub struct BuildProfileArgs {
    /// Release build: semantic tree shaking plus runtime/metadata pruning.
    #[arg(long, conflicts_with_all = ["strict_aot", "hard_rt"])]
    release: bool,

    /// Closed-world full AOT: release + no JIT, runtime reflection, or unresolved dynamic code.
    #[arg(long, conflicts_with_all = ["release", "hard_rt"])]
    strict_aot: bool,

    /// Hard-real-time admission: strict AOT + no GC/unbounded allocation/waits and WCET evidence.
    #[arg(long, conflicts_with_all = ["release", "strict_aot"])]
    hard_rt: bool,

    /// Forbid hosted stdlib roots and implicit OS/libc providers.
    #[arg(long)]
    freestanding: bool,
}

impl BuildProfileArgs {
    pub fn backend_args(&self) -> Vec<OsString> {
        let mut args = Vec::new();
        if self.release {
            args.push(OsString::from("--release"));
        } else if self.strict_aot {
            args.push(OsString::from("--strict-aot"));
        } else if self.hard_rt {
            args.push(OsString::from("--hard-rt"));
        }
        if self.freestanding {
            args.push(OsString::from("--freestanding"));
        }
        args
    }
}

/// Deno-style scoped permissions forwarded to the Oreslang compiler/runtime.
///
/// Scope-taking flags require '=' so a bare permission flag can mean "all"
/// without consuming the following Oreslang source path.
#[derive(Clone, Debug, Args)]
pub struct PermissionArgs {
    /// Choose runtime-only or compile-time-plus-runtime permission admission.
    #[arg(
        long,
        value_enum,
        default_value_t = PermissionCheck::Runtime
    )]
    permission_check: PermissionCheck,

    /// Allow every Ores-owned privileged I/O category.
    #[arg(long)]
    allow_all: bool,

    /// Allow filesystem reads; bare means all, =PATHS narrows to comma-separated roots.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "PATHS"
    )]
    pub allow_read: Option<String>,

    /// Deny filesystem reads; explicit denies override allows.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "PATHS"
    )]
    deny_read: Option<String>,

    /// Allow filesystem writes.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "PATHS"
    )]
    allow_write: Option<String>,

    /// Deny filesystem writes.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "PATHS"
    )]
    deny_write: Option<String>,

    /// Allow network endpoints; bare means all, =HOST[:PORT],... narrows the scope.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "HOSTS"
    )]
    pub allow_net: Option<String>,

    /// Deny network endpoints.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "HOSTS"
    )]
    deny_net: Option<String>,

    /// Allow environment-variable names.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "NAMES"
    )]
    allow_env: Option<String>,

    /// Deny environment-variable names.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "NAMES"
    )]
    deny_env: Option<String>,

    /// Allow child-process commands.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "COMMANDS"
    )]
    allow_run: Option<String>,

    /// Deny child-process commands.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "COMMANDS"
    )]
    deny_run: Option<String>,

    /// Allow system/process information keys.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "KEYS"
    )]
    allow_sys: Option<String>,

    /// Deny system/process information keys.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "KEYS"
    )]
    deny_sys: Option<String>,

    /// Allow native FFI library roots.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "PATHS"
    )]
    allow_ffi: Option<String>,

    /// Deny native FFI library roots.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "PATHS"
    )]
    deny_ffi: Option<String>,

    /// Allow runtime/hot-code import roots.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "PATHS"
    )]
    allow_import: Option<String>,

    /// Deny runtime/hot-code import roots.
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "*",
        require_equals = true,
        value_name = "PATHS"
    )]
    deny_import: Option<String>,

    /// State explicitly that permission failures must never prompt.
    #[arg(long)]
    no_prompt: bool,
}

impl PermissionArgs {
    pub fn restricts_source_scan(&self) -> bool {
        self.allow_read.is_some()
            || self.deny_read.is_some()
            || self.allow_import.is_some()
            || self.deny_import.is_some()
            || matches!(self.permission_check, PermissionCheck::Compile)
    }

    pub fn backend_args(&self) -> Vec<OsString> {
        let mut args = vec![OsString::from(format!(
            "--permission-check={}",
            self.permission_check.backend_value()
        ))];

        if self.allow_all {
            args.push(OsString::from("--allow-all"));
        }
        push_scope(&mut args, "allow-read", self.allow_read.as_deref());
        push_scope(&mut args, "deny-read", self.deny_read.as_deref());
        push_scope(&mut args, "allow-write", self.allow_write.as_deref());
        push_scope(&mut args, "deny-write", self.deny_write.as_deref());
        push_scope(&mut args, "allow-net", self.allow_net.as_deref());
        push_scope(&mut args, "deny-net", self.deny_net.as_deref());
        push_scope(&mut args, "allow-env", self.allow_env.as_deref());
        push_scope(&mut args, "deny-env", self.deny_env.as_deref());
        push_scope(&mut args, "allow-run", self.allow_run.as_deref());
        push_scope(&mut args, "deny-run", self.deny_run.as_deref());
        push_scope(&mut args, "allow-sys", self.allow_sys.as_deref());
        push_scope(&mut args, "deny-sys", self.deny_sys.as_deref());
        push_scope(&mut args, "allow-ffi", self.allow_ffi.as_deref());
        push_scope(&mut args, "deny-ffi", self.deny_ffi.as_deref());
        push_scope(&mut args, "allow-import", self.allow_import.as_deref());
        push_scope(&mut args, "deny-import", self.deny_import.as_deref());

        if self.no_prompt {
            args.push(OsString::from("--no-prompt"));
        }
        args
    }
}

fn push_scope(args: &mut Vec<OsString>, flag: &str, value: Option<&str>) {
    let Some(value) = value else { return };
    if value == "*" {
        args.push(OsString::from(format!("--{flag}")));
    } else {
        args.push(OsString::from(format!("--{flag}={value}")));
    }
}

#[derive(Debug, Args)]
pub struct BackendArgs {
    /// Override the internal compiler backend executable.
    #[arg(long, value_name = "PROGRAM")]
    pub compiler: Option<OsString>,

    /// Prefix argument passed to the internal compiler backend before --check.
    #[arg(
        long = "compiler-arg",
        value_name = "ARG",
        action = clap::ArgAction::Append,
        value_parser = validate_compiler_arg
    )]
    pub compiler_args: Vec<OsString>,
}

/// Never let raw backend arguments become an alternate permission-grant
/// channel. All host I/O authority must come from PermissionArgs. This is an
/// argument provenance guard, not a sandbox for arbitrary backend executables.
pub fn validate_compiler_arg(raw: &str) -> Result<OsString, String> {
    let forbidden = raw == "--"
        || raw.starts_with('@')
        || raw == "--allow"
        || raw.starts_with("--allow-")
        || raw.starts_with("--allow=")
        || raw == "--deny"
        || raw.starts_with("--deny-")
        || raw.starts_with("--deny=")
        || raw == "--permission-check"
        || raw.starts_with("--permission-check=")
        || raw == "--no-prompt"
        || raw.starts_with("--no-prompt=")
        || raw == "--release"
        || raw.starts_with("--release=")
        || raw == "--strict-aot"
        || raw.starts_with("--strict-aot=")
        || raw == "--hard-rt"
        || raw.starts_with("--hard-rt=")
        || raw == "--freestanding"
        || raw.starts_with("--freestanding=")
        || raw.starts_with("--ores-");
    if forbidden {
        return Err("permission, isolate, and build-profile policy flags must use first-class CLI options, not --compiler-arg".into());
    }
    // Scheduler policy must not bypass typed admission via raw backend
    // prefix arguments while the flags-2-env migration is pending.
    let scheduler_policy = raw.starts_with("--scheduler-")
        || raw == "--clock-mode"
        || raw.starts_with("--clock-mode=")
        || raw == "--time-scale"
        || raw.starts_with("--time-scale=")
        || raw == "--deadline-miss"
        || raw.starts_with("--deadline-miss=");
    if scheduler_policy {
        return Err(
            "scheduler policy flags must use first-class CLI options, not --compiler-arg".into(),
        );
    }
    Ok(OsString::from(raw))
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[command(flatten)]
    pub lints: crate::cycles::Options,
    /// AttoLang source file to execute (.atto canonical; .ores remains compatible).
    #[arg(required = true, value_name = "FILE")]
    pub file: PathBuf,

    #[command(flatten)]
    pub permissions: PermissionArgs,

    #[command(flatten)]
    profile: BuildProfileArgs,

    #[command(flatten)]
    pub backend: BackendArgs,
}

pub fn compiler_command(args: &BackendArgs) -> CompilerCommand {
    let mut command = args
        .compiler
        .clone()
        .map(CompilerCommand::from_program)
        .unwrap_or_else(CompilerCommand::discover);

    if !args.compiler_args.is_empty() {
        command = command.with_prefix_args(args.compiler_args.clone());
    }
    command
}

pub fn permissioned_compiler_command(
    backend: &BackendArgs,
    permissions: &PermissionArgs,
) -> CompilerCommand {
    compiler_command(backend).with_prefix_args(permissions.backend_args())
}

/// Command for diagnostics-only uses (`check`, `lsp`).
///
/// The structured `--diagnostics-v2` transport is exactly
/// `MODE FILE UNIT GIT_SHA`: it carries no permission or build-profile flags.
/// Default permissions (runtime check, no scopes) are irrelevant to a
/// compile-only report and are omitted. Any explicit permission or profile
/// setting would change the verdict, so it fails closed instead of being
/// silently dropped.
pub fn diagnostics_compiler_command(
    backend: &BackendArgs,
    permissions: &PermissionArgs,
    profile: &BuildProfileArgs,
) -> CompilerCommand {
    let base = compiler_command(backend);
    if base.protocol == DiagnosticsProtocol::LegacyText {
        return base
            .with_prefix_args(profile.backend_args())
            .with_prefix_args(permissions.backend_args());
    }
    let default_permissions = permissions.backend_args()
        == [OsString::from("--permission-check=runtime")];
    if !matches!(base.protocol, DiagnosticsProtocol::StructuredV2 { .. })
        || (default_permissions && profile.backend_args().is_empty())
    {
        return base;
    }
    base.with_protocol(DiagnosticsProtocol::Misconfigured {
        reason: "diagnostics-v2 does not carry permission or build-profile flags; \
                 remove them or unset ATTO_COMPILER_DIAGNOSTICS"
            .to_owned(),
    })
}

pub fn profiled_permissioned_compiler_command(
    backend: &BackendArgs,
    permissions: &PermissionArgs,
    profile: &BuildProfileArgs,
) -> CompilerCommand {
    compiler_command(backend)
        .with_prefix_args(profile.backend_args())
        .with_prefix_args(permissions.backend_args())
}

pub fn run(args: RunArgs, pinned_compiler: Option<OsString>) -> ExitCode {
    if !crate::cycles::preflight(
        std::slice::from_ref(&args.file),
        &args.lints,
        args.permissions.restricts_source_scan(),
    ) {
        return ExitCode::from(1);
    }
    let mut backend = args.backend;
    backend.compiler = backend.compiler.or(pinned_compiler);
    let command =
        profiled_permissioned_compiler_command(&backend, &args.permissions, &args.profile);
    let status = std::process::Command::new(&command.program)
        .args(&command.prefix_args)
        .arg(&args.file)
        .status();

    match status {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(1, u8::MAX as i32) as u8),
        Err(error) => {
            eprintln!(
                "oreslang run: failed to start compiler/runtime backend '{}': {error}",
                command.display()
            );
            ExitCode::FAILURE
        }
    }
}
