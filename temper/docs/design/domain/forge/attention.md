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
    them, so they count from the upgrade;
  - `recent_main`, the walls at which `main` moved in the 26 hours
    before its latest, oldest first, at most 512: a landing that adds
    one to `main` appends its wall, and drops the walls 26 hours or more
    before it and, past 512, the oldest. Home bins these walls into the
    person's current clock hour and the 23 before it
    (`../../client/pages/home.md`, 1, *Landed, last 24 h*). Empty in a
    row stored before it, so the window counts from the upgrade.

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
    stored before them, so a first look after the upgrade counts from it;
  - `read` and `read_main`: when the person last read their brief, by
    choosing Dashboard on the project's Home
    (`../../client/pages/home.md`, 1, *The switch*), and the `main`
    count then; none and 0 in a row stored before them, which reads as
    not read. The page takes its mode from them (*Its document*, below).
  - `brief_deferred`: whether the cooldown alone stopped this sitting's
    brief. Absent in older rows (3, *An open sitting at upgrade*).
- **`Looked { project, act }`** (`../../client/forge/records.md`, 11) is admitted by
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
    hour waived (3, *When*). With `read` none it is a look alone, as no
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
  - `brief`, the watcher's own, their `PersonBrief`'s (3); none with no
    row. No watcher reads another's brief;
  - `unpaid`, whether the watcher's last run found nothing to pay for
    it, their `PersonBrief`'s `unpaid` being some (3, *When nothing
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
    `PersonBrief.running` some and under an hour old at the read (3,
    *In flight*); false with no row;
  - `writing_since`, the wall at which that run began, its `running`'s
    `since`, the wall of the decision that asked it, where `writing`
    holds; none where it doesn't, and with no row;
  - `brief_deferred`, whether a brief is deferred for this sitting (3).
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
    `landing` (`adoption.md`, 12); empty with no home.

  It is marked wherever the subject `changes` is (a queue, a branch's
  red, a merge), and at a look of any act, a run asked, a brief and a
  run found unpaid. A look makes the document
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
  A refresh (2, `Looked`'s act) asks by the same rule but for the hour:
  its brief's age doesn't count, since the person asked for a brief of
  what landed since they read the last.
  A party's first look moves no `previous` and starts none. There are no
  timers: nobody looking, or nothing landed and no finding changed,
  spends nothing, and a person who doesn't look starts none.
- **Deferred by the cooldown:** when a new sitting would ask a run but
  for the hour, the look saves a deferral instead. A later Home look in
  that sitting past the hour rechecks *When* without moving the sitting's
  baseline. It clears the deferral whether it asks or not. Clearing it
  and recording any new run are one decision, so looks from several
  clients or after a restart cannot repeat it, even if the run ends
  without a brief. A new sitting or a Refresh with a read mark replaces
  the deferral with its own decision. News that first appears during a
  sitting does not itself make a deferral.
- **An open sitting at upgrade:** an older `Looked` row did not keep
  the boundary's decision. Recover a deferral if the row describes an
  open, non-first sitting whose preceding brief would be hidden on Home,
  whose normal boundary could have fallen in the cooldown, and with no
  run in flight or retained evidence of a run started or refused in that
  sitting. Require uncovered main work already seen at the row's last
  look, or a changed open-findings mark. The old row does not say which
  of this news the boundary saw. Infer the deferral once, on a Home
  look; applying it still checks that the brief is due. A read may
  project this deferral but does not save it.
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
    its `points`, one to four lines, each at most 200 bytes, and their
    `tones`, one a point, `PointTone`: `none`, `landed`, `moving`,
    `trouble` or `needs_you` (3, *Heard*); its
    `purposes`, none to four (*Progress by purpose*); `at`; `landed` and
    `main`, the counts it covers (`main` 0 in one written before it);
    and `findings`, the mark of the open findings it read;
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
  root reads the agent's run wait in the step's outcome that makes it
  (`procedures::Ask::StepMade`'s made tasks whose run waits for an
  account naming none); where it is there, no account serves the person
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
  narrowed to one tool, the project's task reads as its requester (jig's
  `domain/operations.md`, 4), no grants, notes or delegation, and no workspace: a run of this charter selects no repository. A
  project whose policy's delegation doesn't name charter 9 has its
  delegate refused, which is a refused run. It is kept as a tier run's task
  is: jig forgets a result only for a person's request.
