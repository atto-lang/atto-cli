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
| `atto coverage` | `atto-coverage` | Supplied by the coverage tool as needed |
| `atto debugger` | `atto-debugger` | Supplied by the debugger tool as needed |
| `atto test` | `atto-test` | Uses the same launcher when the harness invokes `atto` |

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
   wrappers from this repository with
   `cargo build --release --locked --bin atto-build --bin atto-run --target <target>`.
   Each wrapper is a standalone executable. Put each binary in its own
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
