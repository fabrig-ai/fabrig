# Autonomy dial

Draft, 2026-12-04, from a chat with the user that day. Each person
chooses what reaches them, mostly through what the project writes once in
`.temper/`, and a decision reaches them once, from the top of its chain.
It has three parts:

- **The project's table lives in `.temper/`:** path sets carry their
  class there, beside the kinds' classes and the landing rules that already
  live there.
- **A dial per person and project replaces Away.** It shifts that table one
  step either way for that person.
- **A question climbs its chain.** It waits for the node above the asker to
  settle it, and reaches the person as one card carrying each node's view.

It revises `what-reaches-you.md`, sections 3 to 5,
`../domain/forge/attention.md`, sections 4 to 6,
`../protocol/way-file.md`, sections 5 and 6,
`../domain/copies/following.md`, sections 4 and 5, and
`../domain/agent/agents.md`, section 2, and wins where they differ. Its
example is fabrig's own repository (section 3).

## 1. In one page

- **What goes where** (section 2): the table, its path sets and the landing
  rules are the project's, in `.temper/ways.toml`, reviewed as code. The
  dial is each person's, per project, in temper's store. Nothing is
  deployment-wide.
- **Path sets gain a class** (section 3): `[[defaults.sets]]` gains
  `reaches`. A choice touching a set takes at least that class, whatever
  its kind and whatever its way says.
- **The dial** (section 4) has three positions: `hands-on`, `as-set` and
  `hands-off`. It moves `decide` and `ask` one step, and never moves
  `must-ask` or the fixed kinds. The word Away goes: whether the person is
  there doesn't matter, only what they want to reach them.
- **One judgement** (section 5.1): the pure function
  `temper-protocol-reaches` takes the dial in place of Away's bit.
- **The chain** (section 5.2): a question bound for a person waits first
  for the top node below them, today a chat holding a copy, to judge it.
  That node settles it or passes it on with its suggestion. The question
  reaches the person at once only when the node can't judge it. While the
  node holds a question, it asks its person nothing else.
- **What stays:** the kinds, the fixed waits, Decided for you, Overturn,
  Stop asking, rules by path at landing, a goal's `Asks: always`, and the
  question route of kind 6 and `questions`.

## 2. What goes where

| What | Where | Who changes it | Read by |
|---|---|---|---|
| each kind's class | `.temper/ways.toml`, `[defaults.reaches]` | a change to `.temper/`, signed off by an owner (`../domain/forge/temper-dir.md`, 5) | the judgement (5.1) |
| one way's own classes | `.temper/ways/NAME.toml`, `[reaches]` | the same | the judgement, for that way's work |
| path sets and their classes | `.temper/ways.toml`, `[[defaults.sets]]` with `reaches` (new) | the same | the judgement |
| landing rules by path | `.temper/ways.toml`, `[[defaults.rules]]` | the same | the landing (`what-reaches-you.md`, 7) |
| the dial | temper's store, a row per person and project | that person, from Settings or `temper ctl` | the judgement |
| the fixed kinds: `money`, `irreversible`, `rules`, `other` | code | nobody | the judgement |

- **The dial isn't in `.temper/`:** `.temper/` is shared, lands through
  review and reads the same for everyone, while the dial is one person's.
- **Kind 8, the project's classes setting,** stays for a project without
  `.temper/ways.toml`. Where both name path sets, see section 9.

## 3. temper's own `.temper/`, as it would read

fabrig's `.temper/ways.toml` today holds `offer` and `default` alone, and
each of `goal.toml`, `change.toml` and `milestone.toml` repeats the stock
classes in a `[reaches]` of its own. With this draft:

```toml
offer = ["goal", "milestone", "change", "land"]
default = "goal"

# What reaches the person who started the work. Every way's work takes
# this table, unless the way's own file writes a [reaches].
[defaults.reaches]
wording = "decide"         # agents decide, then tell you
retry = "decide"
tests = "decide"
implementation = "ask"     # asks you; a hands-off dial decides it
dependency = "ask"
departure = "ask"
findings = "ask"

[[defaults.reaches.narrow]]
kind = "findings"
words = "a repair goal for a routine red after landing"
class = "decide"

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
reaches = "ask"

# Landing. A change touching the budgets or the code's rules waits for an
# owner's approval, out of the queue; every other change lands on its own.
[[defaults.rules]]
sets = ["budgets", "code-rules"]
approvals = [{ role = "owner", people = 1 }]
```

- **The way files drop their `[reaches]`,** so that the table is written
  once. A way keeps one only where its work should differ.
- **`reaches` on a set** takes `"decide"`, `"ask"` or `"must-ask"`; left
  out, the set serves the landing rules alone, as today. A way's
  `[reaches]` can't lower a set's class: sets stay the floor
  (`../domain/ways/README.md`, 3).
