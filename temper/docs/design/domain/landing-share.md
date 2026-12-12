# Sharing a turn

Provisional, 2026-11-29, from `../draft/ways-recipes.md`, section 3
(`../draft/ways.execution.md`, W12). How a change's `share`, taken from
its work's way, packs the landings of a project that lands by turn:
which waiting units may share a landing, how many changes it holds,
and how each member is combined in the prepare. The way's file's
member is `../protocol/way-file.md`, 4.5; forming is `landing-turn.md`,
section 2; the prepare is `landing-prepare.md`, 1.2. A change's own
place in its queue, the order packing reads, is `forge/queues.md`.

## 1. In one page

- **A change's share** (2) is recorded from its work's way when the
  change starts: `alone`, the ways it shares with, `at_most` and
  `combine`, with the name of its work's way. A change of no way, or of
  a way whose recipe says none, has none and packs as today.
- **Packing** (3): a train into a repository's main takes its waiting
  units in queue order; the first is always taken; each next one joins
  while the landing, with it, still fits every share in it; the first
  that doesn't fit ends the packing and waits, first in line.
- **Combine** (4): each member's own `combine` reaches the prepare, over
  the train's.
- **Under `turn` alone** (5): a project landing by queue lands every
  change alone, and a train into any other branch takes one unit, so
  only `combine` applies there.
- **Stored** (6): forming reads the share from the change's row, so a
  restart packs as the running engine did.

## 2. A change's share

- **Recorded when the change starts,** beside its work's rule
  (`ways/README.md`, 7), from its change text's `[share]`
  (`../protocol/way-reader.md`, 1.1), and kept on the change for its
  life: a change to the way reaches new work only (`ways/README.md`, 9).
  Each member left out leaves the layer below:
  - **`alone`:** the change's unit lands in a landing of its own.
  - **Its ways** (`with`): the ways whose changes may share a landing
    with it, by name. Left out, it admits every change, of any way or
    of none. Its own way is admitted only where it is named, as
    the project's own `night-batch` example names itself
    (`../draft/ways-gallery.md`, 2.4).
  - **`at_most`:** the most changes a landing holding it may hold. Left
    out, the project's `batch`.
  - **`combine`:** `merge` or `squash`, how its own prefix is made (4).
    Left out, the train's (`landing-settings.md`, 1.1).
- **Its way's name** is the work's, as jig keeps it on the work's root
  (`jig/docs/design/domain/tasks/recipes.md`, 2), recorded on the change
  as it starts, so that another change's ways are judged against it from
  stored state alone. A change of no way has no name: only a change
  naming no ways admits it.
- **A branch landing whole** takes its holder's recipe's share, as it
  takes its rule (`ways/README.md`, 7): a `night-batch` goal's branch
  shares its landing into main with its batch's other goals so. Four
  can land together when the project lands by turn and its `batch` is
  at least four.
- **Not a unit's `with`:** a change's `with` names changes that must land
  with it (`landing.md`, 4.1); a share names the ways whose units may
  land beside its own, and never joins a unit.
- **The floor stays:** `batch` and `landing_members` bound every landing
  whatever the shares, and `by` decides whether a share applies at all
  (5). A share only narrows a landing (`../draft/ways.md`, 5.2).

## 3. Packing a landing

The forming decision of a train into a repository's main
(`landing-turn.md`, section 2) takes its waiting units in queue order,
each whole, as before:

1. **The first unit is always taken,** past `batch` and whatever the
   shares among its own changes: a unit is indivisible (`landing.md`,
   4.1), and one that could never form would wait for ever.
2. **Each next unit joins** where, with it, the landing still fits:
   - it holds no more changes than `batch`, as before, and no more than
     the smallest `at_most` among all its changes, the joining unit's
     included;
   - none of its changes, the joining unit's included, is `alone`;
   - each of its changes admits every other's way: a change naming ways
     admits a change whose way's name is among them and no other, one of
     no way included; a change naming none admits every change.
3. **The first unit that doesn't fit ends the packing:** it waits, first
   in line for the train's next landing, as a unit past `batch` does
   today, and no unit after it joins this one, even one that would fit.
   A refused unit (`landing.md`, 4.1) is held and passed over, as before.

- **Both ways:** a unit joins only where the changes already in the
  landing admit its changes and its changes admit them. The draft's
  letter asks only the joining unit's changes; a change with no share
  would then join a night batch whose ways refuse it.
- **Between units, never inside one:** a unit's own changes land
  together whatever their shares say of each other.
