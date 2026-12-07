# Findings and QA after landing

Provisional, 2026-10-27, revised 2026-11-11 for
`../draft/standing-roles.md`, sections 4 and 8. Revised again on
12-01 from `../draft/hint-backstop.md`: a finding a task holds is its
holding (`finding-holdings.md`), and every red after landing is a
finding. Something found that is
not its finder's to fix now (a QA pass's finding, a flake, a red after
landing, a review's follow-up, a person's word) is a finding:
temper's record in its project, owned by its area's owner
(`areas.md`), and projected as a labelled issue in the project's home,
whose labels temper reads back, so that it can be triaged on the forge
or in temper. And QA after landing: landings mark what a user can
now do, a chooser picks which marks to test, and one tester at a time
tries them on the newest cleared main. It replaces `forge/issues.md`'s
findings, kept in the store and never read back. What is open is `findings.md`, section 10
.

## 1. In one page

- **A finding is temper's record,** numbered in its project: its kind
  (`qa`, `flake`, `red`, `review` or `feedback`), its severity, its area,
  its proof and its state (`new`, `routed`, `claimed`, `backlog` or
  `dropped`), its title and
  its body, which carries its reproduction, its commit and its
  signature: the failing test ids and the failure's first line, where it
  has one. Its issue in the project's home, labelled `finding` and with
  the same, projects it (section 2).
- **Labels are read back** (section 3): a person may triage on the
  forge, by its labels, or in temper; either way the finding's state is
  its labels. A narrow exception to `forge/issues.md`'s "written and never
  read back", for findings alone.
- **temper keeps the mechanics** (section 4): filing, matching by
  signature (a flake seen again is counted, not filed twice), routing,
  closing. The forge keeps the record.
- **A flake at a gate** (section 5): a gate's failure whose every
  failing test matches an open flake finding has its failed jobs rerun
  once rather than repaired.
- **Triage** (section 6): its owner (`areas.md`), its area's or else the
  project's triager, a task or a person, hears it; it hands it on to an
  area, routes it to a goal, to a new goal, to the backlog, or drops
  it.
- **Closed by proof** (section 7): its proof is recorded at filing, a
  change claims it, and a run, its trials or a person's acceptance
  proves it once the claim lands in the base (`finding-proofs.md`). A
  finding a person closes on the forge is dropped in temper. A red
  finding a tier's run files, under `wait: landed` or `wait: cleared`,
  is blamed on its landing and cleared by a run that passes its tests
  (`red-findings.md`, sections 2 and 3).
- **QA after landing** (section 8): marks (`QA:` trailers, a `qa`
  label), a chooser, one pass at a time per project on the newest
  cleared main, a tester with no forge effects whose findings are filed.

## 2. What a finding is

- **Its record** (family `Finding`, `../protocol/store.md`, section 2),
  keyed by its project and its number there, from 1, each the next after
  the project's highest: its kind, severity, area (a name, or none),
  state, title (1 to 200 bytes of UTF-8 with no control character), body
  (at most 4,096 bytes of UTF-8), its filer (a task or a party), when it
  was filed, the last hand-off's why and who handed it, the goal it was
  routed to, a drop's reason, its signature's ids, the times a flake was
  seen, its home's issue once projected, and the forge's labels as last
  read; and its proof, its current claim, a flake's rate and trials, a
  person's acceptance asked and its proof's evidence
  (`finding-proofs.md`, 14). Its owner is not kept: `areas.md`, section
  4 derives it.
- **Its states:** `new`, `routed`, `claimed`, `backlog` and `dropped`;
  `claimed` moved by its claim's integration alone, and closed, by its
  proof's evidence or a red's clearing, kept apart from its state
  (`finding-proofs.md`, 7).
- **Its kinds:** `qa`, `flake`, `red` and `review`, and `feedback`, a
  person's word (`../draft/whole-story.md`, section 2).
