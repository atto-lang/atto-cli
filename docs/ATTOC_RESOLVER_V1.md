# attoc resolver v1 — proposed, not release qualified

The public driver belongs in atto-cli; no new repositories. Keep each source compiler independently usable. The driver resolves (target, architecture, ABI, artifact, backend, version/digest, profile, guarantee scope) before invoking one pinned adapter. The registry is sourced from atto-target-profiles and independently verified toolchain receipts; never infer eligibility from PATH presence or a compiler's self-asserted flags. Explicit backend or digest mismatch fails rather than falling back. The selected digest binds the execution plan, but this model does not execute or verify a binary. Production must enforce exact executable identity, bounded delegated calls/no cycles, atomic artifact publication, authenticated registry and receipt validation, separate host/guest guarantees, no implicit downloads, no shell interpolation, and compiler-owned semantic admission.

## Existing CLI bridge inventory (main source audit, not qualification)
| Backend | Current entry point | Adapter requirement |
|---|---|---|
| java | OresMain / oreslang-compiler | --mode, --platform, --target-os; separate full guest AOT and zero guest tracing GC flags |
| llvm | C++ main / atto-llvm / frontend attoc | local --target ABI; distinguish Rust frontend from C++ native compiler |
| forge | compiler/main.cpp | translate explicit check / emit-asm commands |
| rs | src/bin/attoc.rs | local Wasm / --emit=js; prevent public attoc recursion |
| cranelift | src/main.rs | check / emit-object-strict; no interpretation fallback |
| js | bin/atto-jsc.mjs / oreslang-jsc | explicit JS artifact and runtime scope |
| wasm | scripts/compile-ores.mjs | explicit pinned compiler bridge; stage chain and digests |
| net | Ores.Net.Compiler/Program.cs | check / compile; DLL is not NativeAOT evidence |
| hdl | bin/oreslang-hdl.mjs | explicit hardware artifact and proof scope |
| realtime | bin/atto-rt-compile.mjs | require hard-RT evidence |
| atto | stage-0 seed | no general CLI yet; not qualified |

## Model
Run `node tools/attoc-resolver-model-v1.mjs`. Synthetic two-backend, one target tuple model exhaustively explores 256 capability masks per backend, four profiles, two guarantee scopes, two GC policies, and three explicit/automatic selectors. Independent bitmask oracle checks eligibility, non-downgrade, explicit backend selection, rank determinism and selected digest; additional negatives cover incompatible tuples, pins, duplicate ranks/identities, malformed input and inconsistent scope. Rank is globally unique in this deliberately bounded model; a production registry may instead scope ranks to a normalized candidate tuple. The model does not establish production Rust equivalence, executable identity, host toolchain behavior, actual guest AOT/zero-GC, or release readiness.

## Next integration gates
1. Native Rust resolver implementation and differential checks against this model; explicit backend/target separation and version lock.
2. Versioned compiler protocol and adapter capability receipts, backed by actual positive/negative tests on each compiler.
3. Exact executable identity, safe argument mapping, recursion prevention, atomic output and stable diagnostics.
4. Unified attoc binary and installer, retain legacy commands.
5. Cross-backend actual compilation and execution; strict AOT/zero-GC separately scoped and proven. No silent downgrade.

## Native resolver candidate
The pure Rust module `crates/oreslang-compiler-client/src/resolver.rs` validates the complete candidate registry, selects by exact target tuple, explicit backend and digest, rejects missing guarantees, and returns a borrowed record. This is not an executable launcher or a receipt verifier. Test coverage includes 3,145,728 bounded configurations, independent bitmask oracle, negative controls and 1,536 portable differential vectors. The JS generator must byte-match the checked-in vectors in CI before Rust tests run. Production Rust test execution remains required before qualification. No driver or backend invocation is wired yet.

## Check adapter and publication model
The Rust check adapter plans arguments for Java, LLVM C++ and Rust (`--check`), Forge, Cranelift and .NET (`check`), and explicitly scoped JS scalar-v1 (`--atto-scalar-v1 --check`). These are source-audited entry-point spellings, not equivalent semantic checks. Wasm, HDL, realtime and Atto bootstrap have no generic check route in this candidate; unknown backends fail closed. The planner requires absolute `.atto` or legacy `.ores` paths and returns OS-string argument vectors, without launching a shell or a compiler.
The finite publication model explores all reachable states with two abstract compiler identities and one compilation, including install/uninstall interleavings, staging, execution, verification, cancellation and publication. It checks identity binding, verification provenance and cancellation; three deliberately weakened transitions must yield counterexamples. This does not prove real filesystem atomicity, immutable staging or actual process execution.