- **Its instructions,** the stock's `status.txt`, whole, these words:

  > You write the few lines at the top of a project's home page, for a person, from the facts in your task and the project's live goals, milestones and standing roles, which you read first. The page already says how many pieces of work landed, and its rail how many things need the person: say no count they say. Write at most four points, each one line that starts with "- ", then its tone and a colon, then at most 90 characters: what moved for the person since their last brief, what finished, what is stuck and why, what the open findings are about. Its tone is one of: landed, where the point says something landed; moving, something under way; trouble, a problem being handled or still open, as failures being repaired or open findings; needs you, something only the person can do. Name a piece of work by what it does for the project, never by its title, a goal by its milestone where it has one, and say when a milestone completed and its last goal landed. Name findings by what they are about, grouped, as: "- trouble: Open findings: four tests fail only beside other tests, three CI runs failed for no fault." Then a blank line, the line "Progress:", and at most four lines, one for each purpose that the work in flight or landed since the last brief serves, the busiest first, as "Settings page: 812, 845": a name of at most 40 characters saying what the work is for, a colon, then the numbers of the milestones, goals and changes it groups, as your facts and reads give them. Write no codes (K3), kinds' codes (qa, flake), UTC times, wire or protocol versions or words of how goals run (delegates, cut, wave, spec). Say a person is waited on only where what you read counts questions open to a person, never from a Now alone. Say only what the facts say. No greetings, no advice.

  The file is those bytes alone, with no newline at its end. Its bounds
  keep a point inside *Heard*'s 120-byte fit and a purpose's name inside
  its 80, so no fit cuts one mid-word, and each point one line on a
  laptop's Home (`../../client/pages/home.md`, 1, *The brief*); its
  plain words are a person's, as titles and goals' headlines are
  (`../agent/charter.md`, 4, *Words a person reads first*). The task
  numbers of its Progress lines are for the page, which draws names,
  never numbers.
- **Its words,** made by the forge from its own records alone: the span
  since the party's last brief, the `main` count since it, the titles of
  the changes the landing log holds into a landing branch since that
  brief (at most 20), never into another, each after the number of the
  piece of work it is part of, its row's `goal` where it has one, else
  its own task's, as "- 812: Refund amounts round half to even.", so
  that the agent can group what just landed; the milestones ended since that
  brief (`../milestones.md`, section 9), the failing tests each tier of
  the project's repositories holds, the project's open findings, and
  each live standing role's Now, from the application's notes.
