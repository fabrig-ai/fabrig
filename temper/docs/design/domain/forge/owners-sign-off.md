Contract: who may sign off a change of a project's `.temper/` and temper's method, and what counts as that sign-off; a project's owners, who rely on it as the guard of how their project runs, and the forge connector and the engine's root, which enforce it, depend on it.

# The owners' sign-off

Who may let a change of a project's `.temper/` land, and what counts as their word. The forge's map, [`README.md`](README.md), holds the read of `.temper/`, its revision and the check before landing.

- **In the file:** `[landing] sign_off`, a boolean of the home's
  `.temper/landing.toml` (`../../protocol/README.md`), on in the
  stock. The forge reads this guard
  at each step from the revision in force (the guards, `README.md`). Owners
  turn it off by a landing, and the change that turns it
  off is covered by the sign-off it turns off: it waits for an owner's
  approval as any covered change does, so whether a guard holds at all
  stays the owners' choice, made under the sign-off.
- **Without the file:** where the home's last good revision holds no
  `landing.toml`, the stock's sign-off holds, on;
  owners turn it off by landing a file
  that says so. Kind 4, which held it before, is retired.
- **In force wherever it is on:** on, it holds on each of the project's
  writable forges, the playground's included and one where no owner has
  an account, since an owner signs in temper (1): the sign-off alone
  decides, the owners' choice of whether the method's and `.temper/`'s
  changes wait at all (draft-9, 2026-12-01: a limit to forges where
  an owner has an account was only ever about who could sign). Where no
  person owns the project, a covered change holds (2). On is never
  refused.
- **What it covers:** a change into the landing branch of one of the
  project's writable repositories whose walk
  (the walk of its trees, `README.md`) touches any path under `.temper/`, hooks included, whether or not
  either tip holds method; or whose walk didn't read `.temper/` whole,
  where its head or its base's tip holds `.temper/`. The probe reads,
  beside method, whether each tip holds `.temper/`; where the sign-off is
  in force and either does, the walk is made, kept by its pair as the
  check's is, whatever method holds.
- **A covered change** also waits for one owner's sign-off (3): an
  approval on the forge by a person holding the project's owner role,
  counted as requirement 4 counts one (`change/README.md`): role owner,
  one person, `clean`, so temper's own update before the check keeps it;
  or an owner's approval in temper of the change's ask (1), at its
  head. An owner's request for changes at such a head, on the forge or as
  the ask's "cannot do it", repairs (3); temper's writer, an unmapped
  account, a service and a person of another role count for nothing.
  - **Under the queue,** it is waited for where a covering rule's
    approval is, the change waiting out of its queue while short.
  - **Under the turn,** each covered member's is judged as a rule's
    approval is judged for a member.
- **Not a rule:** it takes no rule's slot and no path set, and holds
  whatever the rules in force ask.
- **Off, the rules in force alone guard `.temper/`:** a rule by path
  naming `.temper/` is how owners ask for a person meanwhile, but for `ci.toml`, below.
- **`ci.toml` always waits for an owner:** a change covered by its
  `ci.toml` waits for one approval by a person holding the
  project's owner role, counted and waited for, under the queue and
  under the turn, as an approval is above, whatever the sign-off says,
  so that no landing by an agent alone removes or loosens a gate or a
  tier. A change covered by the method or by `.temper/` alone, and not
  by `ci.toml`, waits for one only where the sign-off is in force. It
  waits on every forge, the playground's
  included: an owner with no account there signs in temper (1), so the
  judgement refuses no `ci.toml` for want of one.
- **Where no person owns the project,** no one can sign: a covered
  change holds, and asks no one (2).

## 1. The ask

- **When:** at a step of a covered change that waits for an owner's
  sign-off, under the queue or before it joins a turn, where none counts
  at its head (3): the step opens the change's ask, unless one is open
  for that head.
