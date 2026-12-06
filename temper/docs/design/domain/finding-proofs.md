# Finding proofs

Provisional, 2026-12-06, from `../draft/waits-and-proofs.md`, sections 7
and 10. A finding is closed by proof, never by an agent's act or by a
claim nothing checks: its proof is recorded when it is filed; a change
claims it in its commits' trailers or its pull request's body, checked
at the delivery; the claim's landings are carried into the base; and a
mechanical run, a flake's trials or a person's acceptance proves it
there, each outcome with an owner. Triage stays judgement, and so does
a drop (`findings.md`, 6). It replaces `findings.md`, 7's close on a
claim's cleared landing. Why each rule is so is in the draft's notes,
`../draft/waits-and-proofs.notes.md`.

## 1. In one page

- **A proof at filing** (2): `runs` for a red or a flake, `test` for a
  QA or review finding, `person` for feedback; the filer or triage may
  depart from it, with why.
- **A claim** (3): `Fixes-finding: N` in a change's commits' trailers or
  its pull request's body, with `Finding-test: N TEST` where its proof is
  `test`.
- **Checked at delivery** (4): at most 8 findings a change, one test a
  finding, a test in a repository whose gates or tiers list the tests
  they run; refused at the push's admission, in words the run can act
  on.
- **Two landings** (5): the claim's change, landed into its goal's
  branch or the base, and its integration, the landing into the base
  that carries it, through every enclosing landing. One current claim a
  finding; a revert ends it (6).
- **States by events** (7): `claimed` at the integration; closed once
  proved; back `new` to its owner when a proof fails.
- **Proved by a run** (8): the first judged run holding the integration
  whose enumeration lists the test and whose failures don't.
- **Proved by a person** (9): an acceptance in Needs you, raised to the
  project's owners after six hours.
- **A flake's rate and trials** (10, 11): its count of clean trials from
  Wilson's lower bound of its rate, frozen at the integration; trials
  run by the repository's `trial` hook at a pinned cleared revision,
  kept across restarts.
- **Every outcome's owner** (12), **read back from the forge** (13), **the
  store and the wires** (14), **the world** (15).

## 2. A finding's proof

- **Its kinds:**

  | Proof | Default for | What proves it | Evidence kept |
  |---|---|---|---|
  | `runs` | `red`, `flake` | a red: a run clearing it (`red-findings.md`, 6), as before; a flake: its trials (10, 11) | the run, or the trials |
  | `test` | `qa`, `review` | the first qualifying run listing its test and not failing it (8) | the source, the run and the test |
  | `person` | `feedback` | a person's acceptance (9) | the person and the instant |

- **Recorded at filing,** never derived from a claim: every filing sets
  it, its kind's default unless the filer names another. A filer may
  name `person` for a `qa` or `review` finding, or `test` for
  `feedback`, with why in a line (1 to 200 bytes of UTF-8, one line); a
  red or a flake keeps `runs`. A filing naming another proof is refused:
  `a KIND finding is proved by PROOF` (the kind's default, or the two it
  may take); a departure with no why is refused: `a proof other than
  KIND's default takes a why`. A filing naming its kind's default keeps
  no why. A verdict's, a QA pass's and a delivery check's filings take
  the default.
- **Named** by the `finding` tool's `file` (`agent/tools.md`), members
  `proof` and `proof_why`; `temper ctl finding file --proof PROOF --why
  WHY`; the forge's `FileFinding` (14).
- **Changed by triage:** `finding proof NUMBER PROOF WHY`, by its holder
  or a project owner (`areas.md`, 7), under the same rules, its why
  kept. Refused for a finding that is `claimed` or closed (7): `finding
  P/N is claimed: its proof is under way`.
- **Read as its kind's default** on a record that keeps none, a finding
  filed before this build.
- **Shown:** `finding show` prints `proof: PROOF`, with `, because WHY`
  where a why is kept, after its kind and severity; a finding's row
  carries it.

## 3. A claim

- **Its lines,** each a whole line, a trailing carriage return dropped:
  - `Fixes-finding: N`, N the finding's number in the project of the
    change's repository, in decimal digits alone, as the landing log
    reads it today (`red-findings.md`, 6);
  - `Finding-test: N TEST`, the test of finding N's claim: TEST, after
    one space, the rest of the line, 1 to `forge.tiers.test_id_bytes`
    bytes of UTF-8 with no control character, the test's id as its
    repository's gate and tier reports name it (`after-landing-runs.md`,
    3: a JUnit case's `classname.name`, or a line of a lines report).
