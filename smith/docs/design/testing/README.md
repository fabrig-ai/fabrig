# Testing smith

## Purpose

How smith is tested: skein's testing strategy applied to the agent kit, with the worlds, fakes, faults and vocabularies that are smith's own. It serves whoever writes or reviews smith's tests, and the jig and temper worlds that reuse smith's fakes and judges.

## Ideas

- **skein's strategy, as it stands:** [skein's testing strategy](../../../../skein/docs/foundation/testing-strategy.md) holds the tiers, what every fake and world shares, the referee, the two suites and where a failure is fixed; the harness, simulator, ledger, sweeps and inspection are [skein's testing kit](../../../../skein/docs/design/testing/README.md). Behaviour is tested in the domain layer; machine and io worlds are skein's.
- **The worlds, by tier:** step tests in every crate; domain worlds for the tools, session and run domains, the agent's root on a scripted host, and the host domain on a scripted parent; a system world, the local host with the agent in it; protocol worlds, the channel's two halves over bytes cut at random and the LLM component against skein's fake provider; simulated worlds, the machine component, the agent service, a sample host spawning the agent, and the local host with its peers; the real loop; end to end.
- **The real loop:** one thread, one loop, one ring, the product as it ships with its agent inline or spawned, the fakes serving TLS on loopback; git, rg, sh, the checks and the fake program run as children in a scratch directory. Every tier below it connects in plaintext and replays.
- **End to end:** `smith` and `smith-agent` as processes, one test per path through `main`, against fakes with a narrow `PATH`; and live, against the real providers, issuers, Claude Code and a git remote on smith's own accounts, after every landing. Live stories ask for outcomes, never words.
- **Benchmarks are no tier:** real agents on real models, measured outside both suites ([benchmarks](../benchmarks/README.md)).
- **The fakes:** skein's provider, issuer, channel, checkout and machine; smith adds its scripted neighbours (a host, a parent, a run's partner, a person at a terminal, a browser) and `fake-claude`, the program a program backend runs in place of Claude Code.
- **Scenarios and the referee:** a scenario says, in the fakes' terms, what the person types and on what it waits, what the provider answers, the accounts, repositories, checks and faults. The person reacts to what it observes. The referee watches from outside, never a service's state: every message a run accepted ends exactly once, and no line typed is lost. Its checks return findings; nothing catches a panic.
- **Placement:** where what crosses the agent's boundary differs, a scenario runs with the agent inline and spawned under one referee; elsewhere inline; sweeps draw it.
- **Inspection:** smith's adapter reads the domain's waits, tables, reserved room and open host calls at a world's quiet point, for skein's shared checks and jig's relation of a run's host calls.
- **Faults:** the providers' and the program's faults fall in the cheapest world that reaches them, recorded in skein's ledger. A blame table says, per fault, which retries it allows and how a run it strikes may end; one sweep per family asserts that each configured fault fell and blame held. A problem not yet fixed is an ignored scenario naming its work.
- **Parks:** the family *a session's state at a park*, six kinds, each with its outcome if the run resumes and if it ends. A withheld `wait`, a job running and an answered host call fall at any park; a cut turn, an unanswered host call and a kept sub-agent only at a cut. The agent world draws all six, the run world five; the session world tells each close and restore as a story.
- **The drawn agent:** where no script answers, the fake model draws from smith's menu, a body for every tool with every field the product decodes, slots naming what the run was shown (a job, an offset, a listed, found or named path) or a never-issued value, and bodies carrying a value a tool refuses, weighted toward refusals at the tools' entrance.
- **Shapes:** what a completion reached, in a closed, versioned vocabulary: its calls, their answers and references' classes, and its run's end, begin and wake. Each sweep that plays a fake model counts its cases' shapes, and its reach checks read that count.
- **Campaigns:** the tools, run, agent and session worlds' sweeps take their cases through skein's seam and run with fresh seeds after landing; every seed is a valid case, and a generated agent's finding is pinned as its capture.

## Invariants

- Domain worlds use domains and fakes only, never protocol crates.
- Every time that decides how something ends is the shipped one; tiny limits are for counts and bytes.
- A world ends as the product does: no deadline after the last word, and an agent exits after its answer unsignalled.
- Facts change nothing, and the event stream matches what the fakes saw.
- Each fixed scenario has one measured peak under a ceiling with headroom, moved by hand; no world asks a domain's output for room.
- A tier lacking what it needs fails naming it; none passes by skipping.
- A test names its own programs, never the machine's; a fake on a real host takes an address of the test process's own.
- Every test runs on Linux and macOS but those named Linux's, each with its reason.
- A shape holds the vocabulary's words alone, never a path, value or id.

## Edges

- **Reads skein:** the strategy and the testing kit.
- **Reads the repository's tools:** a binary's layer is its line in `tools/tiers/layers.toml`; the pairs `fuzzy-smith`, `live-smith` and `campaign-smith` are the [tiers' map](../../../../tools/tiers/README.md)'s.
- **Read by smith's areas:** each world tests what [domain](../domain/README.md), [protocol](../protocol/README.md) and [shell](../shell/README.md) design.
- **Read by jig and temper:** their worlds run smith's fake model and count shapes in its vocabulary; temper's composed world calls the blame judge and the inspection adapter; jig pairs the park kinds with its wakes; the [shapes reader](../../../../tools/shapes/README.md) reads the vocabulary file.

## Decisions

- Plaintext below the real loop, TLS in it: the replaying tiers must replay.
- Worlds host the shipped agent adapter and local host, never a test-only copy.
- End to end only for paths through `main`; what a command decides is held below its process, through the shell's seams.
- Live on smith's own accounts, signed in once, never a person's; the API-key story is the owner's, since no key is an after-landing input.
- Blame follows the latest cause; a fault whose every draw is an open problem stays unconfigured until its fix, never excluded whole.
- A host call is two park kinds, since its outcomes differ.
- A shape is one completion's, not one run's; answers by kind, not text; run fields in jig's activity words; one vocabulary file the kit, jig and the reader are each held to.
- No `busy` setup: the product can't give it.
- Costs by memory ceilings and CPU budgets, never a test's wall time.

## In the code

- Kits under `smith/testing/`: `smith-faults` (blame, park kinds), `smith-inspect`, `smith-shapes`, `smith-end-to-end-kit`, each crate's `-fixtures`.
- Worlds: `smith/tests/<name>`, the crate `smith-<name>-world`; the menu is `smith-session-world`'s provider; `fake-claude` is `smith/tests/fake-claude`.
- End to end and live: the root package's targets in `smith/tests/end-to-end/`, setup words in `smith/tests/step/`.

## Contracts

- [shapes.md](shapes.md): the shapes vocabulary's form and meaning, held in `smith/testing/smith-shapes/vocabulary.txt`.

## Open questions

- The real loop and containment in CI: a kernel allowing `io_uring`, cgroup v2 delegation and user namespaces.
- Whether the sample host earns a real loop of its own.
- Whether a reacting person moves into skein's world kit, once a second service needs one.
- Which scenarios run in both placements within the budgets.
- What was asked and isn't built is in [unbuilt.md](unbuilt.md).