- **What it reads itself** (jig's `domain/engine/peers.md`, 5.2): the
  project's live goals, their parts done and questions open to a
  person, its live milestones and standing roles; the forge reads none
  of jig's tasks for it.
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
  title whose change kept sign-offs ends with them, by party, as "- 812: Refund
  amounts round half to even. (signed by person 4 and person 7)"; and,
  after the goals, the root names each party the words name, once, by its
  member name, the name the project's people give it, else its login
  (jig's `domain/people/README.md`, section 4), under "People who
  signed:", as "- person 4: Sam", the name a brief gives the same person
  (`../agent/agents.md`, section 2, *Its person by name*). `Request::StatusRun` carries those
  parties, `signers`, beside its words, the forge knowing no names. A
  party the project no longer lists is "- person 9: no longer a member".
- **Heard** at the procedure's next step, from its inbox, the report
  read line by line, each trimmed:
  - *its points:* the lines before the first line `Progress:` that start
    with "- ", in order, the first four, each its text after "- " cut by
    `text::fit` to 120 bytes; with none, the report's first paragraph,
    to its first `Progress:` line, is its one point, cut the same, so a
    report in prose still says something;
  - *its tones:* a point whose text starts with a tone's word and a
    colon, "landed", "moving", "trouble" or "needs you" in any case,
    takes that tone, its text then what follows, trimmed, before the
    fit, and with nothing following it is no point; any other point,
    the prose's among them, `none`;
  - *its purposes:* the lines after `Progress:` that hold a name, a ":"
    and a number, the first four, a leading "- " allowed: the name,
    before the line's last ":", cut to 80 bytes; the pieces, each run of
    digits after it as a task number, the first 16, a repeat once. A
    line with no name or no number is skipped; with no `Progress:` line
    there are none;
  - saved to the `PersonBrief.brief` of the party whose `running` names
    the task, with `at`, the wall, and `landed`, `main` and `findings`,
    `running`'s, and the subject `status` marked.

  A failed, cancelled, refused or empty run, or a report with no point,
  saves nothing and asks nobody: Home keeps the computed words, and the
  next chance is the next sitting. Any result heard clears that row's
  `running` and its `unpaid`: a run that ended so was paid. A result no
  row's `running` names is dropped. The procedure then ends.
- **Progress by purpose** (`../../client/pages/home.md`, 1, *Progress*):
  the agent's judgement, kept beside its brief in the run that writes
  it: each purpose's name, what the work is for, and the pieces of work
  it groups, the project's milestones, goals, changes and chats, in
  flight or landed since the brief before, by task number. The forge
  keeps the numbers as the agent wrote them and reads none of jig's
  tasks for them; a page finds each among the pieces it reads and draws
  each purpose's bar and figure from their states, so judgement is the
  agent's and counting is code's. A number that names no piece the page
  reads is drawn nowhere, so a mistaken one shows nothing of another
  project.
- **Upgrading** (`../../draft/brief-per-person.md`, 4): a `ProjectFacts`
  row stored with its former `brief` and `running` is converted as it
  is read (jig's `protocol/store/layouts.md`), those fields dropped: a
  project's old brief and run go, and a run then in flight has its
  late result dropped, as no `PersonBrief` names it. Each person's brief
  is made again at their next sitting with something new.
- **Upgrading to points and the read mark:** a `Looked` row stored
  before `read` reads with `read` none and `read_main` 0, not read; a
  `ProjectFacts` row before `recent_main` with it empty; a brief stored
  with `sentence` and `lede` reads as one point, its sentence, and no
  purposes, its lede dropped. The stored brief keeps its first point
  where `sentence` was, by that former name, its others beside it, and
  a tombstone for `lede` (`skein/docs/design/data/codec/README.md`, 3), so each
  row converts as it is read by a plan derived from the two layouts
  (`skein/docs/design/data/codec/layouts.md`, 2), no version moving.
- **Upgrading to tones** (the look request `brief-graphite`): the stored
  `StatusBrief` and the client wire's each end with `tones: list 4
  PointTone = []`, so a brief stored before tones reads with none, every
  point `none`, as does a point past the list's end, and Home draws it
  the faint marker (`../../client/pages/home.md`, 1.1, *The brief*).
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
  project's classes (6), the call's `kind`, `paths`
  and `under`, the party's dial for the task's project (4), `as-set`
  with no row, and `always`. A `took` past the options is
  answered ask, whatever the judgement, with no reach and no row.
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
  is (`../ways/README.md`, 3; `../../protocol/way-file.md`, 6):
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
  `repair` (`../red-repairs.md`, 4.1 and 9). It has no path sets. A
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

- **The classes per person** (`attention.md`, 6; `../../draft/what-reaches-you.md`,
  section 11): a team may want one person asked about a path set and
  another not. Default: the classes are the project's and the dial each
  person's, approvals naming roles as they do.

- **Away's upgrade job** (`attention.md`, 4; `../../protocol/store-versions.md`, 1):
  `away-dial` and its converter stay until dev.fabrig.ai has run a
  build that declares it, then go (`AGENTS.md`, 2). Default: so.

- **What code decides, listed** (`attention.md`, 5): a known flake's rerun
  (`../findings.md`, section 5) asks no one and writes no row. Whether
  Decided for you lists it. Default: not listed.
