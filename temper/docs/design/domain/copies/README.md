# The chat and its copy

Provisional, 2026-11-29, from `../../draft/archive/pair.md`, sections 3 to 5,
`../../draft/ways-recipes.md`, sections 2 and 3
(`../../draft/archive/pair.execution.md`, P1), and `../../draft/one-door.md`,
sections 3.1, 3.2, 4 and 7 (`../../draft/one-door.execution.md`, C1),
revised 2026-12-02 for an offer's heading in `task show`. A
**chat** is an agent in a conversation with its person holding a
**copy** of a repository of its own: a branch and an offer ref on the
forge, and a warm checkout on a worker, kept between its turns and saved
at each one's end. It edits and runs there as an implementer does, talks
as a chat does, and offers what it delivers through its **exits**, the
project's ways that take something (`../../protocol/way-file.md`, 4.4),
for its person to accept, by code. Its recipe is `[chat]` in
`ways.toml`, or the stock's (`../../protocol/ways-toml.md`, 1.1). This
document is the chat, its copy, its run, what it holds and its bounds;
its exits, offers, accepts, its change's repairs and its move after
landing are `offers.md`; the goals file a gathering exit's milestone is
cut in is `goals-file.md`; following its work is `following.md`; its
waking for its offer's end, where it asks, is `wake.md`; the work its
copy hands it as jig's holdings is `holdings.md`; and the files it changed
and their diff, read for the pane, are `changes.md`; the ways its copy
holds, judged as they would land and drawn as views, are `ways.md`; the
files its person sends it and the files it hands its person are
`files.md`. The forge child keeps
a copy's records, as it keeps a change's. The chats today's pages start,
from templates, hold no copy and run as before (`../agent/agents.md`).

## 1. In one page

- **The chat** (2, 3) is an agent task in a conversation, the root of
  its own work, started by `temper ctl chat start` with no way (6), with
  no closer: its copy never lands, so it is neither tracked nor closed.
  It ends only when its person closes it; its agent's `finish` parks it.
- **Two refs of its own** (2): its **copy**, which its saves and
  deliveries move, and its **offer**, which a passing delivery alone
  moves; made at the base when it starts, deleted as it closes, and
  refused as a source to anything else.
- **Its run** (3) is Finite in conversation: each reply parks it, the
  host saving the copy as it parks; its person's words wake it; nothing
  it does ends it. Its participant is its requester alone.
- **It holds what an implementer holds, and starts nothing** (4): the
  stock `chat` charter takes the implementer's tools, including `shell`
  by default; its host pushes to its own refs alone;
  jig refuses every task it asks for; its sub-agents inspect alone. Its
  brief lists its exits. Its person's accept of a delegate exit starts
  work beneath it, theirs to fund (`offers.md`, 3.2).
- **Bounded** (5): no worker held between turns; its own budget pays
  its turns; an idle ask after three days; at most 16 live copies per
  person, each a project's setting; closing deletes its refs.
- **From `temper ctl` alone** (6): `chat start` starts one, `task
  message` talks, `task show` reads its copy, its exits, its offers and
  its change, `task accept` accepts an offer (`offers.md`, 3), `task
  cancel` closes it. No page changes until the pages' pass.

## 2. The copy and its offer

- **Its repository:** the project's home, as a goal's own branch's is
  (`../forge/branches.md`, 1): a project with no home adopted, or whose
  home its work may not write, holds no copy, and its start is refused
  saying so (6).
- **Its names,** under the repository's prefix and the work's root, as
  temper's other branches (`../forge/branches.md`): the copy
  `<prefix><root>/p<task>`, the offer `<prefix><root>/o<task>`, the task
  the chat's, which is its work's root. The offer ref pins the newest
  offer, of whatever exit, and the copy every older standing one
  (`offers.md`, 2).
