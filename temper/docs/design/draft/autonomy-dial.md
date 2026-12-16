# Autonomy dial

Draft, 2026-12-04, from a chat with the user that day. Each person
chooses what reaches them, mostly through what the project writes once in
`.temper/`, and a decision reaches them once, from the top of its chain.
It has three parts:

- **What reaches a person is written in `.temper/` alone:** the kinds'
  classes, path sets with their classes, and rules by path. The live
  setting, kind 8, retires.
- **A dial per person and project replaces Away.** It shifts the table
  one step either way for that person.
- **A question climbs its chain.** It waits for the node above the asker to
  settle it, and reaches the person as one card carrying each node's view.

This is backend work. The pages change only as far as they must to stay
true (section 6). It revises:

- `what-reaches-you.md`, sections 2 to 5 and 7;
- `../domain/forge/attention.md`, sections 1 and 4 to 6;
- `../protocol/way-file.md`, section 5, and `../protocol/ways-toml.md`, section 1;
- `../protocol/configuration/settings-kinds.md`, section 1;
- `../domain/ways/values.md`, section 1, and `../domain/ways/README.md`, section 8;
- `../domain/copies/following.md`, sections 4 and 5;
- `../domain/agent/agents.md`, section 2.

It wins where they differ. Its example is fabrig's own repository
(section 3). `answered-where-asked.md` revises its chain (5.2, 5.3's second
walk, 6's card path and 8's parts 3 and 4): the chat answers its work's
questions, asking its person a question of its own, a card with its pick
recommended, where it may not decide; jig's hold retires.

## 1. In one page

- **What goes where** (section 2): kinds' classes, path sets and rules by
  path are written in `.temper/ways.toml` and reviewed as code. The dial
  is each person's, per project, in temper's store. Nothing is
  deployment-wide.
- **Path sets gain a class** (section 3): `[[defaults.sets]]` gains
  `reaches`. A choice touching a set takes at least that class, whatever
  its kind and whatever its way says.
- **Kind 8 retires** (section 2): a project without `.temper/ways.toml`
  takes the stock table, with no path sets.
- **The dial** (section 4) has three positions: `hands-on`, `as-set` and
  `hands-off`. It moves `decide` and `ask` one step, and never moves
  `must-ask` or the fixed kinds. The word Away goes: whether the person is
  there doesn't matter, only what they want to reach them.
- **One judgement** (section 5.1): the pure function
  `temper-protocol-reaches` takes the dial in place of Away's bit.
- **The chain** (section 5.2): a question bound for a person first waits
  up to 10 minutes for the top node below them, today a chat holding a
  copy. That node settles it, or passes it on with its suggestion. While
  the node holds the question, it asks its person nothing else.
- **What stays** (section 7): the kinds, the fixed waits, Decided for you,
  Overturn, rules by path at landing, a goal's `Asks: always`, and the
  question route of kind 6 and `questions`.

## 2. What goes where

| What | Where | Who changes it |
|---|---|---|
| each kind's class | `.temper/ways.toml`, `[defaults.reaches]`, left out for the stock's | a change to `.temper/`, signed off by an owner (`../domain/forge/temper-dir.md`, 5) |
| one way's own classes | `.temper/ways/NAME.toml`, `[reaches]` | the same |
| path sets and their classes | `.temper/ways.toml`, `[[defaults.sets]]` with `reaches` (new) | the same |
| rules by path | `.temper/ways.toml`, `[[defaults.rules]]` | the same |
| the dial | temper's store, a row per person and project | that person, by `temper ctl dial` or Settings |
| the fixed kinds: `money`, `irreversible`, `rules`, `other` | code | nobody |

- **The dial isn't in `.temper/`:** `.temper/` is shared, lands through
  review and reads the same for everyone, while the dial is one person's.
- **Kind 8 retires,** as kind 10 did (`../protocol/configuration/settings-kinds.md`,
  1): its declaration stays, nothing reads it, and a write of it is
  refused, naming `.temper/ways.toml`. Its stored values are left unread.
