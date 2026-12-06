# The lived-in playground

Draft, 2026-12-05, from a session with the user that day, whose
decisions it records. The playground today is the project Demo with
`playground/widget`, one file, and the scripted model's three suggested
requests (`../protocol/setup/playground.md`). The user asked for its
next level: a project already alive when the person arrives, at a real
project's scale, with two guided tours, so that the web client and the
terminal show what temper feels like on real work. It is not
onboarding: the playground starts already set up. It is not realistic
either: its code is placeholder files and its agents' turns are short,
since it shows temper's flow and its pages, not a model's work (the
user, 2026-12-05). It changes the box's playground and the browser
playground alike (`../playground.md`). Its look was drawn in five
rounds of mockups with the user, kept on their machine; sections 2 and
9 say it in words.

## 1. In one page

- **A project already alive** (section 4): on arrival the project
  `whiteboard` has a milestone half done with a goal asking the person
  something, a fix in CI, a change landing, seven pieces landed today,
  chats and a standing Triager. Every record is real: temper made it
  at the start.
- **The project, a collaborative whiteboard** (section 3): a TypeScript
  canvas client, a small Rust sync server and a protocol, about sixty
  placeholder files, set up for real, so no "To begin" shows.
- **Two tours** (section 2): pair on a change, about two minutes, and
  run a milestone, about seven. Each step says where to look, the
  terminal included.
- **The playground's tag** (sections 2.2 and 9): a small pill at the
  top right in place of the banner, a button that opens a centred
  dialog over the page dimmed. The dialog opens by itself on arrival
  with the two tours, and again as each step of a tour starts.
- **One short file tells the whole story** (section 5): the screenplay
  names the repository, every piece of work, how each ends and where it
  stands on arrival, and the tours' steps. The fakes' scripts are
  expanded from it at the start.
- **History made by temper itself** (section 6): at the start, the
  screenplay's pieces run on the real engine with no latency, so the
  web client, the terminal and `ctl` read the same records. What is
  still in flight on arrival holds where the screenplay says.
- **A pace a person can follow** (section 7): the scripted model and
  the fake CI take time in the box too, from the screenplay.
- **One story for both hosts** (section 10): the box and the browser
  playground play the same story. Its data rides in `temper-box` and
  the browser playground's module, an estimated 100 to 150 KB, with no
  download (the user, 2026-12-05).

## 2. What the person meets

### 2.1 Arriving

- **"Try the playground"** on the welcome starts it, as today
  (`../client/forge/family.md`, 7), and the client opens the project's
  Home at arrival (6.2), where today it opens `NewChat`.
- **Home as on any busy project:** its brief, Needs you's count, Work
  moving on its own, Landed with seven today. No "To begin": the
  project's home repository, an Ask temper chat and its other chats
  mark every step done (`to-begin.md`, 3 and 4), with no branch for the
  playground.
- **The dialog over it,** opened by itself (2.2): what this is, the two
  tours, the terminal's line, Start over and Set up temper.
- **Fresh times:** what temper made at the start reads as minutes old,
  in Landed's strip and Home's figures as on any project at that hour
  (the user, 2026-12-05).

### 2.2 The tag and its dialog

- **The tag** replaces the banner (`../client/pages/welcome.md`, 2):
  "Playground · scripted model, in-memory forge", a small pill fixed at
  the page's top right, out of the page's flow, covering nothing, on
  every page of the playground's project. It is a button.
