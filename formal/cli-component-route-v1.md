# Generic component route v1 — reference proof

This solver model is a small reference for the existing public launcher's generic extension selection, local candidate retry and exit-code normalization. It is not a replacement for existing resolver work (#40), not an installation, OS, cache or authentication proof, and not production refinement evidence. Scope: override is absent, empty or configured; recursion marker and catalog entry are boolean; local event is not found, other failure or completed child. Signed 32-bit child status and absent status are modeled separately.

The nine violation queries must be UNSAT, and four reachability controls must be SAT. Run `z3 -smt2 formal/cli-component-route-v1.smt2 | diff - formal/cli-component-route-v1.expected`. Existing component tests and actual launcher/child integration remain independently required. No claim that an arbitrary backend or archive is safe.
