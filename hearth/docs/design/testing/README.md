# Testing hearth

## Purpose

How hearth is tested: skein's testing strategy applied to a daemon that renders, builds and runs immutable machines, with the fakes, worlds and tiers that are hearth's own. It serves whoever writes or reviews hearth's code and tests: where a test goes, what it fakes, and what runs where.

## Ideas

- **skein's strategy, as it stands:** the rules are [skein's testing strategy](../../../../skein/docs/foundation/testing-strategy.md). Each tier makes one more layer real; every tier below the real loop replays from its seed, faults included; fakes are step machines that check their client; a failure is fixed in the lowest tier that shows it. io worlds are skein's: hearth doesn't retest io.
- **The tiers, as hearth fills them:** step tests in each crate; domain worlds, most of hearth's tests, a domain with the machine and tools at their domain faces and the other process scripted; machine worlds, each protocol machine fed recordings, generated output and their mutations; protocol worlds, the builder and the tools' fakes joined by bytes cut at random; simulated worlds, the shipped client's `iterate` on skein's simulator with the fake machine behind its seam; the real loop, the builder with real git on scratch repositories and the real disk; end to end, the `hearth` binary as processes, one test per path through `main`.
- **What runs where:** the gate runs the step, domain, machine and simulated layers in the focused and fuzzy suites. Outside the gate: the real loop and end to end, run after each landing as the pair `real-hearth`; the fuzzy sweeps with fresh seeds, run daily as `campaign-hearth`; conformance, the `conformance_*` and `recorded_*` binaries, run by hand as `conformance-hearth`. Real builds, the boot test and the VM tier would sit outside the gate too, and aren't built.
- **The fake machine:** step machines standing for Linux beneath hearth, with no protocol or io of their own. A generic half (files, handles, processes with their pipes, signals and groups, a ledger) names nothing of hearth's; a hearth half installs the tools' fakes as programs and holds the package universe and the mirror that serves it. It shows an io face of typed operations and a face behind skein's simulator. It refuses what Linux refuses with Linux's error, panics on its client's misuse (a handle it didn't issue), draws listing order from the seed, and keeps for the referee a ledger of each operation and counts per process.
- **A tool's fake:** a step machine with one face, an argument vector, environment and directory in; output in chunks over the world's time, an exit and effects on the fake machine out. Its domain is what the tool does, in its own words; its face parses the arguments and prints the outcome. It refuses what hearth never asks, prints lines shaped like recorded runs, and draws its faults from the seed. git and mmdebstrap's resolution are built; a spawn of anything else exits 127.
- **Recordings:** real runs of each tool as hearth runs them, kept under the tool's version, captured by the conformance tier with `HEARTH_RECORD=1`, never written by hand. One recording is a machine world's transcript and the shape the fake prints.
- **Conformance:** one scenario runs against the real tool and against its fake, and what each leaves is compared. A difference is a conformance bug, fixed scenario first, then fake; a behaviour found in the real tool becomes a scenario before it becomes a feature. Allowed differences are data, each with its reason.
- **The local mirror:** a pin (a Debian snapshot, its `InRelease` digest, the test targets' requests) and a universe kept from it, fetched once online into a cache named by the digest, and served on loopback as the builder's HTTP proxy, which answers the pinned archive's paths and 404 otherwise, so no test leaves loopback.
- **A kit owns its files:** what more than one test crate reads (goldens, the test repository, the mirror's pin, recordings) lives in the kit that serves it, read through its API; a kit finds its directory from the tree's root, never from its caller's manifest directory.
- **Costs are behaviour:** a world holds hearth's cost facts to the fake machine's own figures: a resolution's bytes fetched to the mirror's bytes served, its time to the tool's span from spawn to exit.

## Invariants

- The focused and fuzzy suites need Linux and git, nothing else; every test runs as a regular user, with no root, sudo or network.
- The domain never sees a tool's text: worlds turn the fakes' outcomes into the domain's events.
- The fake machine's generic half depends on nothing of its hearth half, and on skein's io and simulator only at its face behind the simulator; no fake shares a type with what it stands in for.
- A tier outside the gate that lacks what it needs fails naming it (the mirror unfetched, a recording to capture); none passes by skipping.
- A failure found outside the gate is rerun lower down as a scenario that replays, and fixed there.
- A world computes once, per process, what its seed doesn't change; every seed still runs and replays, and no state crosses seeds.

## Edges

- **Reads skein:** the strategy; `skein-world`, `skein-sim`, `skein-heap` for memory ceilings, `skein-scratch` for the tree's root.
- **Reads the repository's tools:** a test binary's layer is its line in `tools/tiers/layers.toml`; the layers' CPU budgets are `tools/tiers/budgets.toml`'s; the profiles and their ceilings are `.config/nextest.toml`'s; how pairs and campaigns run is the [tiers' map](../../../../tools/tiers/README.md).
- **Read by hearth's areas:** each domain's world stands on the fakes, kits and tiers here. [render](../domain/render/README.md)'s world takes MiniJinja, a dev-dependency, as its oracle.
- **temper:** the fake machine's generic half is meant to move into skein when temper builds its own machine; until then it is hearth's alone.

## Decisions

- Run the machine's behaviour at the gate on a fake, not behind sudo and `#[ignore]`: os's real tests never ran at its gate and skipped when a tool was missing.
- Recordings of real runs, not hand-written logs: os's parser fixtures were approximations.
- A fake machine of hearth's own, not a grown skein minimal one: a service's fake machine is the service's; only a generic half moves, and only for a second user.
- No shared types between a fake and hearth: worlds translate, so a fake can't agree with hearth by construction.
- The mirror as a proxy, not a rewritten source list: the test targets' sources and keys stay any builder's, and the proxy is the builder's configuration, never part of a key.
- Scratch repositories written as loose objects with the ids git gives, so real git runs only for the code under test; one test holds the two equal.
- Costs held by counts and by CPU budgets per layer, never by a test's wall time, which on a shared machine is too noisy to fail on; walls are backstops only.

## In the code

- Fakes: `hearth/testing/hearth-fake-machine` (its `linux` and `hearth` halves, `behind` for the simulator), `hearth-fake-git`, `hearth-fake-mmdebstrap`.
- Kits: `hearth-recordings`, `hearth-test-mirror`, `hearth-test-repository`, `hearth-test-fixtures`, `hearth-test-render`, `hearth-test-git`, under `hearth/testing/`.
- Worlds: `hearth/tests/<name>`, the crate `hearth-<name>-world`; `builder` holds the domain, protocol, simulated and real-loop worlds, `conformance` the real tools against their fakes, and the others one subject each.
- End to end: `hearth/crates/hearth/tests/`.

## Contracts

None: the code and its tests are the contract.

## Open questions

- Whether `test-min` and `test-boot` are the right requests for the mirror, and whether a runner keeps the fetched mirror between runs.
- Which tool versions must be recorded: trixie's only, or forky's too.
- Whether the builder's fixed tests (its cold restarts, its large render) outweigh its sweeps in a campaign round, and so move to a binary of their own.
- What was asked and isn't built is in [unbuilt.md](unbuilt.md).