- **Its issue,** in the project's home (jig's `domain/model.md`, 6.1),
  a projection of the record: created by temper (skein's
  `Write::CreateIssue` with its labels), keyed by its purpose (section
  4), its title the finder's.
- **Its labels:** `finding`; `kind:qa`, `kind:flake`, `kind:red` or
  `kind:review`; `severity:low`, `severity:medium` or `severity:high`;
  `area:<name>`, from the project's areas; `state:new`, `state:routed`,
  `state:claimed`, `state:backlog` or `state:dropped`. A project that turns findings on
  has its labels made in its home by temper's own setup, not an effect:
  once its findings are on and its home adopted, temper writes each
  label it lacks through the forge client directly, as an adoption's
  access on a managed Forgejo is the setup's (`forge/adoption.md`, 6), with no
  grant; a label that exists counts as made, each retried until made,
  the progress kept on the project's findings record.
- **Its body:** the key's marker; the reproduction, from a fresh start;
  the commit it was seen at; its signature, a fenced block of the test
  ids and the failure's first line; and, for a routed one, the goal's
  issue it was routed to.

## 3. Read back

- **The keep reads the home's issues** as ever (`forge/keeping-up.md`, 2); each
  finding's labels, as the change feed's row carries them, are compared
  with its record. A `state:` label a person changed is the finding's
  new state, but for one moving it into or out of `claimed`, which only
  events move (`finding-proofs.md`, 13); a `severity:` or `area:` label
  is its new severity or area; two `state:` labels, or none, is the
  newest the record knew, and temper writes it back.
- **Nothing else is read:** not its body, not its comments, not who
  changed the label. An issue without the marker of temper's key is no
  finding, whatever its labels.
- **A finding closed by another hand,** an issue found closed that
  temper's record keeps open and no close of temper's made, is dropped
  in temper, with "closed on the forge" as its reason; one reopened is
  `new` again. temper reads no actor: what it closed itself, it knows
  from its record. The forge's own closing by a keyword is section 7's.

## 4. Filing and matching

- **Who files:** a party with a role in the project, through `temper
  ctl finding file` or a page's act, a person's word through Tell temper
  as `feedback` among them, an outside party's as any
  (`../draft/standing-roles.md`, section 8); an agent task of the
  project, through its `finding` tool (`agent/tools.md`), outside its
  task; the root, for a red of no goal's (after-landing.md, section 7):
  kind `red`, severity `high`, no area (or, for a landing that brought
  a follow change, its follow's owner's area, `forge/follows.md`,
  section 6), its title `Red after landing on
  BRANCH: tier NAME` and its body the red's news words (after-landing.md,
  section 7), once per landing the verdict reddens, and under `wait:
  landed`, for each red of a landing tier, a red finding blamed on the
  landing that caused it (`red-findings.md`, section 2); the QA procedure,
  from its tester's report (section 8); verdicts, a flake
  (after-landing.md, 5.2); and the root, for a flake of a delivery's
  check, a test that failed under load and passed when its process ran
  again, kind `flake`, severity `low`, no area, filed or counted as
  `forge/reds.md`, 5.8 gives its title, body and signature. Each is
  filed as `areas.md`, section 5 routes it.
- **Refused for its own alone:** a filing is refused for what it
  carries or where it goes: an area the project lacks (`areas.md`,
  section 5), a title or body past section 2's bounds, its project's
  findings full (section 9). Never for its holder's room: the news's
  subscription is the root's, admitted apart from the holder's own,
  and a holder it can't be made for still has the finding, unheard
  (`areas.md`, section 5). A hand-off and a route the same (section
  6), so the root's filing of a red or a flake is lost to no task's
  subscriptions.