- **An example,** at `batch` 4, waiting in this order: night-batch goals
  A and B, each `with = ["night-batch"]` and `at_most = 4`; C, a change of
  the stock way `change`, with no share; night-batch goal D. The landing
  takes A and B; C admits them, but their ways don't admit `change`, so
  the packing ends. The next landing takes C first, and D, whose ways don't
  admit C's, waits for the one after.
- **Judged as forming is,** from stored state alone, whenever forming is
  judged (`landing-turn.md`, section 2): no fact of a share wakes forming
  of its own, and a change whose packing ended waits for its train as a
  change behind a held train does, its wait naming the landing holding
  it.

## 4. Combine

- **A member's own `combine`** makes its prefix: its share's, where it
  names one, else the train's `combine`. A member that brings its
  upstream's commits is merged whatever either says
  (`landing-prepare.md`, 1.2).
- **The train's `combine`** is the project's: its `main` for a train
  into the repository's landing branch, its `other` for one into any
  other branch. The project's combine is its home's `ways.toml`
  `[defaults] combine` (`../protocol/ways-toml.md`, 1) where the home's
  last good revision holds one, read in the decision that makes the
  prepare request, so a landing that changes it reaches the next round
  formed after it; else the stock's, `merge` into main and `squash`
  elsewhere (`landing-settings.md`, 1.5). Kind 4, which held it before,
  is retired (`../protocol/configuration/settings-kinds.md`, 1).
- **In the request** (`../protocol/tooling.md`, 4), a member's `combine`
  is given only where it differs from the train's; temper's own prepare
  and a project's prepare command read it alike. `head_trailers` follows
  the combine the member is squashed by.
- **The round keeps what the job reports,** as before
  (`landing-prepare.md`, 1.2): a worker of an earlier build ignores a
  member's `combine` and combines it by the train's, and the member
  lands so, its prefix still its own. Only work of a way with a share
  asks for one, which no project runs until it lands its `ways.toml`.

## 5. Where a share applies

- **Under `turn` alone:** a project landing by queue lands every change
  alone, by its repository's style (`forge/queues.md`), and a share
  changes nothing there (`../draft/ways-recipes.md`, 3).
- **A train into another branch** takes one unit (`landing-turn.md`,
  section 2): only its members' `combine` applies.
- **The order packing reads** is the queue's: a change's own priority
  where it has one, else its goal's (`forge/queues.md`).

## 6. Stored

- **On the change's row,** with its way's rule: its share and its way's
  name are fields of the change's recorded way (family `ChangeCold`'s
  `way_policy`), written once as the change starts. Forming reads them
  there, so a restart, or another build reading the store, packs as the
  running engine did.
- **Nothing on the landing:** a formed landing's members and each one's
  combination are recorded as before (`landing.md`, section 12).

## 7. Upgrades

- **Added fields, with defaults:** the change's recorded way gains its
  share, its way's name and its own priority, each none where absent, so
  a row the build before wrote reads as a change with no share, of no
  named way, ordered by its goal: as it packed then.
- **The prepare request** keeps `version` 1: a member's `combine` is an
  added field an earlier worker ignores (4), and a request without it
  combines every member by the train's.
- **A project without `ways.toml`:** no change has a share or a priority
  of its own; forming, the prepare and the queue run as before, and
  dev.fabrig.ai needs no step.

## 8. Testing

Focused, with fuzzy where it says.

- **Packing,** in the forge's world over waiting changes under `turn`:
  each rule of 3 alone (an `at_most` below `batch`; an `alone` change
  first and next; ways admitting and refusing, a change of no way
  among them; both ways; the first unit taken past every share); the
  example of 3; and a train of changes with no share packing as before.
- **Fuzzy,** in the same world: seeded waiting units, shares and
  `batch`, each formed landing equal to an independent statement of 3's
  rule over the same queue.
- **Combine:** a request giving a member's own `combine` only where it
  differs from the train's; the worker squashing and merging members of
  one stack each by its own; a request without it read as the train's.
- **The project's combine:** a train's request taking `main` and `other`
  from the home's `[defaults] combine` where its revision holds one, a
  member left out at its default, and the stock's where it holds none or
  the project has no home; a share's `combine` still narrowing it; a
  revision taken between two rounds reaching the second.
- **Recorded:** a way's change and a branch landing whole recording their
  share and way's name, and a change of no way none.
- **The project's own `night-batch` example** lands its goals sharing landings
  (`../protocol/way-gallery.md`, 5).

## 9. Later

- **Packing past a unit that doesn't fit,** taking a later unit that
  does: the draft ends the packing there, keeping the queue's order.
- **A share across repositories,** with the merge queue's later batches
  across them (`../draft/merge-queue.md`, 13).
- **The pages:** a change's share and why its packing ended, shown with
  the pages' pass (`../draft/ways.execution.md`, W14).
