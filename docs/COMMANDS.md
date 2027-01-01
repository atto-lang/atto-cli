# Atto command catalog and installation

The public CLI and shipped component executables are Rust programs. Use `atto commands` or `atto commands --json` (schema `atto.command-routes.v1`) to inspect the top-level Rust command inventory without installing anything; `atto --help` describes the parser. Delegated components own their subcommand trees; `atto <command> --help` is the authoritative component help when installed. The list below distinguishes implemented routes from planned commands, not a promise that a release exists for every package.

| Command | Executable | Component repository | Known subcommands / scope |
|---|---|---|---|
| atto build | atto-build | atto-build.rs | current function-coverage Wasm profile; source fallback |
| atto run | atto-run | atto-run.rs | permissioned execution; source fallback |
| atto gen | atto-gen | atto-gen.rs | module, actor; dry-run/check |
| atto test | atto-test | atto-test.rs | test files, race/fuzz options |
| atto index | atto-index | atto-index.rs | update, pr, local query, serve, mcp (component version determines availability) |
| atto coverage | atto-coverage | atto-coverage.rs | list-maps, serve, mcp |
| atto debug | atto-debug | atto-debugger.rs | live debugger interface; component-owned help |
| atto debugger | atto-debugger | atto-debugger.rs | summarize offline captures |
| atto format / atto fmt | atto-format | atto-format.rs | source formatting and read-only checks |
| atto analyze | ores-analyze | atto-static-analysis.rs | advisory lint and compiler-fact analysis |
| atto profile | atto-profiler | atto-profiler.rs | offline trace analysis, web view, Studio descriptor, MCP |
| atto replay | atto-replay | atto-replay.rs | saved-transcript comparison, not live runtime replay |
| atto deploy | atto-deploy | atto-deploy.rs | build, inspect, stage, traffic, canary, rollback, promote, abort, receipt; running native processes of the LLVM and Cranelift compilers, here or through ssh |
| atto deploy plan | atto-topology | atto-deploy-stack.rs | local advisory plan, --live where supported |
| atto check | atto | atto-cli; atto-check.rs extraction planned | compiler check |
| atto borrow-check | atto | atto-cli | compiler CFG and external verifier orchestration |
| atto lsp | atto | atto-cli | --stdio |
| atto doctor | atto | atto-cli; separate atto-doctor.rs probe | compiler configuration; `--inventory`, `--json`, `--require BACKEND` |
| atto toolchain | atto | atto-cli | list, install, import, verify |
| atto commands | atto | atto-cli | read-only route inventory; `--json` |
| atto help, atto version | atto | atto-cli | built-in |
| atto env / atto venv | atto-env | atto-venv.rs | environment metadata, locks, and execution through an explicit executable |
| atto develop | atto-env | atto-venv.rs | shares the `env` component and forwards `develop` |

Independent packaging for check, deploy and LSP remains planned. See [Component releases](COMPONENT_RELEASES.md) for the semantic tooling roadmap.

## Installation

First install a qualified Rust launcher. The Homebrew formula generator and approved release artifacts are described in [DESKTOP_RELEASE.md](DESKTOP_RELEASE.md). A public tap and release must exist before the documented future brew install command works; no tap or production release is created by this change. No public release or Homebrew tap was present at the audit date. Once a qualified formula is published at the canonical tap, the intended installation is `brew install atto-lang/cli/atto`; the exact tap and formula name require publication and clean-machine qualification. This is not an available command yet. For source development, from an approved checkout:

```sh
cargo install --locked --path crates/oreslang-cli --bin atto
```

Source builds may lack a managed catalog. With a catalog-bearing release:

```sh
atto commands
atto toolchain list
atto toolchain install index debug test env analyze profile
atto index --help
atto debug --help
atto test --help
atto env --help
atto profile analyze trace.json
```

The first use of a managed command can fetch the exact pinned component automatically; preinstall is optional. The release catalog binds host target, version, approved URL, archive and executable SHA-256, and required backend. A missing managed package is not made available by naming it in the command inventory. Explicit local overrides and unmanaged sibling/PATH lookup are developer compatibility routes, not verified release admission.

For curl-based offline import, download an approved component ZIP from its exact versioned release URL shown in the trusted catalog or release documentation; do not execute an arbitrary downloaded shell script. For example, after setting APPROVED_COMPONENT_URL to the catalog's exact HTTPS archive URL:

```sh
curl --fail --location --proto '=https' --proto-redir '=https' --output atto-index.zip "$APPROVED_COMPONENT_URL"
atto toolchain import index atto-index.zip
ATTO_COMPONENTS_OFFLINE=1 atto index --help
```

The Rust launcher verifies the pinned archive and executable bytes before installation/use. Import pinned backend dependencies separately when needed. Homebrew and curl are distribution tools, not alternate Python command implementations. No unpinned curl-to-shell bootstrap or release publication is claimed.