- **A live landing rule names no path set:** a write naming `sets` is
  refused, naming `.temper/ways.toml`. A rule stored with sets covers
  every change of its branch, as it does today when the classes lack its
  set (`../protocol/configuration/settings-kinds.md`, 1), so it errs on
  the side of asking.

## 3. fabrig's own `.temper/`, as it would read

fabrig's `.temper/ways.toml` today holds `offer` and `default` alone, and
each of `goal.toml`, `change.toml` and `milestone.toml` repeats the stock
classes in a `[reaches]` of its own. With this draft, those three drop
their `[reaches]`, and `ways.toml` gains only what fabrig wants beyond the
stock:

```toml
offer = ["goal", "milestone", "change", "land"]
default = "goal"

# Path sets. A choice whose change touches one of these paths takes at
# least the set's class, whatever its kind and its way say.
[[defaults.sets]]
name = "budgets"
patterns = ["tools/tiers/budgets.toml"]
reaches = "must-ask"       # asks you, whatever your dial

[[defaults.sets]]
name = "code-rules"
patterns = ["AGENTS.md", "DESIGN.md", "*/AGENTS.md", "skein/docs/foundation/**"]
reaches = "must-ask"

[[defaults.sets]]
name = "schemas"
patterns = ["*/crates/*/schema/**"]
reaches = "ask"            # asks you; a hands-off dial decides it

# Landing. A change touching the budgets or the code's rules waits for an
# owner's approval, out of the queue; every other change lands on its own.
[[defaults.rules]]
sets = ["budgets", "code-rules"]
approvals = [{ role = "owner", people = 1 }]
```

### 3.1 The kinds, and the stock's classes

An agent about to ask names the kind of choice it faces. A project writes
`[defaults.reaches]`, or a way its `[reaches]`, only where it wants a
kind's class to differ from the stock's:

| Kind | The choice | Stock class |
|---|---|---|
| `wording` | words and names in a spec, a design or a page | `decide` |
| `retry` | retrying a failed task, or splitting it in two | `decide` |
| `tests` | a change that touches only tests | `decide` |
| `implementation` | something the spec leaves open | `ask` |
| `dependency` | a new dependency | `ask` |
| `departure` | going against a design that has landed | `ask` |
| `findings` | what to do with findings: a goal, the backlog or a hand-off | `ask`; a routine repair after landing, `decide` |
| `money`, `irreversible`, `rules`, `other` | funds, what can't be undone, these rules, anything unplaced | fixed: always waits |

- **The class** is what happens to a choice of that kind. `decide`: the
  agent chooses, and it is listed for you, with Overturn. `ask`: it asks
  you, unless your dial is `hands-off`. `must-ask`: it asks you, whatever
  your dial.
- **A kind is the asker's own label,** which no code checks. A path is
  checked against the change. So paths carry the rules that matter most,
  and kinds the rest.
- **The list of kinds is code's**, and the stock's classes are a starting
  point. The Decided rows, each keeping its kind and its reason, are the
  record from which to change either (section 9).

### 3.2 The rules of the file

- **`reaches` on a set** takes `"decide"`, `"ask"` or `"must-ask"`. Left
  out, the set serves the rules by path alone, as today. A way's
  `[reaches]` can't lower a set's class: sets stay the floor
  (`../domain/ways/values.md`, 1).
- **`must-ask`** is today's `"ask-away"` renamed. The reader takes
  `"ask-away"` as `"must-ask"`, silently, until dev.fabrig.ai has run one
  build that reads `must-ask`; the next change drops the old word. Its
  format stays 1. A stored or sent class keeps its value under the new
  name, its former name in `was`.
- **Two judgements,** as `what-reaches-you.md`, 7 has them: `reaches` says
  whether an agent may choose for you; the rule says whether the change may
  land. A budgets change you said yes to on its card still waits for the
  owner's approval at landing.
- **Bounds:** the reader keeps its current limits of 6 sets and 6
  patterns of 80 bytes each.

## 4. The dial

