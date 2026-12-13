# Build execution scheduling oracle v1 (draft)

Companion to the Zed-first build contract, atto-spec #713, shared recipe candidates #368 and atto-cli #62 (build profiles). This is not the existing Theater workspace impact planner (#51): that planner selects units; this bounded model consumes an already selected build DAG and explores scheduling/verification outcomes. No second resolver, package lock, CLI command, or real process executor.

## Model and boundary

Four topologically numbered build jobs; every subset of the six possible forward dependency edges (64 DAGs); two concurrent worker slots. Each job is Waiting, Running, Verified, Failed or Blocked. Start only when all predecessors are Verified and capacity is available. Completion becomes Verified only on a successful abstract verification event. Failure transitively blocks downstream waiting jobs; independent work can continue. A finite state has no deadlock if terminal or if some transition is available. The model checks the worker bound, dependency ordering, explicit failure and terminal progress. It does not establish liveness under an unfair scheduler or nonterminating builds.

A separately executed local Node v22 reference traversal of the same finite transition relation returned 3,029 reachable states (summed per graph), 5,778 transitions and 508 terminal states. All three deliberate mutations were detected: premature start (dependency), failed verification accepted (verification), and missing blocked propagation (deadlock). The checked-in Rust oracle in crates/oreslang-cli/tests/build_scheduler_preview.rs encodes the same expected counts; Rust compilation, rustfmt and exact-head tests are NOT_EXECUTED. No actual compiler, artifact, storage or remote worker execution is modeled.

## Integration constraints

Validate and topologically order the actual authenticated build graph before execution. Reject cycles and absent dependencies; do not infer a complete graph from an offered completeness flag. Do not assume logical package edges are identical to stage-level recipe dependencies. Preserve #62 stage-specific invalidation and #51 workspace selection boundaries. Bind each accepted result to the exact recipe, target, builder and output identity under independently authorized verification. Use a bounded worker pool; failure cannot be treated as cache success or release blocked descendants. Preserve typed failure and reason reporting, no silent fallback.

Next model extensions: cancellation, timeouts, bounded queue, worker loss/retry and unique attempt identities, verified cache hits, atomic output publication/leases, crash recovery and actual implementation differential tests. Separate these from this finite proof boundary; no claim of unbounded correctness, security, production scheduling or backend parity.
