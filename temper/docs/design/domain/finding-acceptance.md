# Finding acceptance

Provisional, 2026-12-07, from `../draft/waits-and-proofs.md`, sections 8
and 13. A finding routed to a goal is part of what the goal accepted:
it starts no holding there, the goal's brief lists it under "Findings
you fix", and the goal's closer lands the goal's branch only once each
such finding is claimed by a change that branch holds, or returned by
the goal with why. The proof comes after the landing and is the
finding's own wait (`finding-proofs.md`): the goal never waits for it.
Why each rule is so is in the draft's notes,
`../draft/waits-and-proofs.notes.md`.

## 1. In one page

- **Routed, not held** (2): a route, a repair, a goal made for it or a
  red filed under `wait: cleared` starts no holding at the goal.
- **Findings you fix** (3): a section of the routed task's brief listing
  each with its kind, title and proof, saying how to meet the check.
- **Returned** (4): `finding return`, the routed goal's act, sends one
  back `new` to its owner with why.
- **The acceptance check** (5): the closer's, before its land step and
  before it reports; failing, it holds the closer, escalated to the
  goal; checked again as work lands or a routed finding is written; a
  release lands without it, each finding left back to its owner.
- **Kept with its head** (6): the land step's change merges only at a
  head its closer's check passed on.
- **Fenced at the land step** (7): a finding routed later is judged at
  the goal's end.
- **One edge, one direction** (8); **the store and the wires** (9);
  **the world** (10).

## 2. Routed, not held

- **No holding:** a finding routed to a goal, by `route`
  (`findings.md`, 6), by `repair` (`red-repairs.md`, 4), by a goal made
  for it, or as a red is filed under `wait: cleared` (`red-findings.md`,
  2), has no task holder while it is `routed`. In the decision that
  routes it, a live holding it had elsewhere is settled
  (`finding-holdings.md`, 5) and none is started; its record keeps its
  holding of no task, its generation unmoved.
- **The news stays** a wake: `findings.md`, 6's news to the goal,
  through the subscription the root makes in that decision
  (`forge/topics.md`, 1.1). Nothing else reminds the goal: jig reminds
  no holding, the backstop signals none (`finding-holdings.md`, 8), and
  `finding defer` of a routed finding is refused as one no task holds
  (`finding-holdings.md`, 6).
- **Why no holding:** a holding asks its holder to settle or defer it,
  and a goal's deferral of what its own landing fixes is the circle of
  `../draft/waits-and-proofs.md`, 2. The goal's acceptance replaces it:
  the closer, not a reminder, is what the finding waits on.

## 3. Findings you fix

- **Which runs:** every run that starts from a brief, of a task that is
  the `goal` of at least one finding in `routed` state that is not a
  cleared red (`red-findings.md`, 6). A run that resumes has no brief.
- **Its form:** a forge brief section (jig's
  `domain/engine/briefs.md`, 1.4), named `findings`, beside the forge's
  others (`forge/README.md`, 2): the opening line, a line a finding,
  oldest number first, then the closing line:

  ```
  Findings you fix: your goal lands only once each is claimed by a change it lands, or returned with why.
  finding 2/276: qa, high, proof test: Pin Ask chat's start defaults
  finding 2/280: red, high, proof runs: Red after landing on main: tier slow
  and 3 more.
  A change claims finding N with a line Fixes-finding: N in its commits' trailers or its pull request's body, and names its test with Finding-test: N TEST where its proof is test; the finding tool's return act, with its number and why, returns one to its owner.
  ```

  The claim's lines are `finding-proofs.md`, 3's.

  A finding's line is `finding P/N: KIND, SEVERITY, proof PROOF:
  TITLE`, PROOF as `finding-proofs.md`, 2 reads it, TITLE whole, each
  line cut to 256 bytes at a character boundary as a holding's line is
  (`finding-holdings.md`, 2).
- **Its place:** required, planned with the forge's other sections at
  their priority. It is never cut mid-line: past its bound, the forge's
  section bound as the others take theirs, it keeps whole finding lines
  oldest first, then `and K more.`, K the lines it left out, and its
  opening and closing lines always. Read from the forge's findings
  records alone, in the planning step, as the forge's other sections
  are.
- **What it offers:** nothing to hear or settle. It is the goal's
  knowledge of the check, so a goal pinned to a charter revision older
  than the check learns it from its brief.

## 4. Returned

- **`finding return`,** an act of the `finding` tool (`agent/tools.md`,
  7): `{"act": "return", "number", "why"}`, `why` as `hand` takes it,
  1 to 200 bytes of UTF-8 on one line. By the task the finding is
  routed to, alone: a goal hands back what it accepted with why, where
  `hand`, which needs an area, stays its owner's (`areas.md`, 7).
- **Refused,** in this order, the first that fails, marked an error and
  the run going on:
  1. a finding the project lacks, in the words `hand` refuses it with;
  2. `finding P/N is not routed to you: it is STATE`, STATE its state's
     word, where it is not `routed`;
  3. `finding P/N is routed to task G, not to you` where it is routed to
     another task.
- **Its effect,** in one decision: the finding goes back `new` to its
  owner by `areas.md`, 4's rule, whether or not it has an area, its goal
  none, its why kept as a hand-off's is with the returning task as its
  hander, and its holding started at its owner (`finding-holdings.md`,
  3, *sent back*). Its current claim stays: a fix the goal's branch
  already holds still integrates and moves it (`finding-proofs.md`, 5
  and 7). A returned red keeps its blame and leaves its repair record
  as a red sent back at a goal's end leaves it (`red-repairs.md`, 5.3).
  The answer: `Returned finding P/N; it is HOLDER's.`, HOLDER as
  `areas.md`, 4 names it.
