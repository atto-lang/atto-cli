//! Source-audited machine target names, not capability admission.
use crate::resolver::Target;

pub const PROFILE_SOURCE_HEAD: &str = "13c8461398b39dc368fbc495958fcfa2e43bce2d";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MachineTarget {
    pub triple: &'static str,
    pub pointer_bits: u8,
    pub calling_abi: &'static str,
    pub preview: Target<'static>,
}

/// Exact, deliberately bounded mapping from the pinned architecture registry.
/// No guessing, host fallback, or promotion of registry evidence into qualification.
pub fn llvm_ir_target(triple: &str) -> Option<MachineTarget> {
    let (triple, bits, calling_abi, platform, arch, abi) = match triple {
        "x86_64-unknown-linux-gnu" => (
            "x86_64-unknown-linux-gnu",
            64,
            "sysv",
            "linux",
            "amd64",
            "gnu",
        ),
        "aarch64-unknown-linux-gnu" => (
            "aarch64-unknown-linux-gnu",
            64,
            "aapcs64",
            "linux",
            "arm64",
            "gnu",
        ),
        "i686-unknown-linux-gnu" => ("i686-unknown-linux-gnu", 32, "sysv", "linux", "i686", "gnu"),
        "armv7-unknown-linux-gnueabihf" => (
            "armv7-unknown-linux-gnueabihf",
            32,
            "aapcs32-hardfp",
            "linux",
            "armv7",
            "gnueabihf",
        ),
        "wasm32-unknown-unknown" => (
            "wasm32-unknown-unknown",
            32,
            "wasm-c",
            "wasm",
            "wasm32",
            "bare",
        ),
        "thumbv7m-none-eabi" => (
            "thumbv7m-none-eabi",
            32,
            "aapcs32-soft",
            "bare-metal",
            "thumbv7m",
            "eabi",
        ),
        _ => return None,
    };
    Some(MachineTarget {
        triple,
        pointer_bits: bits,
        calling_abi,
        preview: Target {
            platform,
            arch,
            abi,
            emit: "llvm-ir",
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_widths_are_exact() {
        for (triple, bits, abi) in [
            ("x86_64-unknown-linux-gnu", 64, "sysv"),
            ("aarch64-unknown-linux-gnu", 64, "aapcs64"),
            ("i686-unknown-linux-gnu", 32, "sysv"),
            ("armv7-unknown-linux-gnueabihf", 32, "aapcs32-hardfp"),
            ("wasm32-unknown-unknown", 32, "wasm-c"),
            ("thumbv7m-none-eabi", 32, "aapcs32-soft"),
        ] {
            let t = llvm_ir_target(triple).unwrap();
            assert_eq!(
                (t.triple, t.pointer_bits, t.calling_abi),
                (triple, bits, abi)
            );
            assert_eq!(t.preview.emit, "llvm-ir");
        }
        for triple in [
            "host",
            "amd64",
            "aarch64-apple-darwin",
            "wasm32",
            "x86_64-unknown-linux-musl",
            "",
        ] {
            assert_eq!(llvm_ir_target(triple), None);
        }
    }
}
