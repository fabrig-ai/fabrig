# The playground's laying

How the playground's arrival is made without playing its history: its
facts, typed and named by the screenplay, are numbered, written into
temper's store in one commit beside the fake forge's state built for
them, and the engine opens on them by its restart
(`../../draft/playground-seed.md`, 3.1 and 3.3). This document holds
the seed's facts as the laying reads them, the order of the laying,
what its rows are, how the engine opens on them, and where its code
lives. The playground's start, its acts and its reset are
`playground.md`'s; the fake forge built from facts is skein's
`testing/fakes/forge.md`.

## 1. In one page

- **The seed** (section 2) is the arrival as facts, by name: each piece
  of work with where it stands, each chat, each agent's conversation,
  Home's brief, each time as how long before the
  start. temper-fake's expansion makes it from the screenplay and
  renders its conversations once the numbers are taken; the engine
  reads it and carries none of the story.
- **The laying** (section 3) takes the numbers from the counters that
  keep them, has the forge's part built at the names those numbers
  give, builds every row from its owning domain's record type, and
  commits them with the moved deployment row in one commit.
- **Opened by the restart** (section 4): load, link, rebuild what is
  derived, then the connectors read the forge afresh. The playground's
  row, laid *laid*, turns *running* once the fake forge connects.
  Nothing of the playground is special after it.
- **Where it lives** (section 5): the start makes the scripted account,
  the project and its uses by acts; the service then stops its root,
  lays at its last commit and ends, and its host starts it again on the
  laid rows. The rows are the engine's code; the forge's part is the
  host's: the browser's world lays on its forge in memory, the box
  hands its fake forge an image.

## 2. The seed

- **Facts by name:** a piece or a chat is named by the screenplay's
  name, never by a number; the laying numbers them (3.1). The seed is a
  typed value beside the screenplay's story in
  `temper-engine-domain-forge-vocabulary`'s `playground_story`, the one
  vocabulary temper-fake and the engine both name.
- **A piece of work:** its way, title and words; who asked for it (the
  person, a chat, or a piece such as a milestone for its goals); what it
  is `after`; and where it stands at arrival:
  - *asking:* parked on its question, the question's words and
    choices, held where its way holds it: a goal a milestone made asks
    its requester, and the chat that made the milestone has passed it
    to its person (`../../domain/milestones.md`, 5), so it waits under
    the person's Needs you;
  - *waiting* on the pieces it is `after`, none of them ended;
  - *running:* a milestone whose goals are in flight;
  - *checking:* a change delivered at a head on its branch, its pull
    request open, its CI pending: each context of the repository's CI
    in its order, passed ones first, then at most one running with the
    time it has left, then the blocked ones. A job's lines are never
    seeded: the fake forge derives them from its verdict when read
    (skein's `testing/fakes/forge-laid.md`, 2.4). A `land` piece
    *landing* at arrival is checking at its chat's commit, since main's
    turn is derived at the landing's catch-up (3.3);
  - *landed:* a change landed into its base, with its files; or a goal
    landed into main by its closer, with its report. Only a goal
    reports;
  - *ended:* an agent inside a change, its producer with its change or
    its reviewer with its approving verdict.
- **Every task that carries a fact of the story is a piece,** inner ones
  too: a goal's change, a change's producer and its reviewer, each named
  by its parent's name and its part. The expansion makes them from each
  way's chain (`../../draft/lived-in-playground.md`, 5.2). A landed
  goal's closer and the changes it makes carry none, so the laying makes
  them as the closer does (3.1, 3.3).
- **Home's brief:** its points as the status agent wrote them, and when.
- **A chat:** its kind (Ask temper or a copy chat), its opening words,
  its offer and whether it was accepted, and its conversation; open and
  parked at arrival.
- **A conversation** is the turns an agent's script plays up to the
  arrival, each turn's body in the form a worker commits it, made by
  temper-fake from the same scripts the fake LLM is given. Its turns
  carry numbers only the laying takes (a requester, a question, a note,
  an offer, a pull, a head), so it is rendered after the numbering and
  the forge's part (3.2): the agent's script is played by the fake LLM's
  own choosing against the inputs the engine and worker would give it,
  each tool's result in their form at the laid numbers, so that each
  assistant message is its script's own turn. The engine
  keeps a turn's body opaque, as it keeps every transcript (jig's
  `domain/engine/executors-transcripts.md`, 1), so the laying writes
  the bodies as given. A script goes on from a laid conversation as
  from a played one: a counted script by its conversation's assistant
  turns, a ruled one by the new input alone (skein's
  `testing/fakes/llm.md`). A chat's script is cued by its system text,
  never by its opening words, which a person's new words displace as
  the latest request (`playground.md`, 4).
