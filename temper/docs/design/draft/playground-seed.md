# The playground's seed

The playground arrives in milliseconds. Its arrival (`lived-in-playground.md`,
4) is laid from a short seed, the facts a person finds, written straight
into the two places that hold state, temper's store and the fake forge;
temper then opens on them as it opens after any restart. Nothing of the
history is played. The prelude that plays it today goes
(`lived-in-playground.md`, 6). What the person meets, the tours and the
story are unchanged.

## 1. In one page

- **Why:** today's start makes Whiteboard's history by playing it
  through the engine, the scripted model, the fake forge and its CI:
  52.5 simulated seconds at 1×, about 50 to 80 seconds of host time
  natively (`../../development/playground-work-timing.md`). The browser
  answers before arrival and the person watches the history finish; the
  box waits in real seconds; every walk and journey that starts
  Whiteboard pays it again.
- **The seed is small:** the screenplay that tells the whole story,
  56 files of the repository among it, is 26 KB
  (`temper-fake`'s `stories/whiteboard.json`). The arrival's own facts,
  the work, four chats, the question, short turns and CI's lines, are a
  few KB more.
- **Two places hold state** (section 2): temper's store and the fake
  forge's domain. The fake LLM keeps none: a script picks its turn from
  the conversation it is sent (`../protocol/setup/playground.md`, 6).
  The worker keeps nothing durable: transcripts are the store's, pushed
  branches the forge's, checkouts caches (`../domain/worker/README.md`,
  1). The fake git keeps none of its own (`../testing/fakes.md`, 3).
- **Laid, then opened** (section 3): the start lays the store's rows in
  one commit and builds the forge's state by the forge domain's own
  calls; then the engine opens on the rows by its restart, which loads,
  links and rebuilds what is derived (jig's
  `domain/engine/restart.md`, 3), and the fake forge serves the state
  built for it. The parts stay coherent because one laying numbers
  them all.
- **One path, both hosts:** the browser's world lays and opens in
  memory, in one process; the box lays the same way into its store on
  disk and hands the fake forge, its own process, the state built for
  it. The box's playground stays a project of the person's deployment
  (the user, 2026-12-06).
- **The live prelude goes** (the user, 2026-12-06), with what waits for
  it (section 4).
- **Checked three ways** (section 5): the seed as data, the laid world
  against the arrival, and the laid world going on by the ordinary
  rules.

## 2. What the seed holds

The arrival of `lived-in-playground.md`, 4, as facts. Pieces are named
by the screenplay's names, never by numbers: the laying numbers them
(3.1).

- **The repository,** on the fake forge:
  - *main's history:* the home tree as today, then a commit for each
    landed piece, its files' new lines, in the order the pieces landed;
  - *the branches in flight:* each live piece's branches, their
    commits, and their pull requests, open or merged;
  - *its checks:* each head's CI jobs as the screenplay's CI has them,
    each ended with its verdict and its lines, or pending with the time
    it has left;
  - *its issues,* as today (`lived-in-playground.md`, 3.3), and the
    Triager's comments where it read them;
  - *the adoption:* the bot a collaborator with write, and the
    repository's hook (`../protocol/setup/playground.md`, 7).
- **The work,** in temper's store: each piece's way, title, words and
  place in its tree (its milestone, its goal, its `after`), and where it
  stands at arrival:
  - *landed,* with its report, its change, its landing in the log and
    its time;
  - *waiting on its question,* the question with its choices,
    addressed to the person;
  - *waiting on another piece;*
  - *checking,* its change at a head whose CI is pending;
  - *landing,* its change in main's turn or its landing's CI pending.
- **The chats,** each with its opening words, its transcript, its offer
  and whether it was accepted, open or closed.
- **The agents:** each agent task ended or parked; none runs at arrival.
  A parked agent's conversation, and an ended one's, are the turns its
  script plays up to that point, made from the same expanded scripts
  the fake LLM is given (`lived-in-playground.md`, 5.2), so that a
  script counting assistant messages, or ruled by the turn before,
  goes on from the seeded conversation as it would from a played one.
- **The rest of the project:** the stock ways kept, the standing
  Triager and its Now, Home's brief, the scripted account and its use,
  the person its owner.
