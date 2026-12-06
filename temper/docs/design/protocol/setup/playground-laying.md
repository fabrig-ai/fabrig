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
  each time as how long before the start. temper-fake's expansion makes
  it; the engine reads it and carries none of the story.
- **The laying** (section 3) takes the numbers from the counters that
  keep them, has the forge's part built at the names those numbers
  give, builds every row from its owning domain's record type, and
  commits them with the moved deployment row in one commit.
- **Opened by the restart** (section 4): load, link, rebuild what is
  derived, then the connectors read the forge afresh. Nothing of the
  playground is special after it.
- **Where it lives** (section 5): the rows are the engine's code; the
  commit and the opening are the composition's that holds the store,
  made while no engine has it open.

## 2. The seed

- **Facts by name:** a piece or a chat is named by the screenplay's
  name, never by a number; the laying numbers them (3.1). The seed is a
  typed value beside the screenplay's story in
  `temper-engine-domain-forge-vocabulary`'s `playground_story`, the one
  vocabulary temper-fake and the engine both name.
- **A piece of work:** its way, title and words; who asked for it (the
  person, a chat, or a piece: a milestone for its goals); what it is
  `after`; and where it stands at arrival:
  - *asking:* parked on its question, the question's words and
    choices, held where its way holds it: a goal a milestone made asks
    its requester, and the chat that made the milestone has passed it
    to its person (`../../domain/milestones.md`, 5), so it waits under
    the person's Needs you;
  - *waiting* on the pieces it is `after`, none of them ended;
  - *running:* a milestone whose goals are in flight;
  - *checking:* a change delivered at a head on its branch, its pull
    request open, its CI pending with the time it has left.

  Landed and landing pieces, the Triager and Home's brief are added by
  the seed of Whiteboard (`../../draft/playground-seed.md`, 6, item 3).
- **A chat:** its kind (Ask temper or a copy chat), its opening words,
  its offer and whether it was accepted, and its conversation; open and
  parked at arrival.
- **A conversation** is the turns an agent's script plays up to the
  arrival, each turn's body in the form a worker commits it, made by the
  expansion from the same scripts the fake LLM is given. The engine
  keeps a turn's body opaque, as it keeps every transcript (jig's
  `domain/engine/executors-transcripts.md`, 1), so the laying writes
  the bodies as given. A script goes on from a laid conversation as
  from a played one only where it picks its turn by counting the
  conversation's turns: a chat's script is cued by its system text,
  never by its opening words, which a person's new words displace as
  the latest request (`playground.md`, 4).
- **Times** are offsets before the start: the laying reads the clock
  once and writes each time as that much before it.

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
- **Names from numbers:** each branch is named by its task as the
  engine names it (`../../domain/README.md`, 4), so the forge's part is
  rendered once the numbers are taken.

### 3.2 The order

1. The numbers are taken from the store's deployment row.
2. The forge's part is built at the names the numbers give, by the
   composition that holds the fake forge; it answers each head's
   commit and each pull request's number, which the rows name.
3. The rows are built from the seed, the numbers, the forge's answers,
   the deployment's facts (section 3.3) and the start's time.
4. One commit, through the store's ordinary commit, saves the moved
   deployment row and every row.
5. The engine opens on the store by its restart (section 4).

A failure before step 4 commits nothing; the store's commit is whole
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
- **No run at arrival:** every agent task is parked or ended, and no
  attempt is claimed or running, so the restart adopts none.
- **Store and forge agree:** each branch, head, pull request and check
  a row names is the forge's, at that state; a head the store does not
  explain is a moved branch to the change that reads it
  (`../../domain/forge/change/stalls.md`).
- **Times within their bounds:** a change checking at arrival was
  checked recently enough that its stall bound lies beyond its check's
  time left, so the check ends before the change would stall.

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
  store in memory, the browser's world, the box's serve. The forge's
  part is the composition's that holds the fake forge.
- **Why not the running engine:** the deployment's counters are jig's
  core's alone, and the forge's answers come only after the numbers
  are taken, so a laying in a running engine would need a port into
  the core to take many numbers, a second decision once the forge
  answered, and rows of other domains written past their live state
  until a restart. That was turned down (2026-12-06).
- **The scripted account** stays its own act, `AddKey`, before the
  laying: its key is a secret, kept in the store's secrets and never a
  commit row (`playground.md`, 2). The project, its uses, the adoption
  and the arrival are laid.

## 6. Checking it

- **In `tests/engine`'s world,** on the store in memory: a small seed
  of the kinds of section 2, laid in one commit and opened by the
  restart, read back as laid, and each continuation of
  `../../draft/playground-seed.md`, 5.3, for its pieces, each a
  focused test.
- **Timed:** the laying and the opening, each measured on the host by
  an ignored diagnostic that prints its figures and asserts none.

## 7. Open questions

- **How a running engine opens on the laid rows**
  (`../../draft/playground-seed.md`, 8, its first question): in the box, serve stops its
  engine before the laying and the engine opens again after it; whether
  by the box's restart or in the same process is measured where the
  hosts start the playground by laying.
