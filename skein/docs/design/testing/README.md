# Testing skein

## Purpose

How skein tests the kit, and what it supplies every tree's tiers: [the testing strategy](../../foundation/testing-strategy.md) applied to io, the machines and the loop, with the simulator, harnesses and examples other trees' worlds stand on. It serves whoever writes skein's tests, and a service writing its own tiers on skein. The shared LLM, forge and checkout fakes are the [fakes](fakes/README.md) sub-area.

## Ideas

- **skein tests the kit:** its tiers stop at io under the echo example and at a browser under the UI example. A service's domain, protocol layer and fakes are tested in its own tiers, which stand on skein's and don't retest them; a failure there that comes from io, a machine or the simulator is reproduced in skein's tier and fixed there.
- **Each part has its tier:** lib in step tests; each machine (HTTP, event streams, JSON, TLS, the channel) alone in machine worlds; machines stacked in protocol worlds, joined by bytes cut at random; io over the simulator with a scripted owner in io worlds; the loop in simulated worlds of the examples; the ring in the real loop and the conformance suite; Chromium in the browser tier.
- **The simulator** plays the kernel, not the program: a backend of the kernel boundary for every process of one world, offering each the shell's submit and reap. It never calls a service; the world calls each `iterate`. Every choice comes from one seed and every submission and completion goes into a trace, so a failing seed replays; a broken rule of the boundary fails the world. What a program does is the embedder's fake machine.
- **The simulated world** is a product, not a test kit: processes each a shell `Host`, the fake machine behind the simulator's seam, the clock. A step is one iteration of every live process; time moves only when the world is idle; input enters between steps; it judges nothing. Two loops run it: the world harness's, and a playground's in a browser.
- **The minimal fake machine:** a few files beneath a root, resolved as `openat2` beneath it, refusing what Linux refuses in Linux's order; programs that echo, exit, never exit or fork; the reach probe, and Landlock honoured as Linux would. It stays that small: a service's fake machine is the service's.
- **The world harness** runs the simulated world with a scenario's referee, the trace, the heap at every iteration and the settled world's invariants; the same loop on the shell's ring and real clock; and an end-to-end kit for shipped binaries. It hosts the `Host` a service's `main` drives, calls each hook where `drive` does, tells a starved real run from a slow one, and ends every fixture with its test.
- **The counting allocator** counts each thread's heap; a meter holds a step's peak under its scenario's named ceiling with headroom. Exact checks (zero after release, a byte price) are contracts; ceilings move by hand, never by a type's size; reuse is counted, never read from an address.
- **Sweeps:** a seed splits into independent streams; a ledger records each fault injected, and a sweep fails when a fault it configures never fell in the gate's seeds; cases come through one seam, at the gate, in a campaign or in a replay. An exclusion names its ignored scenario and the work that fixes it, and acts before a fault is injected, never on a finding.
- **Inspection:** a world reads a component's frozen state through an adapter in a kit of the component's tree, as skein's records of waits, bounded tables and relations, and checks at its driver's quiet point that every wait has a live wake, every entry is released by its own rule, and every related record is matched or a named skew.
- **Checks counted:** a shared helper counts the seeds, mutations and store checks it ran, so lost coverage shows while tests pass.
- **Conformance:** one suite of scenarios over a small backend interface runs against the simulator, on calm and fault seeds, and against each real backend (the ring; readiness through epoll and kqueue). What is Linux's alone is checked by name, on Linux.
- **The browser kit** drives headless Chromium over the DevTools protocol on the child's pipes, as a step machine. A test finds by role and accessible name, presses only what is on screen, enabled and uncovered, waits by deadline, and gets trouble reported, never judged. A fake browser in a machine world holds the kit; real Chromium holds the fake.
- **The examples** exist to be tested and copied. The echo is laid out as a service is: domain, protocol layer, service and shell, a crate each, with a fake client that is a step machine; the UI example is an application's view, browser shell and server. Before code come the sized wire protocol, the limits, the entities and the state machines; the service and its `main` come last. What a service finds missing goes into skein first.
- **The portable target:** what a playground's world links builds for `wasm32-unknown-unknown`, linted at the gate, run nowhere there; what reads the system is fenced by `cfg`, never a feature. Test kits stay native.

## Invariants

- A replaying tier replays a seed to the same trace and state digests; TLS worlds don't, since rustls draws from the kernel, so a campaign lists only cases that replay.
- A step fails only on a broken contract; the harness fails a world that doesn't settle within its steps, or idles unsettled with nothing due.
- A check returns its finding as a value; only the loop or test at its top panics, and nothing catches a panic.
- No shipped binary links a crate under `testing/`; the simulated world and the fake machine link none.
- Every world checks the teardown invariant: after the scenario's last word it settles before time reaches a process's policy deadline. No service opts out.
- A limit is shown reached by what is held, never by nearly filling a formula.

## Edges

- **Reads:** the foundation; io's kernel boundary; the shell's `Host` and `drive`.
- **Read by every tree's worlds:** the harness, the simulator, the counting allocator, the scratch paths, the table rows, the fork kit, the sweeps' seam and the inspection records.
- **The repository's tools:** a binary's layer, the CPU budgets and the pairs (`browser-skein`, `live-skein`, `campaign-skein`) are the [tiers' map](../../../../tools/tiers/README.md)'s; the checks file's line is [their contract](../../../../tools/tiers/cli.md)'s; the campaign and `tools/shapes` read the sweeps' lines.
- **A playground** runs the simulated world in a browser.

## Decisions

- Only a minimal fake machine, for skein's own worlds: a service's machine is its own.
- The simulated world in `crates/`, apart from the harness: a playground ships it without the referee, the heap or the trace.
- DevTools over pipes, not WebDriver or a WebSocket: no driver binary, no Node, one loop.
- Findings as values: a check's own tests read them and catch nothing.
- Fork at a cut so a sweep of cuts runs its prefix once; `unsafe` in tests stays in the fork kit and the allocator.
- A campaign's case is derived from its seed, its test and its number alone, so it replays whatever ran beside it.
- Costs held by counts and CPU budgets per layer; walls are backstops.

## In the code

- `skein-sim`, `skein-sim-world`, `skein-fake-machine` in `crates/`.
- Harnesses under `skein/testing/`: `skein-world` (`World`, `Referee`, `real`, `end_to_end`, `sweep`, `inspect`), `skein-heap`, `skein-scratch`, `skein-rows`, `skein-fork`, `skein-checks`, `skein-conformance`, `skein-process-fixture` and the machines' kits.
- Browser: `skein-browser`, `skein-browser-rig`, `skein-fake-person`, `skein-fake-person-browser`.
- Examples: `skein/examples/echo`, `skein/examples/ui`, the fake client `skein-echo-client`; worlds under `skein/tests/`.

## Contracts

- [layout.md](layout.md): a tree's test layout, and where tests may hold `unsafe`.
- [sweeps.md](sweeps.md): the seeds, modes, variables and lines a campaign reads; the variables' reference is [test-env.md](../../../testing/skein-world/reference/test-env.md).

## Open questions

- What was asked and isn't built, and the questions left open, are in [unbuilt.md](unbuilt.md).
