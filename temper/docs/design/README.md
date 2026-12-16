# temper's design

Provisional, 2026-10-18, revised 2026-10-19. What temper is, what it is
built from, and where each part of its design lives. This document
comes first; the documents it lists in section 6 go deeper into each
part. temper is an application
of jig, the kit for agentic applications: jig's design is jig's own
(jig's `README.md`), and temper's documents say what temper adds,
decides or chooses, citing jig for the rest. The mechanics are those of
skein's `programming-model.md`. What is still open is listed in
section 8.

## 1. In one page

- **Software made by agents, directed by people.** temper is where
  people direct the development of software and agents do it: they
  write, check, review and land the changes, on a forge. People decide
  at the level of goals, designs and plans, and steer where agents
  cannot decide. Feedback on code is the agents' business.
- **An application of jig.** jig's core runs the work: tasks, their
  executors (agents, procedures, people), messages, authority, and
  connectors to external systems (jig's `domain/model.md`). temper brings
  what is its own: the forge as a connector, its agents' charters and
  tools, the checkout its workers prepare, its client, and the forge's
  setup.
- **The forge is the one external system** (`domain/forge/README.md`).
  Repositories are adopted as they are. A change has a procedure of its
  own to landing: produced, checked by CI, reviewed by gates, repaired,
  brought up to date, landed through a queue per branch. A goal shows on
  the forge as an issue, a projection temper writes and never reads back.
- **What temper does on the forge is temper's.** It writes only to what
  it owns, lands into shared branches, and takes part as one participant
  in what others own. It never forces a push, and merges exactly the head
  its decision saw. A change it did not make to what it owns is drift:
  the task relying on it is held, and nothing is written over.
- **Mechanics are code, judgement is an LLM's.** Procedures carry out
  what needs no judgement: a change's way to landing, a branch brought
  up to date. An agent is woken for what does: making a change,
  repairing a failure, reviewing, resolving a conflict, revising a plan.
- **The agents are smith's** (`domain/agent/README.md`). temper writes their
  charters and serves their tools; it builds no agent. Its worker hosts
  smith's agent processes, each run in a checkout of the repositories its
  task names (`domain/worker/README.md`).
- **The root is temper's, the rails are jig's.** temper's root composes
  jig's core with the forge connector, speaks jig's hub's link to its
  workers, and routes and translates between them; it decides nothing
  jig's core decides (`domain/root.md`). jig's rails hold temper to
  jig's promises: skein-lib's journal, jig's restart script, its
  conformance world and its referee, with temper's own wiring and its
  fake forge (jig's `rails.md`, section 1).
- **One binary for the box, one per process for a deployment,
  standalone first** (`protocol/README.md`; `protocol/binaries.md`).
  `temper-box serve` runs the engine and one worker in one process on
  one person's machine; `temper-box open` is the person's terminal;
  `temper-box internal agent` is smith's agent, one process per run;
  `temper-box forge` and `temper box` set a forge up and run it
  (`protocol/setup/README.md`). A deployment runs four binaries, each
  holding its process's code alone: `temper-engine`, `temper-worker`,
  `temper-agent` and the client, `temper`; the box links them all
  (`protocol/binaries.md`, 1 and 4).
- **Tested at every tier** (`testing/README.md`): domains and fakes in worlds,
  then through bytes, then the standalone service, hosted agents and
  fake peers on one real ring, then the real binary with an owned
  Forgejo, its runner and real git, then a real model.

## 2. The first milestone

The smallest product that works end to end, for real: one person, on
their own machine, with a terminal, a real Forgejo repository and a real
model. They adopt the repository, ask a chat for a change, follow the
work at the chat's level, and see what landed. The change is checked by
CI and an agent's review, and lands with no person in between.

One story:

1. `temper-box serve` runs on a deployment's directories,
   configured for one Forgejo (with Actions, or with project checks), one
   git identity, one worker and its LLM providers, never an account
   (`protocol/configuration/README.md`; `protocol/credentials-llm-accounts.md`, section 1, and `protocol/credentials-git-identities.md`, section 1
   ). The forge is connected, managed, or owned on a box
   (`protocol/setup/README.md`).
2. `temper-box open DIRECTORY LINK` signs the person in by the printed link
   and shows their inbox (`client/line.md` and `client/sign-in.md`, section 1). With
   no LLM account yet, a banner offers the ways to add one: a sign-in
   with an LLM provider, a Claude Code login made with `temper-box
   program-login`, or a key; the person adds one on the accounts page
   (`client/pages/README.md` and `client/pages/accounts-words.md`, 1).
3. The person adopts a repository into the configured project, through
   the adoption form (`client/forge/family.md`, 4).
4. The person starts a chat and asks for a change; the stock chat reads
   the code through the forge and delegates the change whole to a change
   task (`domain/agent/tools-change.md`, 1; `domain/forge/change/README.md`, 1).
5. Agents do the rest: the change is produced, its pull request opened,
   checked by CI and by an agent's review (the `change` way's own gate,
   `domain/ways/README.md`, 7; `domain/forge/change/gates.md`, 1), repaired when either
   fails, and landed. No person acts on it.
6. The person follows it from the chat: its delegates and their phases
   in words, and, if the change is held, why, with what may be done
   (`client/forge/README.md`, 2.4 and 2.5).
7. The person sees what landed: the pull request and the merge commit,
   in the forge's words, with a link to each on the forge
   (`client/forge/README.md`, 2.5).
8. `temper-box serve` is stopped and started again; nothing the person saw
   is lost, and work in flight goes on.

Not part of it: a person's approval of changes (a choice a person makes
when giving direction, never temper's default), the browser, a run's
live text, the forge's panels in full, GitHub, several people.

## 3. The system

```
person    temper-box open: temper's terminal, its pages around jig's client (client/README.md)
engine    temper-box serve: temper's root around jig's core and the forge connector (domain/root.md)
store     jig's store in the engine's process: jig's records and temper's, committed together (protocol/store.md)
worker    standalone, in the engine's process: temper's worker root on jig's hub, the checkout (domain/worker/README.md)
agents    smith's, one `temper-box internal agent` process per run, on the worker (domain/agent.md)
forge     Forgejo and its runner: polled, hinted by its webhooks (domain/forge.md; protocol/forge.md)
```

- **One engine per deployment.** It is the store's only writer and the
  forge's only client (jig's `domain/model.md`, section 2).
- **The engine decides, the worker hosts, agents think.** The worker
  prepares checkouts, runs agents and pushes what they made; agents reach
  the engine only through the tools their host relays (jig's
  `domain/hosts/README.md`).
- **People reach temper through its client:** temper's pages on jig's
  client, `jig-client`, in a terminal and in a browser
  (`client/README.md`; `client/web/README.md`).
- **Standalone first.** Hosts apart, webhooks from another host, TLS on
  the engine's listeners and contained process trees come with a
  deployment beyond one person's machine (`protocol/README.md`,
  section 11).

