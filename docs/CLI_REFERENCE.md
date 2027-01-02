# Atto CLI command and option reference

This document describes the current launcher parser and routes. It distinguishes built-in launcher commands from delegated extensions and preview/proposal interfaces. A registered route does not prove that a component is installed, release-qualified, or supports every operation on every backend.

The broader component command/option inventory is being maintained in the [central CLI recovery reference](https://github.com/atto-lang/atto-cli-spec.md/pull/6), including nested component commands, recovered historical proposals, and explicit documentation gaps. Keep this launcher reference and the central registry synchronized.

## Top-level command inventory

| Command | Syntax | Ownership and status |
|---|---|---|
| check | atto check FILE... [OPTIONS] | Built into launcher; invokes compiler check. |
| run | atto run FILE [OPTIONS] | Built into launcher; permissioned compiler/runtime dispatch. |
| build | atto build FILE --coverage=functions -o WASM [--compiler PROGRAM] | Built-in/managed wrapper; built-in fallback is experimental single-file function-coverage Wasm only. |
| borrow-check | atto borrow-check SOURCE [--exporter PROGRAM] [--checker PROGRAM] | Built-in orchestration of experimental compiler CFG exporter and Rust verifier. |
| test | atto test [COMPONENT-ARGS...] | Delegates to atto-test. |
| gen | atto gen [COMPONENT-ARGS...] | Delegates to atto-gen. |
| deploy | atto deploy build\|inspect\|stage\|traffic\|canary\|rollback\|promote\|abort\|receipt\|changed\|plan\|release\|compare\|keygen\|sign [OPTIONS] | Change actor code in running processes, through atto-deploy. |
| deploy plan | atto deploy plan [--live] INPUT.json | Advisory actor-upgrade planning only; does not apply deployments. |
| index | atto index [COMPONENT-ARGS...] | Delegates to atto-index. |
| coverage | atto coverage [COMPONENT-ARGS...] | Delegates to atto-coverage. |
| debugger | atto debugger [COMPONENT-ARGS...] | Offline capture analysis. |
| debug | atto debug [COMPONENT-ARGS...] | Separate delegated live-debug interface. |
| env / venv | atto env [ARGS...]; atto venv [ARGS...] | venv is alias for env; delegates to atto-env. |
| develop | atto develop [ARGS...] | Delegates to atto-env with the develop subcommand. |
| format / fmt | atto format [ARGS...]; atto fmt [ARGS...] | fmt is alias for format; delegates to atto-format. |
| analyze | atto analyze [ARGS...] | Local-only ores-analyze preview route. |
| profile | atto profile [ARGS...] | Local-only atto-profiler preview route. |
| replay | atto replay [ARGS...] | Delegates to atto-replay; saved-transcript comparison, not live replay. |
| lsp | atto lsp --stdio [OPTIONS] | Built-in LSP; stdio required. |
| doctor | atto doctor [OPTIONS] | Built-in compiler and prerequisite inspection. |
| toolchain / component | atto toolchain SUBCOMMAND; atto component SUBCOMMAND | Built-in catalog/cache manager; component aliases toolchain. |
| commands | atto commands [--json] | Read-only launcher route inventory. |
| workspace-plan | atto workspace-plan --base-graph BASE.json --head-graph HEAD.json --changed-paths CHANGES.json | Unverified workspace rebuild preview; never authorizes release. |
| version | atto version | Built-in version output. |
| help | atto help [COMMAND], atto --help | Built-in help. |

The legacy oreslang executable uses the same parser. atto is the canonical developer CLI. attoc is the separate compiler executable, not a top-level atto subcommand.

## Shared check/run/lsp/doctor options

### Compiler selection

- --compiler PROGRAM selects an explicit compiler instead of automatic discovery.
- --compiler-arg ARG is repeatable and forwards a literal prefix argument to the backend. It cannot be used to pass permission, policy, build-profile, response-file, --ores-*, or scheduler-policy flags.

These compiler-selection options are accepted by check, run, lsp, and doctor.

### Permission options

check, run, and lsp support:

| Option | Meaning |
|---|---|
| --permission-check=runtime\|compile | Runtime permission enforcement (default) or compile-time rejection of statically identifiable external-I/O calls without the coarse permission. |
| --allow-all | Request all Ores-owned privileged I/O categories. |
| --allow-read[=PATHS], --deny-read[=PATHS] | Filesystem read roots. |
| --allow-write[=PATHS], --deny-write[=PATHS] | Filesystem write roots. |
| --allow-net[=HOSTS], --deny-net[=HOSTS] | Network hosts/endpoints; scoped values may include HOST:PORT. |
| --allow-env[=NAMES], --deny-env[=NAMES] | Environment-variable names. |
| --allow-run[=COMMANDS], --deny-run[=COMMANDS] | Child-process command names. |
| --allow-sys[=KEYS], --deny-sys[=KEYS] | System/process information keys. |
| --allow-ffi[=PATHS], --deny-ffi[=PATHS] | Native FFI library roots. |
| --allow-import[=PATHS], --deny-import[=PATHS] | Runtime/hot-code import roots. |
| --no-prompt | Explicitly disallow permission prompts. |

A bare optional-scope flag means the entire category, e.g. --allow-read. A scoped value must use equals syntax, e.g. --allow-read=./data,/tmp/shared. A following positional source path is not consumed as the scope. Explicit denies override allows. These are launcher request/forwarding contracts; actual enforcement is backend/runtime-specific and unsupported grants must fail closed.

### Build profiles

check and run support the following profile options:

- --release — semantic tree shaking plus runtime/metadata pruning.
- --strict-aot — closed-world full AOT: no JIT, runtime reflection, or unresolved dynamic code.
- --hard-rt — strict AOT plus no GC, unbounded allocation, or unbounded waits; requires applicable WCET evidence.
- --freestanding — forbid hosted standard-library roots and implicit OS/libc providers.

--release, --strict-aot, and --hard-rt are mutually exclusive. --freestanding is orthogonal. A backend must honor a requested profile or reject it; parser acceptance alone is not proof that a backend enforces it. --hard-rt is not a blanket hard-real-time guarantee.

## Command-specific launcher options

### check

    atto check FILE... [--format human|json|jsonl]
        [--diagnostic-profile portable-jsonl-v1]
        [--compiler PROGRAM] [--compiler-arg ARG]...
        [PERMISSION-OPTIONS] [BUILD-PROFILE-OPTIONS]

- One or more input files are required.
- --format selects human (default), JSON, or JSONL diagnostics.
- --diagnostic-profile portable-jsonl-v1 opts into a restricted structured diagnostic transport. It requires an explicit absolute --compiler, default runtime-only permission policy, no additional grants, no build profile, and no compiler prefix arguments. It is not a full general-purpose type-check mode.
- Check verdicts are Accepted (exit 0), Rejected with a recognized compiler diagnostic (exit 1), or NoVerdict (exit 2). Missing compiler, unsupported profile, abnormal exit, or unrecognized diagnostic is NoVerdict, not proof of invalid source. See the central check-verdict-v1 specification.

### run

    atto run FILE [--compiler PROGRAM] [--compiler-arg ARG]...
        [PERMISSION-OPTIONS] [BUILD-PROFILE-OPTIONS]

Exactly one source file is required. The launcher selects the compiler/runtime, forwards profile and permission policy, and preserves the child outcome. Source files may use canonical .atto or compatible legacy .ores extensions.

### build

    atto build FILE --coverage=functions -o WASM [--compiler PROGRAM]

The built-in fallback requires exactly one source file, explicit --coverage=functions, and a new output path via -o/--output. --compiler optionally selects the trusted compiler. Existing output is never overwritten. This fallback is an experimental restricted synchronous scalar function-coverage Wasm profile, not general project compilation, generic build profiles, or automatic coverage/test orchestration.

### borrow-check

    atto borrow-check SOURCE
        [--exporter PROGRAM] [--checker PROGRAM]

Defaults are atto-loan-cfg-export and atto-cfg-ssa-check. The command runs the compiler-owned typed CFG exporter and streams its bounded manifest to the independent Rust verifier. This is an opt-in diagnostic-only, restricted CFG/SSA check, not a complete proof of lifetimes, exceptions, actor ownership, or guest code emission.

### deploy

    atto deploy inspect [--cohort C]
    atto deploy build --source FILE [--compiler COMPILER] [--out DIR]
    atto deploy stage --cohort C --source FILE [--compiler COMPILER]
    atto deploy stage --cohort C --image FILE --sha256 HEX
    atto deploy traffic --cohort C --percent N
    atto deploy canary --cohort C --steps 1,10,50,100 --samples N --step-timeout SECS
    atto deploy rollback|promote|abort --cohort C
    atto deploy receipt --cohort C --operation ID
    atto deploy changed --service NAME --source NEW.atto
    atto deploy changed --from OLD.atto --source NEW.atto
    atto deploy plan --from OLD.atto --source NEW.atto --compiler COMPILER
    atto deploy release --service NAME --from OLD.atto --source NEW.atto --compiler COMPILER
    atto deploy compare --cohort C --samples N [--every K] [--wait SECS] [--source FILE --compiler atto-cranelift]
    atto deploy keygen --out FILE --name NAME
    atto deploy sign --key FILE --cohort C --sha256 HEX

These commands change the code of live actors in running processes, through their control sockets (`--socket PATH`, or `--socket HOST:/PATH` through `ssh`, repeated for several, or `ATTO_DEPLOY_SOCKET`). `COMPILER` is `atto-llvm`, `atto-cranelift`, `atto-java` or `atto-net`, the one that built the program. `canary` with several sockets decides once for all of them. `changed` names the actor types in a new source that differ from what the processes run, or from an older source with `--from`; it changes nothing. `plan --from` prints the order in which changed types can switch, from two sources and without talking to a process; `release` takes those steps in the running processes. `compare` handles some live messages a second time with the new version, in a hidden copy of the actor, and counts what differs; no actor changes its version. `keygen` and `sign` talk to no process: they make a key, and sign an image for processes that take only signed ones. The launcher forwards these commands unchanged to the separately installed `atto-deploy`; `ATTO_DEPLOY_CLI` selects another executable. Exit status: 0 done, 1 refused, 2 nothing changed, 3 unknown because no reply came back, 4 only some of several processes changed. See the [atto-deploy reference](https://github.com/atto-lang/atto-deploy.rs/blob/main/docs/CLI_REFERENCE.md).

    atto deploy plan [--live] INPUT.json

Without `--from` or `--source`, `plan` produces an advisory actor-upgrade plan from a supplied supervisor snapshot. --live asks the topology extension to fetch current supervisor inventory and requires ATTO_CONTROL_URL and ATTO_CONTROL_TOKEN. ATTO_TOPOLOGY_CLI can select a local topology executable. This form does not deploy, scale, mutate a supervisor, or authorize a release.

### lsp

    atto lsp --stdio [--compiler PROGRAM] [--compiler-arg ARG]... [PERMISSION-OPTIONS]

--stdio is required. The LSP command supports backend selection and permission options; it does not accept build-profile selectors.

### doctor

    atto doctor [--inventory] [--json] [--require BACKEND]...
        [--compiler PROGRAM] [--compiler-arg ARG]...

--inventory performs source-free prerequisite PATH lookup. --json emits versioned JSON. Repeat --require for backend prerequisites; accepted backend names are forge, java, llvm, net, rust, and wasm. Requiring a missing tool returns exit 2. The inventory does not invoke a compiler, inspect compiler ABI, execute guest code, or establish runtime parity.

### toolchain / component

    atto toolchain list
    atto toolchain install COMPONENT...
    atto toolchain verify [COMPONENT...]
    atto toolchain import COMPONENT ARCHIVE

atto component is an alias for atto toolchain. install requires one or more component IDs. verify checks cached executables and pinned dependencies without downloading or installing; with no IDs it verifies every catalog entry. import admits a local archive only when it matches the selected release catalog.

Known component IDs: build, run, index, gen, test, coverage, debugger, debug, format, replay, compiler, wasm-compiler, runtime. Only components present in the embedded catalog for the exact launcher version and host target are installable. A source-built launcher may have no embedded catalog.

### commands, help, version, workspace-plan

    atto commands [--json]
    atto help [COMMAND]
    atto --help
    atto --version
    atto version
    atto workspace-plan --base-graph BASE.json --head-graph HEAD.json --changed-paths CHANGES.json

commands lists registered routes, executable names, and route classifications; JSON uses schema atto.command-routes.v1. workspace-plan reads explicit normalized graph/change JSON and emits an UNVERIFIED_INPUT_PREVIEW with rebuild and retirement candidates and release_authorized=false.

## Delegated component references

The launcher forwards component arguments unchanged. Component parser and version determine available nested commands/options. See the [central recovered command/option reference](https://github.com/atto-lang/atto-cli-spec.md/pull/6) for the expanded child-command inventory and explicit qualification caveats.

- atto test: root/effects/audit/security/anti-pattern/fuzz/race/deadlock command forms; includes --root, --effects, --effects-strict, --file, --audit, --audit-file, --fail-on, --audit-format, --security, --anti-patterns, --fuzz-profile, --seed, --cases, --timeout, --race, --trace, --logical, --model, --max-schedules, --deadlock. See atto-test.rs/docs/CLI_REFERENCE.md.
- atto gen: module NAME and actor NAME; --dir, actor --serial, --dry-run, --check. See atto-cli README and atto-gen.rs.
- atto index: update/ingest/status/resolve/describe/refs/callers/callees/paths/conditions/related/origin/descendants/slice/effects/actors/impact/context/query/aql/aql-preview/parity/parity-source/parity-declarations/pr/serve. See atto-index.rs README, src/main.rs and docs/QUERIES.md.
- atto coverage: plan-probes/verify-map/import-map/import-run/list-maps/summary/gate/qualify/qualify-semantic/mcp/run/pr/aql/query/serve. See atto-coverage.rs README.
- atto format / fmt: --dry-run, --write, --check, --stdout, --analyze, --insert-mtd, --ok-to-mod-dirty-files, --ok-to-mod-untracked-files, --ok-to-mod-outside-git, -h/--help, -V/--version. Current component main names and the expected atto-format binary/release alias need independent qualification.
- atto env / venv / develop: delegated atto-env command surface includes init/create/list/inspect/status/lock/verify-lock/exec/develop/plan/init-profile/init-toolchain/artifact import/artifact verify/sync/materialize/verify-materialized/doctor. Schema-2/3 execution remains fail-closed pending a qualified enforcement adapter.
- atto debugger: offline capture summarize example. atto debug: separate live debugging interface; full component option inventory is incomplete.
- atto replay: EXPECTED.tsv OBSERVED.tsv saved transcript comparison; 0 match, 1 divergence, 2 invalid.

analyze and profile are local-only preview routes whose option parsers are component-owned. Use component help where available; do not infer unlisted options.

## Proposed commands — not registered in the current launcher

The following names appeared in prior brainstorming or component/roadmap discussions, but are not current top-level launcher commands: init, new, add, remove, update, clean, watch, package, publish, docs, install, upgrade, task, inspect, targets. Their proposed status does not define accepted flags. A subcommand such as atto index update does not imply a top-level atto update. A separate repository/binary such as atto-package does not automatically register atto package.

## Documentation and qualification rules

Every command/subcommand/alias should record owner, exact executable, syntax, positional cardinality, options/types/defaults/required/repeat/conflicts, environment/config precedence, stdout/stderr and exit behavior, side effects, target/backend support, installation route, and source evidence. Generate help and Markdown from the owning Rust parser where possible. A new or changed flag must have same-PR docs and a parser regression. Unknown flags remain explicit documentation debt; do not guess. Help and layout checks do not substitute for real direct and launcher-mediated operations. Report PASSED, FAILED, UNSUPPORTED, NOT_EXECUTED, and INCONCLUSIVE distinctly.

This document's top-level parser inventory is source-observed. Delegated component details are sourced from each component README/reference and may still require exact parser/help and end-to-end qualification.