- **Where:** in its pull request's body, the change row's `body` as
  today, and in the trailers of the change's own commits, in each
  member repository it delivers to: the commits its delivered head
  holds that the base of its check doesn't, the merge base of
  `refs/temper/landing` and the head, found as `forge/reds.md`, 5.2
  finds a check's base. A commit's trailers are its message's last
  paragraph as `temper-protocol-member-message` reads trailers.
- **`Fixes #n`,** in the home alone, names the finding whose issue is n
  (`findings.md`, 7), once findings have issues; until then it names
  none.
- **Counted once:** the same finding named twice, in one source or two,
  is one claim; a change claims at most 8, as the landing log keeps
  them (`after-landing-storage.md`, 1).
- **Its test's repository** is the one whose commit holds the
  `Finding-test` line, or the change's for its pull request's body.
- **Judged by its reviewer,** not by a run: whether the test reproduces
  the finding, and whether it failed before the fix, are the review's
  (the user, 2026-12-06).

## 4. Checked at delivery

- **At the push's admission** (`worker/checkouts-push.md`, 1, *Admitted
  first*): for a change's checked delivery, the worker reads the claim
  lines and the revert lines (6) of the change's own commits in that
  repository and sends them with its `admit` ask (14); the engine
  judges them with its pull request body's lines before it admits the
  push. A refusal is `unadmitted`, its words below, so the run reads
  `temper did not admit the push to BRANCH: the change's claims: WHY`
  and delivers again once it has fixed them.
- **In this order,** the first that fails refusing:
  1. a `Finding-test` line naming a finding no `Fixes-finding` line of
     the change claims: `Finding-test names finding N, which no
     Fixes-finding line claims`;
  2. more than 8 findings: `a change claims at most 8 findings; this
     one claims K: N1, N2, …`, cut at a number's end to the words'
     bound;
  3. a finding the project doesn't have: `finding P/N does not exist`;
  4. two different tests for one finding, across its commits and its
     body: `finding P/N is named with two tests: A and B`;
  5. a finding proved by `test` whose claim names no test: `finding P/N
     is proved by a test: name it in a line Finding-test: N TEST`;
  6. a test in a repository none of whose gates or tiers lists the
     tests it runs (8, *Its sources*): `finding P/N's test: no gate or
     tier of OWNER/NAME lists the tests it runs`.
- **Admitted,** the change's row keeps the claims, each finding with its
  test where its proof is `test`, and the reverted commits, replacing
  what an earlier delivery's admission kept. A `Finding-test` line for a
  finding proved otherwise is kept on no claim.
- **Not judged:** a save, a job's push and a design delivery send no
  lines, and their admission keeps what the row holds; a worker of the
  previous layout sends none, and the row keeps its body's claims alone,
  as before.
- **Not checked here:** whether the change's head lists the test (the
  draft's 7). A test no run lists is sent back after landing (8).

## 5. A claim's landings

- **Its change landing,** in the decision that first records the
  change's merge into its destination, wherever that is recorded
  (`forge/reds.md`, 5.7, *At its landing*): for each finding the row
  claims that is neither dropped nor closed (7), a new current claim,
  numbered one past the finding's count of claims, that count kept on
  the record. It keeps its change (task, pull request, repository), the
  branch it lies on, the destination, and its commits: the change's
  head and its landing's commit. Its test is the row's for that finding
  where the proof is `test`, none otherwise.
- **One current claim:** a later claim's change landing replaces the
  earlier claim. A run, a trial, a job's result or an answer naming a
  claim's number that is not the current one changes nothing.
- **Carried by each enclosing landing:** a change that lands the branch
  a claim lies on, a goal's closer landing its goal's branch or a
  milestone's closer landing its milestone's branch
  (`forge/branches-closer.md`, 1), the branch its row names as its
  source, carries the claim at its own landing, in that decision: the
  claim then lies on that change's destination, and its commits gain
  that landing's commit, at most 4 in all.
- **Its integration** is the landing into the base, the repository's
  landing branch (`forge/adoption.md`), that carries it: a change of no
  goal's own landing, or the landing of the last branch that carried
  it. It is kept on the claim with its commit and wall time, and the
  finding becomes `claimed` (7) and its proof starts (8 to 11).
- **Never integrated:** a claim whose branch is closed without landing
  lies there until a later claim replaces it; its finding stays as it
  is.
- **Read by a goal's acceptance** (`../draft/waits-and-proofs.md`, 8): a
  claim's change landing, before its integration, is what the
  goal's closer reads; this document records it and judges nothing
  of a goal.

## 6. A revert ends a claim

- **Read with the claims:** the worker sends, with a delivery's claim
  lines, each commit a commit of the change's own reverts by git's own
  line, `This reverts commit SHA.`, SHA 40 or 64 hexadecimal digits, in
  its message; the row keeps them, at most 16.
