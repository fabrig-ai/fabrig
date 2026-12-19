# Testing temper

## Purpose

How skein's testing strategy applies to temper, with the fakes, worlds, checks and tiers that are temper's own. It serves whoever writes or reviews temper's tests: where a test goes, what it fakes, what a world checks and what runs where. The box's own checks are [box/README.md](box/README.md); QA after landing is [qa/README.md](qa/README.md).

## Ideas

- **skein's strategy, as it stands:** the rules are [skein's testing strategy](../../../../skein/docs/foundation/testing-strategy.md): each tier makes one more layer real, every tier below the real loop replays from its seed, faults included, a referee holds each scenario's expectations, and a failure is fixed in the lowest tier that shows it. temper doesn't retest io.
- **The tiers, as temper fills them:** step tests in every crate; domain worlds, most of temper's tests, for each child domain and each component's root; system worlds, the real engine and worker with smith's agents, and the client joined to the engine; machine worlds, git's and the terminal's; the forge's protocol world; the one-process world on skein's simulator; the real loop, the service, agents, clients and fake peers in one loop; end to end, the process tier, the real binary with an owned Forgejo, its runner and real git; and the live tier, with a real model.
- **Where a test goes:** what a person sees is a kit story over `temper-engine-kit`'s ready deployments, reading pages, the forge and main, never rows or the wire; an edge case is a step test in the crate that owns the rule; the domain world keeps what a story can't show (routing, the wire, restarts at their cuts, races). A real-loop or one-process story keeps only what its tier alone shows; its other assertions are scenarios lower down, and a story held wholly below is retired.
- **Peers across a wire, the machine beneath:** LLM providers, their issuers and the forge (Forgejo's and GitHub's dialects) are peers with skein's fakes, met at the wire; Claude Code is smith's fake `claude`; a person is skein's fake person before temper's client. The machine is skein's fake machine, a face for each layer. temper's fake git program reaches the fake forge, API and git in one store, so the branch the worker pushes is the head the engine reads. The box hosts these fakes as processes (`temper-box fake`).
- **Scenarios are content:** scripts and CI cue on what a repository holds, so a wrong change fails in the run and on the forge alike. A world's limits come from a named profile; a figure is changed by name, with its reason.
- **Each world checks more than its scenario:** inspection adapters read the engine's and the worker's waits and bounded tables between iterations; at each quiet point every wait has a wake and every entry its release rule; goals end, are held with words, or keep going; blame and tries follow the fault that caused them; a run's commit, drawn from its seed, is rehearsed as a start would open it; the shipped settings are walked relation by relation, with generated mutations.
- **Faults and workloads:** every fault kind is named once, in `temper-faults`; each world's injector draws its kinds and the iteration each falls at from its own part of the seed, restarts and stops at any iteration among them. `temper-workload` draws goals, a milestone, a landing train, a tier and the parties' acts, and compares outcomes in logical names. The composed sweep mixes one kind of every family at the gate and a catalogue of more in a campaign.
- **Open problems are ignored scenarios:** a known failure is a scenario ignored until its fix lands, with an exclusion that each sweep drawing its fault takes by name.
- **What runs where:** the focused suite is each world's `suite` outside `fuzzy::`, the fuzzy suite its `fuzzy::` modules; both run at the gate within a CPU budget per layer. After landing: `process-temper`, `live-temper`, `browser-temper`, `real-temper`, `worlds-temper` (what the gate's filter leaves out) and `campaign-temper`, fresh seeds once a day; macOS by its own workflow.
- **Tools are binaries:** each is `temper/bin/<name>` over a `<name>-tool` crate holding its table, all of it internal; its table's answers are unit tests.
- **Stage one:** Ask temper's proposal of the reference's settings is checked against a golden by code and by a judge, in a walk never at the gate.

## Invariants

- No tier calls github.com or uses a real credential; live calls to a forge are skein's opt-in conformance, run by hand.
- A fuzzy module never compiles a focused module again or wraps a focused test with the same arguments.
- No story asserts an order between its work and a product deadline on the real clock, or a count that depends on the machine's speed.
- No test hook enters product code: an adapter is a kit beside its component, over the reads it publishes, and a shipped binary links no testing crate.
- A long-runner a test or a journey starts ends with it, however it ends.
- A printed sign-in link is counted, never compared, so its secret reaches no log.
- The process tier holds only what processes show; a finding there is reproduced in the lowest tier that shows it.

## Edges

- **Reads skein:** the strategy; `skein-world`, `skein-sim`, the fake machine, LLM, issuer, forge and person; `skein-heap` and `skein-checks`.
- **Reads smith and jig:** smith's agents and fake `claude`; jig's conformance harness and its store's rehearsal.
- **Reads the repository's tools:** a binary's layer is its line in `tools/tiers/layers.toml`, the budgets are `tools/tiers/budgets.toml`'s, the profiles `.config/nextest.toml`'s and the pairs `tools/tiers/packages.toml`'s; how they run is the [tiers' map](../../../../tools/tiers/README.md). macOS runs through `.github/workflows/macos.yml` and its [helper](../../../../tools/macos/README.md), dispatched by a relay outside this repository.
- **Read by temper's areas:** each area's tests stand on these worlds, kits and fakes.

## Decisions

- Fakes of peers and the machine, never of temper's components: the composed world runs the real engine and worker.
- One fake forge for the API and git, reached by a fake git program rather than real git over HTTP: one authoritative state; real git's behaviour is the transcripts' and the process tier's.
- Costs held by budgets per layer at the gate, never by a test's wall: a slow test moves to its tier, gets cheaper, or its figures go to the user; it is never dropped.
- Owned-Forgejo stories outside the suites: provisioning Forgejo exceeds a suite's budget.
- Restarts fall at any iteration with nothing drained first: a drain would hide what a crash leaves.
- One commit rehearsed a run, drawn from its seed, not every commit: each rehearsal costs a start; the commit-cut sweeps check every commit.
- A fault every draw of which meets an open scenario isn't configured until its fix, rather than configured and excluded: an exclusion needs a condition.
- Campaigns once a day apart from the gate, not rotating seeds at the gate: the gate keeps its seeds, so a red replays.

## In the code

- Worlds: `temper/tests/`, a component's children under `engine/` and `worker/`, then `system`, `client`, `one-process`, `real-loop` and the rest.
- Kits: `temper/testing/`, among them `temper-engine-kit`, `temper-engine-inspect`, `temper-worker-inspect`, `temper-faults`, `temper-workload`, `temper-blame`, `temper-box-kit`, `temper-fixtures`, `temper-recordings`.
- Fakes: `temper-fake` (the box's fakes' documents and plans), `temper-fake-git`, `temper-fake-git-hosted`.
- Tools: the `temper/crates/*-tool` crates, `temper-twin-tool` and `temper-stage-one-tool` among them.
- Process and live tiers: `temper/bin/temper-box/tests/` (`process.rs`, `live*.rs`) and its `proof-live.sh`.

## Contracts

None: the code and its tests are the contract.

## Open questions

- How a real agent's git meets the fake forge while one state stays authoritative; until then the real loop's stories run on the fake git program.
- How much sh the machine's subset takes, and where its interpreter lives, so that the machine and the forge's CI share it.
- What was asked and isn't built is in [unbuilt.md](unbuilt.md).