- **Held from the start:** the chat's template names the copy's
  symbol, which the connector resolves into the two refs' holdings as a
  goal's symbol resolves into its branch's (`../forge/branches.md`, 1),
  exclusive. Both are made at the repository's landing branch's tip as
  the hold is taken, the taking's effect, from one read, and the copy's
  record keeps that commit as the copy's **base**. A make that errors is
  retried as a goal branch's is, and held past its bound. No turn is
  assigned until both are confirmed. Confirming them needs no worker
  place; waiting for a worker neither fails the make nor makes the copy
  read-only (section 3).
- **Its record,** the forge's, keyed by the chat's task: the
  repository; the base; the copy's head and the offer's, as their
  settled writes leave them; `turn_from`, the head its latest turn
  started from (`changes.md`, 2); the last save, its outcome and when;
  its offers (`offers.md`, 2); its change and the offer that change landed
  (`offers.md`, 3); a repair's or a replay's due start (`offers.md`, 5
  and 6); its asks; and its counts of sent and handed files and the
  record of the files sent to it (`files.md`, 3.5).
- **Written by its chat's runs alone,** one at a time, through the
  host (3, *Saved*; `offers.md`, 2), and by the move after landing
  (`offers.md`, 6). The engine admits a push to the copy from its
  chat's run, checked or a save, and to the offer from a checked
  delivery alone, each under its lease: the head the copy's record
  keeps. Anything else is refused at admission, as a push outside a
  task's holdings is (`../forge/writes.md`, 2). A push by another
  identity is drift (`../forge/change/drift.md`, 1): the chat is held,
  its words naming the ref.
- **Readable as change branches are:** on the project's repository,
  where change branches live; a project on a public repository publishes
  a copy's saves as it publishes a change's.
- **No one builds on them:** a copy's or an offer's ref is refused as a
  source wherever a branch is taken as one: `StartWork`'s `from`
  (`../forge/change/opened.md`, 2), a run's `change` call handing in a
  branch (`../agent/tools-change.md`, 1) and a follow's branch
  (`../forge/follows.md`), each by its name's marker, saying the ref is a
  copy's. Only an accepted offer opens a change from one (`offers.md`, 3).
- **Deleted as its chat closes,** both refs, whatever its state, as
  the release of their holds (`../forge/branches.md`, *Deleted as their
  tasks close*): a change it opened has its own branch and stays.

## 3. Its run

