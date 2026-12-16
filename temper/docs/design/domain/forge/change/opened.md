# A change opened from a pushed branch

A person pushes a branch and opens a change from it with one act, and
temper lands it as it lands a change an agent produced, under the same
rules: the act's request, the root's expansion of it into the person's
own change task, the change's first state, taking, and what the change
keeps and serves. Written from `../../../draft/archive/mechanical-changes.md`, sections 1 to 10
; what that draft leaves for later is `opened.md`, section 8's.

## 1. In one page

- **One work start,** `StartWork` with `from`, sent by `temper ctl work
  start --from BRANCH[@COMMIT]` (`../../../client/ctl/ways.md`, 1).
- **Its way** (`../../../draft/ways-only.md`, 4.5): the one named, or
  the first offered landing exit. The way owns the recipe, gates
  and destination. The person requests and funds the work, with no
  producing agent and no goal above a change they start at the root.
- **Taking** (4), its first state: it reads the source branch's head
  once, keeps it and makes the change's own branch at it; then it goes
  on as a change whose producer pushed that head.
- **Then any change** (5): its way, its gates, its trouble and its end
  are `README.md`, 2, and `drift.md`, 1, and `README.md`, 4's.
- **The pushed branch stays the person's:** nothing writes, holds or
  deletes it, and pushing it again changes nothing of the change.
- **Kept and served** (6): the change's row keeps its source and its
  kept head; its panel shows them.

## 2. The request

`StartWork` carries its usual project, words, values, dependencies and
optional way and repository (`../../../client/ctl/ways.md`, 1 and 4).
`from` gives the source branch, with `at` absent for the head when the
change takes it, or the commit meant, 40 or 64 lowercase hexadecimal
digits. It supplies `diff` to a way taking `diff`, a delegate exit's
through the project's landing exit first (3), otherwise `branch` to a
way taking `branch`. With no way named, use the first landing exit
`offer` names (`../../../protocol/way-file.md`, 4.4), never a delegate
exit taking `diff`, nor the default for words alone. With none,
refuse: ``acme offers no way that lands code you hand in``. There is no
landing branch in the request: the recipe's `into` decides it, `base`
being the repository's adopted landing branch (`../adoption.md`, 12).

Before a task or ref is made, judge the way's inputs (`../../ways/README.md`,
2). Check the source against the project and the forge:

