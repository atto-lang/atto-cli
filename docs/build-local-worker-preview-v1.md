# Local worker direct-child experiment v1

Draft companion to build-worker-retry-oracle-v1.md. Adds an executable Rust integration-test harness for a trusted synthetic child: the test binary itself, with exact fixture selection, explicit argv, isolated temporary cwd, env_clear, null stdin, bounded stdout/stderr capture, monotonic elapsed deadlines, cancellation injection, explicit exit classification, and direct-child wait after kill. No production compiler or untrusted command execution; no shell, registry or network access is needed by the fixture. Uses the existing locked tempfile dependency.

Executed independently in local Node v22.16.0 on Linux: six synthetic subprocess experiments passed (literal argv / cleared environment / cwd, nonzero exit 7, bounded stdout, bounded stderr, deadline and cancellation, with direct-child close after termination). This was an independently written ad hoc Node experiment, not a run of the Rust source. Six Rust behavior tests plus fixture entrypoint are authored but NOT_EXECUTED; cargo/rustc/rustfmt unavailable in the session. Node uses event-loop timers; Rust uses a polling preview. Neither approach qualifies a production worker.

## Explicit exclusions / next gates

- This fixture never launches children of its own. Real builds can create descendants, hold inherited pipes, ignore shutdown or run on remote hosts. Require platform-qualified process-tree containment and verified physical retirement before retry or slot release. Uncertain retirement is quarantined, not success. Do not reuse the harness for arbitrary commands.
- A cleared environment and explicit cwd are not filesystem, resource, clock or network isolation. Production hermetic execution needs a separately verified restricted executor profile; unsupported profiles fail closed.
- Captured bytes are limited per stream; actual produced bytes and CPU/time are not proven bounded. Add enforced total budgets, bounded pipe teardown, process-group/job containment, and explicit failure policy for kill/wait errors before real build integration.
- Exit zero is only process completion. Output identity, expected recipe, authenticated receipts, publication and dependency readiness are separate gates. Do not expose an unverified output.
- The synthetic cancellation timer is not a public cancellation API. Real cancellation, deadlines and completion need a documented linearization policy, attempt identities and physical retirement evidence. Test races, spawn failure, worker loss, descendant cleanup and actual process-level crash recovery.
- Use Zed's authenticated dependency closure as input; do not resolve or fetch dependencies in the worker. No change to existing public CLI behavior, dependency lock or deployment authority.