## 4. On skein, smith and jig

temper builds on three repositories, each pinned by `Cargo.lock`, and
follows their design:

| Repository | What temper takes from it |
|---|---|
| skein | the programming model and the testing strategy; lib and its journal; io, its machines and protocols (HTTP, JSON, TLS, the key-value store, channels, accounts); the UI kit and its text shell; the simulator, the fake machine and the fake person |
| smith | the agent: its runs, sessions and tools' families, its agent shell, its host domain and host protocol |
| jig | the core and its children (tasks, authority, people, the fleet, accounts, briefs, notes, views); the hub; the root's shape and its rails; the store, the workers' channel, LLM accounts, configuration, the clients' component; `jig-client`; the conformance world and its referee |

What temper adds is listed in `domain/README.md` (the domain) and
`protocol/README.md`, section 1 (the protocol layer). Where temper needs
something jig lacks, it is added to jig, with temper as its first user,
never built around jig in temper.

## 5. What temper promises

jig's promises (jig's `domain/model.md`, section 11) hold for temper,
checked by jig's referee in temper's worlds with temper's wiring. On the
forge, temper adds:

- **Nothing is forced.** temper never forces a push but one: an agent's
  copy replayed onto its landed base, under its lease, on a ref only its
  holder writes and no one builds on (`domain/copies/offers.md`, 6). It
  never writes to an
  object it does not own but as a participant, and never overwrites a
  change it did not make (`domain/forge/change/drift.md`, 1, and `domain/forge/change/gates.md`, 2).