- **Times** are offsets before the start: the laying reads the clock
  once and writes each time as that much before it. An entry's last
  event, when it landed, ended, asked or was pushed, is its activity.
- **From the screenplay:** temper-fake's `stories/whiteboard.json` holds
  each piece's state at arrival beside its words in `work`, the chats,
  and Home's brief, with times as offsets. The expansion
  makes the seed from them and checks it as data (section 6). Nothing
  of the history is played: the typed story has no prelude and no
  arrival marks.

## 3. Laying it

### 3.1 Numbers

- **Each number from the counter that keeps it:** the deployment's
  (`jig`'s numbers: tasks, which number chats, milestones, goals and
  changes alike; messages, which number words and questions; runs,
  which number each agent's attempt; connector rows), or a domain's
  own where the domain keeps one. The laying takes them in the seed's
  order from the counters as last committed, and the commit moves
  them on, so the playground's numbers never meet the person's
  records'. A landing has no number: it is keyed by its task, and in
  the log by its commit.
- **What takes a number:** a task for each chat and piece; a run for
  each agent that ran, whether or not its conversation is rendered yet;
  a message for each question, each landed goal's report note and each
  ended task's result position; then the tasks of each landed goal's
  closer and its changes, goal by goal.
- **Names from numbers:** each branch is named by its task as the
  engine names it (`../../domain/README.md`, 4), so the forge's part is
  rendered once the numbers are taken.

### 3.2 The order

1. The numbers are taken from the store's deployment row.
2. The forge's part is built at the names the numbers give, by the
   composition that holds the fake forge (3.4); it answers each head's
   commit and each pull request's number, which the rows name.
3. The conversations are rendered at the numbers and the forge's
   answers (section 2).
4. The rows are built from the seed, the numbers, the forge's answers,
   the deployment's facts (section 3.3) and the start's time.
5. One commit, through the store's ordinary commit, saves the moved
   deployment row and every row.
6. The engine opens on the store by its restart (section 4).

A failure before step 5 commits nothing; the store's commit is whole
or not at all, so a refused commit leaves the store as it was.

### 3.3 The rows

- **The owners' records:** each row is built from its owning domain's
  record type, jig's tasks, turns and notes, and the forge connector's
  rows, in the stored form a decision's commit leaves (a live task's
  hot and cold rows, a change's), by the owners' own functions where
  they split or project one. A change to a record breaks the laying's
  build, not the playground at run time.
- **Base, never derived:** the laying writes what a domain keeps as its
  base and leaves to the start what the start derives: the waits judged
  whole, projection plans, the landing's state rebuilt at catch-up,
  status queues, and the connector's outbox (jig's
  `domain/engine/restart.md`, 1 and 3).
- **The deployment's facts as registration writes them:** where an
  ordinary row carries a fact of the deployment, the laid row carries
  the same, from the composition's deployment and never from the seed:
  the project's settings, adoption and funding; a change's reviewer, or
  its landing finds none to review it; a parked run's proof names the
  deployment's model endpoint, or the run starts afresh and its laid
  conversation is not continued.
- **The adoption** is laid as an `Adopt` of the playground's repository
  into its project leaves it, home, landing on `main`, with CI: the
  repository's row with what the adoption reads from the forge (its
  number, its settings, its protection, its checks) taken from the
  forge's part, and nothing the open derives (section 4). A laid
  adoption and an acted one of the same fake repository are the same
  row. The bot's grant and the repository's hook are the forge's, made
  at its connection (`playground.md`, 7).
