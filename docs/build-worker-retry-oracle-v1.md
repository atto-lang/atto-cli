# Build worker retry and cancellation oracle v1

Draft companion to build-scheduler-oracle-v1.md; no actual process execution, cancellation API, remote workers or artifact verification is implemented. Atto owns execution of admitted recipe graphs; Zed retains package resolution. Build profile stages (#62) and workspace impact (#51) remain separate.

Three topologically numbered jobs, all eight forward-edge graphs, two physically occupied worker slots, at most two attempts per job. Phases: Waiting, Running, Draining, Verified, Failed, Cancelled, Blocked. Model transitions:
- dispatch only after verified predecessors and available capacity; increment attempt identity;
- accepted verified success or ordinary failure includes a physical retirement acknowledgement in this abstraction;
- timeout/loss fences the attempt and enters Draining, retaining capacity; a separate physical retirement event permits retry or terminal failure;
- cancellation of a waiting job is terminal; cancellation of a running/draining job retains the slot until retirement and prevents retry;
- old attempt completion while a retry runs, or current completion while draining, is ignored;
- failed/cancelled/blocked predecessors block dependent waiting jobs.

Finite reference traversal in JavaScript, executed in the connector runtime: 7,011 states, 25,325 transitions, 1,219 terminal states summed across eight graphs. All three intentional mutations detected: early capacity release, retry bypassing retirement, stale completion acceptance. Rust integration-test oracle is authored, NOT_EXECUTED. Results are model evidence only. No real worker liveness, process-tree containment, remote partition recovery or actual result authentication is established. Self-loop ignored results are not counted as progress.

Production requirements: unique scoped nonrepeating attempt IDs, expected recipe/target and authorized worker binding, verified output and physical retirement receipts separated unless proven atomic, deadlines on monotonic clock, explicit unknown/quarantined outcomes when remote retirement cannot be proven, bounded cleanup budget, no retry or slot reuse on timeout alone. A lost worker may need external fencing/termination; expiry is not proof of physical retirement. Cancellation must not revoke a completed verified artifact that is independently leased. Persist or fence attempt identities across crash/restart; no counter wrap or replay. The model assumes terminal verification is immutable and valid; it does not verify actual receipt provenance.

Next: durable atomic store publication and concurrent reader lease admission, then real local-worker adapter and differential tests with injected timeout, failure and cancellation. Do not enable public CLI or shared artifact reuse based only on this oracle.
