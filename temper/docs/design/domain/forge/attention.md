# What reaches a person

## 1. A person's facts

What is true of a person, kept by the engine so that it holds on every
device and across restarts, each a `PersonFact`: `ToBegin { project }`, "Skip"
on that project's "To begin" (`../../draft/to-begin.md`, section 5); and `GoalFrom
{ project, chat, goal, at }`, that the person started goal `goal` from chat `chat`'s
document, at the client's clock's `at` (`../../client/pages/README.md`); and
`Ways { project }`, Keep these with no edits on that project's ways,
which counts To begin's ways step done (`change/written.md`, 7).
`KeepAsking { project, subject, at }` is written no more, since a need
offers no Stop asking (6): its variant and record keep their places on
the wire and in the store, as a variant has no tombstone (skein's
`docs/design/data/codec/README.md`, 3), so that a row stored of it is
restored, read by no one, and erased with its project.
It owes nothing to the forge: the
connector keeps it because `Stored` holds every family of temper's, as it does
`Binding` (`../../protocol/store.md`, section 2).

- **Its rows** are held in memory, each its party and its fact, restored whole
  at the restart step, at most 8 times `bindings` times `judge_projects`; a row
  past that is refused at restart, as each family's is.
- **`Dismiss { what }`** (`../../client/forge/records.md`) is admitted by the
  core, the root naming `what`'s project as its scope: a party with a
  role there, in a project not being deleted: a service with a role
  may dismiss too, having no Home, its rows doing no harm. The core's
  ask names the party, and the root hands the connector the request
  with it. In the decision:
  - a `KeepAsking`: answered refused, nothing written;
  - a row held already: answered dismissed, nothing written;
  - the bound reached, all rows' or the party's own (`DISMISSED`, the document's):
    answered too large, nothing written;
  - otherwise the row saved, the subject `dismissed` marked, answered
    dismissed, the answer held behind the commit.

  The answer is held as a set up's is, in memory, and is unknown after
  a restart; the row says what stands.
- **Its document:** the subject `dismissed` is one number,
  `DISMISSED_SUBJECT`, outside the task numbers as `landings_subject`'s
  are, of the party's own scope. The core's ask for a document names the
  watcher's party, and the connector answers that party's rows in key
  order: each watcher's own. A mark makes every watcher's document
  again, so a fact costs each signed-in client one small document;
  a subject per party would make the root read the sign-in on every
  watch.
- **Erased with its project:** the release of a project being deleted
  (jig's `domain/connectors.md`, section 2) erases its rows in its
  decision, beside its settings, and marks the subject when any went.
  jig erases no party (`../../protocol/store.md`, section 7).

## 2. What changed since a person last looked

What a project's Home says of its landings and of the person's last
look (`../../client/pages/README.md`): two families of temper's, kept by the
connector as `Dismissed` is (1), a third keeping each person's brief
(`PersonBrief`, `status-agent.md`, 1, *Kept per person*), and a document computed at its
read.

- **`ProjectFacts`,** one row a project that has landed anything, or
  that held open findings at a sitting (`status-agent.md`, 1, *When*), held in memory,
  restored whole at the restart step, at most `forge.judge_projects`:
  - `landed`, the count of the changes landed, into every landing
    branch of the project. A merge to a goal's branch counts: a change
    that lands on a goal's branch and the goal's own landing on main
    are two;
  - `last_landed`, the wall time of the latest, the time of its
    change's decision; with `landed` 0, the wall the row was made,
    which the document reads as none;
  - `main` and `last_main`, the same of the pieces of work landed into
    main, Work's unit (`../../client/pages/work.md`, 1): a change logged
    into its repository's landing branch (`adoption.md`, 12) adds one,
    unless the project's landing logs hold an earlier landing there of a
    change of its goal, its row's `goal`; so a goal counts once, a change
    of no goal once. No record of each goal is kept: past the logs' bound
    a goal's late landing there counts again. 0 in a row stored before
    them, so they count from the upgrade;
  - `recent_main`, the walls at which `main` moved in the 26 hours
    before its latest, oldest first, at most 512: a landing that adds
    one to `main` appends its wall, and drops the walls 26 hours or more
    before it and, past 512, the oldest. Home bins these walls into the
    person's current clock hour and the 23 before it
    (`../../client/pages/home.md`, 1, *Landed, last 24 h*). Empty in a
    row stored before it, so the window counts from the upgrade.

  The facts are the project's and read the same for everyone; a brief
  and its run are each person's (`status-agent.md`, 1).

  A landing is counted in the decision that first logs its change in
  the landing log (`../after-landing-storage.md`, section 1), once a change; the
  row is saved and the subject `status` marked there. A project with no
  repository left in `repositories` counts nothing. A project without a
  row is not counted while the table is full. The `Landed` log has its
  own bound (`../../protocol/store.md`, section 7).
- **`Looked`,** one row a party and a project, held in memory, restored
  whole, at most `bindings` times `judge_projects`:
  - `previous` and `latest`, walls: the end of the sitting before this
    one, none on a party's first, and this sitting's last look;
  - `seen`, the `landed` count at `previous`, and `next_seen`, the count
    at `latest`, which `seen` becomes when `previous` next moves. Both
    are kept because a sitting's first look must compare what landed
    with where the person stopped: a `seen` taken at that look would be
    the count that look reads, and say that nothing landed;
  - `seen_main` and `next_seen_main`, the same of `main`; 0 in a row
    stored before them, so a first look after the upgrade counts from it;
  - `read` and `read_main`: when the person last read their brief, by
    choosing Dashboard on the project's Home
    (`../../client/pages/home.md`, 1, *The switch*), and the `main`
    count then; none and 0 in a row stored before them, which reads as
    not read. The page takes its mode from them (*Its document*, below).
  - `brief_deferred`: whether the cooldown alone stopped this sitting's
    brief. Absent in older rows (`status-agent.md`, 1, *An open sitting at upgrade*).
- **`Looked { project, act }`** (`../../client/forge/records-status.md`, 1) is admitted by
  the core as `Dismiss` is, the root naming the project as its scope.
  `act` is `look`, the page's look; `read`, Dashboard chosen; or
  `refresh`, Brief's Refresh pressed. In the decision, with `now` the
  wall and `landed` the row's count, 0 with no row, a look first, for
  every act:
  - no row, the bound reached: answered too large, nothing written;
  - no row: `previous` none, `latest` now, `seen` and `next_seen`
    `landed`, `read` none;
  - `latest` under 30 minutes old, or ahead of `now`: `latest` now,
    `next_seen` `landed`, so a sitting keeps one "last looked";
  - otherwise a new sitting: `previous` the old `latest`, `seen` the old
    `next_seen`, `latest` now, `next_seen` `landed`.

  `seen_main` and `next_seen_main` take `main` where those take `landed`.
  Then, by its act:
  - `read`: `read` now and `read_main` `main`;
  - `refresh`, with `read` some: a new sitting now, counted from the
    read, `previous` the row's `read` and `seen_main` its `read_main`,
    whatever the look did to them; `seen` stays, since no page counts
    from it. A run is then asked as a new sitting asks one, its brief's
    hour waived (`status-agent.md`, 1, *When*). With `read` none it is a look alone, as no
    page offers Refresh before a read.

  Each saves the row, marks the subject `status` and answers looked, the
  answer held behind the commit as `Dismiss`'s is and unknown after a
  restart. The 30 minutes are the limit `forge.sitting_ms`, `SITTING` in each
  profile. A story reaches a second sitting on its world's clock, never by
  waiting (`../../testing/process-tier.md`).
- **Its document:** the subject `status`, `status_subject(project)`, one
  number a project, outside the task numbers as `changes_subject`'s are,
  of the project's scope. The core's ask for a document names the
  watcher's party, as for the subject `dismissed` (1), and the
  connector computes it at that read:
  - `landed` and `last_landed`, the row's; 0 and none with no row, and
    `last_landed` none where `landed` is 0; `main` and `last_main`
    likewise;
  - `brief`, the watcher's own, their `PersonBrief`'s (`status-agent.md`, 1); none with no
    row. No watcher reads another's brief;
  - `unpaid`, whether the watcher's last run found nothing to pay for
    it, their `PersonBrief`'s `unpaid` being some (`status-agent.md`, 1, *When nothing
    pays*); false with no row;
  - `previous`, `seen` and `seen_main`, the party's `Looked`; none,
    `landed` and `main` with no row, so nothing reads as new. They say
    the sitting as of the read: where the row's `latest` is `SITTING` or
    more before the read, they are what a look then would make them, its
    `latest`, `next_seen` and `next_seen_main`. So a page's first
    delivery says the sitting its entry's look starts, whether the look
    or the read commits first;
  - `read` and `read_main`, the party's `Looked`'s; none and 0 with no
    row;
  - `writing`, whether a run of the watcher's is in flight: their
    `PersonBrief.running` some and under an hour old at the read (`status-agent.md`, 1,
    *In flight*); false with no row;
  - `writing_since`, the wall at which that run began, its `running`'s
    `since`, the wall of the decision that asked it, where `writing`
    holds; none where it doesn't, and with no row;
  - `brief_deferred`, whether a brief is deferred for this sitting (`status-agent.md`, 1).
    The read projects this too for the sitting an entry's look would
    start, but never asks a run; a deferred brief waits for a look, even
    after the hour;
  - `recent_main`, the row's, the walls 26 hours or more before the read
    left out; empty with no row;
  - `queued`, the project's changes the subject `changes` counts
    (`../../client/forge/records.md`): each in temper's queue, ready or owning
    its turn, and each in the forge's own merge queue (`queues.md`, 1);
  - `red`, whether the forge's red record holds for the home
    repository's landing branch, as that document's `red` for that
    branch: a live repair of the branch (`queues.md`), or a landing a tier
    still holds red (`../after-landing.md`, 5.3). False with no home;
  - `branch`, the home repository's landing branch, its record's
    `landing` (`adoption.md`, 12); empty with no home;
  - `status_agent`, the project's status agent switch as the forge holds
    it at the read (`status-agent.md`, 2), false with no value. While it
    is false, `writing` and `brief_deferred` are false whatever the rows
    hold.

  It is marked wherever the subject `changes` is (a queue, a branch's
  red, a merge), and at a look of any act, a run asked, a brief, a
  run found unpaid and a save, removal or reset of the project's status
  agent switch. A look makes the document
  again for every watcher of the project's, each its own party's; a
  subject per party would make the root read the sign-in on every
  watch (1).
- **Erased with its project,** `ProjectFacts`, `Looked` and
  `PersonBrief` alike, in the same decision as its dismissals (1), the
  subject marked when any went. jig erases no party, so a `Looked` or
  `PersonBrief` row stays until its project goes, as `Dismissed` does
  (`../../protocol/store.md`, section 7).

## 3. The status agent

Moved to [`status-agent.md`](status-agent.md), section 1.

## 4. The dial

A person's position on one project, one of three: `hands-on`, `as-set`
and `hands-off` (`../../draft/autonomy-dial.md`, 4). It shifts the
project's classes one step for that person alone, in the judgement
(6): `hands-on` asks what the classes decide, `hands-off` decides what
they ask (the class `Ask`), and `as-set` leaves them as they are. It
never moves `MustAsk` or the fixed kinds' `Wait`. It is the person's
own, no setting of the project: the classes are the project's, the dial
each person's. It owes nothing to the forge: the connector keeps it as
it keeps a dismissal (1). No engine answers for an agent: the dial only
changes what `decided` says. It has no end and no spell: it stands
until its person moves it.

- **Its row,** `Dial { party, project }`, at most one a party a project,
  holding `position`; held in memory, restored whole at the restart
  step, at most `bindings` times `judge_projects`; a row past that is
  refused at restart, as each family's is. A project with no row is
  `as-set`.
- **`SetDial { project, position }`** (`../../client/forge/records.md`)
  is admitted by the core as `Dismiss` is: the project its scope, a
  party with a role there, in a project not being deleted. In the
  decision:
  - the row already at `position`, or no row and `as-set`: answered,
    nothing written;
  - a row to make with the bound reached: answered too large, nothing
    written;
  - otherwise the row saved at `position`, `as-set` included, the
    subject `dial` marked, answered, the answer held behind the commit,
    held as a set up's is, in memory, and unknown after a restart; the
    row says what stands.
- **Its document:** the subject `dial`, one number, `DIAL_SUBJECT`,
  `1 << 60`, outside the task numbers, of the party's own scope. The
  connector answers the watcher's party's rows in key order, as 1's.
- **Erased with its project,** as 1's, marking the subject when any
  went. jig erases no party (`../../protocol/store.md`, section 7).
- **From Away's rows:** the store's upgrade makes each row of the Away
  switch the dial replaced a dial's (`../../protocol/store-versions.md`,
  1, *The job `away-dial`*): `hands-off` where it was on with no end of
  its own, `as-set` otherwise.
- **Why a position and not a switch:** whether the person is there
  doesn't matter, only what they want to reach them
  (`../../draft/autonomy-dial.md`, 1). A position set once and left
  needs no clock, no spell and no end, so nothing reads the wall to
  judge it and the client works nothing out.

## 5. Decided for you

What an agent decided for a person, and why each question that asked
reached them, kept so that Needs you and Home say so
(`../../client/pages/README.md`) and the person can overturn a decision. The
agent decides: the host tool `decided` (`../agent/tools.md`) asks the
connector whether it may, and its answer is live, so a running task needs
no brief or wake (`../../draft/what-reaches-you.md`, sections 4 and 6).

- **The caller's person,** which the root finds and hands over: the
  person the question would have reached. Of a task whose requester is a
  person, a goal, a chat or any task a person made, that person; of a
  task whose requester is a task, the person of the chat serving it
  (jig's `served_chat`) where that chat's requester is a person, or the
  milestone's requester where that task is a milestone and its
  requester a person (`../milestones.md`, section 5). A
  standing role's requester is its person, so it is that person
  (`../agent/standing.md`, section 3). Of a task whose requester is a
  change, its producer, a repair or a resolution, the change's requester
  where that is a person, or that chat's person where it is a chat
  holding a copy (`../copies/following.md`, 5), and the change is work
  of a way of the project's own `ways.toml`, its recipes' revision a
  repository revision, never the stock's 0 (`../ways/README.md`, 4 and
  8): a change that person, or their chat's offer, started under one of
  the file's ways has its builder's decisions judged for them by that
  way's classes (the requester, 2026-11-29); a gate's review keeps none.
  A route of its own, before the served chat's; a change of
  no way or of a stock way, and a change another task or a role
  requested, find none by it, so a project without `ways.toml` asks as
  before. Any other caller is answered ask by the root, with nothing
  asked of the connector: its questions go to its requester, a task,
  which asks in turn. The root hands over too whether the caller's words
  hold a line `Asks: always`, as `always`.
- **The judgement,** in the call's decision: 6's `judge` of the
  table that judges the call (below), the call's `kind`, `paths`
  and `under`, the party's dial for the task's project (4), `as-set`
  with no row, and `always`. A `took` past the options is
  answered ask, whatever the judgement, with no reach and no row.
- **The table that judges a call,** read one way for the call and for
  the brief's list (below), by one function both use: of a task that is
  work of a way, its work's classes, its recipes' classes text
  (`WORK_CLASSES`, `../ways/README.md`, 6 and 8), its items first and
  the project's set items after them, with the project's sets, so that
  no work item's number moves; a work table written empty is that
  table, and takes no fallback; a work text missing or unreadable, or a
  task of no way, the project's classes (6). A chat's call with
  `answers` reads its asker's (`../copies/following.md`, 4). Only the
  call says a work text unreadable, as now.
- **The items a run may name,** a brief section titled "What may be
  decided for your person" (`../root-translation.md`, 2.2), so that an
  agent finds the numbers `under` takes in its brief, not in `.temper/`
  (`../../draft/archive/decided-items.md`, 2):
  - *who has it:* a run `decided` is declared to, by the predicate that
    declares the tool (`../agent/tools.md`, 7), one for both: a goal's
    agent's and a standing role's where its charter and its authority
    hold the control family, and a stock copy chat's, by control or by
    message; no coder's, reviewer's, asking or status agent's.
  - *its lines:* one for each item with words of the table that judges
    the run's calls, in the table's order, each `- N, KIND: WORDS;
    CLASS.`: `N` the item's place in its table's items, from 1, counted
    before the items without words are left out, as `under` takes it;
    `KIND` its kind as `decided` names it; `WORDS` its words; `CLASS`
    the item's own class in the Settings page's words
    (`../../client/pages/settings-workflow.md`, 1): `Decide` "decided",
    `Ask` "asks", `MustAsk` "asks whatever the dial". Path sets are not
    listed: their items have no words. The class is the item's own; a
    call's `paths`, `Asks: always` and the dial can still make it ask
    (6, *The judgement*).
  - *a copy chat's groups:* its calls are judged by each question's
    asker's table, so its lines come in groups, one for each table among
    the questions open in its inbox that its `answers` would take as the
    brief is gathered (`../copies/following.md`, 4), questions with the
    same table sharing one. A group opens with `For question N:`, or
    `For questions N, M:` for several, numbers as `answers` takes them,
    in ascending order; groups stand in the order of their first
    question. A group with no line is left out. A chat with no such
    question has no list.
  - *its words:* under its title, this first line, then the lines or
    groups; for the stock table:

    ```
    Give `decided` the number of the item your choice falls under as its `under`; a choice under none takes its kind's own class. Paths, your words and your person's dial can still make a call ask.
    - 8, findings: routine repairs after landing; decided.
    - 9, implementation: a product choice: what a person sees, reads or can do; asks whatever the dial.
    - 10, departure: a departure that changes what a person sees, reads or can do; asks whatever the dial.
    ```

    about 300 bytes for the stock's three. A table holds at most 20
    items, each of at most 120 bytes of words (6).
  - *a snapshot:* read as the brief is planned, from the task's context
    as the root reads it for the start section and from the forge's
    project classes; no checkout is read and no way resolved anew. A
    call later in the run is judged by the table as it stands then, so a
    number changed meanwhile means what that table says. A question
    reaching a chat while it runs is listed at its next brief.
  - *optional:* left out where nothing is listed, and where the brief's
    slots or room leave it no place, taking none from a required
    section. Cut, it keeps whole lines and ends with the forge's cut
    marker saying how much was cut (`[N bytes cut]`), never inside a
    line or a character; a cut with no room for its first line and one
    item's leaves it out. It never fails a brief.
- **Its answer is kept as the call's,** `CallPayload::Decided { took,
  reach }`: the taken option's words, or none for ask, and the reach. A
  call answered replays that answer whatever the dial or the classes
  say by then, and writes nothing again: calls are named and decided once
  (`../agent/tools.md`), as `change`'s are.
- **Its row:** every call the connector judges with its `took` among the
  options writes one, decided or asked, so that a question that follows says why it came (6;
  `../../client/pages/README.md`). `Decided { project, number }`: `party`, the
  person's; `task`, the caller; `at`, the decision's wall; `question`, at
  most 400 bytes; `options`, 2 to 6, each at most 120 bytes, and none for
  an asked row; `took`, an index into them, none for an asked row; `why`,
  at most 400 bytes, empty for an asked row; `reach`, the judgement's;
  `overturned`; `goal` (`../red-repairs.md`, 4.5). `number` is one above
  the project's highest, 1 with none.
- **Kept 7 days, bounded by a limit:** a decision that writes a
  project's row first erases that project's rows older than 7 days
  (`DECIDED_KEPT_NS`). A project holds at most `forge.decided_per_project`
  rows (`../../protocol/configuration/limits.md`), 1,024: at the bound,
  the project's oldest row past its day (24 hours, `DECIDED_DAY_NS`) is
  erased in the same decision; with none past its day, no row is
  written and the call is answered ask, its reach as judged, since a row
  still inside its day is never erased for room. So the family is
  bounded by `decided_per_project` times `judge_projects`, and a row past
  that is refused at restart.
- **Its document:** the subject `decided`, per project,
  `(1 << 62) | (1 << 35) | project`, beside `status_subject` (2), of
  the project's scope. It answers the asking party's rows alone, as 2's
  is the asking party's own: what was decided for one person is not
  another's to see or overturn. `rows`, the decided ones, each with its
  taken option's words in place of the options and the index; `asked`,
  the asked ones, each its number, task, `at` and reach; each list the
  newest `DECISIONS_SHOWN`, 128, in number order, and `cut` where either
  left a row out.
- **`Overturn { project, number }`** (`../../client/forge/records.md`) is
  admitted as `SetDial` is. In the decision: no such row, another
  party's, or an asked row: refused, unknown; `overturned` already:
  refused, overturned; otherwise `overturned` set, the row saved, the
  subject `decided` marked, answered. It sends no word to the task: the
  client does, once answered, by its existing message, so that a refused
  message leaves the row as it stands; a chat's row's words go to the
  chat while it lives (`../copies/following.md`, 4).
- **Erased with its project,** as 1's, marking its subject.
- **A chat's `answers`:** `../copies/following.md`, 4 and 5.
- **Nothing answers for anyone.** A question that skips the tool waits as
  ever, and held tasks and proposals always wait, whatever the dial. A
  change's question passed up (`change/questions.md`, 1) reaches its maker, which calls
  `decided` before it would ask its person, as any caller does.

## 6. What reaches a person

What an agent may decide for a person, and what reaches them, is
written in the project's `.temper/` alone, reviewed as code: each kind's
class and the path sets' classes (`../../draft/autonomy-dial.md`, 2 and
3). No setting holds it: kind 8 is retired
(`../../protocol/configuration/settings-kinds.md`, 1). It is judged by
one pure function that the forge's `decided` (5) calls: the crate
`temper-protocol-reaches`, a step crate on `skein-lib` and the client
wire's records alone (`../../draft/what-reaches-you.md`, sections 2 to 4).

- **The project's classes,** its table, are `.temper/ways.toml`'s at its home's last
  good revision (`temper-dir.md`, 3), read at each judgement as the floor
  is (`../ways/values.md`, 1; `../../protocol/ways-toml.md`, 1):
  - *its items:* `[defaults.reaches]`'s, else the stock table's;
  - *its sets:* each of `[[defaults.sets]]` that writes `reaches`,
    numbered by its place among them all, from 1, with its name and
    patterns, and one item of its class without words. A set without
    `reaches` serves the rules by path alone and is no subject.
  - *with no file:* a project with no home, or whose home's revision
    holds no `ways.toml`, has the stock table;
  - *unread:* a project whose home has no good revision read, or whose
    last good `ways.toml` no longer reads, has the empty table, so every
    movable kind asks whatever the dial: nothing is decided by a table
    the forge can't read.

  The same table is the `ways` document's `classes`
  (`../../client/forge/records.md`), which How work runs draws
  (`../../client/pages/settings-workflow.md`, 1).
- **A way's work has classes of its own,** resolved at its start, which
  stand in for the project's items for every decision in that work; the
  project's sets, the fixed waits and Always ask still apply
  (`../ways/README.md`, 8).
- **The kinds,** `Kind`, named in the asker's call as the draft's table
  names them: `wording`, `retry`, `implementation`, `tests`, `dependency`,
  `departure` and `findings`, which a project's classes may move; `money`,
  `irreversible`, `rules` and `other`, *fixed*, which always wait.
  `Kind::ALL`, the kit's order, is the draft's table's with `findings`
  last, after `other`, as everywhere a kind is listed in order (the
  wire's and the store's `ReachKind`, `decided`'s enumeration), and a
  page that lists the movable kinds lists them in it, `findings` after
  `departure`. The draft's `paths` is no call's kind: a
  call names its own kind and the paths it would touch, and each path
  set those touch is an item of its own beside the kind.
  - *`findings`,* starting work on findings
    (`../../draft/home-for-a-person.md`, 5): what becomes of findings
    the asker holds, a goal started for them, the backlog or a hand-off,
    as the triager's question over a group asks it (`../areas.md`, 6,
    *Its groups*). On the wire and in the store it is `ReachKind`'s last
    variant, `findings`, appended so that every earlier value keeps its
    encoding (`../../protocol/configuration/settings-kinds.md`, 1): the
    client wire's layout changes, its version frozen
    (`../../protocol/wires.md`, 9), and `temper-store`, a registered
    family, takes the variant in place, its version unmoved and no
    patch written (jig's `protocol/store/layouts.md`).
- **The classes,** `Class`, strictest last: `Decide`, agents decide, then
  tell you, and a `hands-on` dial asks you (4); `Ask`, asks you, and a
  `hands-off` dial decides; `MustAsk`, asks you, whatever the dial;
  `Wait`, always waits for you, the fixed kinds' alone. On the wire and
  in the store, `ReachClass`'s `must_ask`, its former name `ask_away` in
  `was`; in `.temper/`, `"must-ask"` (`../../protocol/way-file.md`, 5).
- **The dial,** `Dial`: `HandsOn`, `AsSet`, the default, and `HandsOff`,
  4's positions. On the wire and in the store it is `ReachDial`,
  `hands_on`, `as_set` and `hands_off` in that order; in `temper ctl`
  and the pages' words, `hands-on`, `as-set` and `hands-off`.
- **The table,** `Classes { items, sets }`:
  - `items`, at most 20, each `Item { subject, words, class }`: `subject`
    a movable kind or a path set's number (`Subject::Kind`,
    `Subject::Set`); `words` empty for the subject's own item, or at most
    120 bytes of a rule in words that narrows it ("fixes that keep the
    wire format"), for agents to follow and no code to check, so that a
    decision taken under them is listed as any other; `class` one of the
    first three; `act`, `../red-repairs.md`, 4.5. An item is numbered by its place, from 1. A subject has
    at most one item without words; a subject with none is `MustAsk`.
  - `sets`, at most 6, each `PathSet { number, name, patterns }`:
    `number` 1 to 6, unique in the table; `name`, 1 to 40 bytes, in the
    project's classes the set's name in `.temper/`; `patterns`, 1 to 6,
    each 1 to 80 bytes, over the paths of any repository of the project.
  - `Classes::check` refuses, naming the first fault by item or set: more
    items or sets than the bounds; an item of a fixed kind, of `Wait`, of
    words past 120 bytes, naming a set the table lacks, or a second item
    without words of its subject; a set numbered twice or outside 1 to 6,
    a name or a pattern empty or past its bound, no pattern or more than
    6, a pattern not well formed (below).
- **A pattern** is segments joined by `/`, matched against a path's own:
  a segment `**` matches no segment or any run of them; `*` inside a
  segment matches any run of bytes but `/`; every other byte matches
  itself. Well formed: no empty segment, no leading or trailing `/`, and
  `**` only as a whole segment. So `include/vsr.h`, `src/protocol.*` and
  `docs/protocol/**`. A call's path is relative to its repository's root,
  1 to 256 bytes, with no leading `/`; a call names at most 16.
- **The stock table,** `Classes::stock()`: `wording`, `retry` and
  `tests` at `Decide`, then `implementation`, `dependency`, `departure`
  and `findings` at `Ask`, in that order. Its eighth item is `findings`
  with the words "routine repairs after landing" at `Decide`, marked
  `repair` (`../red-repairs.md`, 4.1 and 9). Its ninth is
  `implementation` with the words "a product choice: what a person sees,
  reads or can do", and its tenth `departure` with "a departure that
  changes what a person sees, reads or can do", both at `MustAsk`, so
  that a hands-off dial still asks a person what they would see or do
  (the user, 2026-12-14). It has no path sets. A
  project whose `ways.toml` writes no `[defaults.reaches]` takes its
  items; in a table written, a movable kind with no item asks whatever
  the dial (`../../protocol/way-file.md`, 5).
- **The judgement,** `judge(classes, ask) -> Reach`, of an
  `Ask { kind, paths, under, dial, always }`: the call's kind, its
  paths, `under` the number of an item with words it says its choice
  falls under (0 for none), the person's dial for the project (4), and
  whether the asker's words hold `Asks: always`:
  - *its subjects:* the kind, and each set one of whose patterns matches
    one of the paths;
  - *each subject's class:* a fixed kind's `Wait`; otherwise its own
    item's, or `MustAsk` with none, but where `under` names an item with
    words of that subject, which gives its class instead. An `under`
    naming anything else is not used;
  - *`Asks: always`* lifts every class below `MustAsk` to `MustAsk`, as
    the goal's own choice (`../../client/pages/goal.md`, 3);
  - *the strictest class wins;* its reason the kind where the kind's
    class is the strictest, otherwise the lowest-numbered set at it, or
    `Always` where only the lift made it;
  - *the dial shifts it* (4): under `HandsOn` a `Decide` asks, under
    `HandsOff` an `Ask` is decided, and nothing else moves, so `MustAsk`,
    `Wait` and the lift of `Asks: always` hold at every position;
  - *decided* where that class is `Decide` and the dial is not
    `HandsOn`, or `Ask` and the dial is `HandsOff`; otherwise ask.

  Its answer, `Reach { kind, class, reason, under, sets, matched, dial,
  words }`: `class` the strictest class, before the dial; `reason` `Reason::Kind`, `Reason::Set { number, name }` or
  `Reason::Always`, a set's `name` its name in the table, so that a
  reach names its set whatever `.temper/` says later, and none where a
  record holds no name; `under` the item used, 0 for none; `sets` the
  touched sets, bit `number − 1` each; `matched` the reason set's
  patterns a path matched, bit `i` for its pattern `i`, 0 for any other
  reason; `dial` the position judged; `words` the used item's words as
  the table held them, for the same reason as a set's name, none where
  `under` is 0 or a record holds none. `Reach::decided` says which;
  `Reach::moved` says whether the dial moved the class, a `Decide`
  under `HandsOn` or an `Ask` under `HandsOff`, so that a page says
  "decided because your dial is hands-off" or "asks you because your
  dial is hands-on" from the reach alone. On
  the wire and in the store a reach is the record `Reach`, its reason's
  set a `ReachSet { number, name }`, `name` at most 32 bytes and empty
  for none, `words` at most 120 bytes, `= ""` for none, and `dial` last,
  a `ReachDial`, `= as_set`, Away's `away` dropped: a reach kept from
  before reads `as_set`, so a row Away decided reads by its class
  alone; and a table `ProjectClasses`
  (`../../protocol/configuration/settings-kinds.md`, 1). Pages that say
  a reach's set or item say what the reach carries, and read no table.
- **No narrowing from a need:** a class changes only by a change to
  `.temper/`, reviewed as code (`../../draft/autonomy-dial.md`, 6). A
  need offers no Stop asking and no Keep asking, and no person fact
  records one (1).

## 7. Being told

Moved to [`being-told.md`](being-told.md).

## 8. Open questions

- **"The brief on Home" in Settings** (`status-agent.md`, 1): the status agent always runs
  for now; the switch is another plan's. Default: it runs.

- **A status run's kept row** (`status-agent.md`, 1): a task made for the deployment is
  never forgotten, as jig forgets a result only for a person's request. At
  most one a person a sitting and an hour, each small. Default: kept, until jig
  forgets a deployment's reads.

- **The cost of a brief each** (`status-agent.md`, 1; `../../draft/brief-per-person.md`, 6):
  one run a person a sitting, at most hourly, against one a project.
  Default: accepted, since a run is at most 4 turns and a person who
  doesn't look starts none.

- **A person with no account** on a deployment whose key names them or
  the project (`../../draft/brief-per-person.md`, 6). Default: that key
  pays, by jig's `domain/accounts-uses.md`, 1.3's order.

- **What lands on a goal's branch and then on main** (`attention.md`, 2) counts twice,
  each a change landed. Default: so, said here and in the design of Home.

- **The classes per person** (`attention.md`, 6; `../../draft/what-reaches-you.md`,
  section 11): a team may want one person asked about a path set and
  another not. Default: the classes are the project's and the dial each
  person's, approvals naming roles as they do.

- **Away's upgrade job** (`attention.md`, 4; `../../protocol/store-versions.md`, 1):
  `away-dial` and its converter stay until dev.fabrig.ai has run a
  build that declares it, then go (`CODING.md`, 1). Default: so.

- **What code decides, listed** (`attention.md`, 5): a known flake's rerun
  (`../findings.md`, section 5) asks no one and writes no row. Whether
  Decided for you lists it. Default: not listed.