- **A merge lands what was checked:** exactly the head its decision saw,
  with every requirement its branch's rules enforce met: CI, gates and
  approvals at that head, up to date on the decision's reads
  (`domain/forge/change/gates.md`, 2).
- **A landing temper did not make is news,** like any other
  (`domain/forge/topics.md`, 1.2).
- **A change temper did not make to what it owns holds the task that
  relies on it,** and the client says why (`domain/forge/change/drift.md`, 1).

## 6. Documents

- `status-areas.md`: areas and routing status.
- `domain/forge/change/repairs-later.md`: repairs, resolutions and releases: open questions.
- `domain/landing-forge.md`: what the forge shows of landings and their open questions.
- `protocol/git-later.md`: the checkout’s git: open questions.
- `protocol/git-sweep.md`: the checkout’s git: the sweep of its trash.

- **`domain/`:** temper's domain layer on jig's: its root, the forge
  connector, landings by turn (`landing.md`), what follows a landing
  (`after-landing.md`) and findings (`findings.md`, its reds after
  landing `red-findings.md`), the worker, and
  what temper fills in of smith's agent; and `testing/README.md`, temper's tiers, its fakes, its scenarios and its layout,
  on skein's testing strategy and jig's worlds. Its `README.md` gives the
  reading order, the structure, the names and the decisions.
  - `domain/root.md`: temper's root.
  - `domain/root-translation.md`: the root's boundary translation and output assembly.
  - `domain/root-restart.md`: restarting and stopping the root.
  - `domain/landing.md`: landing by turn.
  - `domain/landing-prepare.md`: preparing candidates, rounds and merge trains.
  - `domain/landing-proof.md`: keys, receipts and proof by dispatch.
  - `domain/landing-turn.md`: the landing turn and its trains.
  - `domain/landing-share.md`: a change's share of a landing, from its way.
  - `domain/after-landing.md`: verdicts and clearing after landing.
  - `domain/after-landing-runs.md`: tier definitions, scheduling and run reports.
  - `domain/after-landing-storage.md`: after-landing effects, reads and durable records.
  - `domain/agent/tools.md`: the agent's tool families and call contracts.
  - `domain/agent/tools-forge.md`: the agent's forge reads.
  - `domain/agent/tools-ways.md`: the agent's ways read, how work runs and a copy judged.
  - `domain/ways/values.md`: the four layers of a way's values and how they resolve.
  - `domain/ways/roles.md`: the ways a standing role may start and the values it may set.
  - `domain/agent/tools-change.md`: a change in the run's words.
  - `domain/agent/tools-goal.md`: a goal in the run's words.
  - `domain/agent/tools-start.md`: a start in the run's words, a standing role's and running work's, and what their briefs list.
  - `domain/agent/see-pages.md`: Ask temper's `see` lists, page by page, and its words for a list not read to its end.
  - `domain/documents/README.md`: a work's documents, in a ref of its own: saved, read by a goal's changes, kept and read through `temper ctl`.
  - `domain/forge/README.md`: the forge connector and its documents.
  - `domain/forge/branches.md`: task branches and held resources.
  - `domain/forge/branches-closer.md`: the goal closer's close, land and report steps.
  - `domain/forge/effects.md`: effects and recovery across restarts.
  - `domain/forge/writes.md`: the record of temper's own writes, and drift judged against it.
  - `domain/forge/releases.md`: a task's release: it finds first, and each failure's account.
  - `domain/forge/judgement.md`: a check's judgement: passed, refused, the runner's or broke, and whether a project's checks can flake.
  - `domain/forge/topics.md`: topics and landings as news.
  - `domain/forge/warm-jobs.md`: each landing branch followed, and a warm job sent to each worker at each move, with its catch-up, failures and the bases told.
  - `domain/forge/updates.md`: lazy, mechanical updates.
  - `domain/forge/adoption.md`: adopting repositories, rules, workflows and landing branches.
  - `domain/forge/adoption-connection.md`: a forge's connection, access state and removal.
  - `domain/forge/adoption-person.md`: who a person is on each forge: a box's link, a person's own, and which answers.
  - `domain/forge/change/README.md`: the change procedure and its documents.
  - `domain/forge/change/direct.md`: a change with no pull request, landed by temper's own push.
  - `domain/forge/change/drift.md`: a change's drift and its own writes.
  - `domain/forge/change/panel.md`: a change's panel.
  - `domain/forge/change/notices.md`: what a relay tells the senders of answers and words.
  - `domain/forge/change/records.md`: a change's records and room.
  - `domain/forge/change/repairs.md`: repairs and their outcomes.
  - `domain/forge/change/repairs-resolutions.md`: merge jobs and conflict resolutions.
  - `domain/forge/change/repairs-briefs.md`: gathering the forge sections of a brief.
  - `domain/forge/change/repairs-releases.md`: holds and releases.
  - `domain/worker/README.md`: the worker's root, assignments, runs and world.
  - `domain/worker/hosted-runs.md`: assignments, lifecycle and failures.
  - `domain/worker/agent-processes.md`: the worker's agent processes and their bounds.
  - `domain/worker/reach.md`: the stock fence a worker builds for a confined attempt, its readiness check and the attempts it refuses.
  - `domain/worker/checkouts.md`: workspaces, their stores and holds, a workspace kept for its run, and the checkout's open questions.
  - `domain/worker/checkouts-prepare.md`: checkout preparation, starting points and failure diagnostics.
  - `domain/worker/checkouts-push.md`: delivery, saving and their open questions.
  - `domain/worker/jobs.md`: job kinds, commands and failure diagnostics.
  - `domain/worker/bases.md`: a repository's base, its updates by the warm job, its copies, a restart and what the worker tells of it.
  - `domain/worker/output.md`: a job's processes' output, its chunks and its bounds.
  - `testing/README.md`: the testing overview, neighbours and layout.
  - `testing/tiers.md`: temper's testing tiers and their open work.
  - `testing/scenarios.md`: scenarios and their referee.
  - `testing/checks.md`: what the worlds check beyond the strategy.
  - `testing/checks-stage-one.md`: stage 1's golden, its check and its judge.
  - `testing/reference-case.md`: the case library and its opening act.
  - `testing/reference-case-changing-direction.md`: the case's change of direction.
  - `testing/reference-case-milestones.md`: the case's milestones and hand-offs.
  - `testing/workloads.md`: the fault vocabulary, seeded workloads in each world and restart comparisons.
  - `testing/workloads-kit.md`: the seeded draw, logical names, parties' acts and outcomes.
  - `testing/workloads-sweeps.md`: per-family and composed sweeps, exclusions and campaigns.
  - `testing/worker.md`: the worker's inspection adapter, the faults of its disk and workspaces, and their sweeps.
  - `testing/box/README.md`: where the box's own checks run, the facts they are handed at the shell's boundary, and what its slow binaries keep.
  - `testing/shells.md`: where temper's shells' own checks run, the facts they are handed at the shell's boundary, and what their slow binaries keep.
  - `testing/fixture-lifetime.md`: how each process a test or a journey starts ends with it however the test ends, and the starts left as they are.
  - `testing/qa/README.md`: QA after landing, beside the deployment: its
    tool, home and loop; its ledger (`testing/qa/ledger.md`), the
    watcher on main (`testing/qa/landings.md`), kept builds
    (`testing/qa/builds.md`), triage (`testing/qa/triage.md`), places
    and copies (`testing/qa/places.md`), a deployment at its place
    (`testing/qa/deployment.md`), a place's two kinds behind one
    interface (`testing/qa/kinds.md`), passes (`testing/qa/passes.md`),
    findings (`testing/qa/findings.md`) and the setups' catalogue with
    its twins (`testing/qa/setups.md`).