- **The dialog,** centred over the page dimmed, large and roomy: on
  arrival and from the tag, its title "This is the playground", a line
  on what it is ("a scripted model and an in-memory forge playing a
  project called whiteboard; nothing here is real work"), the two tours
  as rows each with its length and a Start button, a line naming the
  terminal ("All of this is in your terminal too: run `temper`."), then
  "Start over" and "Set up temper". Closed by ×, a click on the dim, or
  Escape.
- **During a tour** the tag reads "Playground · Pair on a change, 2 of
  4", and the dialog holds the tour's steps: each a line, the step at
  hand open with a sentence or two and what to look at, a "Got it"
  that closes it. It **opens by itself as each step starts** (the user,
  2026-12-05: "I like the idea/flow"), and once closed, what the step
  points at is ringed on the page until the next step.
- **"Start over"** ends the playground and starts it again: a fresh
  whiteboard as on arrival. **"Set up temper"** ends it and opens the
  welcome's Forge step, as the banner's link does today.

### 2.3 Pair on a change (about two minutes)

The request "Snap shapes to a grid while dragging".

1. **Ask for it.** Start opens a new chat in the project with the
   request typed; the person sends it. The agent reads
   `client/src/shapes/drag.ts` and `client/src/canvas/grid.ts`, a
   second or two apart, says in two lines what it would do, and offers
   a change in the way `change`. The step points at the offer.
2. **Accept the offer.** The person accepts it on the chat's page; the
   change starts.
3. **Watch it go.** The change's agent edits three files and finishes;
   the change is pushed and opened; CI runs its lint, unit and
   end-to-end jobs one after another, about 25 seconds; the reviewer
   asks for one change ("Snap the shape's corner, not its centre, so
   aligned shapes line up"); the agent makes it, CI runs again and the
   reviewer approves the new head. The step points at the change's card
   in the chat, and names Work and the terminal.
4. **Landed.** The change lands on main; the chat says so; Landed
   counts one more. The dialog ends on "Look around" and "Run a
   milestone".

### 2.4 Run a milestone (about seven minutes)

The request "Add comments to boards".

1. **Ask for it.** A new chat with the request typed; the person sends
   it. The agent reads a few files, writes the plan's goals beside it,
   and offers a milestone of four goals: "Keep comment threads in the
   board's document"; "Pin comments on the canvas", after the first;
   "Mention people by email and webhook", after the first; "Resolve
   comments and keep their history", after the second.
2. **Accept it.** The milestone starts; its first goal runs. The step
   points at the milestone on Work.
3. **Side by side.** The first lands; the second and third run at
   once. The step points at Work's two running lines, and at the
   terminal's.
4. **A red, repaired.** The second goal's landing fails its
   end-to-end job ("a pin drifts from its shape when zoomed"), since a
   milestone's goal lands whole with CI (`../domain/milestones.md`); a
   repair fixes it and CI passes. The step points at the failed check,
   then at its repair.
5. **A question.** The fourth goal asks the person "Resolved comments:
   hide them for everyone, or only for whoever resolved them?", with
   the two answers as choices. It shows on Needs you, counted on Home
   and in the terminal; the person answers on Needs you or in the
   terminal's `/needs`.
6. **Landed.** The four goals land and the milestone ends; the brief
   says so. The dialog ends on "Look around" and "Pair on a change".

### 2.5 Looking around, and leaving

- **Anything, any time:** Work, Needs you, How work runs, Ask temper, a
  task's transcript, Team with the Triager, the terminal's tabs. They
  are real records on the scripted model, so every page works as on
  any project.
- **Off the script,** the scripted model says what it is: the
  playground's, answering only the tours' requests, which it names, and
  a real model comes with setting temper up (`../playground.md`, 5.4).
- **Leaving** is "Set up temper" in the dialog, or the rail's foot, as
  today.

## 3. The project: whiteboard

A whiteboard several people draw on together, live and offline: a
TypeScript client drawing on a canvas, a small Rust sync server, and
boards as CRDT documents sent over WebSockets. Its repository is
`playground/whiteboard`, replacing `playground/widget`; its project is
named `whiteboard`, after it, where the playground's project was
`Demo`. A generic word, so it names no real product.

### 3.1 The repository

- **About sixty files, placeholders:** each holds a header comment
  saying what the file does and a few plausible lines, enough for a
  transcript's read and a diff's view to show something. Nothing is
  built or run: CI is the fake's (section 7).
- **Its layout:**

  ```
  README.md  LICENSE  package.json  tsconfig.json  Cargo.toml
  .forgejo/workflows/ci.yml    lint, unit, e2e
  client/src/main.ts
  client/src/canvas/           render.ts zoom.ts pan.ts grid.ts hit.ts
  client/src/shapes/           rect.ts ellipse.ts arrow.ts text.ts path.ts select.ts drag.ts
  client/src/sync/             socket.ts doc.ts presence.ts offline.ts queue.ts
  client/src/ui/               toolbar.ts cursors.ts viewers.ts export.ts
  client/src/i18n/             en.json
  client/tests/                shapes.test.ts sync.test.ts offline.test.ts
  client/e2e/                  draw.spec.ts offline.spec.ts export.spec.ts
  server/src/                  main.rs room.rs doc.rs store.rs auth.rs
  protocol/                    README.md messages.ts messages.rs VERSION
  docs/                        architecture.md protocol.md offline.md
  ```

- **One commit to start from:** the fake forge seeds a tree as one root
  commit, with no author, at the fake's clock. A history of a few dozen
  dated commits by three people would make the repository feel older,
  but nothing in temper's pages reads it, so it waits (section 14).

### 3.2 Set up for real

- **The stock ways,** land, change, goal and milestone
  (`../domain/ways/README.md`), as any new project has them, each
  piece of work started in one of them.
- **A standing Triager** (`../domain/agent/standing.md`), the project's
  triager, which shows on Team with "triage" (3.3).
- **"Tell temper how you work" done** by an Ask temper chat (section
  4), as on any project (`../client/pages/home-to-begin.md`).
- **No approval rule.** An approval is a review on the forge's own page
  (`../client/pages/needs-you.md`, 1, *An approval*), and the
  playground's forge serves none (`../playground.md`, 6), so the person
  could not act on one.

### 3.3 The forge's issues and the Triager

- **Three issues,** seeded with the repository, numbered from 12: #12
  "Cursor jitters when zoomed past 400%", #13 "Export to PDF?" and #14
  "The board list doesn't sort by last edit".
- **The Triager** is started by the prelude (6.1) as any standing
  Triager is: charter 14 with `change` in its grant, and the project's
  triager setting naming it (`../domain/areas.md`). Its first session
  reads the issues with `read_issues` (`../domain/agent/tools-forge.md`),
  starts a change for #12, writes in its Now that #13 and #14 are left
  for the person, and waits. temper takes no outside issue in by
  itself (`../domain/findings.md`), so the script does it. A later
  wake, told apart by its Now, only writes its Now again.

## 4. On arrival

What the person finds, made by the prelude (section 6). Each piece's
way is in brackets.

- **In flight (3):**
  - [milestone] "Offline mode", three of five goals landed: "Merge
    edits made offline on reconnect" [goal] running and asking the
    person; "Show who's offline" [goal] waiting on it.
  - [change] "Fix cursor jitter at high zoom", started by the Triager
    from #12, its CI running; it lands a few minutes after arrival.
  - [land] "Add Japanese translations", from its chat, landing; it
    lands within a minute or two of arrival.
- **Needs you (1):** the question of "Merge edits made offline on
  reconnect": "Two people moved the same shape while offline: keep the
  last move, or keep both and flag it?", its choices "Keep the last
  move" and "Keep both and flag it".
- **Landed today (7):** "Export a board as SVG" [goal]; "Show who's
  viewing a board" [change]; "Undo across reconnects" [goal]; "Bump
  dependencies" [land]; Offline mode's "Queue edits while offline",
  "Keep boards in the browser's storage" and "Reconnect with backoff"
  [goal each].
- **Chats (4):** "Why does a big board load slowly?", an Ask temper
  chat answered with no change; "Plan offline mode", whose offer made
  the milestone; "Add Japanese translations" and "Bump dependencies",
  whose offers in the way `land` landed what the chat made in its copy.
- **The Triager:** three issues read, one turned into work.
- **Home's brief,** written by the brief's agent from a script, as on
  any project: "7 landed today, Offline mode is three fifths done, and
  one question waits for you."

Answering the question lets "Merge edits made offline on reconnect"
go on by the answer (5.3) and land, and "Show who's offline" run. The
person may answer at any time, or never.

## 5. The screenplay

### 5.1 One short file

- **The whole story in one file,** `temper-fake`'s
  `stories/whiteboard.json`, written by hand and terse on purpose:
  - *the repository:* its files, each a path and its few lines (3.1);
    its issues (3.3);
  - *the pieces of work,* each a name, its way, its title and words,
    who starts it (a prelude act, 6.1, a chat's offer, a goal, the
    Triager), what it is `after`, how it ends (lands; asks a question
    and goes on by the answer; fails CI once and is repaired; is
    offered by a chat), its files and their new lines, and its pace
    (section 7);
  - *the prelude's acts* (6.1) and its arrival's marks (6.2);
  - *the tours* (section 8): each a name, its request, its steps.
- **Expanded at the start** into the fakes' documents, in the forms
  they read (`../protocol/setup/playground.md`, 4 and 9): the fake LLM's
  `asked`, `cued` and `otherwise`, and the fake forge's repository, its
  issues and its CI. `temper-fake` is temper's own, so its expander may
  know temper's ways and charters; skein's fakes stay generic. Nothing
  is generated into the repository.
- **Not realistic:** an agent's turn is one or two tool calls or a line
  of text; a file's new lines are a handful; CI is the fake's verdict
  after its time. A piece's words say what a person would want to read
  on its page, no more.

### 5.2 Each way's chain

The expander writes every agent's turns that a piece's way runs,
from start to landing (`../domain/ways/README.md`):

- **land:** the chat edits its copy and delivers a `land` offer; the
  prelude accepts it; temper pushes and lands it on CI, with no agent.
- **change:** the implementer reads, edits and finishes with the
  `change` form; the reviewer reads and gives its verdict, approve, or
  for the pair tour's first head a request for one change with its
  remark, then the gate's repair, and approval at the new head.
- **goal:** the goal's agent cuts a `change` into its branch, waits,
  writes its report note and finishes with the `report` form; the
  change's implementer as above; the closer lands the branch on CI,
  with the stock review floor's reviewer where a rule asks for one
  (`../protocol/configuration/stock.md`).
- **milestone, from a chat:** the chat writes its goals document beside
  it, the goals' names, titles, words, budgets and `After:` lines, and
  delivers the `milestone` offer (`../domain/copies/offers.md`); each
  goal as above. A goal's question is `message` in the question form,
  its choices as `Choice:` lines, to its requester, then `wait`
  (`../domain/milestones.md`, 5).
- **Ask temper, a chat answering in words, and Home's brief:** a turn
  of text each.

### 5.3 Cues, captures and branches

- **A script is found by its brief,** as the box's are today: a `cued`
  script is matched in the system text, the earliest match in a part
  winning (skein's `testing/fakes/llm.md`). Each agent's cue is unique
  to it, by the title its brief's Task opens with: a goal's agent by
  its goal's, an implementer by its change's, which the goal's script
  or the offer chooses apart from the goal's, a chat by its opening
  words.
- **Shared openings take one script:** every reviewer is cued by
  "Review this change at the named head"; every CI repair by "Repair CI
  at " and every review repair by "Repair gate " (the story has one of
  each).
- **Captures, new in skein's fake LLM:** a script may take a number
  from its system text by a pattern, such as its requester's from
  `[Requested by task {}]` or its own goal's, and put it in a call's
  arguments. A goal's question names its requester, and its report
  note its own goal, which the screenplay cannot know: a tour may run
  first or second, and the person may start other chats.
- **Branches by input rules,** skein's fake LLM's `inputs`, on both
  hosts, which read the same documents through one reader (the box's
  embedded reader takes counted scripts only today). A script with
  rules is rules all through: each turn is picked by what the turn
  before returned (a `Message `, a `Note ` receipt), each choice's
  answer by its words, the reviewer's verdict by the head it read, and
  the last rule, with an empty cue, asks again.
- **Checked as data** in `temper-fake`'s tests, as the box's scripts
  are today: each cue matched apart where it is looked for and absent
  from every other brief the story makes, each chain complete, and the
  expansion within the fakes' bounds.

## 6. History made by temper

### 6.1 The prelude

- **After the start's acts** (`../protocol/setup/playground.md`, 2:
  the account, the project, the uses, the adoption), the start makes
  the screenplay's prelude, in order, each under the sign-in of the
  person who sent the start, with a key derived from the start's, as
  those acts are, and each admitted as its client's or `ctl`'s
  equivalent is:
  - *start a chat* in the project with its words, as `NewChat` does, or
    an Ask temper chat;
  - *accept* a chat's offer, once the chat has made it;
  - *start work* in a way with its title and words, as `ctl work start`
    does, `--after` a piece where the screenplay says;
  - *start the Triager,* as `role start` does, and set the project's
    triager to it (3.3).
- **In order, by what it answered:** an act that names an earlier
  piece waits for that piece's number from its answer, and an offer's
  accept waits for the offer. A refusal ends the start, *start failed*,
  naming the act; an answer that comes after a reset is dropped.
- **The engine's own loop does the rest:** the scripted model plays the
  agents, the fake forge pushes, checks and merges, and temper lands
  what lands. Nothing is written into the store by hand, so every page,
  the terminal and `ctl` read what they read on any project.
- **No latency** in the prelude's scripts and CI (section 7), so it
  runs as fast as the engine does.
- **Where it holds:** the question waits for the person; the cursor
  fix's CI and the translations' landing take their own minutes, longer
  than arrival can take (6.2), so they are still moving when the person
  arrives.

### 6.2 Arrival

- **Its marks,** the screenplay's: the seven pieces landed, the
  question asked, the Triager's Now written, the cursor fix's CI
  started, the translations' landing started, Home's brief written.
- **The start is answered *running* at arrival,** once every mark
  holds. Until then the welcome shows the playground's start as
  "Starting", as today. Past the start's deadline it is answered *start
  failed*, "its history did not finish", apart from the acts' refusals.
- **Then the client opens the project's Home** with the dialog
  (2.1, 2.2).
- **Its time is measured first** (section 13), natively and in the
  browser's world. If it is more than about fifteen seconds in the
  browser, the browser playground is answered *running* at the acts
  instead, and the person watches the last pieces land, as fresh times
  allow.
- **Start over and a restart** are as today's: a reset removes the
  project, forge and account (`../protocol/setup/playground.md`, 3),
  and a start makes them and the prelude again.

## 7. Pace

- **In the fakes' documents, on the box too:** the scripted model's
  wait before a reply and the fake CI's time to its verdict, which
  today the browser's story A has and the box's fakes keep none
  (`../playground.md`, 5.1). The box keeps them from now on.
- **Per script and per CI job,** each a range drawn from the world's
  seed at each reply and each job, the document's as the default, zero
  where the screenplay says zero, each at most the fakes' 60 seconds.
  The prelude's scripts and CI are zero; the tours' a person's pace:
  0.8 to 1.6 s before a reply, CI 6 to 10 s a job; the cursor fix's
  and the translations' jobs about a minute each.
- **CI's three jobs,** lint, unit and end-to-end, each a context of its
  own, run one after another, each starting when the one before ends.
- **A red on purpose:** the end-to-end job reads a declaration in the
  head, `.ci/e2e` (skein's `testing/fakes/forge.md`), and fails where it
  says `fail`. Only the pins goal's first landing adds it, and its
  repair removes it; every other head has none and passes.
- **No phase switch:** what runs fast and what runs at a person's pace
  is the screenplay's, piece by piece, so the box needs no clock of its
  own and the browser's speed control works as today.

## 8. The tours as data

- **In the playground's read** (`../client/forge/family.md`, 7), in
  place of its cues: each tour's name, its length, its request, and its
  steps, each a title, its words, what it points at, and the
  transition that starts it.
- **A tour is bound to its own work:** "Start" sends `StartTour`, and
  the next chat the person starts in the project with the tour's
  request is the tour's; its offer, the work its acceptance starts and
  that work's goals and changes are the tour's. Another chat with the
  same words is not.
- **Its transitions,** in order, each kept once reached, judged by the
  engine from the tour's own records: the request sent; the offer made;
  the offer accepted; two of its goals running at once; its CI failed;
  its CI passed again after a failure; it asks the person; it landed,
  or its milestone ended.
- **Every client shows the same step:** the read carries each tour's
  step reached, and is read again when a step is reached, by the same
  watch that reads it again on a start or a reset, so the web and the
  terminal, on any device, move together.
- **Start** opens a new chat with the request typed and not sent; the
  person sends it, as anyone would. A tour runs once per start of the
  playground; Start over plays it again.
- **What a step points at** is named by kind: the chat's offer, a
  task's card in the chat, Work's lines of the tour's work, a need's
  card, a failed check. The client rings it where its page shows it,
  and nothing where it doesn't.

## 9. The clients

### 9.1 The web

- **The tag and the dialog** (2.2) in place of the banner, on every
  page of the playground's project, while it runs; the rail's foot
  keeps "Set up temper". While it is leaving, the tag reads "Leaving
  the playground…" and opens nothing.
- **Opened by itself** once per start of the playground in a browser,
  on arrival; and as each step of a tour starts. Its look is the
  mockups' of 2026-12-05: 680 px wide (560 for a tour), centred, the
  page dimmed, To begin's type or larger.
- **Home, Work, a chat, Needs you** are drawn as on any project, with
  no branch for the playground. Work's tags by way come with Work's own
  change to tag each piece by its way, apart from this draft.
- **On a phone** the tag sits where the night switch leaves room;
  settled on the build's recording.

### 9.2 The terminal

- **The launchpad's Status tab** (`../client/tui/box.md`, 6): in place of
  today's banner, "This is the playground: whiteboard, on a scripted
  model and an in-memory forge. Try a tour: /tour pair, /tour
  milestone." The other tabs as on any project; the quiet line keeps
  "playground".
- **`/tour NAME`** sends `StartTour` and puts the tour's request in the
  box; the notes under the tabs show the tour's step, "Pair on a
  change, 2 of 4: Accept the offer", with its words, moved by the same
  read.
- **Where each step is done:** sending the request, following the chat
  and answering the question (`/needs`) in the terminal; accepting an
  offer, and what only the browser shows (Work's lines, a milestone's
  goals, a check), the step names the browser for.
- Its words and look are tuned on the recording (`tui.md`, 5).

## 10. One story, two hosts

- **The box and the browser play the whiteboard,** in place of the
  demo's `scripts.json` and story A: one screenplay, one expander, the
  same records. Story A's kept log is recorded again from the new
  story (`../playground.md`, 9).
- **Handed to the engine** in the playground's typed settings, which
  both compositions already pass it (today the provider and the
  deadline): extended with the prelude, the arrival's marks and the
  tours. The box's fake constructors take the same expansion in place
  of the embedded scripts and the stock seed tree, and the seed, the
  adoption and the read name the repository from the same settings.
- **Which binaries carry it:** `temper-box` and the browser
  playground's world module, where the compositions are. `temper-engine`
  carries the code that reads the settings and none of the story; the
  `temper` client carries none.
- **Its size, estimated:** about 60 placeholder files (about 60 KB),
  about 35 scripts of some 120 short turns (about 40 KB, from story
  A's 320 bytes a turn) and a few KB more: about 100 to 150 KB raw,
  about 40 KB compressed, under 1% of `temper-box` and of the browser
  playground's download (`../../development/playground-figures.md`). No
  bound is set on it for now (the user, 2026-12-05).
- **Room in the fakes and the world,** each just big enough for the
  story at its high water, whichever tour runs first
  (`../playground.md`, 8): the fake forge's files per tree (16 today),
  items and branches per repository (32) and commits (128); the fake
  LLM's scripts per group (16, and 16 in all for the box's embedded
  scripts); the browser world's batches and delegate lists (1), task
  slots (4), live goals per project (1), its briefs and runs, and its
  worker's slots (1), so that two goals run side by side; and the
  memory bounds that follow, measured (`../playground.md`, 9). The box
  runs on its own document's, as any box.

## 11. Testing

- **The arrival, walked natively** in `tests/playground`: the start, the
  prelude, and on arrival the marks of 6.2 and the records section 4
  lists, by count and title.
- **Each tour walked natively,** by skein's fake person through the web
  client's host, as story A's walk is (`../playground.md`, 9): the
  pair tour to its change landed, the milestone tour to its milestone
  ended with the question answered; each tour first, and the other
  after it.
- **The terminal's tour walked** in the one-process world, its fake
  person in front of the terminal client: `/tour pair` to its change
  landed, the step following a start made from the web, and Start over
  clearing it.
- **The screenplay checked as data** (5.3).
- **The browser tier** walks the pair tour on the built playground, as
  it walks story A today.

## 12. What it changes

- `../playground.md`: 1, 2 and 5 (the whiteboard's story in place of
  story A; pace on the box), 9 (the walks), 12 (the box takes the
  story).
- `../protocol/setup/playground.md`: 1 and 2 (`playground/whiteboard`,
  the project `whiteboard`, the prelude and arrival), 4 and 5 (the
  screenplay in place of the demo's scripts and the playground
  charter's words).
- `../client/forge/family.md`, 7: the read's tours, `StartTour`, Home on
  arrival, Start over.
- `../client/pages/welcome.md`, 2: the tag and the dialog in place of
  the banner; NewChat's suggested requests are the tours' requests.
- `../client/tui/box.md`, 6: the Status tab's words, `/tour`.
- skein's `testing/fakes/llm.md` (captures, a script's pace) and
  `testing/fakes/forge.md` (a job's pace, jobs in turn, seeded issues).
- `to-begin.md`, 4, and `../client/pages/home-to-begin.md` hold as
  they are: the project's own records mark the steps done.

## 13. How it is built

A milestone of four goals, in the stock way `milestone`:

1. **Room, pace and captures in the fakes:** the bounds of section 10,
   a script's and a CI job's own pace and jobs in turn (section 7),
   captures (5.3), seeded issues (3.3), the box's fakes on the same
   reader as the browser's. Measures how fast a scripted goal and a
   change run natively.
2. **The whiteboard's story** (sections 3 to 6 and 10), after 1: the
   screenplay, its expander, the prelude and arrival, the typed
   settings, the box and the browser on it in place of the demo's
   scripts and story A, the arrival walked (11). Measures the time to
   arrival natively and in the browser's world, and reports both.
3. **The tours on the web** (sections 2, 8 and 9.1), after 2: the read's
   tours and steps, `StartTour`, the tag and the dialog, Start over,
   both tours walked (11).
4. **The tours in the terminal** (9.2), after 3, walked (11).

## 14. Open

- **The name** `whiteboard`, generic on purpose; the user's to change.
- **A dated history** in the repository (3.1), once the fake forge's
  seed takes commits with authors and dates.
- **An approval** in the story, once the playground's forge serves a
  review page (`../playground.md`, 12).
- **A budget's hold** in the story: budgets are off on a fresh store
  (`../protocol/configuration/stock.md`), and the playground would turn
  them on for one card.
- **Outside issues** taken in by the Triager by itself, once temper
  does (`../domain/findings.md`).
- **A step's dialog** covers what it points at until closed; lighter
  mid-tour dialogs may read better, judged on the build's recording.
- **The browser playground, straight in or by the welcome**
  (`../playground.md`, 11), unchanged by this draft.
