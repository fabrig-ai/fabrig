# World harnesses

`skein-world` serves two kinds of world, both following
`testing-strategy.md`. Each supplies its own fakes, translations, settings
and scenario expectations; the harness knows none of its domain policy.

The crate-root `World`, `Host` and process `Referee` drive processes through
`iterate` on skein's simulator; `real` runs the same processes over the real
ring.

Both register `HostedProgram` factories with `host`. A child needing startup
roots uses `host_roots(program, select_roots)` instead. The selector receives
the exact `Spawn` and returns named `StartupRoot { name, path }` values;
arguments and environment carry the scenario's configuration. The factory
receives `Inherited.roots`, pairing these names with fresh child-owned
`Fd`s, beside its pipes and signal source. It must copy any names it keeps
inside its construction call, so per-process memory remains accounted.

In a real world, `require_hosted` refuses spawns without a hosted factory
unless the world names the exact program bytes with `allow_native`. A hosted
factory still takes precedence. Only the host that owns a child handle can
wait on it or signal it, whether the child is hosted or native.

A simulated scenario implements `Machine::open_root(path)` to issue a fresh
directory `Handle` in its filesystem namespace and `Machine::close_root` to
roll back a partially successful startup. Normal child closes go through the
machine seam. The real world opens those same paths through the shell and
closes rollback descriptors on its shared ring. A failed root open refuses
the spawn before the factory is called. The normal lifecycle closes the
child's roots; a kill closes every descriptor still owned by the child.
Parent and child may select the same directory, but never share descriptor
ownership.

The `streams` module derives independent workload, fault, party and scheduling RNGs, each with named parts, from a world's seed (`skein/docs/design/testing/sweeps.md`, 2).

The `faults` module keeps one run's injected faults, closed intervals, struck
identities and six independent counters (`skein/docs/design/testing/sweeps.md`, 3).

The `sweep` module runs the gate's seeds, fresh campaign seeds or one replayed
seed, and names failing cases. It checks configured faults across seeds and
leaves out named combinations before injection, never findings
(`skein/docs/design/testing/sweeps.md`, 4 and 5). The mode's variables are in
[`test_env::TESTS`](reference/test-env.md).

The `domain` module is the shared machinery of domain worlds:

- `Schedule`, `Key` and latency `Span`: deterministic delivery times,
  FIFO ties, withdrawal and unique names from the world's injected seed.
- `Stage`: hands every event on with an uncapped output queue;
  the world calls the domain and manages its iteration and reclaim point.
- `Ledger`: opens requests by key and checks their one terminal obligation.
- `Trace` and `assert_replays`: compare boundary order and final outcome.
- `Referee`, `Expectations`, `Judge` and `Verdict`: scenario safety,
  liveness deadlines and immediate or scheduled fault injection. This
  observation referee is separate from the crate-root process referee.
- `domain::heap`: explicit reexports of `skein-heap`'s existing `Counting`,
  `Meter` and `Measured`; there is one allocator implementation.

`inspect` supplies frozen component records and shared wait and table checks,
filled by each component's own adapter (`skein/docs/design/testing/inspection.md`).

These helpers are ordinary Rust used only by tests. The world supplies
clock values, limits and observations, bounds the work it scripts and
checks quiescence. No helper performs IO or reads a clock.

The referee regressions and utility contract tests are under
`tests/world/tests/suite/domain_{referee,utilities}.rs`:

```sh
cargo nextest run -p skein-world-tests --test suite -E 'test(domain_referee::) | test(domain_utilities::)'
```
