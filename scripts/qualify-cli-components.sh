#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Public launcher and component-adapter qualification, not release/guest parity.
# An empty test selection is not evidence: use named integration test targets.
cargo test --locked -p oreslang-cli --test coverage_build --test gen --test test_subcommand --test check
cargo test --locked -p oreslang-cli --lib components::tests
cargo test --locked -p oreslang-cli --test managed_toolchain -- --ignored --nocapture
