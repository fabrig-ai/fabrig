# An agent's copy

Provisional, 2026-11-29, from `../../draft/archive/pair.md`, sections 3 to 5,
and `../../draft/ways-recipes.md`, sections 2 and 3
(`../../draft/archive/pair.execution.md`, P1). An agent in a conversation with
its person may hold a **copy** of a repository of its own: a branch and
an offer ref on the forge, and a warm checkout on a worker, kept between
its turns and saved at each one's end. It edits and runs there as an
implementer does, talks as a chat does, and offers what it delivers for
its person to land, by code. A way gives an agent a copy with `holds =
["copy"]` (`../../protocol/way-file.md`, 3); the stock's Pair way is one
(`../../protocol/way-file.md`, 8). This document is the copy, its run,
what it holds and its bounds; its offers, "Land this", its change's
repairs and its move after landing are `offers.md`. The forge child
keeps a copy's records, as it keeps a change's.

## 1. In one page

- **A copy's holder** (2, 3) is an agent task of a way's work, in a
  conversation, ended by its result or its requester's cancel, with no
  closer: its copy never lands, so it is neither tracked nor closed.
- **Two refs of its own** (2): its **copy**, which its saves and
  deliveries move, and its **offer**, which a passing delivery alone
  moves; made at the base when it starts, deleted as it closes, and
  refused as a source to anything else.
- **Its run** (3) is Finite in conversation: each reply parks it, the
  host saving the copy as it parks; its person's words wake it; a
  `finish` with a report or a failure ends it. Its participant is its
  requester alone.
- **It holds what an implementer holds, and starts nothing** (4): the
  stock `pair` charter takes the implementer's tools, `shell` included
  where a deployment grants it; its host pushes to its own refs alone;
  jig refuses every task it asks for; its sub-agents inspect alone.
- **Bounded** (5): no worker held between turns; its own budget pays
  its turns; an idle ask after three days; at most 16 live copies per
  person, each a project's setting; closing deletes its refs.
- **From `temper ctl` alone** (6): `chat start --way pair` starts one,
  `task message` talks, `task show` reads its copy, its offer and its
  change, `task land` lands an offer (`offers.md`, 3), `task cancel`
  closes it. No page changes until the pages' pass.

## 2. The copy and its offer

- **Its repository:** the project's home, as a goal's own branch's is
  (`../forge/branches.md`, 1): a project with no home adopted, or whose
  home its work may not write, holds no copy, and its start is refused
  saying so.
- **Its names,** under the repository's prefix and the work's root, as
  temper's other branches (`../forge/branches.md`): the copy
  `<prefix><root>/p<task>`, the offer `<prefix><root>/o<task>`, the task
  the holder's, which is its work's root.
- **Held from the start:** the holder's template names the copy's
  symbol, which the connector resolves into the two refs' holdings as a
  goal's symbol resolves into its branch's (`../forge/branches.md`, 1),
  exclusive. Both are made at the repository's landing branch's tip as
  the hold is taken, the taking's effect, from one read, and the copy's
  record keeps that commit as the copy's **base**. A make that errors is
  retried as a goal branch's is, and held past its bound. No turn is
  assigned until both are made.
- **Its record,** the forge's, keyed by the holder's task: the
  repository; the base; the copy's head and the offer's, as their
  settled writes leave them; the last save, its outcome and when; its
  offers (`offers.md`, 2); its change and the offer that change landed
  (`offers.md`, 3); a repair's or a replay's due start (`offers.md`, 5
  and 6); and its asks.
- **Written by its holder's runs alone,** one at a time, through the
  host (3, *Saved*; `offers.md`, 2), and by the move after landing
  (`offers.md`, 6). The engine admits a push to the copy from its
  holder's run, checked or a save, and to the offer from a checked
  delivery alone, each under its lease: the head the copy's record
  keeps. Anything else is refused at admission, as a push outside a
  task's holdings is (`../forge/writes.md`, 2). A push by another
  identity is drift (`../forge/change/drift.md`, 1): the holder is held,
  its words naming the ref.
- **Readable as change branches are:** on the project's repository,
  where change branches live; a project on a public repository publishes
  a copy's saves as it publishes a change's.