| Class | `hands-on` | `as-set` (default) | `hands-off` |
|---|---|---|---|
| `decide` | asks you | decided, listed | decided, listed |
| `ask` | asks you | asks you | decided, listed |
| `must-ask` | asks you | asks you | asks you |
| fixed kinds | wait for you | wait for you | wait for you |

- **One per person per project,** set once and left. It has no end time
  and no spell.
- **Stored** as the row Away's becomes
  (`../domain/forge/attention.md`, 4): `{ party, project, position }`. A
  project with no row is `as-set`. A row on at the upgrade reads as
  `hands-off`, and any other row as `as-set`.
- **Set** by `temper ctl dial set --project P POSITION`, with `dial show`
  beside it, and in Settings (section 6).
- **Several people:** each person's dial judges only the questions that
  would reach that person.

## 5. Who decides

### 5.1 The judgement

`judge(classes, ask)` of `../domain/forge/attention.md`, 6, with `away`
replaced by `dial`:

1. **Subjects:** the call's kind, plus each path set of `.temper/` that a
   path named by the call matches.
2. **Each subject's class:**
   - a fixed kind waits;
   - any other kind takes its class from the work's way's `[reaches]`, or
     else `[defaults.reaches]`, or else the stock table; `under` can pick
     one of that table's narrowed items;
   - a set takes its `reaches`.
3. **The strictest class wins.** `Asks: always` lifts it to `must-ask`.
4. **The dial shifts it** as section 4's table does.
5. **The result:** `decide` is decided; anything else asks. The reach keeps
   its reason, plus whether the dial moved it, so that the card can say
   "decided because your dial is hands-off" or "asks you because your dial
   is hands-on". A set is named by its name in `.temper/`.

### 5.2 The chain

A **node** is each task between the asker and the person: a change's
maker, where the change asks up (`../domain/forge/change/questions.md`,
1), a milestone above its goals, and the chat whose offer started the work.

- **Held at the top node.** Today a question from a chat's work enters the
  person's inbox as soon as it is asked
  (`../domain/copies/following.md`, 5). Instead, it waits for the chat's
  judgement, `decided` with `answers` (`../domain/copies/following.md`,
  4):
  - if decided, the chat answers it and it never reaches the person; it is
    listed in Decided for you;
  - if asked, it enters the person's inbox with the chat's suggestion
    beside it.
- **At once where the node can't judge it:** the chat is closed or
  closing, out of funds, or its run failed; and in any case 10 minutes
  after the question was asked.
- **One card per question.** While a chat holds a question of its work, its
  own question to its person, a person task, is refused with: ``question N
  of your work waits for your judgement: call `decided` with `answers`
  N``. After the judgement, its comment is its suggestion, and its charter
  says so.
- **The card shows the path:** each node and its judgement, as in
  "build → change 811 → your chat 805: asks you (dependency); suggests
  crc32fast".
- **Lower nodes keep what they do:** a goal settles its builders'
  questions, or asks its requester in its own words, as today.
- **The hold is jig's:** a question asked of a conversation that waits in
  its person's inbox (jig's `domain/people/README.md`, 5) gains a held
  state: it becomes an entry of the inbox once the conversation's
  application has judged it, or once its bound or its conversation's end
  releases it. jig names no chat or copy; temper gives the bound, 10
  minutes.

### 5.3 Walks on fabrig

Each walk starts from a chat holding a copy, under section 3's file.

- **A wording choice in a design document.** A builder calls `decided`
  with kind `wording` and the path
  `temper/docs/design/domain/forge/attention.md`. No set matches, so it is
  `decide`: decided and listed for a day. On `hands-on`, it asks.
