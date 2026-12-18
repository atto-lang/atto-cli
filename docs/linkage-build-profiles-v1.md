# Linkage and incremental build profiles — draft CLI extension

**PROPOSED / NOT_EXECUTED.** Stacked on [Zed-first build CLI #61](https://github.com/atto-lang/atto-cli/pull/61), complementary to [header linkage spec #717](https://github.com/atto-lang/atto-spec/pull/717). Do not create a second resolver, lock format, cache trust policy or production deployment authorization path.

## Candidate UX

    atto build --link=static
    atto build --link=dynamic
    atto build --link=mixed
    atto build --emit=shared-library
    atto build --emit=static-library
    atto build --emit=interface
    atto build --incremental --explain-rebuild
    atto build --clean

Exact spelling and combinations are reviewable proposals, not installed commands. Mixed means an explicit resolved per-edge policy, not silent fallback. Preserve existing defaults until compatibility review. If a target cannot satisfy requested linkage or AOT profile, reject before publication. Static archive and Windows import-library outputs are distinct. An interface is a typed build artifact, not a loadable image. Separate development fast-link, release LTO, strict real-time (static or independently qualified prebound dependencies), and unsupported embedded/browser modes. Linker selection must be explicit/pinned; lld/mold where compatible, not assumed cross-platform.

## Build recipes and Zed

Zed is the package dependency authority. Use its authenticated graph and exact pins, with no ambient search or new package resolver. Extend existing recipe identity via reviewed versioned stage witnesses, not an unversioned change to #61 vectors. Distinguish interface-generation, object-code generation, final link, and deployment closure. Each stage binds actual compiler/toolchain, target/runtime ABI, edition, flags, profile, source and dependency witness. Compile stage may reuse interface-only witnesses when justified; final static link includes archive/object digest; dynamic final link includes the platform import contract and required link-time inputs; deployment always binds exact admitted shared artifacts and transitive closure. Conservative invalidation remains the fallback until proven. Dependency changes never bypass existing source authorization, cache provenance or policy verification.

## Explain mode and performance

Return actual stage dispositions (reused, rebuilt, relinked, repackaged, unsupported, failed) with reason, logical unit identity and actual counters. Separate planned from observed work; no invented cache hit or timing. Reasons include source membership, API, ABI, embedded generic/inline/constant, target, toolchain, lock, authorization, missing witness and cache miss. Invalid source is rejection, not a successful hit. Cold and warm runs must produce equivalent guest semantics and rejection diagnostics. Measure parsing, type/borrow/effect checks, IR, codegen, linker, cache admission, total wall time and startup separately; report output/closure size, peak RSS and toolchain. Compare unchanged builds, app-only edits, provider implementation edits and interface edits. No speedup promises or automatic linker/optimization changes.

## Deployment

An unchanged dynamic consumer executable may need a newly approved closure and deployment. Never equate no recompilation with no redeployment. Pass build receipts and ABI evidence to the existing deployment dependency graph; preview affected components, not an authorization to deploy. Native library initialization must not precede required admission. Runtime loading is a separate profile. No new tokens, network access, permission grants, or runtime JIT.

Acceptance: preserve #61 recipe/vector tests; add command validation and explain output tests, exact backend invocation and failure propagation, clean/incremental real guest comparison, and explicit unsupported target receipts. No implementation or benchmark evidence in this draft.

## Candidate scalar signature identity integration boundary

[Spec #718](https://github.com/atto-lang/atto-spec/pull/718) now includes an executable bounded C signature codec and golden byte/digest vector. Treat this as one candidate stage witness only. A matching scalar signature fingerprint does not establish unchanged source semantics, full native ABI, embedded dependencies or artifact provenance. Zed remains the resolver of record. Do not change #61 recipe serialization or enable cache reuse from this experimental digest; require reviewed complete stage-specific witnesses, exact authenticated resolution and independent compiler vector agreement first. A consumer may avoid compilation and dynamic relinking after a compatible implementation-only change only under those complete proofs, while deployment always re-admits the changed artifact closure. No new CLI behavior or executed build claimed.

## Executable synthetic stage witness reference

`python3 tests/linkage_stage_witness_reference.py` exhausts 3,072 consistent Boolean change masks across static and shared mode, comparing projected object/executable/deployment identity changes to explicit dependency-set predicates. It also checks incomplete 32-byte identity inputs, unsupported linkage mode, domain and order separation. This is test-only SHA-256 framing of synthetic fixed-size identity tokens, not a new production recipe schema, a Zed adapter, or a cache authorization path. Full source, lock, closure, toolchain, policy and provenance receipt validation remains required under #61 before reuse. The fixture assumes provider changes imply closure changes; it does not establish that relationship for real artifacts or authenticate input witnesses. Mixed linkage and multiple dependency edges are outside the fixture. Keep existing recipe v1 and its vectors unchanged. Actual compiler timing evidence from LLVM #2262/#2264 is separate from these test-only projections.

### Mixed linkage reference

`tests/mixed_linkage_witness_reference.py` extends the synthetic reference to two distinct ordered dependency edges, each with an explicit static/shared mode. Enumerates 20,480 consistent change masks, checks edge order and mode transitions, malformed identities and duplicate resolved edges. Assumes artifact changes imply a changed resolved artifact-closure witness and that mode-only changes with identical semantic/ABI/embedded witnesses do not affect object code. Real PIC/codegen changes must be reflected in toolchain/profile witnesses; mode switching is not universally object-compatible. Not a Zed resolver or production cache key, no receipt authentication or arbitrary graph support. Actual test execution pending.

### Bounded mixed snapshot publication

`tests/mixed_snapshot_model.py` explores a static and a shared provider with three monotonic revisions each, one prepared snapshot, and the static revision embedded in a candidate executable. Local exact blob `4faac6194784b72dfc285e6325e5079f229337eb`: four tests pass; 78 reachable states, 222 transitions, nine eligible publications. Mutants that omit the current-snapshot check or the static relink check reach counterexamples. Shared-only updates permit reuse of the static-linked executable after a fresh plan. This abstract model assumes immutable shared revision per fresh execution and atomic transitions; it is not a filesystem transaction, concurrent deployment or authorization proof. Existing Zed closure/materialization receipts and leases remain required. Real mixed-provider execution is separately recorded in LLVM #2266.