- **The playground's row** is laid *laid*, naming its fake forge, its
  project and its account (section 4).
- **No run at arrival:** every agent task is parked or ended, and no
  attempt is claimed or running, so the restart adopts none.
- **Store and forge agree:** each branch, head, pull request and check
  a row names is the forge's, at that state; a head the store does not
  explain is a moved branch to the change that reads it
  (`../../domain/forge/change/stalls.md`).
- **Times within their bounds:** a change checking at arrival was
  checked recently enough that its stall bound lies beyond its check's
  time left, so the check ends before the change would stall.
- **Landed and ended as the played history leaves them:** an ended task
  is laid as jig's end leaves it (its ended record, summary and
  retention; its result to a person requester, or its ended edge to a
  task requester), never live; an agent's run ends, not parked. A landed
  change keeps its change rows at their landed state, its `Landed` row,
  its landing log entry and, landed into main, the project's facts it
  moved; a landed goal keeps its report as its result and as its report
  note, and its closer and the closer's changes, ended, the closer's
  landing into main logged as any. What the end erases (live rows,
  holds, heads, CI, the closer's row) is not laid.
- **Dependencies and allotments:** a task waits only on the pieces it is
  `after` that have not ended; a milestone reserves only its live goals'
  allotments.
- **No standing roles:** Whiteboard's home tree contains no role file,
  and the arrival sets no project triager and lays no standing task.
  The cursor fix names the project owner as its requester.
- **Home's brief** is laid current: the person's brief for the project
  with its points, its time and the counts it was written at equal to
  the project's facts the laying writes, so that the open asks for none
  (`../../domain/forge/attention.md`), and the person's look at the
  project laid as unseen: seen nothing (no landing, main at zero), the
  laying's landings and main next, the brief not deferred. The stock
  ways are laid kept, as a person's dismissal of the ways fact leaves
  them.
- **The status agent's switch** is not laid: the project has no kind 23
  value (`../configuration/settings-kinds.md`, 1), so it is off, as any
  project that never turned it on is, and its Home shows the Dashboard
  alone, with no brief and no Brief/Dashboard switch
  (`../../client/pages/home-status-agent.md`, 1). The laid brief stays
  laid, unshown while off, and is current should an owner turn the
  switch on.

### 3.4 The forge's part

Built by temper-fake from the seed and the numbers, by skein's `lay`
calls (skein's `testing/fakes/forge-laid.md`, 2), on a repository made
from the screenplay's forge document, its home tree and issues as
today:

- **main's history:** the home tree, then each landing into main in the
  order of the pieces' landing times: the piece's head, made on main's
  tip of that time with its files, and the landing's commit on main,
  whose first parent is main's tip and whose second is the head
  (`../../domain/landing-prepare.md`). A goal lands its goal
  branch: its change's head and its landing on the goal branch first,
  then the goal branch's landing into main.
- **Pull requests:** each landed change's, merged at its landing's
  commit, its branch gone; a landed goal's landing, from its goal
  branch into main, merged; each checking change's, open at its head on
  its branch. Each answers its number in the forge's answers.
- **Checks:** each landed head's contexts passed at its push; each
  checking head's as its seed says.
- **Branches in flight:** a checking change's branch at its head, an
  asking goal's goal branch at main's tip after the history (the home
  tree where nothing landed), its rows naming that head, and each copy
  chat's branches; a `land` piece's head is its chat's commit.
- **The adoption,** the bot's collaboration and the repository's hook,
  is the composition's, as today.
- **The issues** are laid without comments.

## 4. Opened

- **By the restart** (jig's `domain/engine/restart.md`, 1 and 3): the
  core's records, then each connector's, then the runs adopted (none),
  then open; each connector then reads afresh what its system owns, so
  the forge connector learns each head's check from the forge itself.
- **No record judged:** the restart checks no family's rules; it refuses
  only what it cannot decode, a live set past its limits, or a link it
  cannot make, naming the record (`Failure::Link`). A bad laying shows
  as a refused start, or opens wrong, so the laying is checked by its
  tests before (`../../draft/playground-seed.md`, 5.1 and 5.2), never
  at open.
- **The playground's row** is laid *laid*, a state of its own, which
  the opening restart turns to *running* once the engine has opened
  and the fake forge is connected; the page and `ctl playground start`
  read it as *starting*. A restart that finds the row *starting*, a
  start cut before its laying, or *running*, resets it as today
  (`playground.md`, 3).
- **A laid row at open** is a start under way, as a *starting* one is
  before its laying:
  - its fake forge is connected as any start's: under the box, unless
    the forge is connected or connecting, the forge connector asks the
    box for its group (`box.md`, 1), whose fake starts from the image
    laid for it (section 5.3); without a pipe the fakes are the
    runner's;
  - the start's deadline is armed at the open, covering the
    connection alone;
  - once the forge connects, in one decision the row reads *running*,
    which arms the tours, and every start held is answered *running*;
  - a start received while the row reads *laid* is held and takes that
    answer (a key sent before the restart answers unknown, as any
    held outcome's does, so its sender reads the row instead,
    `playground.md`, 2); one past the deadline, or once the group
    failed, is answered start failed, *the forge not connected* or the
    box's why, and the row stays *laid*, so that a start sent again
    asks for the group again;
  - a reset of a *laid* row is a *starting* one's: its project, its fake
    forge and its account removed (`playground.md`, 3).
- **The ordinary rules go on** from the opening: an answered question
  wakes its goal, a pending check ends and its change lands, a chat
  answers new words with its script's next turn.

## 5. Where it lives

- **The rows** are the engine's code, in
  `temper-engine-domain-settings`'s `playground` module, the engine's
  playground code: from the seed alone, so the engine still carries
  none of the story (`../../draft/lived-in-playground.md`, 10).
- **The commit and the opening** are the composition's that holds the
  store, made while no engine has it open: `tests/engine`'s world on its
  store in memory, and on both hosts the service, once its root has
  stopped (5.2). The forge's part is the composition's that holds the
  fake forge, which calls temper-fake's laying of the forge (3.4) on it
  (5.3); temper-fake renders the conversations, as temper's own,
  knowing its ways and charters.
- **Why not the running engine:** the deployment's counters are jig's
  core's alone, and the forge's answers come only after the numbers
  are taken, so a laying in a running engine would need a port into
  the core to take many numbers, a second decision once the forge
  answered, and rows of other domains written past their live state
  until a restart. That was turned down (2026-12-06).

### 5.1 The start's course

1. `StartPlayground`'s decision makes the fake forge's record and the
   row, *starting*, naming it (`playground.md`, 2). It asks the box for
   nothing yet: the fake starts from the image the laying writes.
2. At once, with no forge connected, three acts under the starter's
   sign-in, as `playground.md`, 2 has them: the scripted account by
   `AddKey`, the project by `MakeProject`, its uses by setting the
   account's.
3. Once the uses are answered, the root asks its host to lay, its
   request carrying the laying's site (5.2), and stops admitting.
4. The service lays and ends (5.2), its host starts it again (5.4),
   and the engine opens on the laid rows (section 4).

**The account, the project and its uses stay acts:** the account's key
is a secret, kept in the store's secrets and never a commit row; the
project and its uses are jig core's records, made by their acts in
milliseconds with the core's own checks (the name, the room, the
maker an owner), which a laying would have to repeat. What the
playground arrives with that no act makes in milliseconds, the
adoption, which needs the forge connected, and the arrival, is laid.

### 5.2 The service's laying

- **Asked by its root,** the service stops it as at any stop: its
  commits drained, its clients and workers told, its forge's
  connection closed. Before it closes the store, it lays, in order:
  reads the store's header; has its host take the numbers, build the
  forge's part, render the conversations and build the rows (3.2),
  from the seed, the site and the start's time; commits the rows and
  the moved header as the store's next commit, through its ordinary
  commit; waits until that commit is durable; then closes the store and
  ends *laid*, its host's sign to start it again (5.4).
- **No client holds it:** the start's answer is the next engine's, so
  a laying stop tells jig's clients' component that the application
  answers no more (jig's `protocol/service.md`, 5): the component closes
  the connections of the keyed exchanges still waiting, after the
  answers already given, and the service lays once their sockets have
  closed, not at their timeout.
- **The store admits it** as a stopped root's last commit, its number
  the next (jig's `protocol/store/commits.md`, 1).
- **The site** is the root's at its request: the deployment's facts the
  rows carry (3.3: the settings, charters, templates, limits, the
  resolved ways and the change way, the transcript endpoint), the
  project's authority and funding, the person and their pool, the
  forge's number and the account's. The forge's answers (its repository
  and commits) complete it once the forge's part is built.
- **A failure commits nothing:** a host's refusal or a refused commit
  is named in the service's log, and the service ends *laid* all the
  same; the restart then finds the row *starting* and resets it
  (`playground.md`, 3), so the person meets the welcome.

### 5.3 The forge's part on each host

- **In memory,** in `tests/engine`'s world and the browser's: on the
  world's own forge domain, which its fake forge then serves as laid.
- **In the box,** where the fake forge is a process of its own: serve
  seeds a fresh domain as the fake forge seeds it, from the
  screenplay's forge document under the fake's limits, lays on it, and
  writes the domain's image alone (skein's `testing/fakes/forge-laid.md`,
  4) to
  `playground-N/forge-image`, beside the forge's setup file
  (`place.md`, 3), the directory made 0o700 as needed and the file
  0o600. The fake forge starts from it (`playground.md`, 6). The image
  is the domain's alone: the fake's Forgejo layer, its site
  administrator, the bot and its token are seeded at the fake's start
  as for a new forge, and reconcile then grants the bot and makes the
  repository's hook (`playground.md`, 7). It is made fresh at each
  start and removed with the forge's directory; none is kept in the
  repository.

### 5.4 Started again

- **By the restart** (`../../draft/playground-seed.md`, 8, its first
  question): serve ends with status 75, which the box takes as a planned
  restart, starting it again at once (`box-supervision.md`, 1); the browser's world starts its service's
  process again, on the same disk.
- **Its clients reconnect:** a page or `ctl playground start` that sent
  the start loses its answer with the connection, and reads the
  playground's row once connected again (`playground.md`, 2).
- **Measured** with the rest (`../../draft/playground-seed.md`, 5.4).

## 6. Checking it

- **In `tests/engine`'s world,** on the store in memory: a small seed
  of the kinds of section 2, laid in one commit and opened by the
  restart, read back as laid, and each continuation of
  `../../draft/playground-seed.md`, 5.3, for its pieces, each a
  focused test.
- **The seed as data,** in temper-fake's tests, as the screenplay is
  checked (`../../playground.md`, 5.1): every name resolves; each
  entry's state is one its way reaches (a landed goal's change landed,
  its pieces `after` landed before it, a dependent waiting on what it
  names, an ended agent inside a change that reached it); its times in
  order; each checking head's contexts as CI reaches them; and each rendered conversation
  decoded, its assistant messages the turns the fake LLM picks for its
  inputs, a parked one ending on its wait.
- **Whiteboard laid** in `tests/engine`'s world, from temper-fake's
  expansion, forge and conversations: the arrival of
  `../../draft/lived-in-playground.md`, 4, read by count and title
  through the engine's reads of the laid world; store and forge agreeing
  both ways, every branch, head, pull request and check a row names the
  forge's at that state, and every branch under the playground's prefix
  the forge holds named by a row; and from it, each a focused test, those
  that only start there loading it kept (below): the
  answered question lets its goal land and its dependent run, the cursor
  fix's pending CI ends and it lands, the translations land, a chat
  answers new words by the turn its script picks, and each tour is walked
  from the laid arrival. Synthetic laying fixtures exercise restoring and
  waking a standing role.
- **The adoption and the row laid,** in `tests/engine`'s world: the laid
  adoption's row equal to the one an `Adopt` of the same fake
  repository writes; the laid row kept by the restart, read as
  *starting*, turned *running* once the forge connects, the tours then
  armed and walked from the laid arrival with their steps; a start sent
  while it reads *laid* answered *running* then; and its reset removing
  what a starting one's removes.
- **The laid Whiteboard kept** (`../../draft/fast-focused.md`, 3.1 and
  4.7): Whiteboard as `tests/engine`'s world lays it without a merge
  job, taken once the laying has committed and before the restart, so
  that a test starting from the laid arrival loads it instead of laying
  again, and still opens it by the restart (section 4). It holds:
  - the store at the laid commit: what a store rebuilt from it needs to
    hold the laid store's durable entries, typed rows, catalogue and
    last commit;
  - the fake forge's domain, by `Domain::image` (skein's
    `testing/fakes/forge-laid.md`, 4), restored by `Domain::from_image`
    under the laying's forge configuration;
  - the laying's numbers, by the deployment header they were taken
    from: the loader numbers the screenplay's seed again from it by the
    laying's allocator (3.1), so its numbers are the laying's.
