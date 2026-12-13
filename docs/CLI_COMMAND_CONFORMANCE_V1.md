# Shared CLI command qualification

Run `bash scripts/qualify-cli-components.sh` at the exact launcher source checkout. This gate reuses existing independent regression suites and the clean-cache managed fixture lane; it does not replace workspace CI or release qualification.

| Command | Executed contract |
|---|---|
| build | fixture compiler output validation; no overwrite or accidental execution |
| run | argument and permission forwarding, pinned runtime and child exit |
| gen | deterministic generation, invalid path rejection, no overwrite |
| test | external runner argument forwarding, missing runner and finding versus inconclusive outcomes |
| managed provisioning | existing catalog validation, atomic import/cache/offline behavior and exact dependency routing |

The test runner fixtures are subprocess controls, not evidence of a full test engine or real compiler guest execution. The managed build/run lane uses bounded fixture compiler/runtime components, not all actual backends. Release qualification still requires actual component artifacts, registry access and supported real guest operations. Keep the existing full-workspace tests and existing named source checks; do not infer a pass from no runner or skipped tests.
