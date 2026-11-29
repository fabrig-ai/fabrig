# waits: status

2026-11-29. Where temper's code lags or departs from [waits.md](waits.md).

- **Not yet:** 2 and 4: a change whose forge is lost or away reports no wait, so jig's `news` stands for it; its reads' count starts afresh at an outage's end; a change waiting on its repositories' fresh reads after a start reports no wait of that and has no bound (`temper-engine-domain-forge/src/waits/change.rs`, `waited`; `temper-engine-domain-forge/src/domain.rs`, `change_access_lost`) [in flight: change 23665].
- **Not yet:** 2 and 5: a landing's clock starts afresh at an outage's end and its wait names no outage; a landing waiting on its members' fresh reads after a start has no bound (`temper-engine-domain-forge/src/landing_read_wait.rs`; `temper-engine-domain-forge/src/landing.rs`, `judge`) [in flight: change 23666].
- **Not yet:** 2, 6, 7 and 8: a closer's step figure, a making's and a release's bounds and a room figure past its holders' ends run through an outage (`temper-engine-domain-forge/src/closer.rs`, `temper-engine-domain-forge/src/goal_branch.rs`, `temper-engine-domain-forge/src/domain/release_reads.rs`, `temper-engine-domain-forge/src/room.rs`) [in flight: change 23667].
- **Not yet:** 3: thing 13, a forge's fresh reads, has no code in the client's table (`temper-client-protocol-wire/src/waits.rs`) [in flight: change 23662].
