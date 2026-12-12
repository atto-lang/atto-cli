//! Source-audited artifact argument planning; does not authorize or invoke compilers.
use std::ffi::OsString;
use std::path::{Component, Path};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    LlvmLinuxAmd64Ir,
    LlvmLinuxArm64Ir,
    LlvmLinuxI686Ir,
    LlvmWasm32Ir,
    LlvmLinuxArmv7Ir,
    LlvmThumbv7mIr,
    RustWasmStrict,
    RustJs,
    JsScalar,
    ForgeX86Assembly,
    CraneliftHostStrictObject,
    NetCil,
    HdlStrictRtl,
    RealtimeStrictC,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Transport {
    File,
    Stdout,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Plan {
    pub backend: &'static str,
    pub artifact_kind: &'static str,
    pub args: Vec<OsString>,
    pub transport: Transport,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlanError {
    InvalidPath,
    InvalidOutput,
}

fn valid(path: &Path) -> bool {
    path.is_absolute()
        && path.to_str().is_some_and(|s| !s.contains('\0'))
        && !path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
}

/// Output is a private staging pathname supplied by the caller, never a public destination.
/// No path existence, filesystem alias, artifact format, target qualification or policy
/// guarantee is established by this pure planner.
pub fn artifact_plan(route: Route, source: &Path, output: &Path) -> Result<Plan, PlanError> {
    if !valid(source)
        || !valid(output)
        || source == output
        || !matches!(
            source.extension().and_then(|s| s.to_str()),
            Some("atto" | "ores")
        )
    {
        return Err(PlanError::InvalidPath);
    }
    let (backend, kind, extension, transport) = match route {
        Route::LlvmLinuxAmd64Ir
        | Route::LlvmLinuxArm64Ir
        | Route::LlvmLinuxI686Ir
        | Route::LlvmWasm32Ir
        | Route::LlvmLinuxArmv7Ir
        | Route::LlvmThumbv7mIr => ("llvm", "llvm-ir", "ll", Transport::Stdout),
        Route::RustWasmStrict => ("rust", "wasm-module", "wasm", Transport::File),
        Route::RustJs => ("rust", "javascript-source", "mjs", Transport::File),
        Route::JsScalar => ("js", "javascript-source", "mjs", Transport::File),
        Route::ForgeX86Assembly => ("forge", "x86-64-assembly", "s", Transport::Stdout),
        Route::CraneliftHostStrictObject => ("cranelift", "host-object", "o", Transport::Stdout),
        Route::NetCil => ("net", "cil-library", "dll", Transport::File),
        Route::HdlStrictRtl => ("hdl", "systemverilog-source", "sv", Transport::File),
        Route::RealtimeStrictC => ("realtime", "c-source", "c", Transport::File),
    };
    if output.extension().and_then(|s| s.to_str()) != Some(extension)
        || (route == Route::NetCil
            && output.file_name().and_then(|s| s.to_str()) != Some("OresGenerated.dll"))
    {
        return Err(PlanError::InvalidOutput);
    }
    let src = source.as_os_str().to_owned();
    let dst = output.as_os_str().to_owned();
    let mut js_out = OsString::from("--out=");
    js_out.push(&dst);
    let args = match route {
        Route::LlvmLinuxAmd64Ir => vec!["--target=x86_64-unknown-linux-gnu".into(), src],
        Route::LlvmLinuxArm64Ir => vec!["--target=aarch64-unknown-linux-gnu".into(), src],
        Route::LlvmLinuxI686Ir => vec!["--target=i686-unknown-linux-gnu".into(), src],
        Route::LlvmWasm32Ir => vec!["--target=wasm32".into(), src],
        Route::LlvmLinuxArmv7Ir => vec!["--target=armv7-unknown-linux-gnueabihf".into(), src],
        Route::LlvmThumbv7mIr => vec!["--target=thumbv7m-none-eabi".into(), src],
        Route::RustWasmStrict => vec!["--verify=strict".into(), src, "-o".into(), dst],
        Route::RustJs => vec!["--emit=js".into(), src, "-o".into(), dst],
        Route::JsScalar => vec!["--atto-scalar-v1".into(), src, js_out],
        Route::ForgeX86Assembly => vec!["emit-asm".into(), "x86_64".into(), src],
        Route::CraneliftHostStrictObject => vec!["emit-object-strict".into(), src],
        Route::NetCil => vec!["compile".into(), src, "--out".into(), dst],
        Route::HdlStrictRtl | Route::RealtimeStrictC => vec!["--verify=strict".into(), src, dst],
    };
    Ok(Plan {
        backend,
        artifact_kind: kind,
        args,
        transport,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_preserve_argument_boundaries_and_transport() {
        let root = std::env::current_dir().unwrap();
        let src = root.join("source with spaces.atto");
        let cases = [
            (
                Route::LlvmLinuxAmd64Ir,
                "a.ll",
                "llvm",
                "llvm-ir",
                Transport::Stdout,
                "--target=x86_64-unknown-linux-gnu",
            ),
            (
                Route::LlvmLinuxArm64Ir,
                "a.ll",
                "llvm",
                "llvm-ir",
                Transport::Stdout,
                "--target=aarch64-unknown-linux-gnu",
            ),
            (
                Route::LlvmLinuxI686Ir,
                "a.ll",
                "llvm",
                "llvm-ir",
                Transport::Stdout,
                "--target=i686-unknown-linux-gnu",
            ),
            (
                Route::LlvmLinuxArmv7Ir,
                "a.ll",
                "llvm",
                "llvm-ir",
                Transport::Stdout,
                "--target=armv7-unknown-linux-gnueabihf",
            ),
            (
                Route::LlvmThumbv7mIr,
                "a.ll",
                "llvm",
                "llvm-ir",
                Transport::Stdout,
                "--target=thumbv7m-none-eabi",
            ),
            (
                Route::LlvmWasm32Ir,
                "a.ll",
                "llvm",
                "llvm-ir",
                Transport::Stdout,
                "--target=wasm32",
            ),
            (
                Route::RustWasmStrict,
                "a.wasm",
                "rust",
                "wasm-module",
                Transport::File,
                "--verify=strict",
            ),
            (
                Route::RustJs,
                "a.mjs",
                "rust",
                "javascript-source",
                Transport::File,
                "--emit=js",
            ),
            (
                Route::JsScalar,
                "a.mjs",
                "js",
                "javascript-source",
                Transport::File,
                "--atto-scalar-v1",
            ),
            (
                Route::ForgeX86Assembly,
                "a.s",
                "forge",
                "x86-64-assembly",
                Transport::Stdout,
                "emit-asm",
            ),
            (
                Route::CraneliftHostStrictObject,
                "a.o",
                "cranelift",
                "host-object",
                Transport::Stdout,
                "emit-object-strict",
            ),
            (
                Route::NetCil,
                "OresGenerated.dll",
                "net",
                "cil-library",
                Transport::File,
                "compile",
            ),
            (
                Route::HdlStrictRtl,
                "a.sv",
                "hdl",
                "systemverilog-source",
                Transport::File,
                "--verify=strict",
            ),
            (
                Route::RealtimeStrictC,
                "a.c",
                "realtime",
                "c-source",
                Transport::File,
                "--verify=strict",
            ),
        ];
        for (route, name, backend, kind, transport, first) in cases {
            let out = root.join(name);
            let p = artifact_plan(route, &src, &out).unwrap();
            assert_eq!(
                (p.backend, p.artifact_kind, p.transport),
                (backend, kind, transport)
            );
            assert_eq!(p.args[0], OsString::from(first));
            assert_eq!(
                p.args
                    .iter()
                    .filter(|a| a.as_os_str() == src.as_os_str())
                    .count(),
                1
            );
            if transport == Transport::Stdout {
                assert!(!p.args.iter().any(|a| a.as_os_str() == out.as_os_str()));
            }
        }
        assert_eq!(
            artifact_plan(Route::NetCil, &src, &root.join("wrong.dll")),
            Err(PlanError::InvalidOutput)
        );
        assert_eq!(
            artifact_plan(Route::RustJs, &src, &root.join("wrong.wasm")),
            Err(PlanError::InvalidOutput)
        );
        assert_eq!(
            artifact_plan(Route::RustJs, Path::new("--flag.atto"), &root.join("a.mjs")),
            Err(PlanError::InvalidPath)
        );
        assert_eq!(
            artifact_plan(Route::RustJs, &src, &root.join("../a.mjs")),
            Err(PlanError::InvalidPath)
        );
        assert_eq!(
            artifact_plan(Route::RustJs, &src, &src),
            Err(PlanError::InvalidPath)
        );
    }
}
