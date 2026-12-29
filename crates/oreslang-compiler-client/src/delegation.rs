//! Validate a pre-resolved linear delegation chain. No process launch or authorization.
use std::collections::BTreeSet;

pub const MAX_HOPS: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hop<'a> {
    pub backend: &'a str,
    pub artifact_sha256: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChainError {
    EmptyOrTooLong,
    InvalidIdentity,
    RecursiveDriver,
    RepeatedArtifact,
    RepeatedBackend,
}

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

/// Conservative v1 contract: each backend and executable digest occurs once.
/// Driver identity is supplied independently; no chain may call back into it.
/// This is structural validation only, not proof that an executable obeys the chain.
pub fn validate_chain(chain: &[Hop<'_>], driver_digest: &str) -> Result<(), ChainError> {
    fn digest(s: &str) -> bool {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    }
    if chain.is_empty() || chain.len() > MAX_HOPS {
        return Err(ChainError::EmptyOrTooLong);
    }
    if !digest(driver_digest)
        || chain
            .iter()
            .any(|h| !BACKENDS.contains(&h.backend) || !digest(h.artifact_sha256))
    {
        return Err(ChainError::InvalidIdentity);
    }
    let mut artifacts = BTreeSet::new();
    let mut backends = BTreeSet::new();
    for hop in chain {
        if hop.artifact_sha256 == driver_digest {
            return Err(ChainError::RecursiveDriver);
        }
        if !artifacts.insert(hop.artifact_sha256) {
            return Err(ChainError::RepeatedArtifact);
        }
        if !backends.insert(hop.backend) {
            return Err(ChainError::RepeatedBackend);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

    #[test]
    fn rejects_cycles_aliases_and_driver_recursion() {
        let wasm = Hop {
            backend: "wasm",
            artifact_sha256: A,
        };
        let llvm = Hop {
            backend: "llvm",
            artifact_sha256: B,
        };
        assert_eq!(validate_chain(&[wasm, llvm], C), Ok(()));
        assert_eq!(
            validate_chain(&[wasm, llvm, wasm], C),
            Err(ChainError::RepeatedArtifact)
        );
        assert_eq!(
            validate_chain(
                &[
                    wasm,
                    Hop {
                        artifact_sha256: A,
                        ..llvm
                    }
                ],
                C
            ),
            Err(ChainError::RepeatedArtifact)
        );
        assert_eq!(
            validate_chain(
                &[
                    wasm,
                    Hop {
                        artifact_sha256: B,
                        ..wasm
                    }
                ],
                C
            ),
            Err(ChainError::RepeatedBackend)
        );
        assert_eq!(
            validate_chain(&[wasm, llvm], B),
            Err(ChainError::RecursiveDriver)
        );
        assert_eq!(validate_chain(&[], C), Err(ChainError::EmptyOrTooLong));
        assert_eq!(
            validate_chain(&[wasm; MAX_HOPS + 1], C),
            Err(ChainError::EmptyOrTooLong)
        );
        assert_eq!(
            validate_chain(
                &[Hop {
                    backend: "auto",
                    ..wasm
                }],
                C
            ),
            Err(ChainError::InvalidIdentity)
        );
    }
}
