# Atto CLI components

A release can embed a catalog for its exact launcher version and host target.
The catalog lists concrete component versions, archive and executable lengths
and SHA-256 digests, approved download URLs, and any required compiler or
runtime. The launcher binary is the trust anchor for the catalog. Obtain it
through the approved Atto release process.

| User command | Managed executable | Backend |
| --- | --- | --- |
| `atto build` | `atto-build` | A pinned compiler implementing the current function-coverage Wasm profile |
| `atto run` | `atto-run` | A pinned compiler or runtime supporting the chosen profile and permissions |
| `atto index` | `atto-index` | A pinned facts producer for source operations, when supplied |
| `atto gen` | `atto-gen` | None |
| `atto coverage` | `atto-coverage` | Supplied by the coverage tool as needed |
| `atto debugger` | `atto-debugger` | Supplied by the debugger tool as needed |
| `atto debug` | `atto-debug` | Component-owned live interface |
| `atto format` | `atto-format` | None |
| `atto replay` | `atto-replay` | None |
| `atto env`, `atto venv`, `atto develop` | `atto-env` | None for environment metadata and lock verification |
| `atto analyze` | `ores-analyze` | None for the advisory lint preview |
| `atto profile` | `atto-profiler` | None for offline trace analysis |
| `atto test` | `atto-test` | Uses the same launcher when the harness invokes `atto` |

## Command inventory

The table above lists every command with an independent package in the
component catalog. Install one by its command name, for example
`atto toolchain install coverage`. `build` and `run` also provision their
pinned backend. A read-only `index` invocation can start with the index
package alone.

| Launcher command | Packaging status |
| --- | --- |
| `check` | Built into `atto`. A standalone package would need to reuse the diagnostic protocol and compiler selection. |
| `borrow-check` | Built into `atto`. It calls the separate `atto-loan-cfg-export` and `atto-cfg-ssa-check` tools. |
| `lsp` | Built into `atto`. Independent packaging would need to preserve stdio and the editor command line. |
| `doctor`, `help`, `version` | Provided by the launcher and usable on an empty component cache. |
| `toolchain list`, `toolchain install`, `toolchain import`, `toolchain verify` | Provided by the launcher to inspect, provision, and verify the cache. |