- **Its clock and configuration are fixed,** never kept: the state is
  laid and opened at the laying's start time, under the world's
  configuration for Whiteboard, which the laying and the loader build
  by the same code. A configuration that changes what is laid changes
  the kept bytes (below); one that doesn't changes nothing kept.
- **Kept beside its story:** `temper-playground` holds it as
  `stories/whiteboard/laid.bin` and exports its bytes in
  `temper_playground::stories` as `WHITEBOARD_LAID`, apart from the
  arrival log and named by nothing in the worker's module, so the
  browser's worker never links it (`../../playground.md`, 5.1 and 9).
  Its form is `tests/engine`'s world's own, which alone writes and
  reads it: a leading tag names the form, no other form is read, and
  `temper-playground` never decodes it.
- **Its drift test,** in `tests/engine`'s world, runs wherever the
  tests that load the state run. It lays Whiteboard afresh as above,
  takes its state and compares the bytes with the kept ones; on any
  difference it fails with both sizes and the first part that differs,
  naming its write mode (`SKEIN_CODEGEN_WRITE=1`), in which it writes
  the fresh state to the kept file instead. A change to the laying, the
  screenplay, a row's stored form, the forge's image or the
  configuration turns it red until the state is written again. The
  laying draws nothing the world does not seed and reads only the fixed
  clock, so two layings write the same bytes; a difference between them
  is the laying's fault, fixed where it is, never masked by the
  comparison. It then opens the kept state and the fresh one alike, by
  the restart, and finds the same store rows and the same forge image
  once both have settled, so a loaded arrival is the laid one.