- **`protocol/`:** temper's protocol layer on jig's: the processes and
  the binary, the configuration, the credentials, temper's parts on the
  workers' channel, its families in the store, the floor
  (`protocol/floor.md`), the host tools and LLM
  accounts, the forge's protocol on skein's forge kit (skein's
  `forge/README.md`), git, and the forge's setup. Its `README.md` gives the
  reading order and the names.
  - `protocol/README.md`: the protocol layer's overview, reading order and names.
  - `protocol/service-routing.md`: the engine and worker services' routing.
  - `protocol/service-process.md`: the services in one process, its waits and stops.
  - `protocol/binaries.md`: the deployment's binaries and their closures.
  - `protocol/binaries-box.md`: the box's commands and standalone processes.
  - `protocol/binaries-client.md`: the client binary's interface.
  - `protocol/credentials.md`: credential records and forge access.
  - `protocol/credentials-llm-accounts.md`: LLM accounts and program sign-in.
  - `protocol/credentials-git-identities.md`: git identity credentials.
  - `protocol/store.md`: the store's families, keys and testing.
  - `protocol/store-versions.md`: records and store version changes.
  - `protocol/store-restart.md`: the store's restart and restore protocol.
  - `protocol/git.md`: git invocation mechanics, processes and testing.
  - `protocol/git-operations.md`: the checkout's git operations.
  - `protocol/git-bases.md`: a repository's base: its git and file operations, its `head`, the start's probe of how copies go.
  - `protocol/temper-dir.md`: what temper reads of a repository's `.temper/` and the judgement it makes of it.
  - `protocol/way-file.md`: a way's file, its recipes, the stock ways' files and their checks.
  - `protocol/ways-toml.md`: project defaults, gate recipes and the chat's recipe.
  - `protocol/way-reader.md`: the shared reader, the texts a work's record keeps and standing roles' grants.
  - `protocol/ci-file.md`: a repository's `.temper/ci.toml`, its gates and tiers and their tries, and its checks.
  - `protocol/landing-file.md`: a project's `.temper/landing.toml`, its landing rules and how it lands, and its checks.
  - `protocol/role-file.md`: a project's `.temper/roles/NAME.toml`, one standing role's charter, brief, budget, cadence, topics and grant, and its checks.
  - `protocol/way-gallery.md`: the gallery of ways temper ships, its reference pages for Ask temper, and its tests.
  - `protocol/configuration/settings-kinds.md`: the settings kinds and their values.
  - `protocol/configuration/settings-output.md`: output-derived bounds for larger models.
  - `protocol/configuration/worker.md`: the worker and agent configuration.
  - `protocol/configuration/reach.md`: why confinement is not a file input; the live project setting chooses the mode and the worker builds the reach locally.
  - `protocol/configuration/startup.md`: configuration at the first and later starts.
  - `protocol/configuration/limits-startup.md`: cross-limit startup checks.
  - `protocol/configuration/limits-client.md`: engine and client bounds and watch rooms.
  - `protocol/configuration/stock.md`: stock defaults and their sizing and policies.
  - `protocol/configuration/stock-settings.md`: default charters, templates, policy and project settings.
  - `protocol/setup/box-supervision.md`: step supervision, restarts, stops and output.
  - `protocol/setup/box-backends.md`: the retained sandbox and fake backends.
  - `protocol/setup/box-front.md`: the box beneath its terminal front.
  - `protocol/setup/box-connect.md`: local Box selection, bound ctl sign-in and the coding agent's skill.
  - `protocol/setup/owned-repositories.md`: the first repository and later makes or copies.
  - `protocol/setup/owned-sign-in.md`: signing in through temper to an owned forge.
  - `protocol/setup/playground-laying.md`: the playground's arrival laid from its seed and opened by the restart.
  - `protocol/setup/webhooks.md`: webhook delivery on a box.
  - `protocol/setup/crate-layout.md`: the setup crates and their dependencies.