- **No one builds on them:** a copy's or an offer's ref is refused as a
  source wherever a branch is taken as one: `OpenChange`'s `branch`
  (`../forge/change/opened.md`, 2), a run's `change` call handing in a
  branch (`../agent/tools-change.md`, 1) and a follow's branch
  (`../forge/follows.md`), each by its name's marker, saying the ref is a
  copy's. Only "Land this" opens a change from an offer (`offers.md`, 3).
- **Deleted as its holder closes,** both refs, whatever its state, as
  the release of their holds (`../forge/branches.md`, *Deleted as their
  tasks close*): a change it opened has its own branch and stays.

## 3. Its run

- **Finite, in conversation** (jig's `domain/hosts/charters.md`, 4;
  smith's `domain/run-messages.md`, 1, *A Finite run in conversation*):
  a reply parks it, as a chat's does, and it keeps a Finite run's
  `finish`, `deliver` and `save`. Its charter's waiting time is none, so
  each reply parks at once (`../../protocol/configuration/stock.md`, 3).
- **What parks it:** a reply, or an explicit `wait`. **What wakes it:**
  its person's words, or their yes to a repair ask (`offers.md`, 5).
  **What ends it:** a `finish` with a report or a failure, or its
  person's cancel. Its park waits for its requester's words, never
  "nothing left to await", and spends no try (jig's
  `domain/tasks/lifecycle.md`, 2). A budget's wind-down parks with a
  reply saying what is left. Words that arrive during a turn reach that
  turn, as a chat's do.
- **Its participant** is its requester alone, the person who started
  it: another party's words to it are refused, naming that person
  (jig's `domain/tasks/messages.md`, 5).
- **Its assignment** (`../worker/hosted-runs.md`, 1.1): the copy's
  repository, marked a copy's; its start the copy's head as the record
  keeps it; its push destination the copy and its offer destination the
  offer, each with the head the record keeps as expected; its saved-work
  destination the copy itself, in place of a task's `s` branch; and its
  check's baseline, `refs/temper/landing`, pinned at the copy's base. A
  turn that starts after its change landed, or while its change waits
  for its repair, starts as `offers.md`, 6 and 5 say.
- **Warm between turns:** the worker's workspace for the holder's
  workstream (`../worker/checkouts.md`, 1) is reused, never rebuilt
  empty as a saved start's is (`../worker/checkouts-push.md`, 8): its
  start fetched, its tracked files reset to it and its ordinary
  untracked files removed, as a branch start's are, but its ignored files
  kept, so a build's outputs outlive a turn. Placement prefers the
  worker that has it, as for any workstream. Its person's own checkout
  is never touched.
- **Saved at each turn's end:** as it parks, the host saves the copy,
  the step-7 save of saved work (`../worker/hosted-runs.md`, 1.2): the
  files a `save` takes and no others, committed as saved and pushed
  unchecked to the copy under its lease, after the run's session, and so
  its jobs, have ended. A turn that changed nothing saves nothing. The
  run's answer says how the save went (`../worker/hosted-runs.md`, 1.2,
  step 9). A save refused (a conflict marker), failed or stale keeps the
  last saved copy: the copy's record keeps the outcome and when, `task
  show` says that the edits since are on that worker alone, and the
  holder hears it as news kept for its next turn. Starting a copy
  agrees to these saves: its way's line says so.
- **Its history** resumes from the transcript, compacted as smith
  compacts (smith's `domain/session-context.md`, 1); a fresh start, on
  any worker, prepares the copy from its ref, and the offer, its state
  and any ask are the host's records.

## 4. What it holds, and starts

- **An implementer's tools, no wider:** the stock `pair` charter, 17,
  takes charter 2's models, hosts and tools wherever they are read
  (`../../protocol/configuration/stock.md`, 3): `inspect` and `modify` in
  its copy, the read and message host families, smith's `deliver` and
  `save`, `finish` with a report, and `shell` where the deployment
  grants its implementers `shell`. The worker's confinement bounds both
  alike. A project's own charter for a copy's holder runs by the
  settings it names, as any project charter does.
- **Its words, the `pair` charter's:** work with your person in your own
  copy; show what you change and why; ask when unsure; deliver when you
  think it is done, with the change's title and description, so that
  your person can land it; your repairs come to you while your person
  keeps you open.
- **The host pushes to its copy and offer alone** (2), and the agent
  holds no forge credential, as an implementer holds none
  (`../forge/writes.md`, 2).
- **It starts nothing:** its template's authority allows no task beneath
  it, so jig refuses every creation it asks for, through any tool, a
  batch, a proposal or an amendment, a leaf's included, whatever its
  charter grants; its stock charter names no delegate family, so it is
  declared no `goal`, `change` or `delegate` (`../agent/tools.md`). The
  change an offer opens is its person's (`offers.md`, 3).
- **Its sub-agents inspect alone:** a review in place, when its person
  asks for one, is a sub-agent with `inspect`, on a model the charter
  lists (smith's `domain/run.md`, 5.3, *In conversation, inspect
  alone*).

## 5. Its bounds

- **No worker held between turns,** and no writer lease: between turns
  nothing of it is live, as for any parked run.
- **Its funds:** its own budget, given at its start, pays its turns,
  cumulative across them and within the policy's ceilings, each run's
  spend within the run's cap, as any task's (jig's
  `domain/authority-budgets.md`, 1). Each change it opens is funded
  apart, by its person at "Land this" (`offers.md`, 3); a repair spends
  its change's funds. A top-up is its person's amendment.
- **Idle:** past the project's `copy_idle_ask_seconds`, 259,200 (three
  days) unless set, with no turn and no words, it asks its person once
  whether to keep it: a hold on the holder, its words `Idle since TIME:
  release it to keep it, or cancel it to close it.`, which reaches them
  as a hold of a task they made does. Released, it is kept, and its idle
  span starts again; nothing closes by itself.
- **Live copies** per person, in a project: at most the project's
  `live_copies_per_person`, 16 unless set. A start past it is refused,
  naming the open ones. A live copy costs its two refs and its reserved
  funds, and no worker between turns.
- **Closing,** by its person's cancel or its `finish`: its run ends, its
  refs are deleted (2), its funds released; a change it opened stays
  open, its person's, its repairs then temper's (`offers.md`, 5).

## 6. What a person reads

- **Its start:** `temper ctl chat start --project P --way pair --budget
  B WORDS` (`../ways/README.md`, 2), printing the holder's task.
- **`temper ctl task show TASK`** on a copy's holder adds its copy: the
  ref and head, its base, the last save and its outcome; its offer
  (`offers.md`, 2): number, commit, title, the edits after it and what
  its landing waits for; its change and that change's state; and its
  asks, the change's repair hold and the idle hold. The client's wire
  serves them as the copy's record (`offers.md`, 8).
- **Talking and closing** are `task message`, `task answer` for the
  agent's own questions, `task release` for its asks, and `task cancel`.

## 7. Upgrades

- **Stored:** the copy's record, with its offer, is a new family of the
  forge's, read by the next build by the upgrades rule
  (`../../protocol/wires.md`, sections 6 and 10). A store an earlier
  build wrote holds none.
- **Workers and agents:** a holder's assignment carries what an older
  worker's layout can't keep (its offer destination, smith's
  `conversation`), so its conversion refuses it there and the run waits
  for a worker that has it (`../../protocol/wires.md`, 5 and 8). A chat
  and a goal reach an older worker as today.
- **Main stays redeployable:** a project with no copy runs as today; a
  copy starts only by naming a way that holds one, once its build is on
  the engine. dev.fabrig.ai needs no step by hand.

## 8. Testing

Focused, with fuzzy where it says; a story in temper's world.

- **The refs:** made at the base as the hold is taken, retried and held
  as a goal branch's; deleted as the holder closes; each refused as a
  source, by `OpenChange`, a `change` call and a follow; a push outside
  them, or to the offer unchecked, refused at admission.
- **The run:** a reply parks it and the copy is saved; a turn that
  changed nothing saves nothing; a save refused or stale told at the
  next run and in `task show`; words wake it, another party's refused;
  its park never "nothing left to await"; a `finish` ends it, refs
  deleted.
- **Warm:** a workspace at the copy's head taken as it stands, its
  ignored files kept; one at another head reset to the copy's.
- **It starts nothing:** each creation path refused under its authority.
- **Bounds:** the idle ask once per idle span, released and asked again
  after another span; a start past the cap refused naming the open ones.
- **A story:** a Pair started from `temper ctl` over the fake forge, two
  turns saved, a delivery offered and landed (`offers.md`, 9); and the
  same project without a copy running as today.

## 9. Later

- **Handing over from a copy** to another way, with moves between ways
  (`../../draft/archive/pair.md`, 6).
- **One copy, one change,** closed at landing, as a way of its own.
- **The pages:** "Land this?", the diff and the states, the UX pass's.