- **Who loads it:** the tests that start from the laid arrival and check
  what follows it, each opening it by the ordinary restart: the tours
  walked from it, the cursor fix's laid CI ending, the translations
  landing as their chat hears, and Ask temper answering a fresh opening.
  The laying's and the restart's own tests lay for real (Whiteboard read
  at its arrival, store and forge agreeing, the start's acts then the
  laying with its cursor fix, and the small seeds' tests), and so do the
  continuations laid
  with a merge job, whose configuration differs. A loader that cannot
  read the kept bytes fails naming the drift test's write mode.
- **The service's laying,** in the service's own tests: a start whose
  host lays a small seed commits it as the store's next commit and ends
  *laid*; started again, the service opens on it and the start reads
  *running*; a host's refusal commits nothing and the restart resets the
  row.
- **Each host,** from its own start: the browser's world from Try the
  playground to the arrival on Home (`../../playground.md`, 9); the box
  from `ctl playground start` to `running`, serve ended and started
  again, its fake forge from the image (`testing.md`).
- **Timed:** each layer as it is built, the expansion, the numbering,
  the forge's part, the conversations, the rows, the commit and the
  opening, each measured on the host by an ignored diagnostic that
  prints its figures and asserts none; and on each host the forge's
  image written and read, the service started again, the forge
  connected, the first page read and the first run's clone, reported
  in `../../../development/playground-work-timing.md`.

## 7. Later

- **Opened in the same process:** the service, its laying committed,
  opens its root again on the same store without ending, by a
  mechanism of jig's, should the measured restart (5.4) miss the
  draft's aim (`../../draft/playground-seed.md`, 5.4 and 8, its first
  question); asked of the user before it is built.