- **Finite, in conversation** (jig's `domain/hosts/charters.md`, 4;
  smith's `domain/run-messages.md`, 1, *A Finite run in conversation*):
  a reply parks it, as a chat's does, and it keeps a Finite run's
  `finish`, `deliver` and `save`, with `modify` in its copy. Its
  charter's waiting time is none, so
  each reply parks at once (`../../protocol/configuration/stock.md`, 3).
- **What parks it:** a reply, an explicit `wait`, or its `finish`, with
  a report or a failure, whose words reach its person as a reply.
  **What wakes it:** its person's words, or their yes to a repair ask
  (`offers.md`, 5). **What ends it:** its person's cancel alone
  (`../../draft/one-door.md`, 3.1). Its park waits for its requester's
  words, never "nothing left to await", and spends no try (jig's
  `domain/tasks/lifecycle.md`, 2). A budget's wind-down parks with a
  reply saying what is left. Words that arrive during a turn reach that
  turn, as a chat's do.
- **Its participant** is its requester alone, the person who started
  it: another party's words to it are refused, naming that person
  (jig's `domain/tasks/messages.md`, 5).
- **Its assignment** (`../worker/hosted-runs.md`, 1.1): the copy's
  repository, marked a copy's and delivering; its start the copy's head
  as the record keeps it; its push destination the copy and its offer
  destination the offer, each with the head the record keeps as
  expected; its saved-work destination the copy itself, in place of a
  task's `s` branch; and its check's baseline, `refs/temper/landing`,
  pinned at the copy's base. A turn that starts after its change landed,
  or while its change waits for its repair, starts as `offers.md`, 6 and
  5 say. The engine waits for worker readiness before asking for a plan
  (jig's `domain/engine/preparation.md`, 3). With a settled verdict, the
  forge's plan may wait for both refs to be confirmed. A copy needs both
  writable destinations; it never falls back to a read-only checkout.
- **Warm between turns:** the worker's workspace for the chat's
  workstream (`../worker/checkouts.md`, 1) is reused, never rebuilt
  empty as a saved start's is (`../worker/checkouts-push.md`, 8): its
  start fetched, its tracked files reset to it and its ordinary
  untracked files removed, as a branch start's are, but its ignored files
  kept, so a build's outputs outlive a turn. Placement prefers the
  worker that has it, as for any workstream. The worker never prepares
  the copy in the person's own checkout. A later turn assigned confinement
  still takes the warm workspace, including files an unconfined turn left.
- **Saved at each turn's end:** as it parks, the host saves the copy,
  the step-7 save of saved work (`../worker/hosted-runs.md`, 1.2): the
  files a `save` takes and no others, committed as saved and pushed
  unchecked to the copy under its lease, after the run's session, and so
  its jobs, have ended. A turn that changed nothing saves nothing. The
  run's answer says how the save went (`../worker/hosted-runs.md`, 1.2,
  step 9). A save refused (a conflict marker), failed or stale keeps the
  last saved copy: the copy's record keeps the outcome and when, `task
  show` says that the edits since are on that worker alone, and the
  chat hears it as news kept for its next turn: "Copy save refused",
  "Copy save stale: its branch moved", or "Copy save failed: " and why,
  the push's words (`../../client/forge/repositories.md`, 4, for a
  `workflows` refusal) or else its diagnostic's first line, or its
  reason's words where the diagnostic is empty. Starting a chat agrees
  to these saves: `chat start`'s answer says so (6). Its documents are
  saved with it, as each turn ends and as it delivers
  (`../documents/README.md`, 4).
- **Its history** resumes from the transcript, compacted as smith
  compacts (smith's `domain/session-context.md`, 1); a fresh start, on
  any worker, prepares the copy from its ref, and the offers, their
  state and any ask are the host's records.

## 4. What it holds, and starts

- **An implementer's tools, and its goals' steering:** the stock `chat`
  charter, 17, takes charter 2's hosts and tools wherever they are
  read, and keeps models and host families of its own
  (`../../protocol/configuration/stock.md`, 3): `inspect` and
  `modify` in its copy, the read and message host families, and beside
  them control and propose, with which it steers its milestones' goals
  (`../milestones.md`, 5), smith's `deliver`, with
  its optional `way` and `wake` (`offers.md`, 2; `wake.md`, 2), and
  `save`, `finish` with a
  report, and `shell`, enabled in the stock implementer. Chat and
  implementer alike take their project's confinement mode at assignment:
  an unconfined shell has the worker account's access
  (`../worker/reach.md`, section 1). A project's own
  charter for the chat, `[chat]`'s or `.temper/charters/chat.md`, runs
  by the settings it names, as any project charter does.
- **Its words, the `chat` charter's** (`../../draft/one-door.md`, 3.1 and
  4.4): you work with your person on the code, in your own copy: answer
  how something works, try an idea, make a change, write a draft; show
  what you change and why; ask one question at a time, only one the
  code can't answer, as numbered choices with your recommendation first;
  a draft goes where the project's guide keeps drafts, as a file of your
  copy, and where it names no place, in your documents
  (`../documents/README.md`, 3); when the work's
  shape is clear, suggest the exit that fits it from your brief's
  *Exits*, and deliver for it on your person's yes, or at once where the
  exit is plain, as a finished small change's; tell your person of an
  offer only as the delivery's answer names it, by its number and way,
  and a `nothing` made none, its words naming the offer that stands
  (`offers.md`, 2, *Its answer*); where your turn ends with a next step
  that needs your offer to land, deliver with `wake` `yes`, and say in
  your closing words that you will carry on once it lands, never asking
  your person to tell you when it has (`wake.md`, 6); your person sees
  your offers in this
  chat, under the box in the terminal, and on Needs you once they've
  left it, and accepts one there, so you send them there, never to a
  command; you call an offer an offer, never a proposal, which is
  another of temper's things; your repairs come to you
  while your person keeps you open; `finish` parks you, and only your
  person closes you.
- **Its words on how work runs,** a paragraph of their own
  (`../../draft/describe-a-way.md`, 4): how work runs here is files in
  the project's `.temper/`, and `read_ways` with `ways` says how it runs
  now (`../agent/tools-ways.md`, 2); to add or change a way, read
  `way-file` and `way-gallery` with `read_docs`
  (`../../protocol/way-gallery.md`, 3), write the files in your copy,
  `save`, then call `read_ways` with `copy` and mend what it finds,
  saving before each call, since it judges what was saved, `take`
  giving a stock way's or charter's file the copy needs
  (`../agent/tools-ways.md`, 3 and 4); show your person each way you add
  or change as a `view` block, `way NAME tN`, N your task, beside `way
  NAME` for how it runs now where the project offers a way of that name
  (`../../client/pages/chat/conversation.md`, 3); then suggest the
  project's landing exit, through which it lands as any chat's work, by
  the check before landing and the owners' sign-off
  (`../forge/temper-dir.md`, 4 and 5). Like the rest of the charter, it
  names no command and calls nothing a proposal. A project's own chat
  charter keeps its words, and its run learns how to show a way from
  the line `copy`'s answer closes with (`../agent/tools-ways.md`, 3).
- **Its exits in its brief:** each turn's brief holds a section,
  *Exits*, from the project's newest revision (`offers.md`, 2): a line
  per exit, in `offer`'s order, its name, kind, headline and line, and
  how to deliver for it; or one line saying the project offers none, so
  nothing delivered can be offered. The exits' words come from the ways'
  files, never from the charter (`../../draft/one-door.md`, 3.1). A
  delegate exit taking `diff` says what it does from the way, never
  from its line: ``Accepting it lands what you made through `land`
  first, then starts the work.``, naming the project's landing exit
  (`../../protocol/way-file.md`, 4.4), before how to deliver for it. A
  way's line describes the way for a person and an agent alike.
- **A gathering's goals file in its line:** an exit whose start is a
  gathering says where its goals go and their form
  (`goals-file.md`, 1), after its line and any ``Accepting it lands…``
  sentence, before how to deliver for it: ``Write its goals in
  `<documents>/goals.md` first: a line `## name: Title` for each;
  straight under it, before its words, `After: name, name` where it
  waits for goals above it; then its words.``, `<documents>` the
  directory's name the brief's Documents section gives. It says where
  the `After:` line goes, since one written after a goal's words is
  refused (`goals-file.md`, 2). While budgets are on and its `gathers`
  recipe sets no budget (`../../draft/budgets-off.md`, 5), ``, and
  `Budget: AMOUNT` `` follows the `After:` clause, before ``; then its
  words.``, since admission then refuses a goal
  without one; off, or where the recipe sets one, the sentence names no
  budget, so an agent never needs a figure while nothing enforces it.
  Names' form, the 16 goals and the titles' bounds stay in admission's
  faults, which name the line. The part keeps its byte bound, a project
  whose exits pass it cut as any part is, and is read at each run's
  start, so a switch reaches the chat's next run.
- **The host pushes to its copy and offer alone** (2), and the agent
  holds no forge credential, as an implementer holds none
  (`../forge/writes.md`, 2).
- **It starts nothing:** its template's authority allows no task beneath
  it, so jig refuses every creation it asks for, through any tool, a
  batch, a proposal or an amendment, a leaf's included, whatever its
  charter grants; its stock charter names no delegate family, so it is
  declared no `start`, `goal`, `change` or `delegate` (`../agent/tools.md`). The
  change a landing exit's offer opens is its person's (`offers.md`, 3.1);
  the work a delegate exit's starts is beneath the chat, made by its
  person's act and funded by them, its authority theirs, never the
  chat's (`offers.md`, 3.2; jig's `domain/authority-checks.md`, 1.4).
  One exception, no authority of the chat's: its card, a person task
  asking its person about a question of its work, made by the forge
  through jig's act in its `decided` call's decision (`following.md`,
  5; jig's `domain/people/cards.md`, 3).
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
  apart, by its person at the accept (`offers.md`, 3); a repair spends
  its change's funds. A top-up is its person's amendment.
- **Idle:** past the project's `copy_idle_ask_seconds`, 259,200 (three
  days) unless set, with no turn and no words, it asks its person once
  whether to keep it: a hold on the chat, its words `Idle since TIME:
  release it to keep it, or cancel it to close it.`, which reaches them
  as a hold of a task they made does. Released, it is kept, and its idle
  span starts again; nothing closes by itself. The bound is jig's to keep:
  the forge gives it, with those words but the time, on the copy's write
  holding as it takes it, and gives it again where the setting changes,
  and jig holds the chat at it (jig's `domain/tasks/holds.md`, 5), so the
  forge keeps no sweep and reads no task's phase for it.
- **Live copies** per person, in a project: at most the deployment's
  limit `forge.live_copies_per_person`, 16 unless an owner sets it, one
  figure for every project, read at each copy's start
  (`../../protocol/configuration/limit-settings.md`, 2.3). A start past
  it is refused, naming the open ones and the limit, as `you have 2
  live copies in project 1, at most 2 (forge.live_copies_per_person):
  tasks 41, 42`; a raise lets the next start through with no restart. A live copy costs its two refs and its reserved
  funds, and no worker between turns.
- **Closing,** by its person's cancel: its run ends, its refs are
  deleted (2), its funds released; a change it opened stays open, its
  person's, its repairs then temper's (`offers.md`, 5). Closing ends the
  chat, not its work (`../../draft/one-door.md`, 6): in the same
  decision, each live task beneath it, the work its offers started, is
  moved to its person, who funds it already, with its open questions,
  its proposals and its escalations (jig's `domain/tasks/changes.md`,
  6), and the chat, cancelled, accepts nothing more and answers nothing
  late. `temper ctl task cancel` and `chat close` of a chat holding a
  copy each send it as one compound request, every live delegate but
  its cards moved, then the chat cancelled (jig's `client/domain/client/helpers.md`,
  `close_chat`); the deployment's `Close` moves them too, since its
  person funds them (jig's `domain/people/acts.md`, 3). A delegate whose
  move jig refuses refuses the close whole, naming it, so the person
  cancels or keeps it first.
- **Closed from the close's start:** the chat's cancel leaves its last
  turn the chat template's grace to finish, 5 seconds in the stock,
  while its task stays live (jig's `domain/tasks/changes.md`, 5,
  *Cancelling with a grace*); from the
  decision that begins it, its grace set, or its task held from closing,
  an accept of its offers is refused as one of an ended chat
  (`offers.md`, 3.1), and its standing offers leave its person's
  `offers` (`following.md`, 7), so nothing is started beneath it to be
  cancelled with it.
- **Its work's questions at the close:** in the decision that begins
  it, each of its cards is cancelled and every question it holds becomes
  its person's, as its asker wrote it (jig's `domain/people/cards.md`,
  5); one asked later goes to them at once (`../../draft/one-door.md`,
  6). A moved change,
  its requester now that person, passes each question its agents ask,
  and one it had taken but not yet passed up, to them by its card, as
  any person's change does (`../forge/change/questions.md`, 1, *A
  change no task requested*). One passed up before the close
  moves with the change, and its person answers it in their inbox.

## 6. Starting one, and what a person reads

- **Its start:** `temper ctl chat start --project P --budget B WORDS`,
  with no `--way`, sending the clients' wire's `StartChat`, the chat's
  own request, since a chat is no work (`../../client/ctl/ways.md`, 1;
  `../ways/README.md`, 2), printing the chat's task, then `chat: SOURCE`,
  where its recipe was read, and the line `Your chat saves its copy and
  its documents at each turn's end, where whoever can read the repository
  can read them.` A `chat start` naming a template runs as today, a
  chat with no copy.
- **Its model** (`../../client/pages/chat/composer.md`, 1, *Its closed
  line*): a `StartChat` naming no `llm` takes, as its own, the chat
  template's default that its person's `me` reports in the project,
  template 1's `resolved_default` (jig's
  `client/domain/contract/documents.md`, 1), read in the decision that
  starts it, so that the chat starts on the model and effort the
  launchpad and the web's new chat showed, whoever starts it. Its model,
  effort and speed then go in as a start's `--model`, `--effort` and
  `--speed` do (`../ways/values.md`, 1): over `[chat]`'s own, whose
  `sub_agents` and `later` stay, dropped and said where the chat's
  charter doesn't offer them. With no default reported, it names none,
  as before. `ctl` sends none where its person chose none.