- **At the reverting change's landing,** in the decision of 5: each
  finding of the project whose current claim's commits hold a reverted
  commit loses its claim. One `claimed` goes back `new` to its owner
  (7), why `its claim was reverted by #M`, M the reverting change's pull
  request (`by change T` with none); one not yet claimed keeps its
  state, with no claim.
- **A closed finding stays closed:** proved or cleared, its failure
  again is filed anew, as a red's is (`red-findings.md`, 6).
- **At its own landing,** into whatever branch: a change that reverts a
  fix means to remove it, and carrying reverts through enclosing
  landings would need a record of them on every branch, which nothing
  else needs.

## 7. Its states

- **Moved by events alone:** `new` at filing; `routed` by triage;
  `claimed` once its current claim's integration lands, from `new`,
  `routed` or `backlog`; closed once proved. `backlog` and `dropped`
  stay triage's.
- **Closed is its evidence:** a proved finding keeps its proof's
  evidence (14) and its state, `claimed`; a red is closed by its
  clearing, which stays apart from its state (`red-findings.md`, 6).
  Closed, it is no one's to triage: the `findings` subject's and the
  `finding` tool's `mine` filter pass it over, so Needs you does too;
  its issue, where it has one, is closed with its evidence as a
  comment.
- **`claimed` is no one's to triage:** in that decision its live holding
  is settled, as one that left its holder (`finding-holdings.md`, 5);
  `hand`, `route`, `backlog`, `repair`, `escalate` and `proof` are
  refused for it, `finding P/N is claimed: its proof decides it`;
  `drop`, with its reason, and `blame` stay.
- **Back `new` to its owner:** a proof that fails, a revert (6), or a
  person's rejection sends a finding back `new`, its goal none, its
  holder by `areas.md`, 4's rule, with why kept as a hand-off's is, its
  hander none, and its holding started (`finding-holdings.md`, 3, *sent
  back*), as `red-repairs.md`, 5.3 sends a red back. Its claim goes with
  it; its proof stays.
- **Nothing moves a dropped or closed finding** but triage: a run, a
  trial or an answer for one changes nothing.

## 8. Proved by a run

- **Its sources:** at the integration, the claim keeps the names of its
  test's repository's gates and tiers whose reports list the tests they
  run (*Its enumeration*, below), as the settings in force then give
  them. With none, the finding goes back `new` at once, why `no gate or
  tier of OWNER/NAME lists the tests it runs`; and so does one whose
  claim names no test, its proof having become `test` after the claim
  was made, why `its claim names no test`.
- **Its enumeration:** what a run's report lists as run. A JUnit report
  enumerates its test cases, each one with no `skipped` element, by its
  id (`after-landing-runs.md`, 3), passed, failed or errored; a lines
  report enumerates nothing, its lines being failures. Read for a
  passing run as for a failing one, wherever a claim waits on its
  source, within the forge client's `answer_bytes`; a read cut there
  enumerates the cases it holds whole before the cut.
- **A qualifying run:** a judged run of a source on a revision holding
  the integration: a tier's judged run whose range ends at or after the
  integration's landing (`after-landing.md`, 5), or a landing gate's run
  whose candidate's base holds it (`landing-proof.md`, 2), by the landing
  log's order of the base, else by the forge's compare.
- **It judges, in the step that keeps the verdict,** after the run's
  clearing (`red-findings.md`, 2, *In order*):
  - its enumeration lists the test and its failures don't: **closed**,
    the evidence the source, the run's number, the test and the instant;
  - its failures list the test: back `new`, why `its test TEST failed
    in SOURCE run N`;
  - its enumeration, read whole, doesn't list it: that source has
    **missed** it, kept on the claim; once every source has missed it
    or is gone, back `new`, why `its test TEST is not in SOURCE run N`,
    the last run that missed it, or `its tier SOURCE is gone` where the
    last source was;
  - a many run, a run enumerating nothing, or a cut read not listing
    it judges nothing: the source's next qualifying run does, as a red
    waits (`red-repairs.md`, 5.2).
- **Gone:** a source a start no longer configures
  (`after-landing-runs.md`, 1, *A tier no longer run*), at that start.
- **A red's `runs`:** its proof is its clearing (`red-findings.md`, 6),
  with or without a claim. A `claimed` red that the first enumerated
  judged run of its tier holding the integration still fails goes back
  `new`, why `TIER run N still fails K of its tests after its claim
  #M`; where that run judges it at a goal's end too
  (`red-repairs.md`, 5), that judgement's why stands, once.

