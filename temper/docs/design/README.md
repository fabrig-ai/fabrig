# temper's design

## Purpose

temper is where people direct the development of software and agents do it: agents write,
check, review and land the changes on a forge, Forgejo or GitHub; people decide at the level of
goals, designs and plans, and steer where agents can't decide. It is an application of jig,
the kit for agentic applications: jig's core runs the work (tasks, executors, messages,
authority, connectors), and temper adds what is its own: the forge as a connector, its agents'
charters and tools, the checkouts its workers prepare, its client, and the forge's setup. It
serves the people whose work it runs, the agents that do it, and whoever deploys or operates
it, from one person's machine (`temper box`) to a deployment of one process per host.

Its areas, one line each:

- [The command line](cli/README.md): temper's binaries, how each reads its arguments and
  environment, prints and exits, and the reference pages generated from them.
- [The client](client/README.md): temper's pages on jig's client, drawn once and shown by every
  shell.
  - [`temper ctl`](client/ctl/README.md): how an agent reads, acts and waits in a deployment,
    one call per process or over MCP.
  - [The forge's client side](client/forge/README.md): a change's way to landing, queues,
    approvals, adoption, forges and what a visitor reads, in the forge's words.
  - [The pages](client/pages/README.md): what each page shows and lets a person do, the same in
    the browser and the terminal; [a chat's page](client/pages/chat/README.md) is its own.
  - [The TUI](client/tui/README.md): bare `temper` and `temper box` in a full-screen terminal;
    [its pages](client/tui/pages/README.md), screen by screen.
  - [The browser](client/web/README.md): how the client runs, is served, looks and is checked
    in a browser.
- [The domain](domain/README.md): the step machines the engine and worker run, and the root
  that composes jig's core with the forge connector, the calendar and the trials.
  - [The agents](domain/agent/README.md): charters, host tools, the room, result contracts and
    the agents temper runs.
  - [Copies](domain/copies/README.md): a chat holding a copy of the repository, the one door
    through which a person works on code and starts work.
  - [Documents](domain/documents/README.md): a goal's plan and a chat's drafts, kept in a ref of
    the work's own and never landed.
  - [The forge connector](domain/forge/README.md): what the forge holds of live work, temper's
    writes, goals as issues, and `.temper/` as the governing revision.
    - [A change](domain/forge/change/README.md): one change from produced to landed and verified.
    - [Adoption](domain/forge/adoption/README.md): forges and repositories coming into temper
      and leaving it, and who each forge account is.
    - [Attention](domain/forge/attention/README.md): what reaches a person, the waits with
      their bounds, and follows.
  - [Landing by turn](domain/landing/README.md): a merge queue per branch, batches proved by
    gate runs and fast-forwarded.
  - [After landing](domain/after-landing/README.md): tiers on the newest tip, verdicts by test,
    and findings with one owner each.
  - [Ways](domain/ways/README.md): the named sets of task recipes that start, shape and judge
    work.
  - [The worker](domain/worker/README.md): the execution host for runs and jobs, within their
    bounds and reach; [its checkouts](domain/worker/checkout/README.md) are its only writer of
    the forge.
- [The protocol layer](protocol/README.md): jig's layer composed with temper's components
  into the engine, workers, agents and the clients' listener.
  - [Configuration](protocol/configuration/README.md): what a process is told at its start, and
    settings while a deployment runs.
  - [The forge](protocol/forge/README.md): how the engine reaches a forge on skein's forge kit.
  - [Git](protocol/git/README.md): the worker's git component for its checkouts.
  - [The forge's setup](protocol/setup/README.md): connecting or owning a forge, and a
    deployment's first files; [the box](protocol/setup/box/README.md) runs it all on one
    machine, and [the playground](protocol/setup/playground/README.md) is temper on a fake
    forge.
  - [A repository's `.temper/`](protocol/temper-dir/README.md): the files a project writes to
    tell temper how its work runs; a published surface.
- [Testing](testing/README.md): skein's strategy applied to temper, its fakes, worlds, checks
  and tiers; [the box's checks](testing/box/README.md) and
  [QA after landing](testing/qa/README.md).

## Ideas

- **The forge is the one external system.** Repositories are adopted as they are. A change has
  a procedure of its own to landing: produced, checked by CI, reviewed by gates, repaired,
  brought up to date, landed by queue or by turn. A goal shows on the forge as an issue, a
  projection temper writes and never reads back.
- **What temper does on the forge is temper's.** It writes only to what it owns, lands into
  shared branches, and takes part as one participant in what others own. A change it didn't
  make to what it owns is drift: the task relying on it is held, and nothing is written over.
- **Mechanics are code, judgement is an LLM's.** Procedures carry out what needs no judgement
  (a change's way to landing, a branch brought up to date); an agent is woken to make, repair,
  review, resolve or plan.
- **The agents are smith's.** temper writes their charters and serves their tools; it builds no
  agent. Its worker hosts smith's agent processes, each in a checkout of the repositories its
  task names.
- **The root is temper's, the rails are jig's.** The engine's root composes jig's core with the
  forge connector, speaks jig's hub's link to its workers, and routes and translates between
  them; it decides nothing jig's core decides.
- **One engine per deployment,** the store's only writer and the forge's only client. The
  engine decides, the worker hosts, agents think: agents reach the engine only through the
  tools their host relays.
- **A project says how its work runs** in its repositories' `.temper/`: ways, charters, areas,
  landing, standing roles, hooks and gates, read at a commit and judged before they govern.
- **People reach temper through its client,** one root of pages drawn in a line terminal, the
  TUI and the browser; agents reach the same root through `temper ctl`.
- **Standalone first:** `temper-box` holds the whole product in one process on one machine; a
  deployment runs `temper-engine`, `temper-worker`, `temper-agent` and the client `temper`, each
  linking only its own process's code.

## Invariants

- temper names skein, smith and jig; none of them names temper. Where temper needs something jig
  lacks, it goes into jig with temper as its first user, never around jig in temper.
- jig's promises hold for temper, checked by jig's referee in temper's worlds with temper's
  wiring.
- A merge lands exactly the head its decision saw, with every requirement its branch's rules
  enforce met at that head; temper never forces a push onto what others build on.
- A landing temper didn't make is news like any other.
- The engine makes no LLM call; a worker holds no store.
- Secrets never reach a domain: a domain names a credential by number and generation.
- Wires are frozen once a build ships them, and stores open down to their floor; an upgrade
  works on a copy.

## Edges

- **skein:** the code's rules, its
  [programming model](../../../skein/docs/foundation/programming-model.md) and
  [testing strategy](../../../skein/docs/foundation/testing-strategy.md); io, its protocols, the
  forge kit, the UI kit and shells, the simulator and the fakes.
- **smith:** the agent, its sessions, tools' families, host domain and host protocol.
- **jig:** the core and its children, the hub, the root's shape and rails, the store, the
  workers' channel, LLM accounts, configuration, the clients' component, `jig-client`, and the
  conformance world and its referee.
- **Forges:** Forgejo and its runner, owned on a box or run by a person, and GitHub through its
  App; LLM providers through smith.
- **The repository's tools:** the lint profiles (`tools/lints/`), the tiers (`tools/tiers/`) and
  the citation check (`tools/citations/`).

## Decisions

- An application of jig, not a framework of its own: the work's records, authority and
  restarts are jig's, so temper's domains add only what is temper's.
- What people write on temper's pull requests isn't read, only their approvals: people act in
  temper's client.
- No agent in the engine: one place runs agents, the worker.
- One binary per process for a deployment and one for the box: each links only what its process
  runs, and the box links them all.
- Crates by side, then layer: `temper-engine-*`, `temper-worker-*`, `temper-protocol-*`,
  `temper-client-*`, with the shared and the box's of no side, so the crate graph is the role
  graph.
- Design is kept as maps and contracts (`DESIGN.md`): the code and its tests decide the rest.

## In the code

- The engine's root and its children: `temper-engine-domain`, its ports in
  `temper-engine-domain-boundary`, the forge connector `temper-engine-domain-forge` with its
  `-forge-*` children, and the ways in `temper-engine-domain-ways`.
- The worker: `temper-worker-domain`, `temper-worker-domain-checkout`,
  `temper-worker-domain-tooling` and `temper-worker-protocol-git`.
- The protocol layer: `temper-protocol-store`, `temper-protocol-records`,
  `temper-protocol-worker-wire`, `temper-protocol-temper-dir`, `temper-engine-smith`, and the
  services `temper-engine-service`, `temper-worker-service` and `temper-service`.
- The client: `temper-client-*`; the binaries under `temper/bin/`, each with its shell crate
  (`temper-box-shell`, `temper-engine-shell`, `temper-client-shell`, `temper-worker-shell`,
  `temper-agent-shell`).
- The help as data, `temper-docs`; the playground, `temper-playground`.
- `temper/testing/`: fakes, fixtures and kits; `temper/tests/`: the worlds.

## Contracts

Each area's map lists its own; the schema files hold the forms:

- The clients' wire: `client-wire-v1.schema` and `public-v1.schema` in
  `temper/crates/temper-client-protocol-wire/schema/`.
- The store: `temper/crates/temper-protocol-store-codec/schema/store-v25.schema`, with
  [`protocol/store.md`](protocol/store.md) and [`protocol/store-versions.md`](protocol/store-versions.md).
- Secrets: `temper/crates/temper-protocol-records/schema/secrets-v1.schema`, with
  [`protocol/credentials.md`](protocol/credentials.md).
- The workers' wire: `temper/crates/temper-protocol-worker-wire/schema/worker-wire-v1.schema`,
  with [`protocol/channel.md`](protocol/channel.md) and [`protocol/wires.md`](protocol/wires.md).
- A repository's `.temper/`: listed in [its map](protocol/temper-dir/README.md).
- The journeys: [`client/journey-writer.md`](client/journey-writer.md) and
  [`client/web/look-requests.md`](client/web/look-requests.md).

## Open questions

- A second connector, such as test environments an agent provisions, explores and tears down,
  to check that jig's connector contract isn't the forge's in disguise; it waits for a need.
- A person's approval as a rule: whether temper alone enforces it, or posts the approval as the
  person with a forge credential they signed in with, so the forge's protection requires it too.
- Each area keeps its own in its map and its `unbuilt.md`; what spans areas, the release and the
  first public faces are in [`unbuilt.md`](unbuilt.md).
