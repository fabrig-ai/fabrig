# landed-qa: status

2026-11-21. Where the design lags or departs from [landed-qa.md](landed-qa.md).

Milestone Q1 is designed in `../../testing/qa/README.md` and its documents: the watcher on main's ref, the deployment's kept builds, triage, and the ledger's landings, cases and builds.

Milestone Q2, what the first passes need of temper, is designed and
built: the drive session (`../../client/drive.md`), recipes and their walk
(`../../client/recipe.md`), the fake model's given scripts and strict
switch (`../../protocol/setup/box-backends.md`, 1; skein's `testing/fakes/llm.md`,
2.5), a box started again with a newer build (`../../protocol/setup/box.md`,
1) and a store below the floor refused by name, naming bridge build
`3d1c717d379e`, with no finding (`../../protocol/store-restart.md`, 1). The draft
leaves `../../domain/findings.md`, 8, temper's own pass, as it is (`landed-qa.md`, section 2
).

Milestone Q3, passes on the web client, is designed in
`../../testing/qa/places.md` (places, copies, their making again and the
drive session held open), `../../testing/qa/passes.md` (a pass's start,
session, end, resume and report) and `../../testing/qa/findings.md`
(findings, their request and its goal), with the ledger's passes,
findings and case outcomes (`../../testing/qa/ledger.md`, 2.7 to 2.9 and 4.8 to 4.16
) and the first recipes in `temper/crates/temper-qa-tool/setups/`.

Milestone Q4, the TUI and deeper states, is designed in
`../../testing/qa/setups.md` (the setups' catalogue: the TUI's recipe and
B0's and B1's twins as setups), with a pass taking `tui` cases by default
(`../../testing/qa/README.md`, 3.2; `../../testing/qa/passes.md`, 4), places
with their own ports (`../../testing/qa/places.md`, 2), the figures bounds
and places are tuned from (`../../testing/qa/ledger.md`, 2.10, 4.17 and
6), fake forges that keep their state across a restart (skein's
`testing/fakes/forge.md`, 2.7 and 5, `skein/docs/design/testing/fakes/github.md`, 1.7;
`../../testing/fakes.md`, 2; `../../protocol/setup/box-backends.md`, 1), and scripts
that take values from the conversation (skein's `testing/fakes/llm.md`,
2.6; `../../protocol/setup/playground.md`; `../../testing/fakes.md`, 1).

Milestone Q5, QA on the fakes alone, is designed in
`../../testing/qa/setups.md` (every setup on the box's fake Forgejo, no
place running a Forgejo or a runner), `../../client/drive.md`, 3.4 and 3.5
(ctl lines naming the box's values, and `forge` lines committing a
recipe's files to the fake Forgejo as the person, no credential named),
`../../client/recipe.md`, 2 and 4 (a recipe's `files/`, in its hash), a
pass's `files/` (`../../testing/qa/passes.md`, 2; `../../testing/qa/places.md`,
5 and 6), a head's CI declared by what it holds (skein's
`testing/fakes/forge.md`, 2.3, and `skein/docs/design/testing/fakes/forgejo.md`, 1; `../../testing/fakes.md`, 2;
`../../protocol/setup/box-backends.md`, 1), and the process-tier story of a box at
its place on its fake forges' state (`../../testing/process-tier.md`).