## Public attoc planning preview
The new Cargo binary `attoc` has only two operations: `attoc list-backends` and `attoc plan --preview-registry FILE --target linux --arch amd64 --abi gnu --emit exe --profile strict-aot --scope host --gc none`. Optional `--backend` (default auto) and `--pin` constrain selection. Explicit target dimensions and guarantees are mandatory; no implicit platform or policy defaults. The result is always UNVERIFIED_PREVIEW or a rejection. No compiler executable, source file, shell, subprocess, network, PATH discovery, artifact or authenticated receipt is used. Normal compile commands deliberately fail. Registry JSON is limited to 1 MiB and 1024 candidates, strict schema version 1 with unknown/duplicate fields rejected; candidate capability flags are hypothetical claims, never verified facts. Symlink/nonregular rejection is best-effort in this local preview, not a race-safe filesystem security boundary. A trusted registry loader and OS-specific immutable staging remain prerequisites for execution.

## Preview registry schema and trust admission model
The portable schema is `contracts/attoc-preview-registry-v1.schema.json`; the example `examples/attoc-preview-registry-v1.json` is synthetic, not an actual installation or capability receipt. Global identity/rank uniqueness, duplicate JSON key rejection and size bounds are enforced separately by the Rust parser/resolver, not by JSON Schema alone. `tools/attoc-resolver-admission-model-v1.mjs` exhaustively explores a finite abstract model with two identities, two targets, two policies, one revocation and one compilation. It tests the invariant that execution requires a current independently issued receipt bound to selected compiler, target, policy, epoch and exact staged binary identity. Six deliberately weakened guards must yield counterexamples. The model assumes trusted receipt issuance and atomic transitions; it does not establish cryptographic verification, real filesystem staging or actual concurrent revocation semantics. Production must specify the admission/exec linearization point and revocation contract before invoking a compiler.

## Compiler capability receipt v1 (reference, non-authorizing)
The Node reference verifier in tools/attoc-capability-v1 uses Ed25519 and DSSE with a compiler-specific payload type. It binds every receipt field to independently supplied expectations, including canonical backend repository (rust maps to atto-source.rs), source commit/tree, artifact SHA256 claim, exact target/arch/ABI/emit/profile/scope/GC, policy epoch, test-suite/fixture/output hashes, workflow run/attempt/job/runner/step count and expiry. It requires pinned signer SPKI and envelope digest, canonical compact JSON and positive runner/step counts. It does not read or hash actual compiler bytes, authenticate live CI, establish trust-root authority or provide production execution authorization. Even a valid signature returns execution_authorized=false and qualification_verified=false. Existing release trust and assurance PRs #21–35 remain separate; the future production authority must consume reviewed trust-root/role/epoch policy, live evidence, and actual immutable toolchain bytes without duplicating release authorization. All test signing keys are ephemeral synthetic keys.

## Delegation chain guard
Native structural validation rejects empty/overlong chains (maximum eight hops), unknown backend IDs, malformed digests, repeated artifact identity, repeated backend label and public-driver recursion. This conservative v1 restriction is not an OS-level execution sandbox; a compiler could still spawn another process unless runtime containment independently prevents it. The bounded JS oracle explores all chains up to length four over three labels and four artifact identities (bound three), plus an independent depth-control witness. Native tests are pending execution.

## Artifact transport and byte binding
Eight explicit source-audited artifact routes over seven backends distinguish file outputs from stdout assembly/object streams. No native executable, AOT, zero-GC, target qualification or OS sandbox is inferred from a route. .NET CIL is not NativeAOT; HDL and realtime emit source, not final hardware/native images. Java, LLVM, delegated Wasm and self-hosted Atto artifact routes are deliberately pending. The non-authorizing Node artifact verifier binds one bounded non-shared byte snapshot to the signed digest; runtime dependency closure, executable staging, live evidence and execution permission remain separate. It never executes bytes.

## Runtime closure invariant (future production contract)
Checking one artifact's bytes cannot authorize Java/JVM, JS/Node, .NET, dynamically linked native compilers, Wasm runtimes or delegated subprocesses. Model the executable, loader and complete dependency closure as separate pinned identities. The finite model in tools/attoc-resolver-closure-model-v1.mjs explores staging changes, revocation, admission and launch; staging changes or revocation invalidate the admission. It assumes atomic transitions, fixed trusted expected identities and an abstract closure digest. It does not establish a method to discover or stage real dependencies, OS enforcement, or a cryptographic closure receipt. Four intentionally weakened guards must yield counterexamples. The byte verifier uses the digest returned from the verified signed payload, not a second read of caller-controlled expectations.
