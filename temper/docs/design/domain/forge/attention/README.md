# Attention: what reaches a person, waits and follows

## Purpose

What the forge connector keeps so that a person is asked only what is
theirs to judge and sees what moved: a person's facts and dial, what an
agent decided for them, what changed since they last looked, the
status agent's brief, push to their devices; the waits every procedure
of the forge reports, with their bounds; and follows, which turn
another project's landings into changes. It serves Home, Needs you and
the waits views, agents' `decided` tool, standing roles and owners of
follows. The connector's map is [`../README.md`](../README.md).

## Ideas

- **A person's facts** (`PersonFact`, `Dismissed`, `Dial`, `Device`):
  kept by the connector because its store holds temper's families,
  though they owe nothing to the forge; each per party, restored whole.
- **What changed since a person last looked:** a project's landings
  counted (`ProjectFacts`), a person's sittings (`Looked`), and their
  brief; a document computed at its read.
- **The dial:** `hands-on`, `as-set` or `hands-off`, a person's own per
  project; it shifts the project's classes one step for that person
  alone, never moving `MustAsk` or a fixed kind's wait.
- **What reaches a person** is written in the project's `.temper/ways.toml`
  alone (each kind's class, path sets' classes, else the stock table),
  read at the home's last good revision and judged by one pure function,
  `temper-protocol-reaches`'s `judge`.
- **Decided for you:** an agent's `decided` asks the connector whether
  it may decide for the person its question would reach; each judged
  call writes a row, decided or asked, kept 7 days a project, and the
  person can overturn a decision once.
- **The status agent:** the few lines at the top of a project's Home,
  written for one person by the stock's status charter, at most once a
  sitting and an hour, only with something new; no timers. A project's
  switch, settings kind 23, turns it on; off, a look asks nothing.
- **Push:** each need's arrival pushes to every device of its person,
  where the deployment configures push; a decision of the dial pushes
  nothing. Mail and a digest are not built.
- **Waits:** after each step of a change, a landing, a closer, a tier's
  run or a follow, the forge tells jig's core the task's waits, at most
  four, named by codes the client reads; each has a bound, its own clock
  or its kind's step figure, and at the bound a hold with one shape of
  words. A making and a release keep their bounds in the forge itself.
- **Behind an outage:** a wait on a forge in an outage has no bound; when
  it ends the bound returns, moved later by the gap.
- **No bound, with a reason:** a wait behind another task (a turn, the
  outbox's earlier entries, a dependency) is bounded by that task's own
  waits; an operator's hold, a follow watching for its source's next
  landing (*standing*) and a tier's running run (*no deadline*) have no
  bound and show their age.
- **A follow** (settings kind 12): a source branch of a repository its
  project adopts as context, path prefixes, a target, an owner (a person
  or a standing role), how its changes start, and its check. Each
  landing touching the paths, or with files unknown, joins the follow's
  queue; a follow task makes one change per landing, in order, each
  depending on the one before; the owner starts, holds, skips or merges
  them; a gate of its own checks each against the source commit.
- **Lag and parity:** the landings neither followed nor skipped, and the
  check's newest verdict, kept by code and shown with the dependencies.

## Invariants

- No timer starts a brief: a person who doesn't look spends nothing.
- A device's endpoint and keys let whoever holds them push: no log
  prints them and no one but their party reads them.
- An agent's decision never moves what must be asked; only the dial and
  the project's classes decide, at the home's last good revision.
- A write in flight is never given up at a bound; a sign-off goes
  overdue rather than holding.
- A follow's changes land in the source's order; each landing in its
  paths is followed or skipped once, never twice; no follow change is
  held for a cancelled dependency.
- No follow question leaves the target's project, and the source's
  project is told nothing.

## Edges

- **jig:** needs and their arrival, person tasks, the waits record and
  deadlines (a forge outage moves no deadline), standing roles and their
  cadence, the served chat that names a caller's person.
- **The root** finds a caller's person and hands it to `decided`; it holds
  each push as a delivery behind the decision's commit.
- **Protocol:** `.temper/ways.toml`'s classes and sets, the settings
  kinds, `application.push`, store families
  ([`../../../protocol/README.md`](../../../protocol/README.md)).
- **Clients:** Home, Needs you, Decided for you, the waits view, the
  follows document and `temper ctl follow`.
- **Change procedure:** a follow change is a change; its gate and
  repairs are the change's ([`../change/README.md`](../change/README.md)).

## Decisions

- The classes are the project's and in `.temper/`, reviewed as code; the
  dial is each person's; no setting holds either.
- `Decided` keeps its asking party: "decided for you" would be false on a
  colleague's Home.
- A sitting keeps the count seen at its start, so coming back never
  reads as nothing landed.
- A brief per person, at most hourly, rather than one a project: a run is
  small and only a person who looks starts one.
- A bound counts from a wait's *since*, which only a step that advances
  moves: a read again at a deadline is a poll, not an end, so a wait
  that reads without advancing still reaches its bound.
- At its bound a wait holds with words naming what it waited for, rather
  than retrying: past a generous bound it has stopped for a reason
  someone must see.
- Wait clocks of landings, closers, releases and room are not stored: a
  restart starts them again, sparing a stored field each.
- A follow's changes are made by code, not by its owner, so a procedure
  stands between; a person's follow is the deployment's task.
- A follow change's words carry the landing's commits and paths and a
  comparison link, not its diff: no forge read gives a range's patch.

## In the code

- `temper-engine-domain-forge`: `away` (dial, decided), `status` and
  `status/report`, `devices`, `dismissed`, `waits`, `follows`,
  `follow_check`, `standing`.
- `temper-engine-domain-forge-vocabulary`: `away`, `devices`,
  `dismissed`, `status`, `follows`, `settings/follow`.
- `temper-protocol-reaches`: the kinds, classes, stock tables, `judge`.
- `temper-engine-service-stock`: the status agent's words (`status.txt`).
- Worlds: the engine domain world's `forge_routes::follow_changes` and
  `red_findings::follows`; the client world's `follows` suite.

## Contracts

- [`follow-check.md`](follow-check.md): the inputs a follow's workflow is
  dispatched with, and how it reports.

## Open questions

- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
