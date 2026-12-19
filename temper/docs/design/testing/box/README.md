# Testing temper's box

## Purpose

Where `temper-box`'s own checks run: which of its test binaries holds each kind of check, the facts a check that replays is handed at the shell's boundary, and what stays in the slow binaries and why. It serves whoever adds or moves a test of the box, its fake backends, its forge setup, its relay or its landing kit. How temper is tested as a whole is [the testing map](../README.md).

## Ideas

- **Homes below the slow binaries:** `temper-box::domain` holds profiles composed in memory and the start's decisions over them, the kit's own checks, the relay's framing and the landing kit's decisions; the shells' step tests hold reads, metadata, bundles, commands' outcomes and each command's wording over supplied facts; `temper-box-shell::simulated` holds the fake backends' hosts on skein's simulated kernel with their real peers; `temper-box::system` holds the live profiles' settings through the client's world joined to the engine; `temper-fake-git-hosted::suite` holds `temper-box fake git`'s table on the hosted disk.
- **Composed, then laid:** a profile (the owned example, init's document, the cluster's description and members, the landing fixtures, the playground's story, the GitHub engine, B0's recipe) is composed once by the box kit, as values, from committed files and fixed facts. Its admission is the service's own checked start, so a drift reddens there, not in a slow binary. A slow story that needs the profile on disk lays what the composer returned, so the story and the check below read one source.
- **The kit's figures follow the served ones:** a worker the kit configures opens with the figures its engine serves it, and a figure the worker holds to its agent's is taken from the `agents` setting, never written as a figure of its own.
- **Facts at the shell's boundary:** a check that replays is handed the configuration's bytes, a file's read result, a path's metadata, a directory's entries, a descriptor's kind, the environment's rows, a command's completion, an answer, a byte stream and a seed, never the machine's. Each seam is a companion of the function that reads the machine, whose production argument is the call the shell makes today, so the start keeps its behaviour.
- **What stays above:** what only the real kernel, a real program or a path through `main` shows: fresh init and start, inherited listeners and the box's pipes, the forge child's descriptors, exits and signals, the held login's lock and hooks, the landing launcher's script, a fetched program's real run, the parent guard's native identities, real TLS, a lock between processes, a connection's real end, and one native witness row of each table that moved below.

## Invariants

- A composer writes nothing; the kit's laying is the one writer of a profile's files, so no story starts from a document no check admitted.
- A check below takes its facts as arguments; only the slow binaries touch the machine.
- Each table that moved below keeps one native row above, as the wiring's witness.
- A refusal is compared in the words the service prints, and holds no secret byte.

## Edges

- **Reads the service and the shells:** `temper-service`'s startup for admission, the worker shell's agent preparation, the engine's and the box's shells' seams, smith's programs-directory verdict.
- **Reads skein:** its simulated kernel and peers for the fake host; its fake machine where a check needs file state.
- **Read by the process and live tiers** (see [the testing map](../README.md)): they lay the kit's profiles and run the box's binary.
- QA after landing runs the box as a person would ([qa/README.md](../qa/README.md)).

## Decisions

- Profiles composed as values and laid, not written by each story: one source for the check and the story, and admission at the step layer.
- `temper-box::system` is a binary of its own: the domain binary holds no system world, and the client's world can't compose the kit's profiles without depending on the kit.
- The fake host's world is the box's own simulated one, not skein's peer worlds, which drive the peers alone, not the box's startup, control listener, outputs and state policy.
- The login hooks' and `proof-live.sh`'s decisions stay tested end to end: they are sh, Python and jq run before any build, which no lower tier runs.
- No new fake: file state is skein's fake machine's, and what it lacks (modes, links, inodes) is recorded as asked or planted as a fixture.

## In the code

- `temper/bin/temper-box/tests/`: `domain` (with `support_tests`, `relay`, `forge_land`, `fake_opening`), `system.rs`, `suite` (the slow binary), `process.rs`, `proof_live.rs`, `live*.rs`.
- `temper/testing/temper-box-kit`: profiles, recipes, the cluster's reader, the relay, the landing kit, GitHub's stories as processes.
- `temper/crates/temper-box-shell/tests/simulated`, `temper/crates/temper-fake-git-hosted`, `temper/crates/temper-fake`.
- `temper/bin/temper-box/proof-live.sh`, the live tier's launcher, checked by `temper-box::suite`.

## Contracts

None: the code and its tests are the contract.

## Open questions

- Whether the login hooks' marker, lock and export decisions and `proof-live.sh`'s admission, store and return decisions should become the kit's Rust, checked below with the scripts left thin; no request asks it.
- What was asked and isn't built is in [unbuilt.md](unbuilt.md).
