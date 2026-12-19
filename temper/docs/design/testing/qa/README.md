# Landed QA

## Purpose

QA after landing, beside a deployment: code watches main, keeps builds,
restores setups, files findings and starts agents; agents triage each
landing into cases and run passes over them at places. It serves the
project's areas with findings filed as goals, and its owner with lines
about its own state. It builds nothing, takes none of the deployment's
worker slots and runs on the machine that holds the places.

## Ideas

- **One tool, one home:** `temper-qa`, every command internal, configured
  by the deployment through `qa.json` in the home
  `TEMPER_INTERNAL_QA_HOME` names, which holds all QA keeps.
- **The ledger:** one JSON document per project, the only record of QA's
  state, written whole under a lock by the loop and the agents' commands
  alike. Its rules refuse what does not fit; a refusal names what it
  refused and records nothing, the agents' only feedback.
- **No coordinator:** one loop, `temper-qa run`, moves landings, cases,
  passes and builds on what it sees. A tick watches main, ends and starts
  triage, ends, resumes and starts passes, files requests, reports cases
  waiting for a build, deletes builds and gives lines, each step saved
  before the next, woken by a socket every saving command pokes, by
  process exits and by its nearest deadline. Each agent session is a
  leaf: it records through commands and ends with its process.
- **The watcher:** main's ref read on every tick; every commit a move
  gained listed, so a goal's merge carried off the first-parent line is
  seen, and seen once. A landing is a goal's merge.
- **Kept builds:** the deployment builds the box, its client, the drive
  tool, the deployment's engine, worker and agent and the web bundle at a
  landed tip and hands them to `temper-qa build keep`, which checks each
  executable's version, writes a sha256sum manifest and records it.
- **Triage:** one landing at a time, an agent session given the landing's
  draft, diff and the surfaces, ctl's first; it answers none with why,
  cases, or a gap. A case for a page or ctl group a queued case covers
  joins it.
- **Places and their two kinds:** a fixed directory with its own `bin/`
  where one box runs, or one deployment's processes, the kinds behind one
  interface, differing only by their values. A pass installs its build
  there.
- **Setups:** one catalogue of recipes, each drive lines from its parent.
  Restoring one unpacks the newest copy of its chain; a copy the build
  refuses is made again from the nearest ancestor whose copy restores.
  A pass may add or change recipes, proven by walking from their parent
  on the same build, and carries them in its request.
- **The held drive session:** `pass open` starts a holder keeping one
  drive session on the place; `pass line` gives it a line and prints the
  answer; `pass close` ends it. ctl cases come first, with no browser.
- **Passes:** a pass takes the newest reached kept build holding queued
  cases, and every case it holds, in one step; one agent session covers
  them, recording outcomes, findings, notes and gaps as it goes. With
  failed cases it files a request and waits, and resumes on a build
  holding its goal's landing to check each finding.
- **Findings:** each with its setup and the lines that reproduce it,
  linked to an open one it matches; a pass's open findings go back as one
  request, put on main by the deployment's command, with one goal started
  on it; after two goals a finding is handed on.
- **Gaps:** what QA should judge and cannot yet (`ctl`, `fake` or `qa`,
  owned by kind), recorded by triage or a pass, filed together as one
  request with no goal, closed by a landing carrying `QA-gap: N`.
- **Lines:** one sentence about QA's own state for an area, kept once in
  the ledger and given once to `notify`; never a finding against temper.

## Invariants

- One loop per home, holding `run.lock`; a second is refused. At its
  start every session the ledger still has running ends as lost.
- Every record is a whole-ledger transaction under `ledger.lock`; a
  refusal writes nothing; a read takes the lock too.
- Landings are triaged in main's order, one session at a time.
- A case is in one pass at a time; a session's end decides each case's
  state; a case blocked twice, or answered as a gap, leaves the queue.
- One pass at a place at a time, on setups of the place's kind.
- A build is deleted only once no pass can need it: unheld, reached by
  triage, and either a newer reached build exists or no queued case asks
  for a landing it holds.
- A saved command stays saved whatever its wake does; nothing waits on an
  agent's words.
- A failed step is tried again at the next wake or after 60 seconds; one
  failing for an hour is a line, once.
- QA's own faults are lines for its owner, never findings.

## Edges

- **The deployment** owns the home and `qa.json`, runs `temper-qa run` as
  a service, calls `wake` after moving main and `build keep` after each
  build, and supplies the agent, request and `notify` commands.
- **The drive tool** (`temper-client-journeys`, from the place's `bin/`)
  walks recipes and runs the drive session at either kind of place; its
  command line, answers and exits, `qa.json`, the copies and the recipes
  stay stable, so a place's build and the QA tool of another commit still
  speak. Its area: [the client](../../client/README.md).
- **The box and its fakes** (`temper-box`, `temper-fake`): every setup's
  forge is the box's fake Forgejo elsewhere, its model the fake model;
  the twins' setups replay `temper-twin-tool`'s scripts.
- **A pass's agent** plays temper's user, its hands in
  `temper/docs/development/qa.md`.
- **Tools' shape:** as temper's tools are ([testing](../README.md)).

## Decisions

- A loop moving records on what it sees, agents as leaves: no
  coordinator to keep in step with agents' words.
- A JSON ledger written whole under a file lock, not a database: small,
  one writer at a time.
- Blocking socket and child-waiter threads, not the service model's ring:
  std and `skein-shell` give these events with no new dependency; the
  threads only report, and the loop alone advances the ledger.
- The machine behind faces (git, processes, clock, drive, archive,
  files): every rule runs over a world in memory; only the production
  faces need the kernel.
- Copies as plain tar archives, made again from recipes when a build
  refuses them: a state in seconds, kept honest by its recipe.
- A copy is made again when the walk from it ended 4 having answered no
  line: a walk's output carries no ready mark an older build would print.
- Setups on the fakes alone, so no place runs a Forgejo or a runner.
- One catalogue in the tool's crate; a kept build older than the move is
  read from its old directory under `temper/docs/development/qa/`.

## In the code

- `temper/bin/temper-qa`: the binary; makes the production faces once.
- `temper-qa-tool`: the command table (`cli`, rendered into
  `reference/`), the loop (`runner`'s `Run`), the `Ledger` and its
  `Home`, the place's `Kind`, the holder (`hold`), the `faces` and the QA
  world (`testing`).
- Tests: `step` (values), `domain` (the QA world in memory), `suite` (the
  production faces), and the binary's suite.
- Setups: `temper/crates/temper-qa-tool/setups/`.

## Contracts

- [`ledger.md`](ledger.md): the ledger's stored form, its upgrades, and
  its lock and writes.

## Open questions

- A line's medium: `notify` today; temper's routing by area may take it.
- Evidence stays beside the ledger, named by the request, until a
  finding is a look's.
- A finding's goal settings are the deployment's command's, until the
  ledger shows what they need.
- A place's nine ports named in `qa.json` rather than listed, once a kind
  binds a use no position names.
- A pass's bound, 7200 seconds, until session times say otherwise; cases
  left by a bound return uncounted and may be taken at once.
- A copy's archive stays uncompressed until its size tells against it.
- A twin's states between plan and landing (CI running, a review under
  way), once a case needs one.
- Unbuilt work: [`unbuilt.md`](unbuilt.md).
