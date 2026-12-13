# Command and option reference

The canonical command-contract recovery is [atto-cli-spec.md #6](https://github.com/atto-lang/atto-cli-spec.md/pull/6). The candidate includes a source-grounded launcher table and historical command/flag proposals; it is not a release inventory.

Current Rust launcher parser: `check FILE... --format human|json|jsonl`, `run FILE`, `build FILE --coverage=functions -o WASM [--compiler PROGRAM]`, `borrow-check SOURCE [--exporter PROGRAM] [--checker PROGRAM]`, `deploy plan [--live] INPUT.json`, `lsp --stdio`, `doctor`, `toolchain list|install|import`, `version`, help. Test/gen/index/coverage/debugger delegate arguments to their owning component; see [component releases](COMPONENT_RELEASES.md). The public format/debug/env routes are not in inspected main; do not claim they work. Scope-specific parser options and exact blob references are in the central candidate.

Check/run support `--release`, `--strict-aot`, `--hard-rt` mutually exclusive, and `--freestanding`; check/run/lsp support `--permission-check=runtime|compile`, `--allow-all`, `--no-prompt`, scoped allow/deny pairs for read/write/net/env/run/sys/ffi/import. Bare scope means category-wide; use equals for scoped lists. Check/run/lsp/doctor accept `--compiler PROGRAM` and repeatable `--compiler-arg ARG`. Scheduler policy is currently rejected in raw compiler args and not admitted as first-class RunArgs; historical scheduler proposal is in central recovery.

Historical candidates: workspace-plan #51, component verify #57, gen schema-ir #58, compiler-check #60, Zed-first workflows #61/#62, portable diagnostic profile #65, debug #42 and env #48. Install only qualified components via current catalog; Homebrew/curl distribution documentation remains pending actual approved release channels. Do not present guessed install URLs as valid.

Central recovery: [atto-cli-spec.md #6](https://github.com/atto-lang/atto-cli-spec.md/pull/6). Source inspection only; binaries and CI not executed in this pass. Do not infer release qualification or backend parity.
