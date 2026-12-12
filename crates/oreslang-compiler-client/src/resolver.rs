//! Pure, native compiler selection. This does not authenticate receipts or execute a compiler.
//! Callers must construct candidates from authenticated, exact-artifact evidence.
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    Dev,
    Release,
    StrictAot,
    HardRt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scope {
    Guest,
    Host,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gc {
    Allowed,
    None,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target<'a> {
    pub platform: &'a str,
    pub arch: &'a str,
    pub abi: &'a str,
    pub emit: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub target: Target<'a>,
    pub profile: Profile,
    pub scope: Scope,
    pub gc: Gc,
    pub backend: Option<&'a str>,
    pub pin: Option<&'a str>,
}

#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    pub target: Target<'a>,
    pub backend: &'a str,
    pub digest: &'a str,
    pub rank: u32,
    pub installed: bool,
    pub verified: bool,
    pub release: bool,
    pub guest_aot: bool,
    pub host_aot: bool,
    pub guest_zero_gc: bool,
    pub host_zero_gc: bool,
    pub hard_rt: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResolveError {
    InvalidRequest,
    InvalidRegistry,
    AmbiguousRegistry,
    NoQualifiedBackend,
}

fn token(value: &str) -> bool {
    let mut bytes = value.bytes();
    let first = bytes.next();
    matches!(first, Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit())
        && bytes.all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-')
        })
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
}

impl Target<'_> {
    fn valid(&self) -> bool {
        [self.platform, self.arch, self.abi, self.emit]
            .into_iter()
            .all(token)
    }
}

impl Candidate<'_> {
    fn valid(&self) -> bool {
        self.target.valid()
            && token(self.backend)
            && digest(self.digest)
            && (!self.host_aot || self.guest_aot)
            && (!self.host_zero_gc || self.guest_zero_gc)
    }

    fn eligible(&self, request: &Request<'_>) -> bool {
        let aot = matches!(request.profile, Profile::StrictAot | Profile::HardRt);
        let no_gc = request.gc == Gc::None || request.profile == Profile::HardRt;
        let (scope_aot, scope_zero_gc) = match request.scope {
            Scope::Guest => (self.guest_aot, self.guest_zero_gc),
            Scope::Host => (self.host_aot, self.host_zero_gc),
        };
        self.target == request.target
            && request.backend.map_or(true, |name| self.backend == name)
            && request.pin.map_or(true, |pin| self.digest == pin)
            && self.installed
            && self.verified
            && (request.profile == Profile::Dev || self.release)
            && (!aot || scope_aot)
            && (!no_gc || scope_zero_gc)
            && (request.profile != Profile::HardRt || self.hard_rt)
    }
}