- **Times as offsets:** each time in the seed is how long before the
  start it happened. The laying reads the clock once and writes each as
  that much before it, so every visit's pages read "minutes ago". A
  pending check's time left is kept as the screenplay's pace has it
  (`lived-in-playground.md`, 7).
- **In the screenplay:** its `prelude` and `arrival` members give way to
  each piece's state at arrival, beside its words in `work`, and the
  chats' and the Triager's. The screenplay stays text. A binary form
  comes only if parsing it is measured to matter.

## 3. Laying it

### 3.1 Expanded, then laid

- **Expanded by `temper-fake`,** as the screenplay's scripts and forge
  document are today (`lived-in-playground.md`, 5.1): into the typed
  arrival, facts by name, checked as data (5.1).
- **Laid by the engine,** at `StartPlayground`
  (`../protocol/setup/playground.md`, 2): its playground's account,
  project, uses and adoption, and the arrival's rows, all in one commit.
  Each task, chat, question and landing takes the next number from the
  deployment's counters, which the commit moves on, so the playground's
  numbers never meet the person's records'.
- **The same records the domains write:** each row is built from the
  owning domain's own record type and written through the store's
  ordinary commit, so a change to a record breaks the laying's build,
  not the playground at run time. The laying writes what a domain keeps
  as its base; what a start derives it leaves to the start.
- **The forge's part from the same numbers:** branches are named by
  their tasks (`temper/<root>/c<task>` and the rest,
  `../domain/README.md`, 4), so the forge's part is rendered once the
  numbers are taken, in the same laying.

### 3.2 The forge's state

- **Built by the domain's own calls,** at its domain face: commits,
  pushes, pull requests, merges, issues, comments, collaborators, hooks,
  and checks with their verdicts or the time they have left. The
  domain names commits by a count from 1 (skein's
  `testing/fakes/forge.md`, 3), so the laying knows each head's name
  as it builds it and writes the same names into the store's rows.
- **In the browser** the world's forge is in the same process: the
  laying builds on the world's forge domain directly.
- **In the box** the fake forge is a process of its own
  (`../protocol/setup/playground.md`, 6). Serve builds the domain in
  its own process, writes the forge's image (skein's
  `testing/fakes/forge.md`, 2.7 and 5) into the playground's forge
  directory beside its setup file, and asks the box for the group
  (`../protocol/setup/box.md`, 1); the fake forge starts from that
  image in place of its seed. The image is made fresh at each start,
  in milliseconds, from the seed; no image is kept in the repository.

### 3.3 Opened

