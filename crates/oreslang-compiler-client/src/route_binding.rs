//! Resolve and bind an exact preview tuple to an audited artifact route.
//! This is intentionally non-authorizing and only admits dev/guest/GC-allowed previews.
use crate::artifact_adapter::{artifact_plan, Plan, PlanError, Route};
use crate::resolver::{resolve, Candidate, Gc, Profile, Request, ResolveError, Scope};
use std::path::Path;

#[derive(Debug, Eq, PartialEq)]
pub enum BindingError {
    UnsupportedPolicy,
    Resolution(ResolveError),
    UnsupportedRoute,
    Plan(PlanError),
}

#[derive(Debug, Eq, PartialEq)]
pub struct BoundPreview<'a> {
    pub selected_digest: &'a str,
    pub plan: Plan,
}

/// Route vocabulary is deliberately exact; host-relative and intermediate
/// artifact routes do not imply target qualification. No fallback on mismatch.
pub fn bind_preview<'a>(
    request: &Request<'_>,
    registry: &'a [Candidate<'a>],
    source: &Path,
    staging_output: &Path,
) -> Result<BoundPreview<'a>, BindingError> {
    if request.profile != Profile::Dev || request.scope != Scope::Guest || request.gc != Gc::Allowed
    {
        return Err(BindingError::UnsupportedPolicy);
    }
    let candidate = resolve(request, registry).map_err(BindingError::Resolution)?;
    let t = candidate.target;
    let route = match (candidate.backend, t.platform, t.arch, t.abi, t.emit) {
        ("llvm", "linux", "amd64", "gnu", "llvm-ir") => Route::LlvmLinuxAmd64Ir,
        ("llvm", "linux", "arm64", "gnu", "llvm-ir") => Route::LlvmLinuxArm64Ir,
        ("llvm", "linux", "i686", "gnu", "llvm-ir") => Route::LlvmLinuxI686Ir,
        ("llvm", "linux", "armv7", "gnueabihf", "llvm-ir") => Route::LlvmLinuxArmv7Ir,
        ("llvm", "bare-metal", "thumbv7m", "eabi", "llvm-ir") => Route::LlvmThumbv7mIr,
        ("llvm", "wasm", "wasm32", "bare", "llvm-ir") => Route::LlvmWasm32Ir,
        ("rust", "wasm", "wasm32", "bare", "wasm") => Route::RustWasmStrict,
        ("rust", "javascript", "portable", "none", "js") => Route::RustJs,
        ("js", "javascript", "portable", "none", "js") => Route::JsScalar,
        ("forge", "native", "amd64", "unspecified", "asm") => Route::ForgeX86Assembly,
        ("cranelift", "host", "host", "host", "object") => Route::CraneliftHostStrictObject,
        ("net", "dotnet", "portable", "cil", "dll") => Route::NetCil,
        ("hdl", "hardware", "unspecified", "none", "sv") => Route::HdlStrictRtl,
        ("realtime", "c", "portable", "none", "c") => Route::RealtimeStrictC,
        _ => return Err(BindingError::UnsupportedRoute),
    };
    let plan = artifact_plan(route, source, staging_output).map_err(BindingError::Plan)?;
    // Defense against accidental adapter remapping.
    if plan.backend != candidate.backend {
        return Err(BindingError::UnsupportedRoute);
    }
    Ok(BoundPreview {
        selected_digest: candidate.digest,
        plan,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolver::Target;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const TARGET: Target<'static> = Target {
        platform: "linux",
        arch: "amd64",
        abi: "gnu",
        emit: "llvm-ir",
    };
    fn candidate(backend: &'static str, rank: u32, digest: &'static str) -> Candidate<'static> {
        Candidate {
            target: TARGET,
            backend,
            digest,
            rank,
            installed: true,
            verified: true,
            release: true,
            guest_aot: true,
            host_aot: true,
            guest_zero_gc: true,
            host_zero_gc: true,
            hard_rt: true,
        }
    }
    fn request() -> Request<'static> {
        Request {
            target: TARGET,
            profile: Profile::Dev,
            scope: Scope::Guest,
            gc: Gc::Allowed,
            backend: None,
            pin: None,
        }
    }

    #[test]
    fn bind_selection_and_reject_mismatch_without_fallback() {
        let root = std::env::current_dir().unwrap();
        let src = root.join("input.atto");
        let out = root.join("output.ll");
        let entries = [candidate("llvm", 1, A), candidate("forge", 0, B)];
        assert_eq!(
            bind_preview(&request(), &entries, &src, &out),
            Err(BindingError::UnsupportedRoute)
        );
        let q = Request {
            backend: Some("llvm"),
            pin: Some(A),
            ..request()
        };
        let p = bind_preview(&q, &entries, &src, &out).unwrap();
        assert_eq!(p.selected_digest, A);
        assert_eq!(p.plan.backend, "llvm");
        assert_eq!(
            bind_preview(&Request { pin: Some(B), ..q }, &entries, &src, &out),
            Err(BindingError::Resolution(ResolveError::NoQualifiedBackend))
        );
        for profile in [Profile::Release, Profile::StrictAot, Profile::HardRt] {
            assert_eq!(
                bind_preview(&Request { profile, ..q }, &entries, &src, &out),
                Err(BindingError::UnsupportedPolicy)
            );
        }
        assert_eq!(
            bind_preview(&Request { gc: Gc::None, ..q }, &entries, &src, &out),
            Err(BindingError::UnsupportedPolicy)
        );
        assert_eq!(
            bind_preview(
                &Request {
                    scope: Scope::Host,
                    ..q
                },
                &entries,
                &src,
                &out
            ),
            Err(BindingError::UnsupportedPolicy)
        );
        assert_eq!(
            bind_preview(&q, &entries, &src, &root.join("output.exe")),
            Err(BindingError::Plan(PlanError::InvalidOutput))
        );
    }
}
