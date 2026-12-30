# Draft: Design native backend selection and measurement interface

Keep current atto/attoc command semantics; propose explicit target/profile selection and an opt-in machine-readable measurement mode without changing default output. Resolve backend identity, executable version, compiler tree, flags, target capabilities and artifact digest before invoking. No automatic fallback to another backend on unsupported features; emit a clear reason. Distinguish build and execution phases, cold process versus warm service and actual exit code. Test unknown backend, missing executable, mismatched capability, timeout and deterministic structured output. Integrate shared benchmark protocol, not another benchmarking engine.

## Dependencies and gates
See [syntax agreement](https://github.com/atto-lang/atto-spec/pull/522), [native analyzer](https://github.com/atto-lang/atto-static-analysis.rs/pull/13), [benchmark protocol](https://github.com/atto-lang/atto-benchmarks/pull/16) and [incremental index](https://github.com/atto-lang/atto-index.rs/pull/132). Reconcile existing work before implementation. No implemented feature or executed-test claim.