`atto debug` delegates to `atto-debug` for live debugging. `atto debugger`
analyzes captures. `atto toolchain install env` prepares all three
environment entry points. The `workspace-plan` preview consumes explicit
graphs, and `atto deploy plan` delegates to the local `atto-topology` tool.
[Command catalog and installation](COMMANDS.md),
[environment](https://github.com/atto-lang/atto-cli/pull/48),
[workspace preview](https://github.com/atto-lang/atto-cli/pull/51),
[deployment](https://github.com/atto-lang/atto-deploy.rs).

The catalog currently admits releases owned by `atto-lang`. A deployment
component from `atto-co` needs an explicit owner binding in the catalog and
validation against that package's approved release.

For each release target, qualify every listed package in a fresh cache.
Verify that first use or explicit installation adds just that command and
its declared dependencies. Repeat offline, exercise an actual operation,
and check that corrupt archives and incompatible pins fail before launch.
Run the same matrix against the published Zed coordinate before promoting
the catalog.

## Clean-machine tests

The installer suite builds the ordinary launcher with an embedded fixture
catalog. It imports Zed-format ZIPs in isolated caches, uses the real build and
run wrappers, and exercises a native fixture process for index, compiler, and
runtime behavior. It checks the cold offline error, simultaneous imports,
cache reuse without the source ZIP, source generation, MCP stdout, pinned
backends, exit status, and failure on modified archives or cached executables.
It runs in Linux and desktop CI. The public release gate still needs
first-use HTTPS installation from the real registry on each published target
and a real backend run.

```sh
cargo test --locked -p oreslang-cli --test managed_toolchain -- --ignored
```

The release workflow runs a separate suite against the catalog embedded in
the binary it will package. It installs every advertised component from the
approved HTTPS sources into a separate empty cache, checks the exact set of
installed components, and repeats installation offline. When advertised,
`atto build` must produce identical instrumented Wasm on first use and
offline with only its pinned compiler. The suite also starts a fresh MCP
session through `atto index` and repeats initialization offline. Read-only
indexing must install only index, even when source updates have a pinned
compiler. `atto gen` generates the same source on first use and offline with
only its own package installed. The environment case tests shared aliases
and rejects a changed lock. Analyzer qualification verifies the advisory
finding and exit status. Profiler qualification verifies the reported
critical path for a small trace.

```sh
ATTO_COMPONENT_CATALOG="$PWD/catalog.json" cargo test --release --locked \
  -p oreslang-cli --test release_toolchain -- --ignored --nocapture
```

For an offline rehearsal, set `ATTO_QUALIFICATION_ARCHIVES` to a directory
with the approved Zed ZIPs named by component ID, such as `index.zip`,
`build.zip`, and `wasm-compiler.zip`. The suite imports those archives and
reuses the cache offline. This rehearsal covers archive admission and cache
reuse. Use the HTTPS run to qualify distribution.

## Verification and semantic tooling roadmap

The Vow and Vera survey led to twelve proposed CLI operations in the
correct-by-construction program. Plan package admission and CLI/MCP equivalence
with the owning tooling projects. Each release case below needs an executable
provider for the operation, the same frozen input on both entry points, and
assertions on the result and any workspace changes.
[Engineering ledger](https://github.com/atto-lang/atto-tooling-conformance/issues/20).

| Planned command | End-to-end acceptance case |
| --- | --- |
| `atto inspect` | Query a typed symbol and its dependencies. Reject an ambiguous selector with a structured diagnostic. |
| `atto prove` | Prove checked subtraction for a satisfiable contract. Reject a defective implementation and report solver unknown separately. |
| `atto synthesize` | Independently verify the generated candidate against the original spec. Produce an explicit failure for an unrealizable spec. |
| `atto counterexample` | Produce a typed witness for the defective implementation and replay it against the actual backend. |
| `atto verify --incremental` | Edit a dependency that affects a proof. Confirm that required proofs are invalidated and clean and incremental verdicts agree. |
| `atto contract audit` | Accept a satisfiable contract and reject an impossible precondition that makes a proof vacuous. |
| `atto edit --semantic` | Apply a valid typed edit and reverify its affected obligations. Reject a stale revision without changing the workspace. |
| `atto proof diff` | Distinguish an equivalent rewrite from a change that weakens a postcondition. |
| `atto merge --semantic` | Reject a contract conflict across otherwise nonoverlapping edits and preserve the original tree. |
| `atto parity --verify` | Execute the same guest fixture on qualified backends, compare outcomes, and report unsupported backends explicitly. |
| `atto explain --json` | Emit the versioned diagnostic with a stable identifier and structured cause on stdout. |
| `atto spec validate` | Accept a consistent spec and reject contradictory obligations without producing a verified artifact. |

Explicit extension overrides such as `ATTO_INDEX_CLI` still take precedence.
An official component in the catalog takes precedence over sibling binaries and
`PATH`. An unmanaged extension retains its existing local lookup. Source
builds without a catalog use their built-in build and run code, and
`--compiler` continues to select an explicit compiler. Index queries can run
without a compiler. Source updates use the catalog's compiler or the user's
explicit `ATTOC` or `--attoc` selection.

The first invocation downloads a ZIP and extracts only the expected
`pkg/bin/<executable>` entrypoint. Concurrent invocations coordinate per
component and executable digest. The launcher checks cached executable bytes
before every launch. Zed-backed catalogs resolve the exact package, version,
and target through Zed's qualified binary API. The launcher checks the API
response against the release pins, then obtains the ZIP from Zed's
content-addressed artifact endpoint. It can fetch the pinned digest
directly when the registry cannot serve qualified metadata. A GitHub
Releases mirror can cover artifact endpoint downtime. The launcher prints
installation progress on stderr. Set
`ATTO_COMPONENTS_OFFLINE=1` to require a warm cache. Use
`atto toolchain list` to inspect the pinned versions and
`atto toolchain install index build run` to prepare a machine before going
offline. Preinstallation also provisions the selected commands' pinned
backend dependencies. To import a ZIP obtained from `zed-binary download`
or another trusted release handoff, use
`atto toolchain import index atto-index.zip`. Atto verifies the same
release pins and installs the archive through the same atomic cache.
Import each required component and backend for a fully offline install.
The cache is under
`$XDG_CACHE_HOME/atto` or `$HOME/.cache/atto` on Unix and
`%LOCALAPPDATA%\atto` on Windows. A digest mismatch stops execution and the
affected cache entry can be removed before retrying.

## Stage a release

1. Build and qualify each approved binary for the selected target. Build the
   standalone commands from this repository with
   `cargo build --release --locked --bin atto-build --bin atto-run --bin atto-gen --target <target>`.
   Put each binary in its own
   staging directory under `bin/`. Author its identity in `.atto.cli.toml`
   and generate the Zed projection on the target platform.

   ```sh
   cargo run --locked -p oreslang-cli --example zed-cli-manifest -- \
     packaging/components/atto-build/.atto.cli.toml > staging/.zpkg.toml
   ```

   Use the source commit and exact component version approved for that
   package. An entrypoint has to be self-contained or use runtime facilities
   provisioned on the target. The projection adds the executable suffix for
   Windows. `.atto.pkg.toml` identifies libraries and `.atto.toml`
   identifies apps and end projects.
2. From each staging directory, use the reviewed `zed-binary pack` and
   `zed-binary verify` tools for that target. A GitHub asset can carry the
   exact same ZIP as the Zed registry. Use versioned GitHub release URLs
   when offering a mirror. The Cloudflare edge provides the public package
   API and the registry artifact endpoint backed by R2. An unavailable Zed
   endpoint can fall back to an approved mirror. A metadata, length, or
   digest mismatch stops the install.
3. Create the inventory JSON for the host target. Each entry has a component
   identifier, exact SemVer, and local archive path. Set `"zed": true`
   to resolve the package by its Zed descriptor identity. Optionally list
   up to three pinned download URLs for mirrors.
   Set `compiler` for managed `build` and `run`, and for `index` when it
   should provision its own facts producer. Backend component identifiers are
   `compiler` and `wasm-compiler` (both expect `attoc`), and `runtime`
   (expects `oreslang-compiler`). Use the same dependency ID to share a
   backend between commands. For example, an index client that only offers
   offline query functionality can use the following inventory entry.

   ```json
   [
     {
       "component": "index",
       "version": "0.1.0",
       "archive": "atto-index-aarch64-apple-darwin.zip",
       "zed": true,
       "urls": [
         "https://github.com/atto-lang/atto-cli/releases/download/v0.1.0/atto-index-aarch64-apple-darwin.zip"
       ]
     }
   ]
   ```

4. Generate the release catalog on the target host and check it in at
   `packaging/components/catalogs/<target>.json`. The Rust generator hashes
   both the archive and its entrypoint, checks the Zed descriptor's version
   and target, and verifies dependency references. Inventory paths are
   relative to the inventory file.

   ```sh
   cargo run --locked -p oreslang-cli --example component-catalog -- inventory.json > catalog.json
   ATTO_COMPONENT_CATALOG="$PWD/catalog.json" cargo build --locked --release --bin atto
   ```

   The tag workflow tests and embeds a checked-in catalog for the matching
   target. Standalone component archives are staged separately from the
   launcher archive. Publish the launcher and the artifacts together only after
   the [existing binary distribution gates](DESKTOP_RELEASE.md) are satisfied.
   Use `zed-binary publish --artifact-route qualified` from the approved
   package publisher's checkout for a Zed mirror. Check that the public
   content-addressed URL serves the same ZIP to a clean client before
   including it in a release catalog.

A catalog is exact for a release. Patch updates to compatible components can
use independently versioned binaries, but require a new reviewed catalog and
launcher build. Runtime guest permissions continue to come from the run
command's explicit inputs and backend policy.

## Zed storage boundary

Atto installs through the public Zed API and artifact endpoints at the
Cloudflare edge. A publisher can keep package-specific records in its own
tenant D1 database. Shared registry state such as namespace ownership,
immutable package versions, and publication records belongs in Neon Postgres
when those operations span publishers. R2 holds the versioned artifact bytes.
The installer needs only the package coordinates and artifact pins.