- **`must-ask`** is today's `"ask-away"` renamed. `"ask-away"` is still read
  as `"must-ask"`, with one warning naming the new word
  (`../protocol/way-file.md`, 11).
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
- **Stored** as the row that Away's becomes
  (`../domain/forge/attention.md`, 4): `{ party, project, position }`. A
  project with no row is `as-set`.
- **Set** from Settings' *What reaches you*
  (`../client/pages/settings-workflow.md`) as three choices, and by
  `temper ctl dial set --project P hands-off`, with `dial show` beside it.
  Away's switch leaves the rail and the phone's top bar.
- **Several people:** each person's dial judges only the questions that
  would reach that person.

## 5. Who decides

### 5.1 The judgement

`judge(classes, ask)` of `../domain/forge/attention.md`, 6, with `away`
replaced by `dial`:

1. **Subjects:** the call's kind, plus each path set that a path named by
   the call matches.
2. **Each subject's class:**
   - a fixed kind waits;
   - any other kind takes the class from the work's way's `[reaches]`, or
     else `[defaults.reaches]`, or else kind 8, or else the stock table;
     `under` can pick a narrowed item;
   - a set takes its `reaches`.
3. **The strictest class wins.** `Asks: always` lifts it to `must-ask`.
4. **The dial shifts it** as section 4's table does.
5. **The result:** `decide` is decided; anything else asks. The reach keeps
   its reason, plus whether the dial moved it, so that the card can say
   "decided because your dial is hands-off" or "asks you because your dial
   is hands-on".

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
  closing, out of funds, or its run failed; or the question has waited
  past the hold's bound (section 9).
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
  releases it. jig names no chat or copy.

### 5.3 Walks on fabrig

Each walk starts from a chat holding a copy, under section 3's table.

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

## 6. What doesn't change

- The kinds, the fixed waits, Decided for you and Overturn
  (`../domain/forge/attention.md`, 5), and Stop asking (`what-reaches-you.md`,
  5), whose offers now include a set's `reaches`.
- Rules by path at landing (`what-reaches-you.md`, 7).
- The question route: kind 6 and a change's `questions`.
- A goal's `Asks: always`.
- Being told (`../domain/forge/being-told.md`): a question that reaches
  the person is pushed as before. One the dial decides isn't pushed.

## 7. Parts and their checks

1. **Sets carry a class in `.temper/`.** The way-file reader takes
   `reaches` on `[[defaults.sets]]` and reads `"ask-away"` as `"must-ask"`
   with a warning. The judgement takes these sets.
   *Check:* the reader's focused tests (good, fault, the old word); a
   judgement test where a set from `.temper/` beats a way's `decide`.
2. **The dial replaces Away.** It needs the store row, the judgement's
   input, Settings' three choices and `temper ctl dial`, and Away's switch
   leaves the pages. *Check:* fuzz the judgement over class, dial and
   `Asks: always`. `must-ask` and the fixed kinds are never decided;
   `hands-on` decides nothing; `hands-off` decides `decide` and `ask`
   alone. A store upgrade test: a row on at the build before reads as
   `hands-off`.
3. **The hold, in jig.** A question to a conversation is held until the
   application judges it, released by its bound or by the conversation's
   end. *Check:* jig's world: one inbox entry after a judgement that asks,
   none after one that decides, and entries appearing at the bound and at
   the close.
4. **The chain, in temper.** The chat's judgement releases or answers the
   question, the person task is refused while one is held, and the card
   shows its path. *Check:* temper's forge world on the `change` walk
   (5.3): one need with the suggestion, none on `hands-off`, and the
   refusal's words; the client's needs in the gallery's states.

## 8. Later

- **A dial per piece of work,** set at its start and moved live, as one
  more layer above the project's. It is one more input to the judgement,
  stored on the work's record like a way's values
  (`../domain/ways/README.md`, 3). `Asks: always` would become its
  `hands-on`.
- **Every node passes the same question up.** `answers` would be offered
  to any node, not only chats, so that a goal's "ask" passes its
  builder's question on with its suggestion, rather than writing a new
  one.
- **A dial with an end time,** if needed again: "hands-off until 08:00".
- **What reaches you beyond questions:** results, landings, reds, each to
  Needs you, a digest or nothing (`../domain/forge/being-told.md`).

## 9. Open questions

- **Names:** the classes `decide`, `ask` and `must-ask`, and the dial
  positions `hands-on`, `as-set` and `hands-off`. Default: these.
- **The hold's bound:** how long a question waits for the chat's
  judgement before it reaches the person anyway. Default: 10 minutes from
  when it was asked.
- **Kind 8's path sets beside `.temper/`'s:** a project could name sets in
  both places. Default: both count, the strictest wins, and the card names
  where the set is written.
- **Home's Away spell:** Home's headline takes a form of its own while
  an Away spell holds (`../client/pages/home-decisions.md`, 1), read from
  Away's counts at its start. Default: that form goes with Away, and
  Home's "since you last looked" (`../domain/forge/attention.md`, 2)
  serves instead.