- **`client/`:** temper's client on `jig-client`. Its `README.md` is the
  client: its client root and pages, the forge's client family, its view,
  the terminal, signing in, and the clients' listener; `client/forge/README.md` is the
  forge's part of the client, `client/web/README.md` the browser shell,
  `client/web/journeys.md` the browser's journeys as walks and their prints,
  `client/tui/journeys.md` the TUI's journeys as walks and their prints,
  `client/web/journey-redaction.md` a person's recorded file's redaction,
  `client/journey-writer.md` the one writer of main's journey files,
  run after each landing,
  `client/journey-writer-requests.md` how look requests are compared
  and rendered against the print, and how their verdicts are kept,
  `client/journey-walks.md` a journey's walk, printed in one process
  with no box, browser or recording,
  `client/web/look-requests.md` the look requests' round trip,
  `client/box-binary.md` how `temper box` finds or downloads
  `temper-box`, `client/view-crates.md` the view's crates and how it
  was cut into them, `client/domain-crates.md` the client root's
  crates and how it was cut into them,
  `client/drive.md` the session driving the browser, TUI and ctl for QA's
  recipes or a journey's walk on a box, a line at a time from a given build,
  `client/recipe.md` the recipes it walks to the states QA's cases start from,
  `client/ctl/README.md`
  `temper ctl`, temper for agents (reads, jig's operations and waits,
  from a command line), `client/ctl/findings.md` its reads of findings
  and of a goal's reds after landing, `client/ctl/tools-crates.md` the agents' tools'
  crates and how they were cut into them, and `client/web/mockups/` the pages' design: their look,
  parts, words and acts, binding for what is not built yet and
  reconciled to what temper draws, with a `STATUS.md` of their own.
  Its documents go by surface (the user, 2026-11-07): what is generic
  to the client in `client/` itself, the browser's in `client/web/`, the
  TUI's in `client/tui/`, and `temper ctl`'s in `client/ctl/`.
  - `client/README.md`: the client's overview and crates.
  - `client/root.md`: the client root's state, routing and requests.
  - `client/sign-in.md`: signing in and the small store.
  - `client/view.md`: the view's shape, limits, cards and times.
  - `client/view-navigation.md`: the view's navigation.
  - `client/tui/README.md`: the TUI's overview and loop.
  - `client/tui/directory.md`: the TUI's directory and local link.
  - `client/tui/host.md`: the TUI's host and seam.
  - `client/tui/box.md`: the TUI in front of a box.
  - `client/tui/box-startup.md`: the box front's stages and startup screens.
  - `client/tui/box-lending.md`: lending the box front's terminal.
  - `client/tui/box-web.md`: opening the browser from the box front.
  - `client/web/README.md`: the browser shell overview.
  - `client/web/shell.md`: the browser shell and host.
  - `client/web/serving.md`: serving the page and bundle.
  - `client/web/addresses.md`: addresses and navigation.
  - `client/web/handed-preview.md`: the standalone reader of a handed HTML snapshot.
  - `client/web/sign-in.md`: signing in.
  - `client/web/bundle.md`: the bundle in the binary.
  - `client/web/push.md`: push notifications.
  - `client/web/gallery.md`: the gallery and its tests.
  - `client/web/gallery-project-states.md`: project and settings states.
  - `client/web/gallery-journey-states.md`: journey and interaction states.
  - `client/web/look.md`: the shared look.
  - `client/web/look-welcome.md`: the welcome's look.
  - `client/web/look-settings.md`: settings and accounts' look.
  - `client/web/look-chats.md`: chats and their documents' look.
  - `client/web/look-ways.md`: ways of working's look.
  - `client/web/journeys.md`: journey walks and prints.
  - `client/web/journeys-recordings.md`: recording and replaying journeys.
  - `client/journey-walks.md`: a journey's walk.
  - `client/journey-walks-world.md`: executing a walk in a world.
  - `client/pages/README.md`: the pages' overview, reads and deferred checks.
  - `client/pages/address-contracts.md`: the pages' addresses, watches, reads and acts.
  - `client/pages/piece.md`: a piece's browser page, with its parts and timeline.
  - `client/pages/shared-behaviour.md`: task titles and terminal approval across pages.
  - `client/pages/needs-you.md`: the browser's needs and Only you.
  - `client/pages/needs-you-terminal.md`: the terminal inbox and its cards.
  - `client/pages/needs-you-tell.md`: filing a person's words through Tell temper.
  - `client/pages/needs-you-state.md`: the needs, replies and decisions the client keeps.
  - `client/pages/waits.md`: a project's waits, and the words a page says a wait in.
  - `client/pages/settings.md`: the settings and deployment frames.
  - `client/pages/settings-workflow.md`: How work runs and choosing a way.
  - `client/pages/settings-proposals.md`: proposing, reviewing and deciding settings.
  - `client/pages/home.md`: a project's Home and the rules for its parts.
  - `client/pages/home-across-projects.md`: Home's aggregation across projects.
  - `client/pages/home-findings.md`: findings' severity, groups and cards on Home.
  - `client/pages/home-to-begin.md`: the optional setup steps and navigation on a project's Home.
  - `client/pages/home-decisions.md`: Decided for you and overturning a decision.
  - `client/pages/home-writing.md`: Home while the status agent writes the brief.
  - `client/pages/home-status-agent.md`: Home, Home on All projects and the TUI's Status tab while a project's status agent is off.
  - `client/pages/welcome.md`: the welcome's frame, Forge and Ready.
  - `client/pages/welcome-model.md`: connecting and trying a model in the welcome.
  - `client/pages/accounts.md`: the accounts page and connecting an account.
  - `client/pages/accounts-words.md`: the accounts' phrasebook, waits and sign-in words.
  - `client/tui/pages/README.md`: the TUI's state, shared words, foot and commands.
  - `client/tui/pages/header.md`: the two-line header on the launchpad, welcome and starting screens.
  - `client/tui/pages/sign-in.md`: signing in and renewing from the engine's link, and at a deployment by name.
  - `client/tui/pages/refused.md`: the screen for a build the engine refuses.
  - `client/tui/pages/launchpad.md`: the launchpad and its needs walk.
  - `client/tui/pages/status.md`: the launchpad's Status tab.
  - `client/tui/pages/keys.md`: the launchpad's keys: its list's single keys, renaming on a row, the keys screen.
  - `client/tui/pages/chat.md`: a chat's conversation and question.
  - `client/tui/pages/every-call.md`: Ctrl-t's every call shown, each with its result whole.
  - `client/tui/pages/copy.md`: a chat in its own copy: its start, first line, offers, attending and close.
  - `client/tui/pages/change.md`: a change's page: its step, its pull request or none, its changes, its head's checks and its landing.
  - `client/tui/pages/design-session.md`: Ask temper’s document pane and reply choices; the old design session is retired.