- **Its account** (the user's request of 2026-12-06: every chat starts
  on an account named, never one to be decided): the web and the TUI
  always send `llm`, the model, effort and account their picker shows,
  the person's choice or the default with its default account
  (`../../client/pages/chat/composer.md`, 1, *The default account*;
  `../../client/tui/pages/copy.md`, 1). `WorkLlm`'s `account`, a
  runtime account's number, becomes the chat's LLM choice's account
  preference (jig's `domain/tasks/README.md`, section 3), as a creation
  naming one in jig's form does, so that the chat's first run takes that
  account (jig's `domain/accounts-uses.md`, 1.3); an account its person's
  `me` doesn't list among the accounts of the model the chat starts on
  is dropped and said, as a model the
  charter doesn't offer is (`../ways/values.md`, 1), and the chat's run
  chooses as for none. A `StartWork` naming one takes it the same way.
- **Its record,** made with it as a way's work's is
  (`../ways/README.md`, 6): jig's recipes named `chat`, a name no way's
  file may take (`../../protocol/way-file.md`, 2), with their source and
  revision as a way's, holding one recipe, `chat`, the resolved
  `[chat]`; its classes an empty `[reaches]`, so that every decision of
  its own asks, whatever the dial, as Pair's did. Its exits aren't in it:
  they are read at the project's newest revision whenever they are
  needed (`offers.md`, 2).
- **`temper ctl task show TASK`** on a chat adds its copy: the ref and
  head, its base, the last save and its outcome; its exits, each name,
  kind, headline, line and `takes`, in `offer`'s order; its standing
  offers (`offers.md`, 2): each number, way, commit, its documents'
  commit, title, the edits after it and its prompt; its change and that
  change's state; its asks, the change's repair hold and the idle hold;
  its documents' line (`../documents/README.md`, 8); and its handed and
  sent files (`files.md`, 5.4). The client's wire
  serves the joined details on read, and the copy's record (`offers.md`, 8)
  is watched by its `Copy { task }` watch under the read's visibility,
  delivered again at each change to the record and as its work moves
  (`following.md`, 7, *Marked as its work moves*), which
  `task show --until offered` waits on (`../../client/ctl/tools-waiting.md`),
  and which the terminal's `/ways` and its prompts are to draw later.
- **An offer in `task show`,** headed by its way (`offers.md`, 2,
  *Headed by its way*): a head line, `offer N for WAY: HEADLINE,
  "TITLE"`, HEADLINE the headline of the copy's exit named WAY,
  `offer N for WAY: "TITLE"` where the named exit is gone; then, each indented two spaces, `COMMIT,
  K saves after it; documents: DOCUMENTS` (`1 save`, and `none` for no
  documents), its prompt, `landing requirements unavailable` where it
  has none, and its goals' lines as before. The stock Hand it over's:
  `offer 3 for hand-it-over: Hand it over, "Hand off receipts"`, then
  `  1212121, 0 saves after it; documents: none` and `  It lands after
  CI, once up to date, after its review.` With `--json`, each offer's
  object gains `headline`, that headline or `null`.
- **What it changed:** the copy's files changed from its base, or in
  its last turn, with their lines and their diff, a read of the client's
  wire under the chat's visibility (`changes.md`), which the pane is to
  draw.
- **Talking and closing** are `task message`, `task answer` for the
  agent's own questions, `task release` for its asks, and `task cancel`
  or `chat close`, which move its live work to its person (5).
- **The work it started:** `task show` on a chat lists, for each offer
  it started, the offer's number and way and the work's root, with that
  task's state, from the copy's record (`offers.md`, 3.2), and each
  work's state, its questions waiting with the chat's suggestion and
  whether the chat is attended (`following.md`, 6 and 7).

## 7. Upgrades

- **Stored:** the copy's record, with its offers, is a family of the
  forge's, read by the next build by the upgrades rule
  (`../../protocol/wires.md`, sections 6 and 10); the members this build
  adds take defaults (`offers.md`, 8). A store an earlier build wrote
  holds no chat, and may hold a pair of the build before: an agent of
  the stock Pair way, its record that way's, its charter 17 by number.
  It keeps running as a chat of the old record: its `finish` parks it
  too, and its offers land by the record's `offers` recipe
  (`offers.md`, 8).
- **Charters:** the stock chat in its own copy uses charter 17,
  `chat`. The old delegating charter is retired
  (`../../protocol/configuration/stock-settings.md`, 1, *Retired*).
- **Workers and agents:** a chat's assignment carries what an older
  worker's layout can't keep (its offer destination, smith's
  `conversation`, its delivery's optional `way`), so its conversion
  refuses it there and the run waits for a worker that has it
  (`../../protocol/wires.md`, 5 and 8).
- **Main stays redeployable:** a project with no chat of this kind runs
  as today; one starts only by `temper ctl chat start` naming no
  template, once its build is on the engine. dev.fabrig.ai needs no
  step by hand: a project made by an earlier build holds its copy of
  policy 1 without charter 17 and the finish and head jobs, and the
  stock brings them to its policy at the engine's start
  (`../../protocol/configuration/stock.md`, 2).

## 8. Testing

Focused, with fuzzy where it says; a story in temper's world.

- **The refs:** made at the base as the hold is taken, retried and held
  as a goal branch's; deleted as the chat closes; each refused as a
  source, by `StartWork`, a `change` call and a follow; a push outside
  them, or to the offer unchecked, refused at admission.
- **The run:** granted `modify`, `deliver` with its optional `way`, and
  `save`; a reply parks it and the copy is saved; a turn that changed
  nothing saves nothing; a save refused or stale told at the next run
  and in `task show`; words wake it, another party's refused; its park
  never "nothing left to await"; a `finish`, done or failed, parks it,
  and its person's cancel ends it, refs deleted.
- **Warm:** a workspace at the copy's head taken as it stands, its
  ignored files kept; one at another head reset to the copy's.
- **It starts nothing:** each creation path refused under its authority.
- **Its start:** with the stock `[chat]`, a project's `[chat]`, a
  project's ways without one and with or without `chat.md`; with no
  home; a `--way` refused; a `--template` starting today's chat.
- **Its brief:** the *Exits* section, with the stock `land`, a
  project's landing exit, and none; a gathering exit's goals file
  sentence off, on with a `gathers` recipe without a budget, and on
  with one, another exit's line unchanged, the part within its bound.
- **Its words:** the stock charter's, in the stock's own tests: each
  part 4 gives it, the paragraph on how work runs among them, naming
  no command and one proposal, where it says an offer is none, and
  within the stock's bounds as `temper-service`'s step tests hold them.
- **Closing keeps its work:** `task cancel` and `chat close` of a chat
  with a live hand-over and a live milestone, each moved to the person
  in one decision with their open questions, the chat cancelled and its
  refs deleted; a move refused refusing the close whole; a chat of
  today's pages closed as today.
- **Bounds:** the idle ask once per idle span, released and asked again
  after another span; a start past the cap refused naming the open ones.
- **A story:** a chat started from `temper ctl` over the fake forge, two
  turns saved, a delivery offered for `land` and accepted
  (`offers.md`, 9); and the same project without a chat running as
  today.

## 9. Later

- **Following its work** (`../../draft/one-door.execution.md`, C4).
- **A page's close** of a chat holding a copy: the pages send a plain
  cancel, which ends its work with it, until their pass composes the
  close of 5 (`../../draft/one-door.execution.md`, C5 and C6).
- **One copy, one change,** closed at landing, as a way of its own.
- **The pages:** a chat's offers drawn as prompts, the diff and the
  states, from the reads above (`../../draft/one-door.execution.md`, C5
  and C6).
