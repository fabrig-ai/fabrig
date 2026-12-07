# The guards in force

Provisional, 2026-12-07, from `../../draft/project-as-code.md`, section
5 (its part 4). What a change into a landing branch is judged by, its
landing rules, the owners' sign-off, the classes and path sets and the
rules by path, and where each comes from: the home's `.temper/` at its
landing branch's last good revision, never the change's own. How that
revision is read and kept is `temper-dir.md`, 3; the sign-off's ask and
who may answer it, `temper-dir.md`, 5.

## 1. What they are

- **The project's landing rules:** `[[rules]]` of the home's
  `.temper/landing.toml` (`../../draft/project-as-code.md`, 4.1), each
  a rule as kind 2 holds one (`change/gates.md`, 2).
- **The owners' sign-off:** its `[landing] sign_off`, on in the stock
  (`temper-dir.md`, 5).
- **The classes and path sets:** `.temper/ways.toml`'s (`attention.md`,
  6).
- **The rules by path:** `[[defaults.rules]]` (`../ways/README.md`, 3).
- **From the home's last good revision** (`temper-dir.md`, 3), each of
  them. Kinds 2 and 4 stand in for a revision that holds no
  `landing.toml`, until those kinds retire (`../landing-settings.md`,
  1.1). The deployment's rules, kind 1, hold over the project's as
  before (`change/gates.md`, 2).

## 2. Never the change's own

- **No guard from a change's trees:** none is read from a change's
  head, a goal's branch or a copy's tree. A change touching `.temper/`
  is judged by the guards in force as any change is.
- **So a loosening meets what it loosens:** a change that lowers a
  rule or turns the sign-off off waits for the rule and the sign-off it
  would loosen, and lands under them once they're met; one that narrows
  a class has its own agents' questions judged by the class in force.
  Once it lands, the revision it brings is the guards in force for
  every change after it, itself never.
- **Its trees still say what it is:** its form is checked before it
  lands (`temper-dir.md`, 4), what it touches is its walk's
  (`temper-dir.md`, 4 and 5; `tree-walk.md`), and its hooks run from its
  own branch (`../../protocol/hooks.md`, 3). None of these is a guard.

## 3. When each is read

- **The rules and the sign-off at each step** of a live change, as a
  stored rule is (`change/gates.md`, 3): a revision a landing moves
  holds a live change from its next step, and lets one go there too.
  The step that decides a merge reads them afresh, so no merge is
  decided under a revision that has since moved.
- **The classes at each judgement** (`attention.md`, 6); **the rules by
  path and a way's work classes** as the work's start recorded them
  (`../ways/README.md`, 9).
- **Nothing kept outlives its revision:** what a step judged under one
  revision's rules or sign-off, a kept pass among it (`temper-dir.md`,
  4), is judged again at a step under another's, and a merge's check in
  flight under the one admits nothing under the other. So a change
  found uncovered while the sign-off was off waits for an owner at its
  first step after a landing turns it on. A kept probe stands: pinned to
  its commits, it says what their trees hold, which no revision moves;
  only what was judged from it is judged again.
- **An ask the sign-off no longer needs** is withdrawn at the step that
  finds it so, the sign-off off in force and the change not covered by
  `ci.toml` (`temper-dir.md`, 5.1).

## 4. A moved revision steps live work

- **When:** a revision taken (`temper-dir.md`, 3) that gives the
  project rules or a sign-off other than the one before.
- **What:** each live change of the project is stepped, as a stored
  rule's change steps it (`change/gates.md`, 3), and the project's
  changes and approvals are marked for the clients. So a change a
  lowered rule or a sign-off turned off no longer holds goes on with no
  news of its own, and one a raised rule now holds says so at once.
- **Nothing else:** a revision whose rules and sign-off are the same
  steps no change for them.

## 5. Why

- **No change votes under the guards it writes,** so no agent's landing
  loosens a guard unseen: the guard a change would loosen judges it,
  and the sign-off, on in the stock, puts an owner before every change
  of `.temper/` while it's on, the one turning it off included.
- **Turned down:** the guards as the deployment's settings, or as the
  project's last stored settings. Either takes the project's method out
  of its code, which a landing changes and a person reviews.

## 6. Upgrades

- **No stored form and no wire moves:** the rules and the sign-off are
  read from the revision already stored (`temper-dir.md`, 3), kind 4's
  member is kept as it is for a revision holding no `landing.toml`, and
  a kept pass or probe is working state, never stored.

## 7. Testing

- **Focused,** in the forge domain's crate: the sign-off read from the
  revision in force, on in the stock, off where its `landing.toml` says
  so, and kind 4's where it holds none; a moved revision whose rules or
  sign-off differ steps each live change of the project, and one whose
  don't steps none; a pass kept while the sign-off was off holds no
  change once a revision turns it on.
- **In temper's world,** over the fake forge:
  - a change lowering the base's `landing.toml` rule waits for the
    approval the base's rule asks, and lands once it's given;
  - a change turning `sign_off` off waits for an owner's sign-off and
    lands once given, and the next change touching `.temper/` then
    lands with no ask;
  - a rule landed on the base holds a live change at its next step,
    and one lowered there lets a waiting change land with no news of
    its own.

## 8. Later

- **The rules by path at each step,** as the rules by branch are, once
  the two are one kind of rule (`../../draft/project-as-code.md`, 11).