- **`cli/`:** temper's command lines: each binary's package, crate,
  table, help, exits and environment, and the test set its tests read
  (`cli/README.md`). The reference documents generated from the tables,
  each binary's `<binary>-args.md` and `<binary>-env.md` and the test
  set's `test-env`, are in the tables' crates (`cli/README.md`, 9).
- **`playground.md`:** the box's playground run whole in a visitor's
  browser: the world's composition, its stories as data, the page and
  its frame, how it is served, bounded and tested.
- **`release.md`:** the download: the one Linux binary of a release,
  its identity and floors, what the machine must have, how a release
  is made, Apple Silicon's file for the site, and its walk on a fresh
  machine.
- **`draft/`:** the drafts, the vision this design is written from
  (the repository's `DESIGN.md`). `draft/after-landing-repairs.md`
  stays here while its reference deployment milestones are still to run.
- **`draft/archive/`:** finished drafts kept with their design departures,
  including `draft/archive/layouts-both-ways.md`,
  `draft/archive/model-speeds.md` and `draft/archive/whose-red.md`.
- **Status files:** beside each document, `<name>.status.md`, where
  the code lags or departs from it; `STATUS.md` tells how to roll them up.

## 7. Conventions

- **A bare file name** names a document of the same directory: in
  `domain/`, `client/forge/README.md` is `domain/forge/README.md`; in `protocol/`, it is
  `protocol/forge/README.md`. temper's other documents are named by their path
  from there: `protocol/forge/README.md`, `../client/README.md`; from this
  directory, `domain/root.md`.
- **Code cites a section** by the document's path from this directory,
  at module or type level: `domain/forge/change/README.md`, 2; `protocol/forge/README.md`,
  2.2; `client/pages/README.md`.
- **jig's documents** are named with jig's name and their path in jig's
  `docs/design/`: jig's `domain/connectors.md`, jig's
  `protocol/channel/README.md`, jig's `client/domain/client/README.md`. jig has two
  `jig/docs/design/client/domain/client/README.md` and two `testing/README.md`, so a bare jig file name is never
  enough.
- **smith's documents** likewise: smith's `domain/run.md`. skein's
  foundation documents by their own names: `programming-model.md`,
  `testing-strategy.md`, `notes.md`; skein's design documents with
  skein's name: skein's `runtime/lib.md`.
- **Each document** says in one page what it is, then its structure, its
  parts, what it owes and is owed below the domain, its world, and what
  is open. It states the contract; where the code lags or departs is its
  status file's.

## 8. Open questions

- **A second connector:** test environments, which an agent provisions,
  explores and tears down. It would check that jig's connector contract
  is not the forge's in disguise. It waits for a need.
- **A person's approval as a rule:** whether temper alone enforces it,
  or posts the approval as the person, with a forge credential they
  signed in with, so that the forge's protection requires it too
  (`domain/forge/README.md`, section 11).
- **Contributions in and out:** outside contributions to a project
  temper works on, and temper's own contributions upstream
  (`domain/forge/README.md`, sections 7 and 8). Neither is needed first.

## 9. Crates' names

temper's crates follow jig's rule (jig's `crate-names.md`, section 1), with
temper's side before the layer:

- `temper-engine-domain` (the root), its typed ports and journal in
  `temper-engine-domain-boundary`, its way recipes and paths in
  `temper-engine-domain-ways`, and its forge children
  `temper-engine-domain-forge`, `-forge-vocabulary`, `-forge-change`,
  `-forge-landing`, `-forge-issues` and `-forge-tiers`, which own skein's forge client,
  `skein-forge-client`, and its calendar, `temper-engine-domain-calendar`;
  `temper-worker-domain` (the worker's root),
  `temper-worker-domain-checkout` and its job capability,
  `temper-worker-domain-tooling` (`domain/worker/jobs.md`);
- the protocol layer's: `temper-worker-protocol-git`,
  `temper-protocol-store`, `temper-protocol-records` (the forges'
  records), `temper-protocol-worker-wire`, `temper-protocol-brief` (the
  brief's fitting), and `temper-engine-smith`, the translation to smith; the forge component is skein's,
  `skein-forge-connection`;
- the forge's, of no side: skein's, `skein-forge` (its documents and
  call plans, which the forge component and the setup share) and
  `skein-forge-setup` (reconcile); its setup's rest, outside the
  services, `temper-forge-setup`, `temper-forge-setup-shell` and the
  box's machine, `temper-box-machine`; a pinned binary's fetch and Claude Code's launcher, of
  no side, `temper-fetch`, `temper-fetch-shell` and `temper-launcher`;
- the user documentation's, of no side, `temper-docs`
  (`protocol/documentation.md`); the settings' form, `temper-settings-form`;
  `temper-box init`'s files, `temper-init`; the fakes the binary ships,
  `temper-fake` and `temper-fake-git` (`testing/fakes.md`, 3);
- the playground's, of no side: its composition, `temper-playground`,
  its page, `temper-playground-page`, and the fake git program it hosts,
  `temper-fake-git-hosted` (`playground.md`, 3);
- the client's, under `temper-client-` (`client/README.md`, section 2);
- the services, `temper-service-core`, `temper-engine-service`,
  `temper-worker-service` and their one process, `temper-service`
  (`protocol/services.md`); the box's binary, `temper-box`, and
  the engine's, `temper-engine`, packages under `bin/` whose crates are
  `temper-box-shell` and `temper-engine-shell`, with the shell they
  share, `temper-shell`, and `temper-version` (`cli/README.md`, 2); the
  deployment's client, `temper`, with its `temper-client-shell` crate, and its agent, `temper-agent`
  (`protocol/binaries.md`).

`protocol/components.md` says what each holds and depends on. Test
kits are named by their kind (`testing/temper-github-app`); the
forge's are skein's (`skein-fake-forge-domain` in skein's `crates/`,
`testing/skein-throwaway-forgejo`), and the worlds live in `tests/`
(`testing/README.md`, section 5).