- **By the engine's restart:** load, then link, then derived state
  rebuilt (jig's `domain/engine/restart.md`, 1 and 3). The restart
  judges no record, since its writers are trusted; so the laying is
  checked before (section 5), never at open.
- **In the box:** serve ends once the laying's commit is durable and
  the box restarts it (`../protocol/setup/box-supervision.md`, 1), or
  opens again in its process (Open questions, 1). The welcome shows
  "Starting" across it. The start's answer is kept in memory alone
  today, and unknown after a restart (`../protocol/setup/playground.md`,
  2), so the laid row's state, *starting* until the engine has opened
  and *running* then, is what the page and `ctl playground start` read
  across it.
- **In the browser:** the world's service restarts on its memory store.
- **Answered *running*** once the engine has opened on the laid rows and
  the fake forge is connected. There are no marks to wait for, and the
  start's deadline covers the laying, the restart and the connection
  alone.

### 3.4 After arrival

- **The ordinary rules go on:** an answered question wakes its goal, a
  pending check ends at its time and its change lands, the landing takes
  main's turn, a chat answers the person's words. Nothing of the
  playground is special after the laying.
- **The first run after arrival** clones its copy from the fake forge,
  as any run on a fresh worker does. Its time is measured with the
  rest (5.4).
- **Leaving, Start over and a box's restart** are as today
  (`../protocol/setup/playground.md`, 3): a reset removes the project,
  the forge and the account; a start lays them again.

## 4. What goes

- **The prelude and its waits:** the prelude's acts, its await act, the
  arrival's marks, *its history did not finish*, the answer at adoption
  and the fifteen-second rule (`../protocol/setup/playground.md`, 2;
  `lived-in-playground.md`, 6). The engine's code for them
  (`temper-engine-domain-settings`'s `playground/prelude.rs` and
  `playground/arrival.rs`) and the screenplay's `prelude` and `arrival`
  members go with them.
- **The scripts stay:** the tours' scripts run as today, and every
  agent's script still makes that agent's seeded conversation (section
  2), so one script is the source of what the agent said and of what
  it says next.
- **The history's timing** in `../../development/playground-work-timing.md`,
  its Whiteboard's arrival, is replaced by the laying's (5.4).

## 5. Checking it

### 5.1 The seed as data

In `temper-fake`'s tests, as the screenplay is checked today
(`lived-in-playground.md`, 5.3): every name resolves; each piece's state
is one its way reaches (a landed goal's changes landed, a question's
goal waiting, a dependent waiting on what it names); each seeded
conversation is its script's own turns; and the expansion stays within
the fakes' bounds.

### 5.2 The laid world against the arrival

- **What the person finds,** read from the laid world: the records of
  `lived-in-playground.md`, 4, by count and title, as the arrival test
  reads them today (`tests/engine`'s `playground/arrival.rs`).
- **Store and forge agree:** every branch, head, pull request and check
  the store names is in the forge's domain, at that state; and every
  branch under the playground's prefix the forge holds, the store
  names.

### 5.3 Going on from it

Each a focused test from the laid world, with no history played:

- answering the question lets its goal go on and land, and its
  dependent run;
- the cursor fix's pending CI ends at its time and the fix lands;
- the translations' landing lands;
- a chat answers new words by its script's next turn;
- the Triager reads a new issue;
- each tour walked from the laid arrival, as the walks do today
  (`lived-in-playground.md`, 11).

### 5.4 How fast

Measured natively and in the browser's world, and reported in
`../../development/playground-work-timing.md`: the expansion, the
laying, the engine's open, the forge's build, and the first page read;
and the first run's clone. The aim is tens of milliseconds in the
browser's world and hundreds at most in the box (the user,
2026-12-06). A layer that adds noticeably more is fixed before the next
is built on it. The figures inform; no budget is set from them here.

## 6. How it is built

A milestone in the stock way `milestone`, each goal designing from this
draft as it runs:

1. **The fake forge built from facts** (3.2), in skein's fake forge
   where the domain lacks a call: a check pending with a given time
   left, a merged pull request with its history; the box's handover by
   image. Checked by the forge's own tests and timed.
2. **The laying in the engine** (3.1, 3.3), in `tests/engine`'s world:
   a small seed of a goal waiting on its question, its dependent, a
   change whose CI is pending and a chat, laid in one commit and opened
   by the restart; the continuations of 5.3 for each; timed.
3. **Whiteboard's seed** (section 2, 5.1, 5.2), after 1 and 2: the
   screenplay's arrival as facts, its expansion, the whole of Whiteboard
   laid in the engine's world; the arrival and coherence checks; the
   continuations of 5.3.
4. **Both hosts on the seed** (3.2, 3.3, section 4), after 3: the
   browser's world and the box start the playground by laying, the
   box's forge by image; the prelude and what waits for it removed, in
   code and design; the walks and journeys started from the laid
   arrival; the timings of 5.4 reported.

## 7. Later

- **Seeded worlds for testing:** a test starts any world from a seed of
  its own and feeds it events, faults among them, in place of playing
  a history to reach its first state. The fuzzy suites are its first
  users. This milestone lays the playground alone.
- **A box restarted while the playground runs** could keep it, the fake
  forge's state kept by its image; today's reset stays
  (`../protocol/setup/playground.md`, 3).

## 8. Open questions

1. **How a running engine opens on the laid rows.** Recommended: the
   restart, as 3.3 has it: serve ends after the commit and the box
   starts it again, and the browser's world restarts its service. It is
   the path every restart already proves, and the deployment it
   restarts holds no real forge's work
   (`../protocol/setup/playground.md`, 1). Measure it in goal 4 and
   only if it misses 5.4's aim, open the root again in the same
   process, a mechanism of jig's. Grafting the rows into each running
   domain within one decision is not recommended: it would add a second
   way to load every record kind.
2. **Where the laying's code lives.** Recommended: the rows by the
   engine's playground domain, from the typed facts alone, so that the
   engine still carries none of the story (`lived-in-playground.md`,
   10); the forge's part by the compositions that hold the fake forge,
   the box's serve and the browser's world, from the numbers the laying
   took.