- **Wakes the closer:** a return is a write that moves no branch, and
  is checked against the goal's acceptance in its decision (5,
  *Checked again*).
- **Its contract:** `return` is one more value of the `finding` tool's
  `act`, a layout change of its line, so the host tools' contract moves
  one version, kept with its text, and each kept version from the floor
  whose `finding` line differs has its adapter, which hands the old
  call on unchanged, since every act an older contract names is a
  current one (`../protocol/wires.md`, 7). `temper ctl` has no `return`:
  a finding is routed to a task, never to a party.

## 5. The acceptance check

- **The closer's** (`forge/branches-closer.md`, 1): made where the
  closer reads afresh before a land step is made, once containment
  reads not contained, and before it reports where it makes no land
  step, the base holding the goal branch's tip or the goal holding no
  goal branch; whether the close step ran or was skipped. It comes
  after the `Left:` hold (*What its goal's report leaves holds it
  first*), and is judged on the forge's records alone, with no read of
  the repository.
- **Its set:** the findings routed to the goal at that moment, each in
  `routed` state naming the goal, at most `forge.findings_per_project`.
- **Passes** when each finding of its set:
  - is no longer `routed` to the goal: returned (4), routed elsewhere,
    put in the backlog, dropped, or `claimed`; or
  - has a current claim lying on the goal's branch, in its repository:
    its change landed into that branch, or a landing carried it there
    (`finding-proofs.md`, 5). The goal's held branch moves only by its
    own recorded writes, forward (`forge/change/drift.md`, 1), so every
    head read after that landing holds the claim's change; a revert
    ends the claim (`finding-proofs.md`, 6), and with it the pass; or
  - is a red already cleared (`red-findings.md`, 6), whatever its
    triage state.

  For a goal with no goal branch, a claim's change lands into the base,
  so its finding is `claimed` there and leaves the set by the first
  rule.
- **Kept on the closer's row** (9): where it stands, `unchecked`,
  `passed`, `held` or `released`; the head it was made on, the goal
  branch's tip containment read or the land step's change's head (6),
  none with no goal branch; its set; and the findings it left.
- **Failed, held:** the closer holds, as its `Left:` hold does, and the
  hold escalates to the goal as the closer's holds do. Its words, cut
  to the hold's bytes, the list cut at a finding's end with `, and K
  more` and the last sentence kept:
  `the goal's routed findings are neither claimed nor returned: finding
  2/276, finding 2/280. Claim each with a change that names it, and its
  test where its proof needs one, or return it with why.`
- **Checked again** with no release asked of anyone:
  - *by the forge,* in each decision that writes a finding of a held
    check's set or routed to its goal (a return, a route elsewhere, the
    backlog, a drop, a red's clearing), or records a change's landing
    into the goal's branch (its claims, `finding-proofs.md`, 5): the
    forge judges the check again on its records; passing, it keeps
    `passed`, the head unchanged, and asks the deployment's release of
    the closer's hold at its revision (jig's `domain/tasks/changes.md`;
    `domain/connectors-procedures.md`, 1.3), so the closer steps as
    after any release and goes on. Still failing, the hold stands, its
    words as they were;
  - *by the closer,* as it reads afresh once new work has ended
    (`forge/branches-closer.md`, 1, *New work waits for, and reopens,
    the steps*), and at a measurement of its hold (jig's
    `domain/tasks/lifecycle-holds.md`, 1), which judges it again and
    holds again, with words naming what is left now, where it fails.
