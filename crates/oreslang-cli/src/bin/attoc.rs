//! Public compiler planning entry point. Never executes a compiler in v1 preview.
use clap::{Parser, Subcommand, ValueEnum};
use oreslang_compiler_client::resolver::{
    resolve, Candidate, Gc, Profile, Request, ResolveError, Scope, Target,
};
use oreslang_compiler_client::route_binding::{bind_preview, BindingError};
use serde::Deserialize;
use serde_json::json;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const MAX_REGISTRY_BYTES: u64 = 1024 * 1024;
const MAX_CANDIDATES: usize = 1024;
const BACKENDS: [&str; 11] = [
    "java",
    "llvm",
    "forge",
    "rust",
    "cranelift",
    "js",
    "wasm",
    "net",
    "hdl",
    "realtime",
    "atto",
];

#[derive(Parser)]
#[command(
    name = "attoc",
    version,
    about = "Atto compiler planning preview; compilation disabled"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Preview selection from explicitly untrusted capability claims; never compile.
    Plan {
        #[arg(long)]
        preview_registry: PathBuf,
        /// Optional source pathname for non-executing argument planning.
        #[arg(long, requires = "staging_output")]
        source: Option<PathBuf>,
        /// Hypothetical private staging pathname; no file is created.
        #[arg(long, requires = "source")]
        staging_output: Option<PathBuf>,
        #[arg(long)]
        target: String,
        #[arg(long)]
        arch: String,
        #[arg(long)]
        abi: String,
        #[arg(long)]
        emit: String,
        #[arg(long, default_value = "auto")]
        backend: String,
        #[arg(long)]
        pin: Option<String>,
        #[arg(long, value_enum)]
        profile: BuildProfile,
        #[arg(long, value_enum)]
        scope: GuaranteeScope,
        #[arg(long, value_enum)]
        gc: GcPolicy,
    },
    /// List recognized backend identifiers, not installed or qualified backends.
    ListBackends,
}

#[derive(Clone, Copy, ValueEnum)]
enum BuildProfile {
    Dev,
    Release,
    StrictAot,
    HardRt,
}

#[derive(Clone, Copy, ValueEnum)]
enum GuaranteeScope {
    Guest,
    Host,
}

#[derive(Clone, Copy, ValueEnum)]
enum GcPolicy {
    Allowed,
    None,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewRegistry {
    schema_version: u32,
    candidates: Vec<PreviewCandidate>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewCandidate {
    backend: String,
    target: String,
    arch: String,
    abi: String,
    emit: String,
    digest: String,
    rank: u32,
    installed_claim: bool,
    evidence_claim: bool,
    release: bool,
    guest_aot: bool,
    host_aot: bool,
    guest_zero_gc: bool,
    host_zero_gc: bool,
    hard_rt: bool,
}

impl PreviewCandidate {
    fn bounded(&self) -> bool {
        BACKENDS.contains(&self.backend.as_str())
            && [&self.target, &self.arch, &self.abi, &self.emit]
                .into_iter()
                .all(|s| s.len() <= 128)
    }

    fn hypothetical(&self) -> Candidate<'_> {
        // These claims are intentionally not authenticated. Only the non-executing
        // preview uses them; no execution API or trusted receipt is produced here.
        Candidate {
            target: Target {
                platform: &self.target,
                arch: &self.arch,
                abi: &self.abi,
                emit: &self.emit,
            },
            backend: &self.backend,
            digest: &self.digest,
            rank: self.rank,
            installed: self.installed_claim,
            verified: self.evidence_claim,
            release: self.release,
            guest_aot: self.guest_aot,
            host_aot: self.host_aot,
            guest_zero_gc: self.guest_zero_gc,
            host_zero_gc: self.host_zero_gc,
            hard_rt: self.hard_rt,
        }
    }
}

fn read_registry(path: &Path) -> Result<PreviewRegistry, &'static str> {
    let meta = std::fs::symlink_metadata(path).map_err(|_| "registry-unreadable")?;
    if !meta.is_file() || meta.len() > MAX_REGISTRY_BYTES {
        return Err("registry-not-bounded-regular-file");
    }
    let file = File::open(path).map_err(|_| "registry-unreadable")?;
    let meta = file.metadata().map_err(|_| "registry-unreadable")?;
    if !meta.is_file() || meta.len() > MAX_REGISTRY_BYTES {
        return Err("registry-not-bounded-regular-file");
    }
    let mut bytes = Vec::new();
    file.take(MAX_REGISTRY_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "registry-unreadable")?;
    if bytes.len() as u64 > MAX_REGISTRY_BYTES {
        return Err("registry-not-bounded-regular-file");
    }
    let registry: PreviewRegistry =
        serde_json::from_slice(&bytes).map_err(|_| "invalid-registry-json")?;
    if registry.schema_version != 1 {
        return Err("unsupported-registry-version");
    }
    if registry.candidates.len() > MAX_CANDIDATES
        || registry.candidates.iter().any(|c| !c.bounded())
    {
        return Err("invalid-registry");
    }
    Ok(registry)
}

