# Zed-first Atto CLI: Nix-inspired command contract v1

DRAFT: documentation/implementation plan only, no executable command or backend support claimed. Atto owns build orchestration; Zed owns dependency management. Use [zed-cli](https://github.com/zed-pkg/zed-cli), [zed-interfaces](https://github.com/zed-pkg/zed-interfaces) and their pinned contracts. Preserve Atto package manifests and compiler adapters. No new Atto package resolver, registry or second dependency lock.

## User workflow (candidate)

- zed add org/package@requirement and zed install update dependency intent/lock explicitly. .zpkg.toml and .zpkg.lock are authoritative.
- zed validate --require-lock is read-only offline validation. Its current v1 direct requirement check does not establish transitive completeness.
- zed install --frozen materializes pinned inputs (may fetch missing artifacts; frozen does not mean offline).
- atto build --plan --json computes an authenticated recipe graph, no implicit installs or build execution.
- atto build --frozen --offline realizes verified local inputs or fails with actionable missing-closure diagnostics; no silent lock rewrite/network/hook.
- atto build --explain reports cache hit/miss reasons and actual parse/type/codegen/link work. atto build --verify-reproducible requires an independent execution and output comparison, not cache retrieval.
- atto graph / atto why-depends explain typed source, package and build edges.
- atto develop consumes Zed's normalized environment plan, with optional pinned Nix/tool provisioning adapter; no hidden shell activation or network.
- atto test / atto verify consume exact artifact IDs and return versioned evidence. atto run executes the selected artifact under explicit runtime permissions, not build permissions.
- atto deploy TARGET --plan produces a non-authorizing plan using existing Theater graph/API contracts; applying a plan requires separate explicit target authority. No hosted orchestration or billing in this repository.

All commands above beginning with atto are design targets. Zed command examples are documented upstream; no claim that Atto integrates them yet.

## Adapter boundary

Use a shared Rust orchestration crate or versioned adapter, not independent per-backend implementations. Pin actual Zed executable/library identity and supported interface schema. Prefer upstream typed library API if suitable; otherwise use a versioned machine-readable subprocess protocol with bounded output, explicit working directory and environment, no shell concatenation, typed failures, no automatic arbitrary package hooks. A frozen build accepts a verified materialization/closure receipt, validates package IDs, versions, artifact hashes, VCS pins and edges, and pins immutable toolchain/runtime/environment identities. The existing lock v1 omits edges: require validated full closure metadata; do not manufacture it from direct lock coverage. If upstream lacks a suitable receipt, request it upstream before enabling certified frozen builds.

Zed already provides ~/.zed-pkg/store and zed_modules; treat those as package materialization, not trusted writable build output. Use a distinct Atto output store with immutable objects, authenticated recipe receipts, staged publication and leased retention. No symlink boundary assumptions; authenticate package paths before compiler visibility checks. Container packaging uses Zed's documented copy-install ownership contract when appropriate.

## Integration order

1. Define shared versioned recipe and output receipt schema in coordination with atto-spec; canonical hashing vectors, no execution.
2. Add Rust read-only adapter for Zed metadata + closure validation. Test missing/wrong lock, unsupported interface version, ambiguous edges, missing package bytes, absent tools and offline behavior; do not invoke unknown hooks.
3. Extend existing CLI compiler resolver model (#40), immutable Git context (#41) and workspace planner (#51); reuse their contracts and do not fork the planner. Build a shared plan before invoking any compiler.
4. Implement local restricted execution, immutable output store, atomic publication and retention; fail closed on unsupported isolation. Separate user-supplied toolchain from certified profile.
5. Add backend adapters and conformance matrix for all supported atto-source.* targets. Require actual guest tests for claims of backend parity.
6. Integrate the existing Theater deployment API and architecture declarations (atto-spec #711); keep production control plane in its authorized repository. Only enable apply after deployment admission/rollback evidence.

## Evidence gates

Machine-readable plan records recipe IDs, dependency/closure evidence, target, reasons and typed errors without secrets or private absolute paths. Negative tests include lock drift, incomplete closure, unknown Zed schema, unauthorized cache receipt, wrong compiler target, failed/cancelled execution, divergent reproducibility, stale deployment plan and no implicit deploy. Model finite publication/lease invariants and replay them against implementation. Track PASSED/FAILED/UNSUPPORTED/NOT_EXECUTED distinctly. This documentation PR adds no runtime code, tests are NOT_EXECUTED, and no command is certified.

References: https://nix.dev/manual/nix/2.34/store/derivation/index.html ; https://github.com/zed-pkg/zed-cli ; https://github.com/zed-pkg/zed-interfaces .
