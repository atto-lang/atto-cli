# Portable batch refinement qualification

The pure shared verdict algebra has Accepted < Rejected < NoVerdict, with maximum as the join. This integration test checks the actual Rust launcher against an independent reference on every ordered nonempty batch of length one to three (155 worlds over five input classes). Each file is sent to a real explicitly selected compiler; acceptance, ASCII and Unicode-line unresolved-name rejection, unavailable scalar profile and absent input are distinguished. The report must preserve the diagnostic sequence, exact input path, severity and unresolved-name coordinates, source bytes and absence of generated artifacts. The earlier 39-world qualification is a separate historical result; the expanded suite requires fresh execution.

Run with a trusted exact-source portable compiler:
```sh
ATTO_PORTABLE_TEST_COMPILER=/absolute/path/to/compiler cargo test --locked -p oreslang-cli --test portable_batch -- --ignored --nocapture
```
The explicit required invocation must execute the ignored test. The ordinary workspace suite does not qualify this backend. No proof of full compiler semantics or arbitrary-size batch implementation is claimed. Related generated-source qualification PR #59 covers default transport and different fixtures; this is opt-in portable-profile batch refinement. Actual guest execution remains distinct.