## 9. Proved by a person

- **Asked at the integration:** of the finding's filer where a party
  filed it and holds a role in the project still, else of the project's
  owners (role 0). The ask keeps the claim's number, whom it asks, its
  instant and whether it is raised.
- **In Needs you:** the forge's `findings` read with `mine`
  (`../client/forge/records.md`, 7) lists each ask, whatever `state` it
  filters, for the party asked, and for a party holding role 0 where
  the owners are asked or it is raised, as a card asking `Does #M fix
  finding P/N: TITLE?`, M the claim's pull request, with **Accept** and
  **Reject**, a reject taking a reason (`../client/pages/needs-you.md`,
  1). Each finding row carries its proof, claim, ask and evidence (14).
- **Raised after six hours** unanswered, as an unheard holding is
  (`finding-holdings.md`, 8): the forge keeps its due instant beside
  the holdings' backstop's, and raised, the ask is the owners' too,
  then theirs to answer, as any raised item is.
- **Answered** by the card, `temper ctl finding accept NUMBER` or
  `temper ctl finding reject NUMBER WHY`, the forge's `AnswerFinding`
  (14), by the party asked or a project owner. Refused for another
  party, `finding P/N's acceptance is PARTY's`; for a finding no ask
  waits on, `finding P/N awaits no acceptance`; and for a page's
  answer naming a claim that is no longer current, `finding P/N's
  claim changed: read it again`.
- **Accepted:** closed, its evidence the party and the instant.
  **Rejected:** back `new` (7), the answer's words its why.
- **Also asked** of the owners where a flake's rate is unknown (10) or
  its trials could not run (11), its card saying why.

## 10. A flake's rate

- **Its rate** is its runs failed over its opportunities, counted on
  its record from its filing until its claim's integration, then
  frozen. Its filing is the first of each: 1 failed of 1.
- **An opportunity,** after its filing:
  - a flake of a tier: an enumerated judged run of that tier whose
    enumeration lists every one of its ids, failed where any of them
    failed in the run, before or at its rerun;
  - a flake of a delivery's check (`forge/reds.md`, 5.8): a check's
    report from its repository naming its key, passed or refused,
    failed where the key is `failed` or `flake` there. At each check's
    start, the reds' answer (`forge/reds.md`, 5.4) also names the keys
    of the project's check flakes of that repository whose rate isn't
    frozen, which the worker writes to `temper/watch`, and the check
    reports each it ran as it reports a red's key (14).

  Each run's or check's identity counts once. A many run, or one
  listing none of its ids, counts nothing; `seen` is counted as
  before, apart.
- **Its count** is the fewest clean trials that a flake failing at its
  rate's lower bound passes by luck less than 5% of the time: the
  smallest k with (1 − p)^k < 0.05, p Wilson's lower bound at 95%
  confidence (z = 1.96) of failed over opportunities. One failure in 2
  runs asks for 31 trials, 10 in 100 for 53, 33 in 100 for 11, and 1 in
  1 for 13. Step code computes it in integers or fixed point, giving
  those four.
- **Unknown,** with no opportunity kept (a flake filed before this
  build): its proof becomes a person's acceptance of the owners (9),
  why `its rate is unknown`.

## 11. A flake's trials

- **Pinned** to the first landing into the base, at or after the
  integration, whose verdict is cleared (`after-landing.md`, 5.3): its
  commit, kept on the loop's record once it is cleared.
- **A trial job:** a worker job of the flake's repository, checked out
  at the pinned commit, runs the repository's `trial` hook once per
  trial, a fresh process each, given the flake's source and ids. One
  such job runs at a time per repository, the oldest claim's first. A
  job runs trials until the count is reached, a trial fails or can't
  run, or its deadline, the project's hook ceiling
  (`../protocol/hooks.md`, 2.3), leaves no room for one more trial's
  time.
- **A trial's exit:** 0 passed; 3 can't run here, the repository's own
  tooling saying its budget or the revision can't take it; anything
  else, or a trial past its time, failed, its output's tail, at most
  2,048 bytes, its log. Each trial's CPU, user and system, the worker
  measures.
- **Kept across restarts:** the pinned commit, the count, the trials
  passed and the CPU spent, added in the decision on each job's result;
  a job lost with a restart is started again from what is kept.
- **Its outcomes:**
  - the count reached: **closed**, the evidence the count, the pinned
    commit and the CPU spent;
  - a trial failed: back `new` (7), why `trial K failed at COMMIT`, its
    log kept on the loop's record and in its owner's news;
  - can't run, or a job failing before its first trial (no hook, a
    checkout that can't be made): the first time, the loop waits for the
    next cleared landing after its pinned one and pins there; the
    second, its proof becomes a person's acceptance of the owners (9),
    why `its trials could not run: WHY`;
  - the job's deadline: the next job goes on.