- **What a verdict files:** its reproduction is the tier's or gate's
  workflow at the run's commit with its failing tests alone; its first
  line, the failed job's failed step's last line (skein's `Read::Job`);
  its severity `low` for a flake and `high` for a red; no area, so that
  the triager hands it on (`areas.md`, section 5).
- **A signature** is the repository, the tier or gate, a set of test
  ids in byte order, and the failure's first line. A failure is matched
  against the open findings of its kind with the same repository and
  tier or gate, by test id: a flake whose ids are all an open flake
  finding's is counted on it (its record's count, and a comment once
  per day at most), never filed again; a red's or a QA finding's is
  filed anew, naming the open ones it overlaps. A delivery's check is a
  source as a tier or gate is, named `check`: its flake's signature is
  the repository, `check`, the test's key as its one id and no first line
  (`forge/reds.md`, 5.8). Open is any state but `dropped`; a blamed
  red finding (`red-findings.md`, 3) is open until cleared, whatever
  its state, and holds its ids while open (`red-findings.md`, section 7).
- **Kept on the record** as options appended after its fields
  (`../protocol/store.md`, 2): `signature`, the repository (its forge
  and repository, as a `Change` row names one), the source (1 to 64
  bytes: `check`, a tier's or a gate's name), the ids (1 to 64, each at
  most 512 bytes, in byte order), or none and `many` (`red-findings.md`,
  section 5), and the first line (at most 512 bytes, empty for a
  check's); and `seen`, the times a flake was seen, from 1. A finding
  filed otherwise has neither. A red finding a tier's run files
  keeps its blame and its clearing too (`red-findings.md`, section 9).
  The ids' two bounds are the
  signature's own, and a start holds `forge.tiers.failing_tests` and
  `forge.tiers.test_id_bytes` within them, so that a tier's ids always
  fit a signature whole (`../protocol/configuration/limits.md`).
- **Purposes,** tag 9 in `forge/README.md`'s table: a finding's filing, by its
  source (a verdict's repository, tier and run; a QA pass and its
  case's number; a task's call) and, where it has one, its signature's
  first id in byte order, else 0, so that the same thing asked twice
  files once.

## 5. A flake at a gate

- **When a gate fails** at a candidate (`landing-proof.md`, 2.3) and every
  failing test of the run (its artifact, as a tier's: after-landing-runs.md,
  section 3) matches an open flake finding, its failed jobs are rerun
  once (skein's `Write::Rerun`). Passing, the receipt is made as a pass
  and the flake counted; failing again, it is a real failure, and a
  repair. A test matches a flake finding of the gate's repository whose
  source is the gate or `check`, by its key; the rerun is kept on the
  landing's row and made once per landing (`landing-regate.md`, 2).
- **A gate that reports no tests** is never treated so: its failure is
  a repair, as ever.
- **A repair that finds only flakes** says so with its verdict, and
  the failed receipt is then superseded by one fresh run, with no
  release (`landing-regate.md`, 3).

## 6. Triage

- **Its owner** triages it: its area's owner, else the project's
  triager (kind 13), else the project's owners, by `areas.md`, section
  4's rule. A finding that becomes a task's is that task's holding
  (`finding-holdings.md`), and news to it on the
  project's findings topic (`forge/topics.md`, 1.1); one that becomes a
  person's is in their Needs you (`areas.md`, section 5).
- **Each act settles** the holding it handles, in its decision, and one
  that gives the finding a new task holder starts that one's
  (`finding-holdings.md`, 3 and 5): a hand-off starts the next holder's;
  a route or a repair starts none, the finding then part of its goal's
  acceptance (`finding-acceptance.md`); the backlog and a drop end it;
  an escalation holds it until its end; `blame` settles nothing.
- **Not now, said once:** the task holding a finding defers it with
  `finding defer`, why and until an answer it asked for or the end of
  a task of its own work, six hours at most (`finding-holdings.md`, 6),
  rather than leaving it owed and reminded
  every 30 minutes.
- **Its acts,** by its holder or a project owner (`areas.md`, section
  7), a task's through its `finding` tool and a party's through `temper
  ctl` (section 9), each writing the finding's record, and its labels
  once it has an issue, in one decision:
  - **handed on:** to an area, with why in a line (`areas.md`, section
    5);
  - **to a goal:** news to that goal with the finding, `routed`, the
    goal kept on the record, and the goal's issue named in the finding's
    issue's body;
  - **to a new goal:** the triager makes one, naming the finding, as
    any goal is made, then routes it there;
  - **to the backlog:** `backlog`, until a later triage;
  - **dropped,** with a reason: `dropped`, the reason kept, and its
    issue closed with the reason as a comment;
  - **repaired,** for blamed red findings (`red-findings.md`, 3): one
    repair goal for several, made as the triager's delegate and each
    routed to it, its attempt counted (`red-repairs.md`, section 4);
  - **blamed,** for the same: its blame moved to another landing or to
    none (`red-repairs.md`, section 3).

  A red finding routed to a goal is judged at that goal's end, and goes
  back to its holder `new` where its tests still fail
  (`red-repairs.md`, section 5). A finding routed to a goal is part of
  the goal's acceptance: listed in its brief, claimed or returned
  before its closer lands it, and any other kind still routed at its
  end goes back to its owner (`finding-acceptance.md`, 3, 5 and 7).
- **News to a goal,** for a route: `Finding P/N for you: TITLE`, then
  its kind, severity and area as `areas.md`, section 5's second line,
  then its body, cut to `tasks.message_bytes` as there, through the
  goal's subscription to the project's findings topic, which the root
  makes in that decision as for an owner, apart from the goal's own
  room (`areas.md`, section 5). A routed or dropped finding
  is no one's to triage: its holder still reads by the rule, and it
  leaves Needs you.
- **A goal hears a finding** as news it may act on: the fix is a change
  like any, which claims it, `Fixes-finding: n` and its test where its
  proof needs one (`finding-proofs.md`, 3), or the goal returns it with
  why (`finding-acceptance.md`, 4).

## 7. Closing

- **Closed by proof,** never by a landing that names it:
  `finding-proofs.md` says how. A change claims a finding by
  `Fixes-finding: n` in its commits' trailers or its pull request's
  body, checked at its delivery; the claim's landing into the base
  makes it `claimed`; and its proof, recorded at its filing, closes it:
  a run, a flake's trials or a person's acceptance. A blamed red
  finding, filed by a tier's run under `wait: landed` or `wait:
  cleared` (`red-findings.md`, 3), is closed by a run that passes its
  tests, which clears it with or without a claim, and the landing that
  names it is named in that run's comments (`red-findings.md`, section
  6).
- **The forge's own keywords** would close its issue at the merge: an
  owned Forgejo's setup turns its closing keywords off
  (`../protocol/setup/README.md`, `CLOSE_KEYWORDS` empty); GitHub's
  per-repository setting, "Auto-close issues with merged linked pull
  requests", is named at adoption, with whether it is off. On GitHub,
  whatever it says, and on any other forge, a finding closed in the
  minute after a landing whose commits name it is the keyword's, and
  temper reopens it with a comment saying it closes once proved, until
  a check of whether the setting also stops a commit's keyword under a
  ref update says the reopening can go.
- **From a repository other than the home,** `Fixes #n` would name that
  repository's own issue n. There a change names a finding by the
  trailer `Fixes-finding: n`, which no forge reads; temper reads it in
  any member repository, and `Fixes #n` in the home alone.
- **A finding closed on the forge** by another hand is dropped in temper
  (section 3).

## 8. QA after landing

- **Marks:** a landing marks what a user can now do, by a `QA:` trailer
  in a commit it brought, or a `qa` label on a member's pull request.
  Only marked landings are tested.
- **The chooser,** named by the project's settings (usually the
  triager), hears each new mark once its landing is cleared, and
  chooses it or leaves it in the backlog of marks, from priorities and
  spend: `temper ctl qa choose` or its tool.
- **The pass:** a standing procedure of the forge's, `qa`, one per
  project, which starts a pass once a chosen, untested mark is on a
  cleared main, never two at once. A pass runs on the newest cleared
  main, and covers every chosen mark not yet tested; marks chosen while
  it runs wait for the next.
- **The tester** is the pass's delegate: an agent under the project's
  tester charter, untracked, with no forge effect and no grant to push,
  whose workspace is the cleared main, read-only. It uses the product as
  its users do, and writes down what it expects before trying each
  case. Its result is a report in the verdict contract: each case's
  outcome, and each finding with its reproduction, severity and area,
  in the QA report contract (`agent/charter.md`, 3): `cases`, each a mark's
  landing, what it expected, its outcome (`passed`, `failed`,
  `blocked`) and notes; and `findings`, each a title, a reproduction,
  a severity, an area and the mark it came from, each field within the
  contract's bounds.
- **Its findings** are filed (section 4) by the pass from the report,
  kind `qa`, and the triager routes them. The marks it covered are
  tested.

## 9. Effects, views and the store

- **Effects:** an issue created with labels (kind 8), an issue's labels
  set (kind 13, an edit), a comment (kind 7); no kind of its own, since
  the labels are made by setup (section 2), so no grant grows the
  stock's authority rows. skein's
  `CreateIssue` takes labels, and `Write::Labels { number, labels }`
  sets an issue's whole set of labels by name, `Write::CreateLabel {
  name, color }` makes one, `Exists` when the name is taken.
- **Views and acts** (`../client/ctl/tools.md`, a group `finding` and a
  group `qa`): `finding file`, `finding list`, `finding show`, `finding
  hand`, `finding route`, `finding backlog`, `finding drop`, `finding
  repair`, `finding blame`, `finding proof`, and a person's `finding
  accept` and `finding reject` (`finding-proofs.md`, 2 and 9); `qa
  marks --project PROJECT`, `qa choose LANDING`, `qa passes --project
  PROJECT`. They are the forge's requests `FileFinding`, `HandFinding`
  and `TriageFinding`, its subject `findings` and its read `Finding`
  (`../client/forge/records.md`), and the agents' `finding` tool
  (`agent/tools.md`), whose `defer` is the agents' alone, since a
  person holds no holding (`finding-holdings.md`, 6). Every `show` and
  `list` prints each holding's state (`finding-holdings.md`, 9).
- **In the store:** `Finding` (by its project and number), its holding
  an added member (`finding-holdings.md`, 10), `Mark` (by
  landing), `QaPass` (by its task), through the baseline's rules. A
  project keeps at most `forge.findings_per_project`
  (`../protocol/configuration/limits.md`): a filing past it erases the
  project's oldest finding that is `routed` or `dropped`, or cleared,
  never an uncleared red finding with a blame, filed under `wait:
  landed` or `wait: cleared` (`red-findings.md`, 2), and with
  none is refused, `the project's findings are full: K new`; a red
  filed under `wait: cleared` so refused is not filed, and one filed
  under `wait: landed` so refused waits on
  its tier's record (`red-findings.md`, section 7).
- **Settings:** the project's areas and its triager are kinds 12 and 13
  (`../protocol/configuration/settings-kinds.md`, 1). The issue's projection
  on or off, the chooser and the tester charter come with the issue and
  QA: until then, in the document's `landing` member, as `by` is
  (`landing-settings.md`, 1.1), `findings`, true or false (false by default).

## 10. Open questions

- **Severity and area by whom:** the finder's (the tester, the verdict)
  or only the triager's.
- **A review's follow-up as a finding** (the draft's kind `review`):
  filed by a review's verdict contract's follow-ups, or only by an
  agent's tool.

## 11. The world

Stories in the forge's world, the fake forge keeping labels and
reading them back: a verdict's flake filed as a labelled finding,
counted when seen again; a person relabelling one `state:backlog`,
read back; the triager routing one to a goal; a claimed finding closed
by its proof (`finding-proofs.md`, 15), and the forge's keyword closing
reopened before; a gate's failure matching only flakes rerun once; a QA pass on
the newest cleared main, its tester's report filed.