fn error_code(error: ResolveError) -> &'static str {
    match error {
        ResolveError::InvalidRequest => "invalid-request",
        ResolveError::InvalidRegistry => "invalid-registry",
        ResolveError::AmbiguousRegistry => "ambiguous-registry",
        ResolveError::NoQualifiedBackend => "no-matching-preview-candidate",
    }
}

fn run(command: Command) -> Result<serde_json::Value, &'static str> {
    match command {
        Command::ListBackends => Ok(json!({
            "schema_version": 1,
            "status": "IDENTIFIERS_ONLY",
            "backends": BACKENDS,
            "execution_authorized": false,
        })),
        Command::Plan {
            preview_registry,
            source,
            staging_output,
            target,
            arch,
            abi,
            emit,
            backend,
            pin,
            profile,
            scope,
            gc,
        } => {
            if [&target, &arch, &abi, &emit]
                .into_iter()
                .any(|value| value.len() > 128)
                || (backend != "auto" && !BACKENDS.contains(&backend.as_str()))
            {
                return Err("invalid-request");
            }
            let registry = read_registry(&preview_registry)?;
            let candidates: Vec<_> = registry
                .candidates
                .iter()
                .map(PreviewCandidate::hypothetical)
                .collect();
            let request = Request {
                target: Target {
                    platform: &target,
                    arch: &arch,
                    abi: &abi,
                    emit: &emit,
                },
                profile: match profile {
                    BuildProfile::Dev => Profile::Dev,
                    BuildProfile::Release => Profile::Release,
                    BuildProfile::StrictAot => Profile::StrictAot,
                    BuildProfile::HardRt => Profile::HardRt,
                },
                scope: match scope {
                    GuaranteeScope::Guest => Scope::Guest,
                    GuaranteeScope::Host => Scope::Host,
                },
                gc: match gc {
                    GcPolicy::Allowed => Gc::Allowed,
                    GcPolicy::None => Gc::None,
                },
                backend: (backend != "auto").then_some(backend.as_str()),
                pin: pin.as_deref(),
            };
            let selected = resolve(&request, &candidates).map_err(error_code)?;
            let route = match (source, staging_output) {
                (Some(source), Some(output)) => {
                    let bound = bind_preview(&request, &candidates, &source, &output).map_err(
                        |e| match e {
                            BindingError::UnsupportedPolicy => "unsupported-route-policy",
                            BindingError::Resolution(e) => error_code(e),
                            BindingError::UnsupportedRoute => "unsupported-route",
                            BindingError::Plan(_) => "invalid-route-path",
                        },
                    )?;
                    let args: Vec<_> = bound
                        .plan
                        .args
                        .iter()
                        .map(|arg| arg.to_str().ok_or("invalid-route-path"))
                        .collect::<Result<_, _>>()?;
                    if bound.selected_digest != selected.digest
                        || bound.plan.backend != selected.backend
                    {
                        return Err("route-identity-mismatch");
                    }
                    Some(json!({
                        "backend": bound.plan.backend,
                        "artifact_kind": bound.plan.artifact_kind,
                        "transport": match bound.plan.transport {
                            oreslang_compiler_client::artifact_adapter::Transport::File => "file",
                            oreslang_compiler_client::artifact_adapter::Transport::Stdout => "stdout",
                        },
                        "args": args,
                        "staging_output": output.to_str().ok_or("invalid-route-path")?,
                    }))
                }
                (None, None) => None,
                _ => return Err("invalid-request"),
            };
            Ok(json!({
                "schema_version": 1,
                "status": "UNVERIFIED_PREVIEW",
                "route": route,
                "execution_authorized": false,
                "qualification_verified": false,
                "candidate": {
                    "backend": selected.backend,
                    "claimed_digest": selected.digest,
                    "rank": selected.rank,
                    "target": selected.target.platform,
                    "arch": selected.target.arch,
                    "abi": selected.target.abi,
                    "emit": selected.target.emit,
                }
            }))
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(value) => {
            println!("{value}");
            ExitCode::SUCCESS
        }
        Err(code) => {
            eprintln!(
                "{}",
                json!({
                    "schema_version": 1,
                    "status": "REJECTED",
                    "reason": code,
                    "execution_authorized": false,
                })
            );
            ExitCode::from(2)
        }
    }
}
