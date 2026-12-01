# D002: The core's continuations are bare numbers

- **Kind:** complexity
- **Where:** `jig-domain-core/src/routing/flight.rs`, `jig-domain-core/src/routing/run/claim.rs`, `jig-domain-core/src/routing/run/delegation.rs`, `jig-domain-core/src/engine.rs`, `jig-domain-core/src/vocabulary.rs`, `jig-domain-core/src/lib.rs`
- **Seen:** 2026-10-31 at `c30cf6a03`, in the jig code-quality review (T7, A1 F1, F5; order of work, item 9)
- **Seen:** 2026-10-31 at `1b5c98834`, in the quality run's debt list (item 9)
- **Checked:** 2026-12-01 at `252738902f`
- **Value:** high (fewer maps and `unreachable!` arms in the core; one lookup per answer)
- **Size:** L
- **Status:** kept (paid by goal 19177, `jig/docs/design/domain/engine/continuations.md`; the file stays while temper/docs/design/draft/jig-domain-api.md cites its path, and goes with that draft)
- **Paid when:** a child's answer finds its continuation by one typed lookup; no `Map<u64, u64>` keyed by task stands for a pending claim, and no loop over `flights` searches for one.
- **Measure:** two counts in `jig/crates/jig-domain-core/src` outside tests, each to 0: `rg -ow 'claiming|procedure_creation_token|watch_token|take_settings_offering|RESUME_START|PUBLIC_RESUME_START' jig/crates/jig-domain-core/src -g '!**/tests/**' -g '!**/tests.rs' | wc -l`, the claim's table keyed by task, the slab's searches by another name and `Resume`'s ranges (34 at `252738902f`); and `rg -o 'Work::Event' jig/crates/jig-domain-core/src -g '!**/tests/**' -g '!**/tests.rs' | wc -l`, the core's entrance carried as its own work (212 at `252738902f`).

## What

The quality run added `flights: Slab<flight::Flight>` (`lib.rs`), so part of this was paid.
What remained at `252738902f`:

- `claiming: Map<u64, routing::run::claim::Pending>` keyed by task number: the tasks child's
  `Done` and `Refused` tried their token against the slab, then as a task's number against the
  claim's table (`routing/task/done.rs`, `routing/task/refused.rs`);
- flights found by walking the slab for another name: a procedure step's holdings by task and
  step, a watch by its party's watcher, a settings offering by its request (`routing/flight.rs`);
- `Resume` dispatched by its token's range to three tables, the hosts', the public reads' and the
  start's (`engine.rs`);
- `Work::Event(CoreEvent)` carrying the core's entrance as its own work (`vocabulary.rs`).

## Why it matters

"Child X answered request R, so continue R" is the core's central step. Without a type
for it, every map that holds a continuation needs its own fallback and its own
`unreachable!` arms (D017), and a token can be tried against the wrong map.

## What pays it back

The flight slab's id as the only reply token, holding the continuation's data per kind;
the claim and procedure holdings moved into it; the core's own work apart from its entrance.
Helps D003 and D017.