## 12. Every outcome's owner

| Outcome | Then |
|---|---|
| a qualifying run lists the test, not failed | closed (8) |
| the test failed in a qualifying run | back `new` to its owner: `its test TEST failed in SOURCE run N` |
| the test absent from every source's run | back `new` to its owner: `its test TEST is not in SOURCE run N` |
| its tier removed | back `new` to its owner: `its tier SOURCE is gone` |
| no source lists its tests | back `new` to its owner at the integration |
| a many run, or one enumerating nothing | the source's next qualifying run judges it (8) |
| a person's acceptance unanswered | in that person's Needs you, raised to the owners after six hours (9) |
| the person answers no | back `new` to its owner, the answer's words as why |
| a flake's rate unknown | a person's acceptance of the owners (10) |
| a flake's trial fails | back `new` to its owner with that trial's log (11) |
| a flake's trials can't run, twice | a person's acceptance of the owners (11) |
| its claim reverted | back `new` to its owner: `its claim was reverted by #M` (6) |

## 13. Read back from the forge

Where a finding has an issue, once issues are built
(`findings.status.md`):

- **`state:claimed`** is written as the other states are
  (`findings.md`, 2).
- **A person's `state:` label** moving a finding into or out of
  `claimed` is written back, since only events move it.
- **A person closing its issue** is a drop, as today (`findings.md`, 3),
  but for a close in the minute after a landing that names it, the
  keyword's, which is reopened with a comment saying it closes once
  proved (`findings.md`, 7).
- **A person reopening a proved finding's issue** makes it `new` again,
  as a reopened issue does today, its evidence kept as history.
- **Its evidence** is commented on the issue as it closes.

## 14. The store and the wires

Each member is added with a default
(`skein/docs/design/data/codec/README.md`, 3), so no version moves.

- **`Finding`** (`findings.md`, 2) gains its proof, with its why; its
  count of claims and its current claim (5): change, pull request,
  repository, branch, commits, test, integration, sources and missed
  sources; its rate (10); its trial loop (11): claim, pinned commit,
  count, passed, CPU, the job in flight, whether it has waited, the last
  failed trial's log; its ask (9); and its proof's evidence. Absent,
  each reads as a finding filed before: its kind's proof, no claim, no
  rate, no loop, no ask, not proved.
- **`FindingState`** gains `claimed`, an added variant.
- **A change's row** gains its claims and its reverted commits (4).
- **The worker's wire:** `Admit` (`worker/checkouts-push.md`, 1) gains
  its claim lines and reverted commits, none by default; the reds'
  answer (`forge/reds.md`, 5.4) gains the watched keys, none by
  default.
- **The forge's requests:** `FileFinding` gains the proof and its why;
  `TriageFinding` gains the act `proof`; `AnswerFinding` is new. The
  client wire's finding row and detail gain the proof, the claim, the
  ask and the evidence, added fields in the client's next layout,
  unbridged (`../protocol/wires.md`, 9).
- **The host tools' contract:** the `finding` tool's `file` gains
  `proof` and `proof_why`, and its act `proof` is new, in a contract
  version of its own (`../protocol/wires.md`, 7).
- **The repository's hooks** gain the moment `trial`
  (`../protocol/hooks.md`, 2).

## 15. The world

Stories in the forge's world and the engine's domain world, with the
fake forge and fake workers:

- a `qa` finding claimed with a test, `claimed` at its integration and
  closed by the first enumerated run listing that test passed; the
  same failing, and the same with the test absent from the run, each
  sent back `new` with its why;
- a claim lacking its test, or naming nine findings, or two tests for
  one finding, refused at the push's admission;
- a claim carried through a goal's landing into a milestone's branch
  and the milestone's into the base, integrated there alone;
- a later claim replacing an earlier one, the earlier one's run
  changing nothing;
- a revert of the claim's change sending a `claimed` finding back;
- a person's acceptance closing a `person` finding, a rejection sending
  it back, and its silence raised after six hours;
- a flake claimed, its rate frozen at the integration, its count from
  Wilson's lower bound, its trials run to that count and closing it, a
  failed trial sending it back, and its trials resumed across a
  restore;
- a check's flake counting its opportunities from watched keys.

## 16. Open questions

- **A test the change's head doesn't list,** refused at delivery in the
  draft's 7, needs the delivery's message in the check that lists the
  head's tests, which runs before the delivery's commit is made.
  Default: a run that doesn't list it sends the finding back after
  landing (8).