- **A new dependency under the `change` way** (the user's case). The
  builder of change 811 asks with kind `dependency` and the paths
  `temper/crates/temper-store/Cargo.toml` and `Cargo.lock`. No set
  matches, so it is `ask`. The question goes up to the change's requester,
  the chat, and is held there. The chat calls `decided` with
  `answers` and is answered ask, so one card reaches the person, carrying
  the chat's suggestion and the path. On `hands-off`, the builder's own
  call is decided: the dependency is added and listed, and neither the
  chat nor the person is asked.
- **A budget raised.** A builder's `tests` choice touches
  `tools/tiers/budgets.toml`. The `budgets` set is `must-ask`, which beats
  `decide`, so it asks at every dial position. At landing, the rule waits
  for an owner's approval, out of the queue.
- **A field added to a wire schema** under
  `temper/crates/temper-client-protocol-wire/schema/`: kind
  `implementation` and the `schemas` set, both `ask`. It asks on `as-set`
  and is decided on `hands-off`, with the reason "schemas".
- **A goal past its budget:** `money` waits at every position. Held tasks,
  proposals and escalations wait for their decider, as today.

## 6. The pages, as little as they must

- **Away's switch** leaves the rail and the phone's top bar, and Home's
  form for an Away spell goes with it (`../client/pages/home-decisions.md`,
  1).
- **Settings' *What reaches you*** (`../client/pages/settings-workflow.md`)
  draws the project's table as `.temper/` resolves it, read only, with the
  file to change named, and the person's dial as three choices in place
  of Away's.
- **Stop asking and Keep asking go,** with the `KeepAsking` fact
  (`../domain/forge/attention.md`, 1), since what they wrote was kind 8.
  The "why it reached you" line stays.
- **A card's path** (5.2) is one more line under its question.

## 7. What doesn't change

- The kinds, the fixed waits, Decided for you and Overturn
  (`../domain/forge/attention.md`, 5).
- Rules by path at landing (`what-reaches-you.md`, 7), written in
  `.temper/`.
- The question route: kind 6 and a change's `questions`.
- A goal's `Asks: always`.
- Being told (`../domain/forge/being-told.md`): a question that reaches
  the person is pushed as before. One the dial decides isn't pushed.

## 8. Parts and their checks

1. **The table in `.temper/` alone.** The way-file reader takes `reaches`
   on `[[defaults.sets]]`, and takes `"ask-away"` as `"must-ask"`. The
   judgement takes `.temper/`'s sets and the stock, never kind 8. Kind 8
   retires, a live landing rule's `sets` is refused, and Stop asking goes.
   *Check:* the reader's focused tests (good, fault, the old word); a
   judgement test where a set from `.temper/` beats a way's `decide`; a
   settings test refusing kind 8 and a rule naming sets.
2. **The dial replaces Away.** It needs the store row and its upgrade,
   the judgement's input, `temper ctl dial`, and section 6's pages.
   *Check:* fuzz the judgement over class, dial and `Asks: always`.
   `must-ask` and the fixed kinds are never decided; `hands-on` decides
   nothing; `hands-off` decides `decide` and `ask` alone. A store upgrade
   test: a row on reads as `hands-off`.
3. **The hold, in jig.** A question to a conversation is held until the
   application judges it, or its bound or the conversation's end releases
   it. *Check:* jig's world: one inbox entry after a judgement that asks,
   none after one that decides, and entries appearing at the bound and at
   the close.
4. **The chain, in temper.** The chat's judgement releases or answers the
   question, the person task is refused while one is held, and the card
   shows its path. *Check:* temper's forge world on the `change` walk
   (5.3): one need with the suggestion, none on `hands-off`, and the
   refusal's words; the client's needs in the gallery's states.
5. **After one redeploy of dev.fabrig.ai:** a change drops `"ask-away"`
   from the reader. fabrig's `.temper/` writes none today, so nothing
   there changes.

## 9. Later

- **Kinds from use:** once Decided rows show how agents label their
  choices, the kinds and the stock's classes can be revised, or a project
  given kinds of its own.
- **Stop asking, again,** as an offer of a change to `.temper/ways.toml`
  that the need's reason composes.
- **A dial per piece of work,** set at its start and moved live, as one
  more layer above the project's. It is one more input to the judgement,
  stored on the work's record like a way's values
  (`../domain/ways/values.md`, 1). `Asks: always` would become its
  `hands-on`.
- **A dial with an end time,** if needed: "hands-off until 08:00".
- **What reaches you beyond questions:** results, landings, reds, each to
  Needs you, a digest or nothing (`../domain/forge/being-told.md`).

## 10. Open questions

None at present.
