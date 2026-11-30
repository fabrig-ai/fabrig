# What reaches a person

## 1. A person's facts

What is true of a person, kept by the engine so that it holds on every
device and across restarts, each a `PersonFact`: `ToBegin { project }`, "Skip"
on that project's "To begin" (`../../draft/to-begin.md`, section 5); and `GoalFrom
{ project, chat, goal, at }`, that the person started goal `goal` from chat `chat`'s
document, at the client's clock's `at` (`../../client/pages/README.md`); and `KeepAsking
{ project, subject, at }`, that the person pressed Keep asking on a need's reason
for the item of `subject` (6) at the client's clock's `at`, so that its Stop
asking is not offered for 7 days (`../../draft/what-reaches-you.md`, section 5). It owes nothing to the forge: the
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
  - a `KeepAsking` where the party holds one of that project and subject
    with another `at`: that row erased and the new one saved, the subject
    `dismissed` marked, answered dismissed;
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
(`PersonBrief`, 3, *Kept per person*), and a document computed at its
read.

- **`ProjectFacts`,** one row a project that has landed anything, or
  that held open findings at a sitting (3, *When*), held in memory,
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
    them, so they count from the upgrade.

  The facts are the project's and read the same for everyone; a brief
  and its run are each person's (3).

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
    stored before them, so a first look after the upgrade counts from it.
- **`Looked { project }`** (`../../client/forge/records.md`) is admitted by
  the core as `Dismiss` is, the root naming the project as its scope.
  In the decision, with `now` the wall and `landed` the row's count, 0
  with no row:
  - no row, the bound reached: answered too large, nothing written;
  - no row: `previous` none, `latest` now, `seen` and `next_seen`
    `landed`;
  - `latest` under 30 minutes old, or ahead of `now`: `latest` now,
    `next_seen` `landed`, so a sitting keeps one "last looked";
  - otherwise a new sitting: `previous` the old `latest`, `seen` the old
    `next_seen`, `latest` now, `next_seen` `landed`.

  `seen_main` and `next_seen_main` take `main` where those take `landed`.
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
  - `brief`, the watcher's own, their `PersonBrief`'s (3); none with no
    row. No watcher reads another's brief;
  - `unpaid`, whether the watcher's last run found nothing to pay for
    it, their `PersonBrief`'s `unpaid` being some (3, *When nothing
    pays*); false with no row;
  - `previous`, `seen` and `seen_main`, the party's `Looked`; none,
    `landed` and `main` with no row, so nothing reads as new;
  - `queued`, the project's changes the subject `changes` counts
    (`../../client/forge/records.md`): each in temper's queue, ready or owning
    its turn, and each in the forge's own merge queue (`queues.md`, 1);
  - `red`, whether the forge's red record holds for the home
    repository's landing branch, as that document's `red` for that
    branch: a live repair of the branch (`queues.md`), or a landing a tier
    still holds red (`../after-landing.md`, 5.3). False with no home;
  - `branch`, the home repository's landing branch, its record's
    `landing` (`adoption.md`, 12); empty with no home.

  It is marked wherever the subject `changes` is (a queue, a branch's
  red, a merge), and at a look, a brief and a run found unpaid. A look makes the document
  again for every watcher of the project's, each its own party's; a
  subject per party would make the root read the sign-in on every
  watch (1).
- **Erased with its project,** `ProjectFacts`, `Looked` and
  `PersonBrief` alike, in the same decision as its dismissals (1), the
  subject marked when any went. jig erases no party, so a `Looked` or
  `PersonBrief` row stays until its project goes, as `Dismissed` does
  (`../../protocol/store.md`, section 7).

## 3. The status agent

The few lines at the top of a project's Home, written by an agent from
what the engine keeps, for one person: at most once a sitting of theirs
and only with something new to say to them
(`../../draft/brief-per-person.md`, 2). Its charter is the stock's 9
(`../../protocol/configuration/stock.md`).

- **When:** in the decision of a party's `Looked` that moves `previous`
  (2), read for that party: something new since their brief, `main`
  above their brief's `main`, or the open findings' mark other than
  their brief's (*The open findings*, below), none with no brief; and
  their brief over an hour old or none, and no run of theirs in flight.
  A party's first look moves no `previous` and starts none. There are no
  timers: nobody looking, or nothing landed and no finding changed,
  spends nothing, and a person who doesn't look starts none.
- **A project that has landed nothing** has no `ProjectFacts` row (2).
  Where it holds open findings at such a decision, that decision makes
  its row, `landed` 0, `last_landed` the wall, saved and the subject
  `status` marked, as a landing makes one, and the party's run then
  starts by the same rule. Past `judge_projects` no row is made and no
  run starts.
- **Kept per person:** `PersonBrief`, one row a party and a project,
  beside `Looked` (2), held in memory, restored whole at the restart
  step, at most `bindings` times `judge_projects`, as `Looked`:
  `{ party, project, brief, running, unpaid }`:
  - `brief`, none or what the status agent last wrote for that party:
    `sentence`, `lede`, `at`, `landed` and `main`, the counts it covers
    (`main` 0 in one written before it), and `findings`, the mark of the
    open findings it read;
  - `running`, the run in flight (*In flight*);
  - `unpaid`, none or the wall at which the party's last run found
    nothing to pay for it (*When nothing pays*).

  The row is made in the decision that first asks a run of the party's
  in the project; past its bound none is made and no run starts. It is
  saved, and the subject `status` marked, wherever one of its fields
  changes as the items below say.
- **In flight:** `PersonBrief.running`, none or `{ task, landed, main,
  since, findings }`, saved in that decision, `findings` the mark its words were
  made with, `task` none until the root has made it, so a restart keeps
  it. A run in flight over an hour counts as none, so one that is held or
  waits on an account never stops the next, and its late result is
  dropped, as `running` no longer names it.
- **Made** as a tier run's task is (`../after-landing-runs.md`, section 2):
  `Request::StatusRun { project, party, since, words, findings, signers
  }`; the root makes a procedure task, code `STATUS_CODE`, funded from
  the party's pool in the project, on `Core::pool_seed(project, party)`
  (jig's `domain/authority.md`, 6.2), and answers `Event::StatusTask {
  project, party, task }`, or `Event::StatusRefused { project, party }`
  with no seed or a refused admission. A run's task is found by
  `Domain::status_owner(task)`, the party and project whose `running`
  names it.
- **What funds it:** the party's pool in the project (jig's
  `domain/authority-budgets.md`, section 1), within that pool's room, the
  project's ceiling and the rules' run cap, which a run returns what it
  leaves of. Its payer is the person, so an account is chosen as for any
  of their runs (jig's `domain/accounts-uses.md`, 1.3): their own, a plan
  included, then those whose uses name them or the project, then the
  deployment's. The project's period funds no brief; a key whose uses
  name the project still pays each person's, as it pays for any work
  inside it (4.2).
- **When nothing pays** (`../../draft/brief-per-person.md`, 3): a run is
  unpaid where the root finds no seed for it, the pool having no room
  (or the run cap or the ceiling leaving nothing), or its admission
  refused; or where its agent's run waits with no account to name. The
  root reads the agent's run choice (jig's `Core::run_choice`) in the
  decision that makes the agent, once it is made; where it is
  `RunWait::Account` naming no account, no account serves the person
  for charter 9's models, and the root ends the procedure at once, its
  agent cancelled and its reservation given back to the pool, and
  answers `Event::StatusRefused { project, party }` for the party and
  project `status_owner` gives. A run that waits on an account that
  serves the person but isn't usable now (limited, or its source on no
  host with room) waits as any run of theirs, and is not unpaid. At
  `StatusRefused` the forge clears the party's `running`, sets `unpaid`
  to the wall, saves the row and marks the subject `status`. `unpaid`
  goes back to none at the party's next result heard (*Heard*). A
  person whose run is unpaid keeps no task waiting: their next sitting
  asks again, by *When*, since nothing their run would have covered has
  been covered.
- **Its run:** the procedure's first step delegates to charter 9 with the
  task's words, unlisted, no person asked (`asks` false), its authority
  narrowed to no tools, grants, notes or delegation, and no workspace: a run of this charter selects no repository. A
  project whose policy's delegation doesn't name charter 9 has its
  delegate refused, which is a refused run. It is kept as a tier run's task
  is: jig forgets a result only for a person's request.
- **Its instructions,** the stock's `status.txt`, whole, these words:

  > You write the few lines at the top of a project's home page, for a person, from the facts in your task. The page already says how many pieces of work landed and how many things need the person: say no count it says. Write one sentence of at most 25 words on what moved for the person since their last brief: what landed or, where nothing landed, what changed among the open findings. Then a blank line and at most two plain sentences, 70 words in all, on what stands out: what finished, what is stuck and why, what the open findings are about. Name at most three landings, each by what it did for the project, never by its title. Name findings by what they are about, grouped, as: "Most of the open findings are about tests: four fail only beside other tests, and three CI runs failed with no fault in the change they checked." Name a goal by its milestone where it has one and by what it does, and say when a milestone completed and its last goal landed. Write no codes (K3), kinds' codes (qa, flake), UTC times, wire or protocol versions or words of how goals run (delegates, cut, wave, spec). Say a person is waited on only where a line counts questions open to a person, never from a Now alone. Say only what the facts say. No greetings, no lists, no advice.

  The file is those bytes alone, with no newline at its end. Its word
  bounds keep the brief inside *Heard*'s 200- and 600-byte fits, so no
  fit cuts it mid-word, and its plain words are a person's, as titles
  and goals' headlines are (`../agent/charter.md`, 4, *Words a person
  reads first*).
- **Its words,** made by the forge, and the root adding the goals and
  the standing roles, which are core's: the span since the party's last
  brief, the `main` count since it, the titles of the changes the
  landing log holds into a landing branch since that brief (at most 20),
  never into another, the project's live goals each with
  its delegates done and total, as "Make the widget fix: 1 of 3 parts
  done", and, where any of its live direct delegates is a person task,
  how many, as "Make the widget fix: 1 of 3 parts done, 2 questions
  open to a person" ("1 question"), a goal in a milestone named by its
  milestone first, the project's live milestones and those ended since that
  brief (`../milestones.md`, section 9), the failing tests each tier of
  the project's repositories holds, the project's open findings, and
  each live standing role's Now. They say only what the engine keeps.
  `since`, in `Request::StatusRun`, is the party's brief's `at`, as the
  project's was; everything else in them is the project's, the same
  words for every person over the same span. They name a person only as
  the items below do, the reader among them, by the member name the
  project's people give them (*Who signed*).
- **The open findings** (`../findings.md`, 2): the project's findings
  in state `new` or `backlog`, as the forge holds them. Their part of
  the words, made by the forge in the same decision as the rest of its
  words:

  ```
  Open findings: 11
  - qa: 1 high, 2 medium
  - flake: 4 low
  - red: 1 high, 3 low
  High ones, newest first:
  - Refund rounding drops a cent on split payments (qa)
  - The compaction test fails on CI's runner alone (red)
  ```

  The first line counts them; then a line for each kind with any open,
  in the order `qa`, `flake`, `red`, `review`, `feedback`, the kind's
  label word (`../findings.md`, 2), each severity with any in the order
  high, medium, low, joined by ", "; then, where any is high, "High
  ones, newest first:" and the high ones' titles, the highest number
  first, at most 20, each followed by its kind in parentheses, and "-
  and K more" past the 20. With none open, the part is the one line
  "Open findings: none". Each line ends in a newline. The part names no
  finding's number, area or holder: the agent names findings by what
  they are about.
- **Their mark:** none where no finding is open, else the SHA-256 of the
  part's bytes (skein's `sha256::digest`). A brief keeps the mark its
  run was made with, so a run starts when what the words would say of
  the findings differs from what the last brief read: a finding filed,
  one leaving `new` and `backlog`, or one's severity changed; a move between
  `new` and `backlog` changes nothing it says, and starts none. A brief
  written before briefs kept a mark keeps none, so a project with open
  findings has its next sitting's run read them.
- **Their place:** `Request::StatusRun` carries the part as `findings`,
  beside `words` and `signers`; the root sets it after the goals and
  "People who signed:", and before "Standing roles:". The words are
  fitted to the spec's bound as before, from their end: the roles' part
  first, then the findings' part from its end.
- **The roles' Nows** (`../agent/standing.md`, section 8): after the
  goals, a line "Standing roles:", then for each of the project's live
  standing roles, label 3, by number, at most 8, a line "Role N:", or
  "Role N, 15 questions open to a person:" where any of its live direct
  delegates is a person task (a role asks its person so,
  `../agent/standing.md`, 3), counted as the words are made, and its
  Now's body, read as `role show` reads it, the note described `now` in
  its scope, cut to 1,024 bytes at a character's edge, or "no Now yet".
  The words are fitted to the spec's bound as before, the roles' part
  cut first from its end. A Now the root cannot read is left out, and the
  run goes on: a brief never waits on a role.
- **Who signed** (`change/gates.md`, 2, *Sign-offs kept at landing*): a
  title whose change kept sign-offs ends with them, by party, as "- Refund
  amounts round half to even. (signed by person 4 and person 7)"; and,
  after the goals, the root names each party the words name, once, by its
  member name, the name the project's people give it, else its login
  (jig's `domain/people/README.md`, section 4), under "People who
  signed:", as "- person 4: Sam", the name a brief gives the same person
  (`../agent/agents.md`, section 2, *Its person by name*). `Request::StatusRun` carries those
  parties, `signers`, beside its words, the forge knowing no names. A
  party the project no longer lists is "- person 9: no longer a member".
- **Heard** at the procedure's next step, from its inbox: the report's first paragraph is `sentence`, the rest
  `lede`, cut by `text::fit` to 200 and 600 bytes, saved to
  the `PersonBrief.brief` of the party whose `running` names the task,
  with `at`, the wall, and `landed`, `main` and `findings`,
  `running`'s, and the subject `status` marked. A failed, cancelled, refused or empty run
  saves nothing and asks nobody: Home keeps the computed words, and the
  next chance is the next sitting. Any result heard clears that row's
  `running` and its `unpaid`: a run that ended so was paid. A result no
  row's `running` names is dropped. The procedure then ends.
- **Upgrading** (`../../draft/brief-per-person.md`, 4): a `ProjectFacts`
  row stored with its former `brief` and `running` is converted as it
  is read (jig's `protocol/store/layouts.md`), those fields dropped: a
  project's old brief and run go, and a run then in flight has its
  late result dropped, as no `PersonBrief` names it. Each person's brief
  is made again at their next sitting with something new.
## 4. The Away switch

A person's switch on one project: while it is on, what the project's
classes let Away decide (6, the class `Ask`) is decided for that
person, and shown afterwards (5). It is the person's own, no setting of
the project: the classes are the project's, Away each person's. It owes
nothing to the forge: the connector keeps it as it keeps a dismissal
(1). No engine answers for an agent: the switch only changes what
`decided` says.

- **Its row,** `Away { party, project }`, at most one a party a project,
  held in memory, restored whole at the restart step, at most `bindings`
  times `judge_projects`; a row past that is refused at restart, as each
  family's is. It holds:
  - `since`, a wall: when it last went on;
  - `until`, a wall or none: when it goes off by itself, which the
    client works out (`../../client/pages/README.md`), none for "I turn it
    off";
  - `landed` and `main`, `ProjectFacts`' (2) at `since`, 0 with no
    facts, `main` 0 in a row stored before it;
  - `off`, a wall or none: when it went off, none while it has not.
- **On at a wall** when `off` is none and `until` is none or after that
  wall. Past `until` nothing is written: `decided` judges Away off, the
  client draws it off, and the spell's end reads as `until`.
- **`SetAway { project, on, until }`** (`../../client/forge/records.md`) is
  admitted by the core as `Dismiss` is: the project its scope, a party
  with a role there, in a project not being deleted. In the decision, at
  its wall:
  - `on`, the row on: `until` replaced, the spell kept;
  - `on`, no row or the row not on: a new spell: `since` the wall,
    `landed` and `main` the project's, `off` none, `until` as asked;
  - not `on`, the row on: `off` the wall, `until` as asked;
  - not `on`, the row not on: `until` as asked, and `off` its `until`
    where it ran out with none written, so the spell's end stays where it
    was;
  - not `on`, no row: a row with `since` and `off` the wall, `landed` and
    `main` the counts: Settings' choice of `until` kept while off;
  - a row to make with the bound reached: answered too large, nothing
    written;
  - a row that comes out the same: answered, nothing written.

  Otherwise the row saved, the subject `away` marked, answered, the
  answer held behind the commit, held as a set up's is, in memory, and
  unknown after a restart; the row says what stands.
- **Its document:** the subject `away`, one number, `AWAY_SUBJECT`,
  `1 << 60`, outside the task numbers, of the party's own scope. The
  connector answers the watcher's party's rows in key order, as 1's.
- **Erased with its project,** as 1's, marking the subject when any
  went. jig erases no party (`../../protocol/store.md`, section 7).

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
  where that is a person and the change is work of a way of the
  project's own `ways.toml`, its recipes' revision a repository
  revision, never the stock's 0 (`../ways/README.md`, 4 and 8): a change
  that person started under one of the file's ways has its builder's
  decisions judged for them by that way's classes (the requester,
  2026-11-29); a gate's review keeps none. A route of its own, before
  the served chat's; a change of
  no way or of a stock way, and a change a task or a role requested,
  find none by it, so a project without `ways.toml` asks as before. Any other caller is answered ask by the root, with nothing
  asked of the connector: its questions go to its requester, a task,
  which asks in turn. The root hands over too whether the caller's words
  hold a line `Asks: always`, as `always`.
- **The judgement,** in the call's decision: 6's `judge` of the
  project's classes (kind 8, or its stock), the call's `kind`, `paths`
  and `under`, the party's `Away` row for the task's project on at the
  decision's wall (4), and `always`. A `took` past the options is
  answered ask, whatever the judgement, with no reach and no row.
- **Its answer is kept as the call's,** `CallPayload::Decided { took,
  reach }`: the taken option's words, or none for ask, and the reach. A
  call answered replays that answer whatever the switch or the classes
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
  admitted as `SetAway` is. In the decision: no such row, another
  party's, or an asked row: refused, unknown; `overturned` already:
  refused, overturned; otherwise `overturned` set, the row saved, the
  subject `decided` marked, answered. It sends no word to the task: the
  client does, once answered, by its existing message, so that a refused
  message leaves the row as it stands.
- **Erased with its project,** as 1's, marking its subject.
- **A chat's `answers`:** `../copies/following.md`, 4 and 5.
- **Nothing answers for anyone.** A question that skips the tool waits as
  ever, and held tasks and proposals always wait, away or not. A
  change's question passed up (`change/questions.md`, 1) reaches its maker, which calls
  `decided` before it would ask its person, as any caller does.

## 6. What reaches a person

What an agent may decide for a person, and what reaches them, is one
setting of a project's, its classes (`../../protocol/configuration/settings-kinds.md`,
1, kind 8), judged by one pure function that the forge's `decided`
(5) and the client (`../../client/pages/README.md`) both call: the crate
`temper-protocol-reaches`, a step crate on `skein-lib` and the client
wire's records alone (`../../draft/what-reaches-you.md`, sections 2 to 5).

- **A way's work has classes of its own,** resolved at its start, which
  stand in for the project's for every decision in that work; the path
  sets' classes, the fixed waits and Always ask still apply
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
  tell you; `Ask`, asks you, and Away may decide (4); `AskAway`, asks
  you, even when away; `Wait`, always waits for you, the fixed kinds'
  alone.
- **The table,** `Classes { items, sets }`:
  - `items`, at most 20, each `Item { subject, words, class }`: `subject`
    a movable kind or a path set's number (`Subject::Kind`,
    `Subject::Set`); `words` empty for the subject's own item, or at most
    120 bytes of a rule in words that narrows it ("fixes that keep the
    wire format"), for agents to follow and no code to check, so that a
    decision taken under them is listed as any other; `class` one of the
    first three; `act`, `../red-repairs.md`, 4.5. An item is numbered by its place, from 1. A subject has
    at most one item without words; a subject with none is `AskAway`.
  - `sets`, at most 6, each `PathSet { number, name, patterns }`:
    `number` 1 to 6, unique in the table; `name`, 1 to 40 bytes, as the
    person reads it ("vsr's protocol core"); `patterns`, 1 to 6, each 1 to
    80 bytes, over the paths of any repository of the project.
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
- **The stock tables,** `Classes::stock(Way)`, the draft's defaults
  (`../../draft/what-reaches-you.md`, section 2): *You approve*, no item, so
  every movable kind asks even when away; *Agents review* and *Draft
  first*, `wording`, `retry` and `tests` at `Decide`, then
  `implementation`, `dependency`, `departure` and `findings` at `Ask`,
  in that order, so that starting work on findings asks unless the
  person is away (`../../draft/home-for-a-person.md`, 5), then an
  eighth item, `findings` with the words "a repair goal for a routine
  red after landing" at `Decide`, so that a triager's `decided` naming
  it by `under` 8 is decided (`../red-repairs.md`, sections 2 and 9);
  no set in any. A project whose kind 8 holds a table without a `findings` item
  asks it even when away, as any subject with no item, until its
  person's Stop asking or a proposal moves it. A project whose kind 8 holds no value has Agents
  review's, the stock way of kind 2's stock rule 1
  (`../../protocol/configuration/stock.md`).
- **The judgement,** `judge(classes, ask) -> Reach`, of an
  `Ask { kind, paths, under, away, always }`: the call's kind, its
  paths, `under` the number of an item with words it says its choice
  falls under (0 for none), whether the person's Away is on at the
  decision's wall (4), and whether the asker's words hold `Asks:
  always`:
  - *its subjects:* the kind, and each set one of whose patterns matches
    one of the paths;
  - *each subject's class:* a fixed kind's `Wait`; otherwise its own
    item's, or `AskAway` with none, but where `under` names an item with
    words of that subject, which gives its class instead. An `under`
    naming anything else is not used;
  - *`Asks: always`* lifts every class below `AskAway` to `AskAway`, as
    the goal's own choice (`../../client/pages/goal.md`, 3);
  - *the strictest class wins;* its reason the kind where the kind's
    class is the strictest, otherwise the lowest-numbered set at it, or
    `Always` where only the lift made it;
  - *decided* where that class is `Decide`, or `Ask` with Away on;
    otherwise ask.

  Its answer, `Reach { kind, class, reason, under, sets, matched, away
  }`: `reason` `Reason::Kind`, `Reason::Set(number)` or `Reason::Always`;
  `under` the item used, 0 for none; `sets` the touched sets, bit
  `number − 1` each; `matched` the reason set's patterns a path matched,
  bit `i` for its pattern `i`, 0 for any other reason; `away` whether Away
  was on. `Reach::decided` says which. On the wire and in the store a
  reach is the record `Reach`, and a table `ProjectClasses`
  (`../../protocol/configuration/settings-kinds.md`, 1).
- **Away may decide** while the table holds an item of `Ask`
  (`Classes::away_may_decide`): what the client's switch is shown by
  (`../../client/pages/README.md`).
- **Stop asking,** `offers(classes, reach)` and `narrowed(classes, reach,
  offer, words)`: the narrowest changes that would have decided a reach
  that asked, each a whole table the person proposes or an owner applies
  (`../../client/pages/README.md`; `../../draft/what-reaches-you.md`, section
  5):
  - `Offer::Decide(subject)`, for a reason `Kind` of a movable kind: the
    item `under` named moved to `Decide`, or with none the kind's own
    item, added at the end where it has none;
  - `Offer::Words(set)`, for a reason `Set`: an item of that set with the
    person's words, 1 to 120 bytes, at `Decide`, added at the end;
  - `Offer::Split(set)`, for a reason `Set` whose set holds two patterns
    or more of which `matched` is some but not all: the matched patterns
    leave it for a new set at the lowest free number, named the set's
    name and ", in part", cut at a character to 40 bytes, with an item
    at `Decide`; the set keeps its number, its other patterns and its
    items.

  None for a fixed kind, for `Always`, or for a reach decided; an offer
  the table has no room for is left out. Where a second subject asked as
  strictly, the narrowed table still asks, and the need it raises next
  names that one.

## 7. Being told

What reaches a person while they aren't looking: a push to each device
they turned it on for, as each need that holds work reaches them
(`../../draft/what-reaches-you.md`, section 9). It is the person's own,
as Away is (4): their devices are rows the connector keeps (7.1), the
root pushes as jig's core tells it a need arrived (7.2), and the
deployment turns push on in its configuration (7.3). Mail and the
digest are designed (7.4) and not built.

### 7.1 A person's devices

- **Its row,** `Device { party, number }`, the party's own, held in
  memory and restored whole at the restart step, at most `DEVICES`, 8,
  a party and 8 times `bindings` in all; a row past either is refused at
  restart, as each family's is. It holds:
  - `endpoint`, the push service's URL for that browser's subscription,
    1 to 1,024 bytes that skein's `Endpoint::parse` takes (skein's
    `net/push.md`, section 2);
  - `p256dh`, 65 bytes, and `auth`, 16 bytes, the subscription's keys;
  - `label`, 1 to 60 bytes of UTF-8, what the person knows it by,
    "Safari on iPhone";
  - `at`, the wall it was added or last replaced at.

  `number` is one above the party's highest, 1 with none. An endpoint
  and its keys let whoever holds them push to that browser, so no log
  prints them and no one but the party reads them.
- **`AddDevice { endpoint, p256dh, auth, label }`**
  (`../../client/forge/records.md`), of the party's own scope, is
  admitted for a person; a service, which no need reaches, is refused
  `person`. In the decision, at its wall, the first that holds:
  - push off on this deployment (7.3): refused, `off`;
  - an endpoint that doesn't parse, or whose origin isn't one of the
    deployment's push services (7.3): refused, `service`;
  - a `p256dh` whose first byte isn't 4, or a label empty, past its
    bound or not UTF-8: refused, `malformed`;
  - the party holds a row of that endpoint: its keys and label
    replaced and `at` the wall, its number kept, as a browser
    subscribing again does; with the same keys and label, answered with
    nothing written;
  - another party holds a row of that endpoint: that row erased in the
    same decision, then the new row as below, so that a browser one
    person signed out of and another signed in to pushes for the second
    alone;
  - the party at `DEVICES`, or the family at its bound: refused, `too
    many`;
  - otherwise the row saved under its new number.

  The subject `devices` marked, answered `added { number }`, the answer
  held behind the commit and kept as `SetAway`'s is (4).
- **`RemoveDevice { number }`,** of the party's own scope: no such row
  of the party's, refused `unknown`; otherwise the row erased, the
  subject marked, answered `removed`.
- **Its document:** the subject `devices`, one number, `DEVICES_SUBJECT`,
  `1 << 59`, outside the task numbers, of the party's own scope. The
  connector answers the watcher's party's rows in number order, each `{
  number, label, at, endpoint }`, never the keys: the browser finds its
  own row by its subscription's endpoint, and a page shows the
  endpoint's origin alone.
- **Erased by nothing else:** a device is no project's, and jig erases
  no party (`../../protocol/store.md`, section 7). A member removed from
  every project keeps theirs, and no need reaches them, so nothing is
  pushed.

### 7.2 A push

- **What starts one:** jig's core tells the root each need's arrival,
  `NeedArrived { party, project, task, needs }`, in the decision that
  made it (jig's `domain/people/README.md`, section 8). Every need holds
  work: a question waits for its answer, a proposal or an escalation for
  its decision, a person task for its result. What Away decides is no
  need, since `decided` answers before a question is asked (5), so while
  a person is away only "always waits" and "even when away" items, and
  questions that skip `decided`, reach them and push
  (`../../draft/what-reaches-you.md`, section 9). A Decided row pushes
  nothing.
- **The root, in that decision,** asks the forge connector for the
  arrival's pushes: one `Push` for each device the party holds, none
  with push off or no device. The connector writes nothing for it. The
  root holds each push as a delivery behind the decision's commit, as
  it holds every delivery, and the service sends it once the commit is
  durable (7.3).
- **`Push { party, device, endpoint, p256dh, auth, topic, payload }`:**
  - `topic`, `p` and the project's number in decimal, `p7`: a phone
    that was offline is given the latest count of each project, not a
    pile of them;
  - `payload`, JSON, `{"title":"temper","body":LINE,"project":N}`:
    `LINE` is "1 thing needs you in NAME" or "COUNT things need you in
    NAME", `COUNT` the arrival's `needs` and `NAME` the project's name as
    the core holds it; `N` the project's number, which the browser opens
    Needs you at (`../../client/web/push.md`, 1). Never the
    question's words, its task's title or who asked: the push service
    carries the payload sealed, but a phone shows it on a locked screen.
    A name that would take the payload past skein's `PAYLOAD_BYTES` is
    cut on a UTF-8 boundary and ends "…".
- **Sent once,** with a `TTL` of 86,400 seconds, a day, and `Urgency`
  `high`: the service seals and posts it (skein's `net/push.md`) and
  tells the root `Pushed { party, device, endpoint, answer }`. `Gone`
  erases the device, in a decision of its own, where the party still
  holds it with that endpoint, marking `devices`; every other answer
  changes nothing. No push is sent again: a lost one costs a count that
  the next push, or the page, gives.
- **Bounded:** at most `PUSHES_IN_FLIGHT`, 16, being sent at once, each
  within 10 seconds from its connection to its answer; a push past them
  is dropped, never queued, since a burst of needs is a burst of the
  same few counts.
- **A sign-off's wait** (`change/questions.md`, 2) is a read of the
  forge's, not a jig need, and pushes nothing: rules by path reshape it
  (`../../draft/what-reaches-you.md`, section 7).

### 7.3 The deployment's push

- **Off unless configured:** `application.push` absent or `null`
  (`../../protocol/configuration/engine.md`) is off: no device can be
  added, nothing is pushed, and the deployment's read says so
  (`../../client/forge/records.md`), so the page says this deployment
  doesn't push (`../../client/pages/told.md`).
- **On, with three members:** `key`, a data path to the VAPID key,
  PKCS#8 PEM of a P-256 key (skein's `net/push.md`, section 3), private,
  0o600, read at start, a key skein's `Vapid::from_pkcs8_pem` refuses
  refusing the start, naming the file; `subject`, the `mailto:` or
  `https:` URI the push services may reach the operator at; and
  `services`, the origins pushes may go to, by default Google's,
  Mozilla's and Apple's: `https://fcm.googleapis.com`,
  `https://updates.push.services.mozilla.com` and
  `https://web.push.apple.com`. A browser whose push service is another
  (Microsoft Edge's, under `notify.windows.com`) is refused until the
  deployment names its origin.
- **The service sends each push:** it matches the endpoint's origin
  against `services` (a push whose origin has left them is dropped),
  seals it with the key and subject (skein's `seal`), connects to the
  origin's host as it connects to a forge, over TLS for `https` with the
  trust roots it gives forges, posts it, reads the status, closes, and
  tells the root skein's `answer` of it.
- **What else a phone needs,** which no configuration gives: the web
  client served over HTTPS at the deployment's name
  (`application.clients.public`; `../../protocol/sign-in.md`, section 2),
  since a browser subscribes only on a secure origin, and a box on
  loopback is one for its own machine alone; and on iOS, the web app
  added to the Home Screen first (`../../client/pages/told.md`).
- **The key is kept for good:** browsers subscribe with its public half,
  which the deployment's read gives clients, so a new key leaves every
  device subscribed to the old one: each push to it is refused, and the
  person turns it on again on their page.
- **A box** pushes only if its configuration is given push, as any
  deployment's; a story with no browser registers a device with `temper
  ctl push add` (`../../client/ctl/tools-acts.md`, 1) whose endpoint is a fake
  push service's (skein's `testing/fakes/push.md`).

### 7.4 Mail and the digest

Designed, not built: the milestone's nice part, left when push took
the changes it was given.

- **Mail where push can't reach:** a need that pushes nothing, because
  the person has no device, is sent by mail, the same line as a push's
  body, to the address the person set, if the deployment has mail on.
- **The digest:** decided rows, landings and the status agent's brief
  for each of the person's projects, by mail once a day at the person's
  hour, or never; while away, Away's decisions wait for it.
- **The person's own:** a row `Told { party }`, set by the party's
  record as `SetAway` is: `mail`, an address of 3 to 254 bytes, or none;
  `digest`, the next wall it is sent at, which the client works out as
  it works out `until` (4), or none for never.
- **The deployment's mail:** `application.mail` absent or `null` is
  off; on, `host`, `port` (465 for TLS from the start, 587 for
  STARTTLS), `from`, an address, `user`, and `password`, a data path,
  private, 0o600, read at start.
## 8. Open questions

- **"The brief on Home" in Settings** (`attention.md`, 3): the status agent always runs
  for now; the switch is another plan's. Default: it runs.

- **A status run's kept row** (`attention.md`, 3): a task made for the deployment is
  never forgotten, as jig forgets a result only for a person's request. At
  most one a person a sitting and an hour, each small. Default: kept, until jig
  forgets a deployment's reads.

- **The cost of a brief each** (`attention.md`, 3; `../../draft/brief-per-person.md`, 6):
  one run a person a sitting, at most hourly, against one a project.
  Default: accepted, since a run is at most 4 turns and a person who
  doesn't look starts none.

- **A person with no account** on a deployment whose key names them or
  the project (`../../draft/brief-per-person.md`, 6). Default: that key
  pays, by jig's `domain/accounts-uses.md`, 1.3's order.

- **What lands on a goal's branch and then on main** (`attention.md`, 2) counts twice,
  each a change landed. Default: so, said here and in the design of Home.

- **What ends the Away switch** (`attention.md`, 4): `until`, by the client's next
  08:00, and a hand. Quiet hours and notifications are the client's
  later parts (`../../client/README.md`, section 5); neither is the
  switch's.

- **The classes per person** (`attention.md`, 6; `../../draft/what-reaches-you.md`,
  section 11): a team may want one person asked about a path set and
  another not. Default: the classes are the project's and Away each
  person's, approvals naming roles as they do.

- **What code decides, listed** (`attention.md`, 5): a known flake's rerun
  (`../findings.md`, section 5) asks no one and writes no row. Whether
  Decided for you lists it. Default: not listed.