- **Repository:** only among the adopted repositories a change may land
  into (not context, with the forge's `open` kind held). With several and
  none named: ``project P has several repositories, R1, R2: name one with
  --repository``; with none: ``project P has no repository a change lands
  into``; with a named one not among them: ``R is not a repository of
  project P``. With only one, none named means that one.
- **Source:** ``BRANCH is past the forge's N-byte name bound``; a copy or
  offer ref under the repository's prefix: ``BRANCH is a copy ref and
  cannot be used as a change source`` (3.1). Only an accept hands in a
  chat's commit. A missing ref or one not at the commit given when the
  change takes it is a failure of the started change (4), not a refusal
  of this request.

Its answer is a work start's: the task, way, source of the way and
ignored values, or the refusal's words. The same key gets the first
answer and starts nothing twice (`../../../client/ctl/ways.md`, 1).

## 3. The change it makes

- **Resolved and kept** as for a start with words alone
  (`../../ways/README.md`, 2, and `../../ways/values.md`, 1, and `../../ways/README.md`, 4 and 6): the handed change is the
  selected way's start, not a change built in its place. Apply the
  way's `into`, gates and landing rules, the floor and the person's
  work values as usual. A root keeps its resolved recipes. No producer
  run and no holding of the person's source.
- **Its words** are the start's TEXT, its title the first line. Its
  repository, base, title and way policy are the ordinary change
  parameters; parameter 19 gives the source (3.1). No copy link.
- **Admission and funding** are the work start's: the person's creating
  offer limits the task's authority, task allowance, depth and budget;
  the core judges the member and reserves the budget from the person's
  role's pool. Its reviews, resolutions and repairs may spend it. Core
  refusals travel whole. The change itself spends nothing.
- **A way taking `branch` rather than `diff`** starts the work's own held
  branch at the selected source commit in that repository. Check the
  optional commit against the observed head before making the held
  branch; keep the observation once, across restart. The held branch's
  catch-up base remains its ordinary landing base. Nothing writes,
  holds or deletes the person's ref. With no source the work starts
  its branch as it did before (`../../../protocol/way-file.md`, 4.4).
- **A delegate exit taking `diff`** (`../../../draft/land-first.md`, 3)
  lands the source first, as an accept does
  (`../../copies/offers.md`, 3.4): the act makes two roots of the
  person's in one batch, the project's landing exit's handed change
  from the source, resolved and kept as a start naming that way is, and
  the named way's start, depending on the change by its place in the
  batch, so it starts once the change has landed and is held where the
  change fails or closes. Both take the start's words. `--budget` or
  `--as-allowed` funds the way's start alone; the change takes the
  landing exit's start budget where its recipe sets one, and none
  otherwise. The answer is a work start's, naming the way's root. A
  start that gathers is refused, nothing made, since a gathering takes
  no dependency (jig's `domain/tasks/gatherings.md`, 2) and its goals
  come later: ``way `milestone` makes a milestone, which can't wait for
  your branch to land: offer it from a chat, or land the branch
  first``.

### 3.1 Parameter 19, the source

Bytes, `BRANCH` or `BRANCH:COMMIT`: the source branch's name, within
the forge's name bound, then, where `at` was given, a colon and the
commit in 40 or 64 lowercase hexadecimal digits. A branch name holds no
colon, so the value's last colon parts them. The start keeps it with the
change, `source`. A value in another form, or one beside parameter 3,
number parameter 11 of 1, or parameter 16, 17 or 18, refuses the
change's start as a malformed parameter.

A change with parameter 19 has no producing task. Its own branch is
`temper/<root>/c<task>`, named in its batch as a produced change's is
(`../branches.md`), and its first state is taking (4).

A source that is a copy's or an offer's ref, by its name's marker under
the repository's prefix (`../branches.md`), is refused in `StartWork`'s
`from` (2), and so is one in a parameter 19 that
no "Land this" made: only "Land this" opens a change from an offer
(`../../copies/README.md`, 2).

**A handed change** is the one "Land this" makes (`../../copies/offers.md`,
3): parameter 19 the offer ref at the offer's commit, and parameter 20,
a number, the copy holder's task, which no other change carries. Its
row keeps the offer's commit as `kept` from its first save, so taking
reads no source: it runs the finish job first where the offer asks
(`../../copies/offers.md`, 4), then makes its branch at `kept`.

## 4. Taking

- **Its own branch is held from admission:** the hold is taken as the
  task becomes active, before the branch exists (jig's
  `domain/tasks/holds.md`, 2).
- **Select:** it reads the source branch's head through the forge's
  reads, once:
  - the branch missing, it ends failed, `BRANCH is not in OWNER/NAME`;
  - with `at` and a head that is another commit, it ends failed,
    `BRANCH is at HEAD, not COMMIT: push it and open again`, HEAD in
    hexadecimal;
  - otherwise the head is kept on the change's row, `kept`, in the step
    that reads it, before any effect is sent.

  A change that ends here made no branch; its hold is released.
- **Make:** the change's effect that makes a branch makes its own branch
  at the kept head, under temper's identity. One found already at the
  kept head counts as made.
- **Taken:** the kept head is its pushed head, and it goes on as a
  change whose producer pushed it (`README.md`, 2): a head its landing
  branch already contains ends it with no change, in that section's
  words; any other opens its pull request at once, its title
  parameter 10, with no producer's result to wait for.
- **Never read twice:** once a head is kept, the source branch is never
  read again. A restart before the head is kept reads it, nothing having
  been kept; a restart after makes the branch again at the kept head,
  one found there counting as made, and one found at another head holds
  the change as its branch moved (`drift.md`, 1).
- **A read or a make that errors** is retried as the change's effects
  are, the wait counted against the change's stall bound from its
  entering taking, as its producing's would be (`repairs.md`). Past the
  bound, or at an error the forge's client gives up on, the change is
  held, its words `taking BRANCH: WHY`, BRANCH the source and WHY the
  error, and the hold reaches the person as a hold of a task they made
  does. Released, it resumes where it stopped, reading where nothing was
  kept and making otherwise, its stall counted afresh.
- **An outage is not such an error:** a read or a make that ends
  `Unavailable` or `Timeout` after the client's attempts, or
  `NotConnected`, puts its forge in an outage (`../keeping-up.md`, 5),
  and taking waits behind it as any step does (`../waits.md`, 2,
  *Behind an outage*): nothing holds it while the outage lasts, and at
  its end the stall goes on with what it had counted, its bound moved
  by the outage's gap. Only the other errors the client gives up on
  hold it.
- **Cancelled while taking,** it ends as a cancel does, its own branch
  deleted where it was made (`README.md`, 4); one not made only loses
  its hold.
- **temper's move, then temper's moves:** temper's identity made the
  branch, so its repairs', resolutions' and updates' pushes are the
  change's own, and a push to it by another identity is drift
  (`drift.md`, 1), as for any change. Drift reads heads and writers,
  not who authored the commits.
- **The pushed branch is never written, held or deleted.** Pushed again
  or deleted after the change kept its head, nothing of the change
  moves; to land a newer head the person opens another change.

## 5. Then as any change

- **Its way** is its project's at its first readiness
  (`../../landing.md`, section 1): under `turn`, it gates on what the
  rules covering its branch ask for, waits for its train, joins its next
  landing and lands when the branch contains its prefix
  (`../../landing.md`, section 3), a rule asking CI and up to date alone
  asking nothing a landing doesn't meet; under `queue`, CI at its head,
  its gates, its turn, its updates and its merge (`README.md`, 2).
- **The rules decide what it needs, unchanged:** a rule asking for an
  agent's review gets one, run under the review charter as any
  change's (`gates.md`, 1).
- **Trouble** (`repairs.md`): a conflict at prepare goes to a
  resolution, a red blamed on it or a review that says no to a repair,
  each an agent's run under the forge's change charter, within the
  change's bounds and its budget. Past them it is held, and the hold
  reaches the person.
- **Its end:** landed, its branch deleted as a landed change's is;
  cancelled, it leaves its landing as a cancel does
  (`../../landing.md`, 4.3) and its branch is deleted; failed, its
  branch kept for a person to read until its tree's root, the change
  itself, closes (`../branches.md`).
- **What the opener sees:** the act's answer, the change's task; then
  `change show`; the change among the project's changes in the changes
  view and `landing history`, shown as a produced change is; its news
  and holds in their inbox, as a task's they made.

## 6. Kept and served

- **Its row** (`../../../protocol/store.md`, 2, *A change's two parts*):
  `source`, the branch and the `at` named or none, kept from the start;
  `kept`, the head taking selected, none before; and the state `taking`.
  Each defaults to none, so a stored change reads as before: temper's
  store is a registered family, its version stays and nothing is
  patched (`../../../protocol/store-versions.md`, section 1).
- **Its panel** (`../../../client/forge/served.md`, 2): its step
  `taking` while it takes, and its source, the branch, the `at` named
  and the kept head, while it takes and after; none for a change with
  no source.
- **The client's wire** changes its layout for the new request and the
  panel's source and step, its version frozen
  (`../../../protocol/wires.md`, section 9): a client of the new
  layout meeting an engine of the previous one is refused by name at
  the hello, before any task is made. Engine and workers: nothing moves,
  no job runs and no worker is asked.

## 7. Testing

Focused and fuzzy suites alone (`../../../draft/archive/mechanical-changes.md`,
section 10, whose items are the stories):

- **The connector's world** (`temper/tests/engine/forge`), with a change
  made as the root makes it, parameter 19 given: taking, its failures,
  its restarts, its hold and its cancel, the pushed branch never
  written, and the change landing under `turn` and under `queue`, under
  the stock's rules, through a resolution and a repair; its fuzzy
  sequences under `turn` with the trains' combine as `merge` and as
  `squash`.
- **The engine's world** (`temper/tests/engine/domain`) and the root's
  own tests: the request's expansion, its refusals, and one story from
  the request to the change's pull request; an open sent again once its
  kept answer made room, answered unknown with no task made.
- **The forge domain's own tests** (`temper-engine-domain-forge`): a
  full table of opens' kept answers answering the next open, its oldest
  dropped, never a pending one; every expired answer dropped at once.
- **ctl** (`../../../client/ctl/testing.md`): the act's usage, its answer,
  its replay and its refusals.
- **Versions:** the client wire's version refused by an engine of the
  previous one.

## 8. Open questions

The draft's later steps, each drafted with the user
(`../../../draft/archive/mechanical-changes.md`, section 11): trouble back to
the opener rather than to a resolution or a repair; what may be opened,
by path set and role; a goal's branch as the target; out-of-band fixes
through the act; opening from the web's Changes page; and moving an
opened change to its branch's newer head.

Whether a second open of a branch a live change was opened from is
refused: under a new key, it makes a second change, as nothing refuses
it (3); only a resend under the first key opens nothing new (2).
