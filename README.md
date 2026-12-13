> **AI agent instructions (organization-wide):** Before working on code, issues, or pull requests, read and follow the [organization `AGENTS.md`](https://github.com/atto-lang/.github/blob/main/AGENTS.md), including its **merge-first stealth-development policy**. Honor any repository-local `AGENTS.md`, explicit holds, and GitHub-enforced rules.

# atto-cli

Command-line tools for building, running, testing, and managing AttoLang projects.

## Naming migration and language authority

This repository is maintained at [atto-lang/atto-cli](https://github.com/atto-lang/atto-cli); use `https://github.com/atto-lang/atto-cli.git` for Git remotes and canonical `.atto` source examples. The normative language contract is [atto-spec](https://github.com/atto-lang/atto-spec), with executable guest evidence tracked by [atto-platform-conformance](https://github.com/atto-lang/atto-platform-conformance). Follow current ownership, borrowing, effects, actor, and syntax rules there; do not infer implemented features from a README or unexecuted CI.

## Purpose

Provide a consistent CLI surface for builds, run/test workflows, and permissions.

## Repository responsibilities

- Keep interfaces, schemas, and behavior documented in a backend-neutral form where applicable.
- Use test fixtures and reproducible evidence to distinguish proposed behavior from implemented behavior.
- Record breaking changes, migration notes, and dependencies on other AttoLang components.

## Validation

Validation should rely on checked-in tests and exact-commit CI results. When reporting parity, distinguish **passed**, **failed**, **unsupported**, and **not executed**. Avoid inferring guest-runtime support from host-only tests.

## Status and development

This README records the intended role of this repository; it is not a claim of feature completeness. Consult the source tree and workflow files for actual implementation and verified build commands. Contributions should preserve compatibility with the canonical language contract.

## Ecosystem

- [AttoLang](https://github.com/atto-lang)
- [Language specification](https://github.com/atto-lang/atto-spec)
- [Cross-platform conformance](https://github.com/atto-lang/atto-platform-conformance)

## Repository ownership and contribution routing

**Belongs here:** Cross-backend user-facing build/run/test entry points, project manifests, target selection and ergonomic diagnostics.

**Belongs elsewhere:** Individual compiler backend implementations belong in atto-source.*; test harness mechanics belong in atto-test.cli; language grammar in atto-spec.

**Security and portability boundary:** Do not quietly enable network/host capabilities. Fail closed on unsupported targets; pin selected compiler, artifact and manifest provenance.

AttoLang is the canonical project name; new source, examples and documentation use `.atto` and the `atto-lang` repository organization. This README defines scope, not feature readiness.

**Acceptance:** name the exact source SHA/tree, runtime/toolchain, positive and negative checks and execution receipt before claiming support. Host-only tests and empty CI steps do not prove guest execution.

## Optional canonical Rust borrow verification (draft)

Normal `atto check program.atto` continues to rely on each compiler's own fast, in-pass ownership/borrow analysis. The new **opt-in** `atto borrow-check program.atto` command launches the compiler's `atto-loan-cfg-export` tool, requires it to successfully compile and export a bounded typed CFG, and passes that manifest over stdin to the independent canonical Rust `atto-cfg-ssa-check` verifier. Both executables are experimental in [atto-source.rs #295](https://github.com/atto-lang/atto-source.rs/pull/295) and [atto-borrow-checker.rs #42](https://github.com/atto-lang/atto-borrow-checker.rs/pull/42); they are **not yet bundled with this CLI**.

The currently supported deep-analysis profile is a limited diagnostic CFG/SSA loan oracle, not proof of whole-program lifetimes, native guest execution or production backend parity. Missing tools or unverified checks fail closed. See [deep borrow verification and CI usage](docs/deep-borrow-check.md).

## Rust toolchain doctor

`atto doctor` reports the selected compiler configuration. Use `atto doctor --inventory` for source-free prerequisite availability, or `atto doctor --json --require rust --require wasm` to require selected backend tools. Missing requested tools return exit code 2; JSON retains schema version 1 and does not expose executable paths. This mode does not launch tools, invoke compilers or establish runtime parity. The former Python bootstrap CLI is retired; use the Rust executable.

Build the launcher with `cargo build --locked --bin atto`. Run `cargo test --locked -p oreslang-cli --test doctor_inventory` for the inventory process contract. The standalone [atto-doctor.rs](https://github.com/atto-lang/atto-doctor.rs) compiler-location probe is a separate Rust extraction candidate; integrate the two Rust behaviors before removing the launcher fallback.

## Legacy provenance and transfer verification

The historical predecessor was `ores-truffle-oreslang/oreslang-cli` (Oreslang / ores-lang; historical provenance only). The current project is AttoLang and the canonical developer CLI is `atto` ([atto-lang/atto-cli](https://github.com/atto-lang/atto-cli)); the compiler CLI is `attoc` (backend-specific availability). Use those names and `.atto` in new instructions. This repository is maintained in `atto-lang`; matching names or imported history do not establish preserved numeric repository identity or code parity. Preserve working legacy `.ores` inputs and historical package/CLI aliases until compiler-backed replacements and consumers are verified. New source follows canonical `.atto` contracts.

Language build/check/execute developer CLI and compiler invocation contracts belong here; production deployment orchestration and billing do not. [atto-lang](https://github.com/atto-lang) maintains language, portable libraries and tooling; [atto-co](https://github.com/atto-co) separately governs commercial deployment, tenant infrastructure, identity, marketplace and billing. Any further original-ID transfer or commercial carve-out requires separate owner authorization and independent security review. This document authorizes no transfer or private-source mirror.

Before an authorized transfer, coordinate in [historical Oreslang migration issue #26](https://github.com/ores-truffle-oreslang/.github/issues/26) (provenance only; current organization: [atto-lang](https://github.com/atto-lang)) and review the authorized runbook. Record source/target administrators, numeric ID, exact SHA/tree, history, visibility, access, rulesets, open PRs/issues, releases, packages, consumers, CI/billing/runners, secrets, deploy keys, apps, webhooks, Pages and rollback ownership. Verify unchanged ID/history/tree and restored controls afterward; execute exact-head tests before changing consumers. Zero-step jobs are NOT_EXECUTED; host-only and source-free checks do not certify compiled guest execution or production capabilities.

## Separately installed components

Official components can be installed on first use by a launcher built with a
[release component catalog](docs/COMPONENT_RELEASES.md). Local source builds
continue to support explicit overrides and existing sibling or PATH lookup.

### Scaffold source with `atto gen`

```sh
atto gen program demo --dir src --compiler-check
atto gen module billing --dir src
atto gen actor Counter --dir src
atto gen actor SerialCounter --dir src --serial
```

The templates produce one `.atto` file and print its path. Modules and actors
capitalize the first letter of the supplied name in the declaration. The
default directory is the current directory. Generation creates a new file
unless you explicitly select replacement.
Use `--dry-run` (also `--stdout`) to preview the exact source without creating
any project files. Use `--check` to compare an existing regular file with the
deterministic scaffold. A missing or changed file returns status 2.

`--compiler-check` runs `attoc --check` before writing the file or printing a preview.
Set `ATTOC` to select the compiler or supply `--compiler PATH`, which also
enables checking. Modules and actors are checked with a temporary entry point
that uses the generated declaration. The emitted source contains only the
scaffold. Compiler diagnostics go to stderr. If checking fails, the output
path stays untouched. Generation without these flags works offline.

To inspect a generated program in AttoIndex, run from the workspace root
with a facts-v1-capable `attoc` and the index extension installed.

```sh
atto gen program hello --dir src --index-facts > hello.facts.jsonl
atto index ingest hello.facts.jsonl --source src/hello.atto
atto index describe src/hello.atto::main/0
```

`--index-facts` enables checking, requires a workspace-relative output path,
and prints the compiler's JSONL for the file it creates. It is available for
programs, whose exact source includes the entry point required by the
compiler's single-file facts mode. After editing the source, use
`atto index update .` with the same compatible compiler to refresh the
workspace index.

#### Replace a file with a checkpoint

Normal generation creates a new file. To replace an existing regular file
with a scaffold, pass `--replace`.

```sh
atto gen program demo --dir src --replace --compiler-check
```

The generator moves the live original to a uniquely named
`.atto-gen-backup-*/original` checkpoint next to the destination before
publishing. It reports the recovery path on stderr. The checkpoint keeps
uncommitted work and works inside or outside any version control system.
Generation leaves the repository's commits, index, and stash alone.
If the destination changes during generation, the command fails and
preserves the changed bytes. Symlinks and other non-regular destinations
are refused in replacement mode.

#### Complete a scaffold with a model

Create `.atto.ai.toml` at the workspace root. Set `model` to a model
installed on your local server or available through your provider's
Chat Completions endpoint.

```toml
default_model = "local"

[models.local]
endpoint = "http://127.0.0.1:11434/v1/chat/completions"
model = "your-installed-model"
timeout_seconds = 60
max_tokens = 1024

[models.hosted]
endpoint = "https://api.openai.com/v1/chat/completions"
model = "your-chat-model"
max_completion_tokens = 2048
```

`--ai TASK` opts in to a model request. Select another profile with
`--ai-model PROFILE`, or use another configuration file with
`--ai-config FILE`. Hosted endpoints require HTTPS and an exact URL match
via `--ai-endpoint URL`. If the server needs a bearer key, select its
environment variable with `--ai-key-env NAME`. The request follows the
[Chat Completions API](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create).
Use `max_tokens` for servers such as [Ollama](https://docs.ollama.com/api/openai-compatibility)
that use that field. Without either token setting, the request sends
`max_completion_tokens = 2048`.

```sh
atto gen program demo --ai 'Return the triangular number for 10.' --stdout
atto index update .
atto gen program client --dir src --ai 'Follow the error handling pattern in parse_input.' \
  --context 'src/parser.atto::parse_input/1' --index-facts > client.facts.jsonl
```

The request contains the task, scaffold, and any explicitly requested index
context. Repeat `--context` for up to four exact symbols or workspace-relative
source locations. The generator queries the existing index and checks source
freshness before sending it. Index context can include source excerpts,
coverage gaps, and uncertain facts.

The model fills the function or handler body. The generated unit must be
self-contained. `attoc --check` runs in a temporary directory before the
result is printed or written. A model failure, unavailable context, or failed
check leaves the destination unchanged. Program scaffolds can still emit
facts with `--index-facts` or use `--replace` with a checkpoint.

Install the generator ahead of time with `atto toolchain install gen` from a
release catalog that includes it. For a source checkout, build the launcher
and its sibling generator with `cargo build --locked --bin atto --bin atto-gen`.

### Coverage, index and debugger extensions

The public command is `atto coverage`. The Rust CLI launches the separately
installed coverage extension executable (internal name `atto-coverage`),
first using an explicit `ATTO_COVERAGE_CLI` override, otherwise a sibling of the
CLI executable, then PATH when the release has no managed coverage entry.
Arguments, working directory, stdio and child exit status are preserved; a
missing or interrupted extension is inconclusive (exit 2). No fallback from a
broken explicit override. Examples: `atto coverage list-maps runtime.sqlite`,
`atto coverage mcp runtime.sqlite`. Bare `atto coverage` is forwarded; the
full compile/test workflow remains pending backend support.

The same extension discovery is available for `atto index` via `ATTO_INDEX_CLI`, a sibling binary, or PATH. Both commands support the local web console (`serve`) in their respective installed extensions. No web or SQLite dependencies are linked into guest programs.

### Deployment planning extension

`atto deploy plan INPUT.json` delegates to `atto-topology upgrade-plan` from
[Atto Deploy Stack](https://github.com/atto-lang/atto-deploy-stack.rs/pull/38).
Install a build with that planner, or set `ATTO_TOPOLOGY_CLI` to its executable.
It emits advisory JSON from a supplied supervisor snapshot, including the
child roots affected by the restart policy.

`atto deploy plan --live INPUT.json` reads the exact target and candidate
descriptor from the input file. The topology extension fetches current
supervisor inventory through the read-only planning API. Set
`ATTO_CONTROL_URL` and `ATTO_CONTROL_TOKEN` for that mode, and use an extension
build with `upgrade-plan-live` support.

### Debugger extension

The same dispatcher supports `atto debugger` via the separately installed
`atto-debugger` binary (explicit `ATTO_DEBUGGER_CLI`, sibling, then PATH).
For example `atto debugger summarize < capture.tsv`. Debugger arguments are
forwarded unchanged, including `--help`, `--version`, `--` and empty arguments;
the extension owns their meaning. This command is distinct from the proposed
`atto run app.atto --debugger` runtime activation. This draft adds no listener,
remote attachment, compiler instrumentation, or runtime activation. Install only
trusted local extension binaries. Managed extensions are pinned by version and
SHA-256 in the launcher catalog.

### Experimental instrumented build

`atto build main.atto --coverage=functions --compiler /path/to/attoc -o main.wasm` invokes the explicit trusted single-file Wasm compiler with the function-coverage flag and captures its stdout. Only an artifact with the expected function inventory and dense function exports is published to a new output path. Existing output is not replaced. Full coverage, raw compiler prefixes, generic build profiles and project orchestration are not supported by this slice. Artifact framing checks are not full Wasm validation or source provenance; the collector independently validates getter signatures. No guest dependency or mandatory JIT introduced.

## Canonical CLI reference

The [CLI specification](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/README.md) is the candidate authority for the public CLI contract; [language semantics](https://github.com/atto-lang/atto-spec) remain separate. Repository, command, binary and package names are distinct.

| Public command | Owning component / current route in v1 |
| --- | --- |
| `atto build` | [atto-build.rs](https://github.com/atto-lang/atto-build.rs); built-in/managed wrapper until qualified extraction |
| `atto run` | [atto-run.rs](https://github.com/atto-lang/atto-run.rs); built-in/managed wrapper |
| `atto check` | [atto-check.rs](https://github.com/atto-lang/atto-check.rs); built-in |
| `atto gen` | [atto-gen.rs](https://github.com/atto-lang/atto-gen.rs); managed/local extension |
| `atto test` | [atto-test.rs](https://github.com/atto-lang/atto-test.rs); external harness/legacy alias |
| `atto deploy` | [atto-deploy.rs](https://github.com/atto-lang/atto-deploy.rs); launcher planning |
| `atto index` | [atto-index.rs](https://github.com/atto-lang/atto-index.rs); managed/local extension |
| `atto coverage` | [atto-coverage.rs](https://github.com/atto-lang/atto-coverage.rs); managed/local extension |
| `atto debugger` / `atto debug` | [atto-debugger.rs](https://github.com/atto-lang/atto-debugger.rs); capture extension / separate proposed integration |
| `atto env` / `atto venv` | [atto-venv.rs](https://github.com/atto-lang/atto-venv.rs); preserve `atto-env`, canonical venv proposed |
| `atto borrow-check` | [atto-borrow-checker.rs](https://github.com/atto-lang/atto-borrow-checker.rs); built-in orchestration |
| `atto lsp` | [atto-lsp.rs](https://github.com/atto-lang/atto-lsp.rs); built-in |
| `atto doctor`, `help`, `version`, `toolchain` | launcher; standalone help/toolchain candidates pending |
| `atto docs`, `atto install` | proposed components; not registered |
| `atto format` | [atto-format.rs](https://github.com/atto-lang/atto-format.rs); inventory omission in this spec revision; launcher route not qualified here |

For installed components consult their own `--help` and README for supported flags; generic dispatch forwards native arguments unchanged and the component owns parsing. For managed releases use the reviewed exact-version catalog and [component releases](docs/COMPONENT_RELEASES.md); do not infer availability from a repository or descriptor. Standalone build/run/check/gen extraction must not displace working routes before qualification. `--help-all`, JSON help, `commands` and `docs` are proposed interfaces, not promises of implementation.

### Specification and qualification

Candidate v1 sources: [commands](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/commands-v1.md), [dispatch](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/dispatch-v1.md), [manifest/distribution](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/cli-manifest-v1.md), [Rust repository layout](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/repository-layout-v1.md), [conformance](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/conformance-v1.md). These are contract requirements, not release evidence. A CLI component owns its parser; generic launcher forwarding preserves native arguments and structured stdout. Managed installation requires a reviewed exact-version catalog, verified artifacts and qualified direct/launcher operation tests; layout/help alone is not qualification. Record unsupported and not-executed cases explicitly.

### Detailed arguments and options

The merged [command reference PR #70](https://github.com/atto-lang/atto-cli/pull/70) adds [docs/CLI_REFERENCE.md](docs/CLI_REFERENCE.md) with repository-local source/README evidence and outstanding qualification gaps. The reference records observed behavior, not an installed interface. Use it alongside the [central recovered command reference PR #6](https://github.com/atto-lang/atto-cli-spec.md/pull/6). Keep the local reference and central registry synchronized; do not duplicate or independently redefine flag semantics.
