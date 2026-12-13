# hosts: status

2026-12-13. Where smith's code lags or departs from [host.md](host.md).


Section 2 has no known gap in carrying a usable program check's optional
email alongside its state.

Section 2's list read has no known implementation gap: the host starts
the agent with the grant on stdin, bounds and cancels it, and answers
after the child settles, without taking a run slot.

- **Not yet:** 1, 3: the agent spawned in a contained tree with its view, its own
  trees inside it, and proved empty: `smith-host-protocol/src/process.rs`
  spawns a plain child with three pipes.
- **Not yet:** 3: a failed opening goes up without its exit (`smith-host-protocol/src/process.rs`, `ProcessEvent::Unspawned`) [in flight: change 40508].

Section 5.3 retains version-7 opening context in its bounded turn body;
version-6 local layout fingerprints keep the existing older-store refusal.

- **Departs:** the local host sets one token tag by hand.
