# A delegate exit that lands first

Draft, 2026-12-04, from a chat with the user (task 33346). Where a
project's guide names a place for drafts, as fabrig's `DESIGN.md` does,
a chat's draft is a file of its copy, landed by an exit and cited by the
work it leads to ([one-door.md](one-door.md), 3.3). So starting a
milestone from a draft takes two offers today: `land` for the draft,
then `milestone` naming it, each accepted on its own. This draft makes
it one: a delegate exit may take `diff`, and accepting its offer lands
the offer's commit through the project's landing exit, then starts the
way's work once that has landed, in one keyed act.

## 1. In one page

- **`diff` beside `words` and `documents`** (3): a delegate exit taking
  `diff` lands the offered commit first, as a change of the project's
  landing exit, and is still a delegate exit.
- **One delivery, one accept** (4, 5): the chat delivers once, for the
  way; the prompt says what lands first, then what starts; the accept
  opens the landing change and makes the work, waiting on it.
- **The work starts from the base** once the change has landed, as any
  work does, so a goal waiting on another (`After:`) still starts with
  that goal's work, and the draft is on the base before any goal runs.
- **Unchanged:** the `deliver` hook, the documents, the landing exit and
  its offers, a delegate exit not taking `diff`, and the landing
  change's repairs, which reach the chat while it is open.

## 2. Today, and the ways not taken

- **Two offers:** the chat delivers for `land`, then for `milestone`.
  An accept already makes the work wait for the chat's live change
  (`../domain/copies/offers.md`, 3.2, *After the chat's own change*), so
  both can be delivered in one turn, but their person still accepts two
  offers.
- **A goal: `branch`, until this is built.** fabrig's `goal` way
  takes `branch` (`.temper/ways/goal.toml`): the goal's branch starts at
  the offer's commit, the draft on it, checked by the `deliver` hook,
  and the draft lands with the goal (`../domain/copies/offers.md`, 3.2).
  It reaches the base only as the goal lands. Once this is built, the
  `goal` way takes `diff` in its place (7).
- **A milestone can't take `branch`:** fabrig's gathering holds no
  branch (`../protocol/way-file.md`, 4.4, *Where each may stand*).
  Pinning each goal's branch at the offer's commit instead would start
  a goal that waits on another behind it: a task takes its holds as it
  becomes active (`jig/docs/design/domain/tasks/lifecycle.md`, 1,
  *Waiting*), and a goal's branch is made at the base's tip then, the
  goals it waited for landed (`../domain/forge/branches.md`, 1). A
  milestone holding a branch can take `branch`, but lands whole
  (`../domain/milestones.md`, 12), which fabrig's Milestone doesn't
  promise.
- **The draft as a document:** `documents` already reaches every goal,
  but [one-door.md](one-door.md), 3.3 keeps a draft in the repository
  where the guide names a place; the `deliver` hook checks the copy, not
  the documents; and a goal's documents are its plan, read by every
  change it starts, so each goal would have to commit the draft itself.

## 3. The way file

- **What combines** (`../protocol/way-file.md`, 4.4): `diff` alone on a
  landing exit, as today; on a way whose start isn't a handed change,
  `diff` with `words`, `documents` or both; never `diff` with `branch`,
  since the work starts after the commit has landed.
- **Its kind** is still its recipe's ([one-door.md](one-door.md), 4.2):
  a landing exit is a way whose start is a handed change taking `diff`
  alone; any other way taking `diff` is a delegate exit that lands
  first. The ways' reader gives each exit its kind (`ExitKind`), and the
  clients draw it as sent.
- **It lands through the project's landing exit,** the one way offered
  that is a landing exit ([one-door.md](one-door.md), 4.2: at most one),
  under that way's resolved recipe, destination, landing and gates, as
  accepting its own offer would (`../domain/copies/offers.md`, 3.1, step
  4).
- **Its faults,** at `takes`' line: where the revision offers no landing
  exit, ``.temper/ways/milestone.toml:4: `takes`: `diff` on a delegate
  exit lands through the project's landing exit, and `ways.toml` offers
  none``; with `branch`, ``.temper/ways/goal.toml:4: `takes`: `diff`
  lands before the work starts, so `branch` can't join it``.
- **The defaults that look for `diff`** keep finding the landing exit:
  Save and `work start --from` naming no way take the first way taking
  `diff` alone, never a delegate exit taking it
  (`../protocol/way-file.md`, 4.4, *Several ways may take `diff`*).
  `work start --from BRANCH` naming such a way lands the branch's head
  first, then starts the way, as an accept does.

## 4. The offer

- **Delivered as today** (`../domain/copies/offers.md`, 2): the hook
  runs on the copy with its documents beside it, and both commits are
  pinned.
- **It keeps the landing exit's resolved recipe** beside its own way's,
  and the accept's check of a changed way (`../domain/copies/offers.md`,
  3.1, step 1, *Changed but still offered*) covers both, offering the
  same commit again where either changed.