/// Deterministic pure resolution. No PATH lookup, subprocesses, network, or implicit fallback.
/// The returned record is borrowed from the exact validated registry snapshot.
/// Registry ranks are globally unique in protocol v1.
pub fn resolve<'a>(
    request: &Request<'_>,
    registry: &'a [Candidate<'a>],
) -> Result<&'a Candidate<'a>, ResolveError> {
    if !request.target.valid()
        || request.backend.is_some_and(|name| !token(name))
        || request
            .pin
            .is_some_and(|pin| request.backend.is_none() || !digest(pin))
    {
        return Err(ResolveError::InvalidRequest);
    }
    // Validate the whole snapshot before selection, even unrelated candidates.
    if registry.iter().any(|candidate| !candidate.valid()) {
        return Err(ResolveError::InvalidRegistry);
    }
    let mut identities = BTreeSet::new();
    let mut ranks = BTreeSet::new();
    let mut best: Option<&Candidate<'_>> = None;
    for candidate in registry {
        let t = candidate.target;
        let identity = (
            candidate.backend,
            t.platform,
            t.arch,
            t.abi,
            t.emit,
            candidate.digest,
        );
        if !identities.insert(identity) || !ranks.insert(candidate.rank) {
            return Err(ResolveError::AmbiguousRegistry);
        }
        if candidate.eligible(request) && best.map_or(true, |old| candidate.rank < old.rank) {
            best = Some(candidate);
        }
    }
    best.ok_or(ResolveError::NoQualifiedBackend)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const TARGET: Target<'static> = Target {
        platform: "linux",
        arch: "amd64",
        abi: "gnu",
        emit: "exe",
    };

    fn candidate(
        backend: &'static str,
        rank: u32,
        digest: &'static str,
        bits: u16,
    ) -> Candidate<'static> {
        Candidate {
            target: TARGET,
            backend,
            digest,
            rank,
            installed: bits & 1 != 0,
            verified: bits & 2 != 0,
            release: bits & 4 != 0,
            guest_aot: bits & 8 != 0,
            host_aot: bits & 24 == 24,
            guest_zero_gc: bits & 32 != 0,
            host_zero_gc: bits & 96 == 96,
            hard_rt: bits & 128 != 0,
        }
    }

    fn request() -> Request<'static> {
        Request {
            target: TARGET,
            profile: Profile::StrictAot,
            scope: Scope::Host,
            gc: Gc::None,
            backend: None,
            pin: None,
        }
    }

    fn outcome(request: &Request<'_>, registry: &[Candidate<'_>]) -> u8 {
        match resolve(request, registry) {
            Ok(c) if c.backend == "llvm" && c.digest == A => 1,
            Ok(c) if c.backend == "forge" && c.digest == B => 2,
            Err(ResolveError::NoQualifiedBackend) => 0,
            result => panic!("unexpected result: {:?}", result),
        }
    }

    #[test]
    fn exhaustive_two_candidate_oracle() {
        let mut count = 0;
        for a in 0..256 {
            for b in 0..256 {
                let entries = [candidate("llvm", 0, A, a), candidate("forge", 1, B, b)];
                let reverse = [entries[1], entries[0]];
                for profile in [
                    Profile::Dev,
                    Profile::Release,
                    Profile::StrictAot,
                    Profile::HardRt,
                ] {
                    for scope in [Scope::Guest, Scope::Host] {
                        for gc in [Gc::None, Gc::Allowed] {
                            for backend in [None, Some("llvm"), Some("forge")] {
                                let q = Request {
                                    profile,
                                    scope,
                                    gc,
                                    backend,
                                    ..request()
                                };
                                let mask = 3
                                    | if profile == Profile::Dev { 0 } else { 4 }
                                    | if matches!(profile, Profile::StrictAot | Profile::HardRt) {
                                        if scope == Scope::Host {
                                            24
                                        } else {
                                            8
                                        }
                                    } else {
                                        0
                                    }
                                    | if gc == Gc::None || profile == Profile::HardRt {
                                        if scope == Scope::Host {
                                            96
                                        } else {
                                            32
                                        }
                                    } else {
                                        0
                                    }
                                    | if profile == Profile::HardRt { 128 } else { 0 };
                                let expected = if backend != Some("forge") && a & mask == mask {
                                    1
                                } else if backend != Some("llvm") && b & mask == mask {
                                    2
                                } else {
                                    0
                                };
                                assert_eq!(outcome(&q, &entries), expected);
                                assert_eq!(outcome(&q, &reverse), expected);
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(count, 3_145_728);
    }

    #[test]
    fn negative_controls() {
        let a = candidate("llvm", 0, A, 255);
        let b = candidate("forge", 1, B, 255);
        let q = request();
        assert_eq!(
            resolve(&q, &[a, Candidate { rank: 0, ..b }]).unwrap_err(),
            ResolveError::AmbiguousRegistry
        );
        assert_eq!(
            resolve(&q, &[a, Candidate { rank: 2, ..a }]).unwrap_err(),
            ResolveError::AmbiguousRegistry
        );
        assert_eq!(
            resolve(&q, &[a, Candidate { digest: "bad", ..b }]).unwrap_err(),
            ResolveError::InvalidRegistry
        );
        assert_eq!(
            resolve(
                &q,
                &[Candidate {
                    guest_aot: false,
                    ..a
                }]
            )
            .unwrap_err(),
            ResolveError::InvalidRegistry
        );
        assert_eq!(
            resolve(
                &q,
                &[Candidate {
                    guest_zero_gc: false,
                    ..a
                }]
            )
            .unwrap_err(),
            ResolveError::InvalidRegistry
        );
        assert_eq!(
            resolve(
                &Request {
                    backend: Some("../llvm"),
                    ..q
                },
                &[a]
            )
            .unwrap_err(),
            ResolveError::InvalidRequest
        );
        assert_eq!(
            resolve(&Request { pin: Some(A), ..q }, &[a]).unwrap_err(),
            ResolveError::InvalidRequest
        );
        assert_eq!(
            resolve(
                &Request {
                    backend: Some("llvm"),
                    pin: Some(B),
                    ..q
                },
                &[a, b]
            )
            .unwrap_err(),
            ResolveError::NoQualifiedBackend
        );
        assert_eq!(
            resolve(
                &Request {
                    backend: Some("llvm"),
                    ..q
                },
                &[
                    Candidate {
                        verified: false,
                        ..a
                    },
                    b
                ]
            )
            .unwrap_err(),
            ResolveError::NoQualifiedBackend
        );
        assert_eq!(
            resolve(
                &Request {
                    target: Target {
                        arch: "arm64",
                        ..TARGET
                    },
                    ..q
                },
                &[a, b]
            )
            .unwrap_err(),
            ResolveError::NoQualifiedBackend
        );
        assert_eq!(
            resolve(
                &Request {
                    backend: Some("forge"),
                    pin: Some(B),
                    ..q
                },
                &[a, b]
            )
            .unwrap()
            .digest,
            B
        );
        assert_eq!(
            resolve(&q, &[]).unwrap_err(),
            ResolveError::NoQualifiedBackend
        );
        let malformed = Candidate {
            digest: "bad",
            rank: 3,
            ..b
        };
        let duplicate = Candidate { rank: 2, ..a };
        for entries in [[a, duplicate, malformed], [malformed, duplicate, a]] {
            assert_eq!(
                resolve(&q, &entries).unwrap_err(),
                ResolveError::InvalidRegistry
            );
        }
        let malformed_digest = format!("{}\n", "a".repeat(63));
        assert_eq!(
            resolve(
                &q,
                &[Candidate {
                    digest: &malformed_digest,
                    ..a
                }]
            )
            .unwrap_err(),
            ResolveError::InvalidRegistry
        );
        assert_eq!(
            resolve(
                &Request {
                    target: Target {
                        platform: "linux\n",
                        ..TARGET
                    },
                    ..q
                },
                &[a]
            )
            .unwrap_err(),
            ResolveError::InvalidRequest
        );
        let max_rank = Candidate {
            rank: u32::MAX,
            ..a
        };
        assert_eq!(resolve(&q, &[max_rank]).unwrap().rank, u32::MAX);
    }

    #[test]
    fn differential_reference_vectors() {
        // The checked-in vectors are generated by the independent JS reference model.
        let vectors = include_str!("../../../tools/attoc-resolver-vectors-v1.tsv");
        let mut count = 0;
        for line in vectors.lines() {
            let fields: Vec<_> = line.split('\t').collect();
            assert_eq!(fields.len(), 7);
            let a = fields[0].parse().unwrap();
            let b = fields[1].parse().unwrap();
            let profile = match fields[2] {
                "dev" => Profile::Dev,
                "release" => Profile::Release,
                "strict-aot" => Profile::StrictAot,
                "hard-rt" => Profile::HardRt,
                _ => panic!("invalid profile vector"),
            };
            let scope = match fields[3] {
                "guest" => Scope::Guest,
                "host" => Scope::Host,
                _ => panic!("invalid scope vector"),
            };
            let gc = match fields[4] {
                "none" => Gc::None,
                "allowed" => Gc::Allowed,
                _ => panic!("invalid GC vector"),
            };
            let backend = match fields[5] {
                "auto" => None,
                "llvm" => Some("llvm"),
                "forge" => Some("forge"),
                _ => panic!("invalid backend vector"),
            };
            let expected: u8 = fields[6].parse().unwrap();
            let q = Request {
                profile,
                scope,
                gc,
                backend,
                ..request()
            };
            let entries = [candidate("llvm", 0, A, a), candidate("forge", 1, B, b)];
            assert_eq!(outcome(&q, &entries), expected, "vector {}", count);
            count += 1;
        }
        assert_eq!(count, 1536);
    }
}
