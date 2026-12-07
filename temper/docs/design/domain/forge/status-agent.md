# The status agent

This document holds the status agent, split from
[`attention.md`](attention.md): when it writes a person's brief and
from what (1), and the project's switch that turns it on (2).

## 1. The status agent

The few lines at the top of a project's Home, written by an agent from
what the engine keeps, for one person: at most once a sitting of theirs
and only with something new to say to them
(`../../draft/brief-per-person.md`, 2). Its charter is the stock's 9
(`../../protocol/configuration/stock.md`).

- **When:** in the decision of a party's `Looked` that moves `previous`
  (`attention.md`, 2), read for that party: something new since their brief, `main`
  above their brief's `main`, or the open findings' mark other than
  their brief's (*The open findings*, below), none with no brief; and
  their brief over an hour old or none, and no run of theirs in flight.
  A refresh (`attention.md`, 2, `Looked`'s act) asks by the same rule but for the hour:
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
- **A project that has landed nothing** has no `ProjectFacts` row (`attention.md`, 2).
  Where it holds open findings at such a decision, that decision makes
  its row, `landed` 0, `last_landed` the wall, saved and the subject
  `status` marked, as a landing makes one, and the party's run then
  starts by the same rule. Past `judge_projects` no row is made and no
  run starts.
- **Kept per person:** `PersonBrief`, one row a party and a project,
  beside `Looked` (`attention.md`, 2), held in memory, restored whole at the restart
  step, at most `bindings` times `judge_projects`, as `Looked`:
  `{ party, project, brief, running, unpaid }`:
  - `brief`, none or what the status agent last wrote for that party:
    its `points`, one to four lines, each at most 200 bytes, and their
    `tones`, one a point, `PointTone`: `none`, `landed`, `moving`,
    `trouble` or `needs_you` (1, *Heard*); its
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
  inside it (jig's `domain/accounts-uses.md`, 1.2).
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

## 2. The project's switch

A project gets briefs only if its owners ask for them, so a project
that never asks spends nothing on them (`../../draft/optional-features.md`,
1 and 3; the user, 2026-12-07: "status will be per-project", off by
default):

- **The switch** is the project's settings kind 23
  (`../../protocol/configuration/settings-kinds.md`, 1): on where its
  `StatusAgent` value says `on`, and off with no value, after a removal
  or a reset, and from the stock. The forge reads it itself, as it reads
  the welcome, kind 20, `Domain::status_agent(project)`.
- **While off, a look checks nothing for a brief.** In the decision of
  a `Looked` (1, *When*), a look's check for a run, whether a new
  sitting's, a refresh's or a deferral's recheck (*Deferred by the
  cooldown*), is skipped: no words or findings mark is made (*The open
  findings*), no `ProjectFacts` row is made for open findings (*A
  project that has landed nothing*), no deferral is inferred (*An open
  sitting at upgrade*), no run is asked, and the `Looked` row's
  `brief_deferred` is saved false. Everything else a look does stays as
  with the switch on: the sitting, `previous`, `seen`, `latest` and the
  read mark move, and the subject `status` is marked (`attention.md`, 2).
- **The status document** says the switch, `status_agent`, and while it
  is off says `writing` and `brief_deferred` false, whatever the rows
  hold (`attention.md`, 2, *Its document*). A save, removal or reset of
  kind 23 marks the project's subject `status`, so every watch of it
  sees the change at its next delivery (jig's
  `client/domain/contract/watches.md`, 1.2). Every page that draws a
  brief learns the switch from that document
  (`../../client/pages/home-status-agent.md`).
- **Turning it off** cancels nothing. A run in flight ends as before
  (*Heard*), and the brief it writes is saved, but not drawn while the
  switch is off.
- **Turning it on** starts nothing at once. The next look checks by
  *When*: a deferral saved before the switch went off, and never cleared
  by a look while off, is rechecked as any deferral is. A brief kept from
  before is drawn only where Home finds it new to the sitting
  (`../../client/pages/home.md`, 1.1, *The brief*), so a stale one stays
  hidden.
- **Upgrading** needs no code: every project on dev.fabrig.ai starts
  off after the deploy, its briefs already kept staying in the store,
  unshown, until an owner turns it on (`../../draft/optional-features.md`,
  8).

## 3. Open questions

- **A deferral kept across a switch turned off and on** with no look
  between is rechecked as though the switch had stayed on (2, *Turning
  it on*). Default: as written; clearing deferrals as the switch goes
  off would be a decision on the setting's save, which the forge's
  judging of settings doesn't make.