Milestone Q6, ctl on a deployment, is designed in
`../../testing/qa/deployment.md` (a deployment's session: its documents
rendered with the place's names, its preparation, its processes, its
lines' values, `deployment patch`, its stop and exits),
`../../client/drive.md`, 2.1, 2.3, 2.6, 3.4 and 3.8 (the `ctl` surface, a
session of ctl and `forge` lines signed in from a file, and a
deployment's lines), `../../client/recipe.md`, 2, 4 and 5.1 (a deployment's
recipe and its walk), `../../testing/qa/places.md` and
`../../testing/qa/README.md`, 3.2 and 6 (places of the deployment's kind),
`../../testing/qa/triage.md`, 3 (ctl cases first, of the configured surfaces
alone), `../../testing/qa/gaps.md`, `../../testing/qa/setups.md`, 5 and 6 (the
first deployment setup, `turn-landing`) and `../../testing/process-tier.md`
(the story of a deployment at its place).

Milestone Q7, the web client and the TUI on a deployment, is designed
in `../../testing/qa/deployment.md`, 2 and 5 to 9 (`{place.bundle}`, the
browser signed in from the engine's fresh link, web and tui lines on
the engine's origin, `deployment patch` ending the TUI and loading the
page again, the end closing both first), `../../client/drive.md`, 2.1,
2.3, 2.4 and 2.6 (`--ctl` beside `--deployment`), `../../client/recipe.md`,
2 and 5.1 (a deployment's chain with web and tui lines, walked in a full
session), `../../testing/qa/places.md`, 4 and 5, `../../testing/qa/passes.md`,
4, `../../testing/qa/triage.md`, 3 and `../../testing/qa/ledger.md`, 4.3 (web
and tui cases on a deployment's setups, run after its ctl cases), and
`../../testing/qa/setups.md`, 5 and 5.1 (`turn-landing`'s engine serving
the place's bundle, and `turn-landing-clients`).

Milestone Q8, one framework, is designed in `../../testing/qa/kinds.md`
(a place's operations, install, start, stop, save, restore and the
lines' values, each written once for both kinds; the kinds' table, the
only place they differ; the nine ports named by use; the drive session's
one place behind one interface; the QA tool's kind answering its
values, each kind's pinned agent left out of a copy, and triage
offering the setups of the kinds the places run), with
`../../client/drive.md`, 5, `../../testing/qa/places.md`, 2 and 8,
`../../testing/qa/triage.md`, 3, and `../../testing/qa/setups.md`, 5.2 and 7
(each box setup weighed and kept the box's, and `ctl-hello`'s state,
which needs nothing of a box, reached at a deployment's place too by
`stock-landing`, one setup in two places; the user, 2026-11-16).

- **Design lags:** none.

- **Design departs:**
  - 5: a copy leaves out its worker's pinned agent, the program and configuration the worker writes into its root's `agent/` at each start (`../../testing/qa/places.md`, 4; `../../testing/qa/deployment.md`, 2), where the draft has a copy the place's whole data: that directory is the build's, a box's 354 of its 372 MB, saved and restored at every setup, and in a copy restored for a newer build it would hold the older program only for the start to replace it. Every start pins from the place's `bin/`, as the draft has the copies name the place's programs. The goal's designer, 2026-11-16.
  - 5: `project-landing` connects the box's fake Forgejo as its admin through a ctl line naming the box's values, where the draft names the web journey's setup as the first recipes' source: the web's connect takes the admin's token itself, which no recipe names, and gives no git program, so the box's agents would reach no fake forge's git. It reaches the journey's state, Hello with `work/hello` and ChatGPT, on the fake Forgejo (`../../testing/qa/setups.md`, 2). The goal's designer, 2026-11-12.
  - 6, 10: a take reads the whole conversation, the agent's brief in its system text among it, rather than a tool's output alone, since a review's brief is where its pull request and head are named (skein's `testing/fakes/llm.md`, 2.6). The goal's designer, 2026-11-12.
  - 2, 12: bounds and places are tuned by the deployment from `temper-qa tune`'s figures and suggestions, never by the loop itself, since `qa.json` is the deployment's (`../../testing/qa/ledger.md`, 6). More than one place gives each place its own ports (`../../testing/qa/places.md`, 2). The goal's designer, 2026-11-12.
  - 3, 10: the client a build keeps is the TUI's recording build (`temper` with `TEMPER_INTERNAL_RECORD=1`, `../../client/tui/journeys.md`, 2), beside the bundle's recording build: the drive session reads the TUI's frames from its saves, replayed natively, since nothing in the tree reads a pseudo-terminal's screen (`../../client/drive.md`, 2.1 and 3.3). The goal's designer, 2026-11-12.
  - 10: a journey is its version-2 walk, printed in a world; main's pages have one after-landing writer (`../../client/journey-walks-world.md`, 1; `../../client/journey-writer.md`). The drive session walks a journey's chain on a box or deployment, or QA's recipes, with a given build in scratch, without writing main's pages (`../../client/drive.md`, 2.7; `../../client/recipe.md`, 5). The journey-walks draft's rule (`journey-walks.md`, 4 to 6).
  - 7: outside a journey's session, the session signs the TUI in itself, by the browser's approval, when a line first needs it, so that no recipe approves and a recipe walks the same from a fresh box or a copy; a journey's walk says `tui approve` explicitly (`../../client/drive.md`, 3.3). The goal's designer, 2026-11-12.
  - 6: B1's twin commits the gate its fixture holds, not ../../../development/acceptance.md, 7's later text, which the twin never met (`../../testing/qa/setups.md`, 4.4). The goal's coordinator, 2026-11-12.
  - 3: a kept build's `bin/fake-claude`, smith's fake of the coding agent's command line, prints no temper commit as its version; it is held by the build's manifest alone, and every temper executable of the build prints the commit (`../../testing/qa/builds.md`, 3). The goal's designer, 2026-11-12.
  - 5, 7: a recipe's step that broke with no landing meaning it to fails the cases on that setup, with its finding, as section 7 has it, where section 5 says they are blocked by it: failed, they come back at the pass's resume (`../../testing/qa/places.md`, 7). The goal's designer, 2026-11-12.
  - 8: a pass's request is a report, `temper/docs/development/qa/requests/pass-<P>-<R>.md`, rather than a draft in `draft/`: it lists findings, not a vision, and needs no status file (`DESIGN.md`, section 4). The deployment's command puts it on main and starts its goal, since how a request reaches main and how a goal starts are the deployment's (`../../testing/qa/findings.md`, 4 and 5). The goal's designer, 2026-11-12.
  - 9: a pass session that records nothing counts its cases as blocked, so that a session that does nothing is not taken again without end; cases with no outcome go back uncounted beside a session that recorded something (`../../testing/qa/ledger.md`, 4.12). The goal's designer, 2026-11-12.
