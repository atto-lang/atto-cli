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

### Inspect installed components

`atto component` is an alias for `atto toolchain`, preserving existing scripts.

```sh
atto component list
atto component install gen
atto component verify gen
atto component verify
```

Verification reads the selected release's cached executables and their pinned
compiler dependencies, checking the expected length and SHA-256. With no
component arguments, every catalog entry must be present and verified.
Missing or modified entries return an error; verification never installs,
downloads, removes, or updates a component. This is a cache integrity check,
not a compiler qualification or provenance certification.

### Experimental scalar schema import (host interchange only)

```sh
atto gen schema-ir user.schema.json --identity user.identities.json
atto gen schema-json user.ir.json
```

Reads two explicit local JSON files (up to 1 MiB each), prints canonical
`atto.schema-ir.scalar.v1` JSON plus a newline, and does not write files.
The identity file has `id`, `name` and `fields` (property name to stable ID).
The supported profile is one closed JSON Schema 2020-12 object with at most
256 string/boolean properties, optionally nullable, and explicit required
properties. Duplicate keys/IDs, unknown keywords, references, unsupported
types and incomplete identities are rejected, not approximated.
The reverse command emits a JSON object with `document` and `identity`;
unsupported profiles, multiple objects, or unsupported scalar types are rejected.
No identity data is dropped. Both commands write only to stdout.
This is the restricted host adapter proposed in atto-spec #684; it does
not yet emit Atto declarations, run migrations, or certify compiler support.

### Scaffold source with `atto gen`

```sh
atto gen module billing --dir src
atto gen actor Counter --dir src
atto gen actor SerialCounter --dir src --serial
```

Each command creates a single `.atto` file, using the supplied name for the
file and capitalizing the first letter in its declaration. The default
directory is the current directory. Existing files cause an error.

```sh
atto gen actor Worker --dir src --dry-run
atto gen actor Worker --dir src --check
```

`--dry-run` prints the exact source bytes to stdout and creates no files or
directories. `--check` succeeds only when the existing regular file matches
the generated bytes; a missing or changed file returns status 2. Neither mode
overwrites source, and the two flags are mutually exclusive. These commands
detect regeneration drift; they do not merge edits or update older templates.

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

### Deploying to a running process

`atto deploy` changes the code of live actors in running Atto processes, here or
on other machines. They keep their PIDs, and no new process is started.

```sh
export ATTO_DEPLOY_SOCKET=/run/user/1000/quotes/deploy.sock
atto deploy inspect
atto deploy stage --cohort quotes --image quotes-v2.so --sha256 "$HEX"
atto deploy traffic --cohort quotes --percent 10
atto deploy traffic --cohort quotes --percent 100
atto deploy promote --cohort quotes
```

`stage` and `canary` also take `--source quotes.atto` in place of `--image` and
`--sha256`, and build the version first. If the program has general actors, add
`--compiler` with `atto-llvm`, `atto-cranelift`, `atto-java` or `atto-net`. Each
actor type is then a cohort with the name of the type.

`canary` does the last three steps by itself: it raises the traffic while the new
version works, then promotes it, or rolls it back. Repeat `--socket` to change
several processes with one command. `--socket web1:/run/quotes/deploy.sock` reaches
a process on another machine through `ssh`.

With several `--socket` options, `canary` decides once for all processes: one that
fails takes the version back from all of them. Keep the command running. If it
stops, every process rolls back by itself when its step runs out of time.

`rollback` sends every actor back to the current version, `abort` drops the new
one, and `receipt` shows what an earlier operation did. The launcher forwards
these commands to [atto-deploy](https://github.com/atto-lang/atto-deploy.rs),
which you install separately: it uses `ATTO_DEPLOY_CLI`, then a sibling binary,
then `PATH`. Arguments and the exit status pass through unchanged. Exit status 3
means that no reply came back and the change may have run.

The target must be a running program of the LLVM, Cranelift, .NET or Java compiler
that opens the [deploy control socket](https://github.com/atto-lang/atto-source.llvm/blob/main/docs/ATTO_DEPLOY_CONTROL_V1.md).
A promoted version survives a restart if the host gives that socket a store.
`--source` works for all four. For Java it takes ordinary actors, not HTTP actors.

A process that was started with a file of trusted keys takes only signed versions.
`atto deploy keygen` makes a key, and `stage --sign-with deploy.pem` signs with it.

`atto deploy changed --service shop --source new.atto` names the actor types in a
new source that differ from what the running processes use. It changes nothing.
It works for programs with general actors. For processes built
by an older compiler, `--from old.atto` compares two sources instead.

`atto deploy plan --from old.atto --source new.atto --compiler atto-cranelift` says
in which order the changed types can switch, so that no actor gets a message it does
not know. `atto deploy release --service shop` with the same options carries that
order out in the running processes. Both work with all four
compilers.

### Deployment planning extension

Without `--from` or `--source`, `atto deploy plan INPUT.json` delegates to `atto-topology upgrade-plan` from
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
| `atto deploy` | [atto-deploy.rs](https://github.com/atto-lang/atto-deploy.rs); `plan` uses atto-topology |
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

For the delegated command catalog and component installation routes, see [Command catalog](docs/COMMANDS.md).