- **What:** one person task, a delegate of the change's task, addressed
  to role 0 of the change's project, with jig's approval contract
  (`jig/docs/design/domain/people/README.md`): the state it
  asks about is the project, the repository, the change and its head,
  bytes the core compares and never reads, and its part the change's
  procedure. The procedure makes it, never the change's run, so jig
  admits it within the project's ceilings whether or not the change's
  own delegation reaches role 0, as it doesn't for a goal's change
  (jig's authority, *A procedure's approval ask*). Its words:

  ```
  Approve this change's landing as an owner?

  "TITLE" touches WHAT. Its head is HEAD, pull request #N.
  ```

  TITLE the change's title, HEAD its head at 12 hexadecimal digits, N its
  pull request's number, and WHAT the first that holds (a change with no
  pull request ends `Its head is HEAD, on BRANCH.`, BRANCH its own):
  `.temper/ci.toml, which decides the project's gates and tiers`;
  ``temper's method in .temper/: PATHS``; ``.temper/: PATHS``; or, where
  the walk didn't read `.temper/` whole, `more than temper could read
  through, so it may touch .temper/`. PATHS are the walk's first three
  changed paths there, in byte order, with ``and N more`` past them.
- **One at a time:** the change's row keeps its ask, `owner_ask`: the
  task's number and revision, the head it asks about and its opening,
  saved in the decision that learns the task's number. A step finds its
  open ask before it opens one: the link, else a live delegate of the
  change's task that is a person task with an approval contract whose
  state names this change, which it links; so a restart or a retried
  decision opens no second.
- **Withdrawn** in the decision that supersedes it, which clears the
  link and cancels the task, its reason saying which: a new head, from
  an update, a repair or a resolution; the change landing, ending, or
  leaving its landing for good; an approval on the forge counting first;
  no person owning the project (2); or the sign-off in force no
  longer covering it. A change that only leaves a
  turn and stays eligible, or is held for anything else, keeps its ask.
- **Out of the line:** a change waiting on its ask holds no queue place
  and no turn slot, as a change short of a sign-off waits out of its
  queue.
- **Its answer is news** for the change, which steps on it (3). The
  end of an ask the change cancelled is none.
- **Shown:** Needs you shows the ask as any person task with an
  approval contract, with the approve and "cannot do it" answers clients
  offer for one; no page changes. The change reports a `sign-off` wait
  naming the owners' sign-off and the ask, which
  `change show` prints in place of a queue place it doesn't hold
  (`../../client/ctl/README.md`).

## 2. Who may answer

- **At the take and the answer:** the root admits a take or an answer
  of an ask only from a person, not a service, holding role 0 in the
  change's project at that moment. Anyone else is refused as jig refuses
  a party the task isn't addressed to, before the task is held or
  answered: a party that took it and has since lost the role, a service
  holding role 0, and whoever a pass-up reached without it.
- **Through pass-up:** a stalled ask is offered on as jig offers any
  person task (`jig/docs/design/domain/people/README.md`), and
  the same check holds for whoever it reaches.
- **No person owns the project:** at a step that would open an ask, or
  that finds one open, where no person holds role 0 in the project, the
  change holds, with no ask open, its words ``no person owns project
  NAME, so no one can sign this change's landing, which touches WHAT;
  make a person its owner, then release``, NAME the project's and WHAT
  as the ask's. A release steps it again.
- **At admission:** the merge's judgement reads the change's sign-off in
  temper again, and counts it only while its person is a person holding
  role 0, under the queue and under the turn. One that no longer counts
  leaves the change short, and its next step asks again.
- **The guard stays the owners':** no agent, procedure, service or
  temper's writer on the forge can sign, so no landing by an agent alone
  loosens a gate.

## 3. What counts

- **Either:** an approval on the forge (above), at the head or one its clean
  updates led through; or an owner's approval of the ask's state, at
  exactly that head. A new head asks again. A change with no pull request
  has the ask alone.
- **Once:** jig admits an answer once, naming the task's revision, while
  the ask is live; one for an ask withdrawn is refused as ended, before
  it can sign or repair.
- **The approval is recorded** with the change: its person, the head it
  approved and the answer's time, a `SignOff` on the change's row,
  `owner_signed`, saved with it and cleared by a new head. It counts for
  this guard alone, never for a rule's approval, and the decision that
  admits the merge keeps it among the change's sign-offs as the forge's
  counted ones are kept (*Sign-offs kept at
  landing*, `change/README.md`), shown where they are. From the answer on, the change's
  panel shows it among its sign-offs, beside its approvals, and once
  the merge is admitted the sign-offs kept for it
  (`../../client/forge/README.md`, `signed`), so `change
  show` names who signed, at which head and when, before the landing
  and after it.
- **"Cannot do it"** is a request for changes: the change repairs, as an
  owner's request for changes on the forge repairs, its reason a
  `Repair` of its own, `owner`, at that head, the owner's words kept on
  the change's row beside it, `owner_words`, at most 4,096 bytes, cut at
  a character's end, as the check's fault keeps its words; its brief
  says an owner asked for changes to this landing in temper, at that
  head, and gives the words.
- **A request for changes wins:** at the same head, an owner's request
  for changes, on the forge or in temper, stands over an approval from
  either.
- **Under the turn:** a member's sign-off at its head, from either
  source, covers what that head brings to `.temper/`; a resolution that
  edits `.temper/` is a new head of its member, which asks again.