- **Its prompt** opens, where the offer's commit is not the copy's base,
  with `First this lands`, the landing exit's waits as its own prompt
  gives them, and `; then the work starts.`, then the way's own prompt
  (`../domain/copies/offers.md`, 2, *Its prompt*). fabrig's Milestone
  with three goals: `First this lands after CI, once up to date; then
  the work starts. Its goals: shape; reads, after shape; pages, after
  shape and reads. Each goal lands after CI, once up to date. It may
  spend up to 60.` Where the offer's commit is the copy's base, nothing
  lands first, and the prompt is the way's alone.

## 5. Accepting

One keyed act, in steps, each keyed by the accept's key and its place,
as a milestone's are (`../domain/copies/offers.md`, 3.3, *Resumed, not
repeated*):

1. **Refusals,** nothing made: `../domain/copies/offers.md`, 3.1, step
   1's, for the way and the landing exit both.
2. **The landing change:** where a change of the chat's in the landing
   exit's way is live, the offer updates it at its held head
   (`../domain/copies/offers.md`, 3.1, step 3); where one of another way
   is live, the accept is refused as step 1 refuses an offer taking
   `diff`; otherwise 3.1's steps 4 to 6 open the person's handed change
   from the offer's commit. Where the commit is the copy's base, there
   is none.
3. **The work:** 3.2's delegate start, or 3.3's acts for a gathering,
   with the landing change as its dependency, as
   `../domain/copies/offers.md`, 3.2, *After the chat's own change* and
   3.3, step 2 already make a live change of the chat's one; its words
   and documents as its way takes them.

- **A refusal of the work** after the change is opened leaves the change
  as accepting the landing exit would have, and the offer stands again,
  as a milestone's refused goal leaves it (`../domain/copies/offers.md`,
  3.3); a new accept finds the change live and waits on it (step 2).
- **Linked:** the copy's record names the change and the work; the
  answer names both, `started: task 812, once change 790 lands`, as 3.2,
  *Linked* words a wait.
- **Funded** (the user, 2026-12-04): `--budget` funds the work, as a
  delegate exit's accept does today; the landing change takes the
  landing exit's start budget where its recipe sets one, and none
  otherwise, so the accept takes no second amount. The change itself
  spends nothing; only its resolutions and repairs do, and past its
  bounds it is held for the person (`../domain/forge/change/opened.md`,
  3 and 5), which a draft's landing rarely meets.

## 6. While it lands, and after

- **The person's change** ([one-door.md](one-door.md), 5): a red or a
  review asking for changes holds it for the chat while the chat is
  open, and its repair's offer updates it
  (`../domain/copies/offers.md`, 5). The work waits meanwhile.
- **Failing or closed,** it holds the work, as
  `../domain/copies/offers.md`, 3.2 says of a chat's live change.
- **Landed:** the copy is replayed at the chat's next turn and its
  standing offers retire (`../domain/copies/offers.md`, 6); the
  accepted one has started its work, which retiring leaves alone. The
  work starts from the base's tip, the draft on it, its words naming the
  draft by path.

## 7. Upgrades

- **The way file:** `diff` beside `words` or `documents` is read from
  this build; the build before faults it, so a project landing one
  first keeps its last good revision, as `branch` did
  (`../protocol/way-file.md`, 11).
- **fabrig's ways** (the user, 2026-12-04), once dev.fabrig.ai runs this
  build: `milestone.toml` takes `["diff", "words", "documents"]`, and
  `goal.toml` the same in place of `branch`, so that a goal and a
  milestone start alike and the draft is on the base before either
  runs, the goal waiting for the change's CI as a milestone's goals do.
- **Stored:** the offer's record gains the landing exit's resolved
  recipe, and an accept's progress its landing change, each a field with
  a default (`CODING.md`, 1); an offer stored before reads with none,
  and lands nothing first.
- **The clients' wire:** unchanged. `ExitTake` holds `diff`, `ExitKind`
  comes from the ways' reader, and the prompt is the engine's text.

## 8. Tests

Focused and fuzzy suites only; walk = false.

- **The ways' reader** (`temper/crates/temper-protocol-ways/tests/chat_exits.rs`):
  each combination of 3, its kind, and each fault's words.
- **The accept** (beside
  `temper/tests/engine/domain/tests/suite/forge_routes/work/copies/branches.rs`; the goal that starts at main once its offered edit lands is the kit story
  `temper/tests/engine/kit/tests/suite/a_goal_offer_starts_at_main_after_its_offered_edit_lands.rs`):
  a goal way taking `diff` opens the handed change at the offer's commit
  and starts the goal once it lands; nothing to land starts it at once;
  a live landing change is updated, not doubled; a red holds the goal
  and reaches the chat; a milestone's goals wait on the change; a
  restart between steps resumes at the next; a refused work leaves the
  change and the offer standing; the change's budget is the landing
  exit's start budget, or none, and `--budget` the work's alone.
- **The prompt:** 4's words, with and without a commit to land.
- **The defaults:** Save and `work start --from` with no way still take
  the landing exit.
- **fabrig's own ways**
  (`temper/tests/engine/domain/tests/suite/forge_routes/fabrig_ways.rs`)
  read `milestone.toml` and `goal.toml` taking `diff`.

## 9. Open questions

None.
