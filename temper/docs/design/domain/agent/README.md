# The agent

## Purpose

What temper fills in around smith's stock agent: the charters its engine
writes, the host tools it serves and how they are declared, the room a
charter is fitted to, the result contracts and delivery as a push, and the
agents temper runs: producers, repairs, resolutions, reviews, a goal's
designer and coordinator, chats, standing roles and Ask temper. It serves
the engine, which runs every task through it, and the people whose work
those agents do.

## Ideas

- **One agent, temper's words.** Every run is smith's agent in a process
  of its own on a worker; temper builds no code into it. Its charter and
  its host's answers are all that make it temper's.
- **A charter** is a setting: instructions, parts chosen by why a run
  runs, models, tools by family, limits. The stock holds its texts in the
  binary; the goal's agent and the implementer are assembled from a set
  of charter files (`common`, `goal`, `design`, `designer`, `coordinator`,
  `implementer`). A deployment's overlay adds lines after the stock's.
- **A project's charters:** where its home repository's revision holds
  `.temper/ways.toml` or a role file, a task of charter NAME runs by the
  project's `.temper/charters/NAME.md`, under the deployment charter's
  settings and overlay, following the newest revision. Each attempt
  records its sources: build, settings revision, the project's set and
  each guide its agent read.
- **Run names:** a charter's `first` and `later` names; the stock names
  the goal's runs `designer` until its first activation ends, then
  `coordinator`, and the core counts and marks agents by them.
- **Host tools by family:** delegate, message, control, decide, propose,
  effect, note, recall, read, settings and ask. A run is declared the tools
  of its charter's families its authority holds, each in a short form
  within 1,024 bytes, the whole form on the `host-tools` help page.
- **`start`** is the one door to work for a standing role and for an agent
  in a way's work, choosing a way or recipe by name; `goal` and `change`
  are the doors for the rest. `read_ways` tells a run how work runs and
  judges its copy.
- **The room:** instructions, brief and declarations share an allowance.
  At start and settings entrances, fitting marks cuts to the brief or
  names a fixed part that won't fit. It counts Smith's ownership and
  encoded bytes using the selected models' endpoints and display routes.
  The assignment names endpoints by number and dialect, and display routes
  by number for each model and its own grant.
- **Delivery is a push.** smith's `deliver` and `finish` with a change are
  the worker's push of exactly the checked tree, never forced; a `save` is
  the same push unchecked. A goal's design delivery goes straight to its
  goal branch, Markdown alone. A receipt names the full head, the branch,
  and that a detached checkout is expected.
- **A standing role** is jig's standing task under a project's role file:
  its person is the project's lowest-numbered owner, its Now its memory,
  its sessions warm while its model's cache lives, its cadence and topics
  its wakes.
- **Ask temper** (charter 11, template 5) explains temper and the
  person's work and proposes settings; it changes nothing. Its tools are
  `see` (addresses read as its person, of its project alone, lists paged
  by a `more` token), `document`, `remember` (a person's preferences, at
  most twelve lines) and `propose_settings` in its asking form. It has no
  workspace.

## Invariants

- The engine domain builds smith's typed charter and the starting inbox.
  Its host-tool definitions also describe the protocol's tool contract;
  smith interprets no temper vocabulary. The engine domain can fit the
  typed charter without encoding it or filling its references. The worker fits its own
  prepared start to its receiving limits.
- The engine never reads a repository and is the only client of the
  store and the forge; the agent acts on the world only through its
  worker's push and host tools.
- A host tool is offered only where a family and the charter gate it; a
  charter whose `tools` name the asking family alone (with settings) is
  declared its asking tools alone.
- A floor review always runs the deployment's reviewer, never a
  project's charter: a charter a change can edit never shapes the review
  of that change.
- A delivery commits on the worker's record of the head, never HEAD: a
  run's own commits keep their files and lose their history. A save
  records its head on the change but completes nothing, opens no pull
  request and starts no dependent.
- A head in words is 40 hex digits on SHA-1, 64 on SHA-256.
- A standing role ends only by a cancel; a finish parks it.
- Retrying a failed run is decided above it, by the engine; a run answers
  once.

## Edges

- **jig** keeps task policy, charters as settings, parts and wakes, the
  brief, holdings and transcripts; `jig-protocol-charter` assembles the
  charter temper fills.
- **smith** runs the loop, the host half and the agent shell; its
  transcript window and limits bound a resume.
- **The worker** ([`../worker/README.md`](../worker/README.md)) prepares
  workspaces and pushes deliveries.
- **The forge** ([`../forge/README.md`](../forge/README.md)) answers the
  forge reads and effects and drives a change's producers, repairs and
  gates; **ways** ([`../ways/README.md`](../ways/README.md)) resolve what
  `start` and `read_ways` name; **copies**
  ([`../copies/README.md`](../copies/README.md)) hold a chat's own copy.
- **The clients** read a run's turns, sources and run names.

## Decisions

- smith's stock agent, not a temper agent: temper's part is words and
  answers, so a smith release reaches temper unchanged.
- A goal's design goes straight to its goal branch, not through a run
  branch and a `run` change, which sat held for a branch not yet
  delivered.
- The goal's agent is one task whose parts change by wake, not a designer
  task and a coordinator task, which would remake the goal.
- A charter's room counts its named models alone, and a run whose charter
  takes the rest reads further models with `read_models`, so a catalogue
  change never refuses a charter.
- The project's charters never reach a floor review: the owners' guard.
- Run names are words alone, in a startup map and a project charter
  file's front matter, not a stored charter field.
- An overlay only adds lines; dropping a stock line sets the charter
  whole.
- `see`'s next page is a token carrying jig's cursor, not a short token
  the root would have to keep.
- `role start` is retired: a project's roles are files of its `.temper/`.

## In the code

- `temper-engine-domain`: `charter` builds the typed charter, starting
  inbox and host-tool declarations.
- `temper-engine-smith`: host-call decoding, answers and refusals, the
  tool contract's versions and the measurement of charter room.
- `temper-charter-set`: a set of charter files and its assembly;
  `temper-protocol-temper-dir` reads a project's charter files.
- `temper-engine-service-stock`: the stock's charters, templates, run
  names and kind marks; texts in `charters/` and `src/stock/`.
- `temper-engine-domain-room`: settings admission and refusal costs;
  `temper-engine-domain`'s `charter_fit` measures the selected endpoint
  sizes and display-route fields and fits the unresolved charter.
  `temper-protocol-brief` cuts sections.
- `temper-engine-domain-see`: `see`'s addresses, read plans and answers.
- `temper-engine-domain`'s routes (`see`, `remember`, `document`, the
  project charters' set) and `temper-engine-domain-translate`.
- `temper-agent-shell`: the deployment's agent process.
- Worlds: `temper/tests/engine/domain` and `temper/tests/system`.

## Contracts

None here. The host tools' contract and its versions, and the form of a
project's `.temper/charters/` and role files, are the protocol layer's
contracts ([`../../protocol/README.md`](../../protocol/README.md)).

## Open questions

- Questions awaiting a decision and unbuilt work:
  [`unbuilt.md`](unbuilt.md).