- **Released:** a release of the hold while its row says `held` lands
  without it. In that step's decision each finding the check left
  still `routed` to the goal goes back `new` to its owner as a return
  sends it (4), its hander none, why `goal G landed without it`; the
  check stands `released`, and the closer checks no more in its life,
  as one release of the `Left:` hold is final. A release that follows
  the forge's own (above) finds `passed`, and sends nothing back.
- **Why any party's release:** the draft makes the override a person's;
  jig's release names no releaser to a procedure, so the closer can't
  tell its goal's release from its person's. The goal's release sends
  each finding left back to its owner, as returning each would, so
  nothing is lost, and the goal's charter leaves the release to its
  person (`../draft/waits-and-proofs.status.md`, Design departs).

## 6. Kept with its head

- **The land step's change merges only at a head its closer's check
  passed on,** or once the check stands `released`: a requirement of
  that change's landing, judged where the owners' sign-off is
  (`forge/temper-dir.md`, 5; `forge/change/gates.md`), for the change
  the closer made as its land step alone.
- **A new head** (`forge/change/drift.md`, 1, *On its requester's held
  branch*) leaves it unmet: the change waits, as for a sign-off, its
  wait's words `its goal's acceptance at HEAD`, HEAD 12 hex digits, and
  the forge makes the closer due in that decision. The closer judges
  its check again, on the set the land step fenced (7): passing, it
  keeps that head and the change goes on; failing, it holds (5).
- **Why at the merge:** a landing takes a new head while its closer
  waits for it, from new work, a design delivery or the closer's own
  close step, and may merge before the closer next steps; a revert
  among new work ends a claim the first check passed on.

## 7. Fenced at the land step, and the goal's end

- **Fenced:** each land step's making keeps the set its check judged,
  and that landing's check, at every head it takes, judges that set
  alone. A finding routed to the goal after the land step is made is
  not in it; a later land step's check takes the set afresh.
- **At its task's end,** where `red-repairs.md`, 5.1 judges each routed
  red as before, each other finding still `routed` to the task:
  - ended done, with a current claim: stays, its claim's integration
    moving it (`finding-proofs.md`, 5 and 7);
  - otherwise back `new` to its owner as a return sends it (4), its
    hander none, why `routed after goal G's landing` where the task
    ended done, `task G was cancelled` where cancelled, `task G failed`
    where failed.
- **A red filed under `wait: cleared` after the branch landed** reaches
  the goal while it lives, its repair going into the base as the
  goal's charter says, and is judged at its end as `red-repairs.md`, 5
  says.

## 8. One edge, one direction

The finding waits for the goal's landing, and nothing at the goal waits
for the finding: proof comes after the landing, and a proof that fails
sends the finding back to its owner (`finding-proofs.md`, 7), never to
the ended goal. So the circle of `../draft/waits-and-proofs.md`, 2
cannot form.

## 9. The store and the wires

- **The closer's row** (`forge/branches-closer.md`, 1, *On its row*)
  gains its acceptance as an added member of the store's registered
  family: where it stands, `unchecked` by default; its head, none by
  default; its set and the findings it left, none by default. A row
  stored before reads `unchecked`, so a goal live at the redeploy has
  its routed findings checked at its close
  (`../draft/waits-and-proofs.md`, 13).
- **A finding's record** gains nothing: a return writes its state, goal,
  why and hander as a hand-off does.
- **The host tools' contract** moves one version for `return` (4).
- **The brief section** `findings` is the forge's own kind, carried to
  the assignment as its others are.

## 10. The world

Focused and fuzzy suites only, in temper's engine domain world
(`temper/tests/engine/domain/`), its forge routes beside the closer's
and the findings':

- a goal's closer held with a routed finding unclaimed, the escalation
  naming it;
- landing once a change claims it, or once the goal returns it, with no
  branch moved;
- a release landing without it and sending it back, why `goal G landed
  without it`;
- a finding routed after the land step judged at the goal's end;
- the goal's brief listing it under "Findings you fix" with how to meet
  the check, and no holding started;
- a cleared red routed to it needing no claim;
- a land step taking a new head checking again.

## 11. Open questions

- **A person's release alone:** carrying who released to a procedure
  (jig's `domain/tasks/lifecycle-holds.md`, 1) would let a goal's own
  release check again rather than land without it. Not for now (5,
  *Why any party's release*).
