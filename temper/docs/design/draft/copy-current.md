# A chat's copy kept current

Draft, 2026-12-05, from a chat with the user (task 33346). Over one
chat, a goal and a change it started landed on main, and the chat went
on working at the base its copy had before them. It could neither read
the code they landed nor run a test against it, and could not fetch
main itself. Later, in a workspace prepared afresh, the project's checks
could not read main's version of a file the copy had changed. This
draft moves a chat's copy onto the base when work the chat started
lands (2), and has every prepare hold its pin's contents of the paths
its start changed (3).

## 1. In one page

- **A copy follows its work** (2): a landing line of the chat's work
  makes the copy's replay due, as its own change's landing does today:
  at the chat's next turn its commits the work didn't carry are
  replayed onto the merge commit.
- **A pin's contents at hand** (3): a prepare whose pinned base differs
  from its start fetches the pin's contents of the paths the two differ
  in, so the project's checks read both sides of what the run changed.
- **Unchanged:** the replay itself, its conflict and its push
  (`../domain/copies/offers.md`, 6); when a pin is taken and where it
  points (`../domain/worker/checkouts-prepare.md`, 2 and 3); the store,
  blob-less (`../domain/worker/checkouts.md`, 2).

## 2. A copy follows its work

- **Seen:** goal 33731 and change 34316, both started from this chat's
  offers, landed on main at `5da180abeafe` and `52a83a593bda`. The copy
  stayed at `21534c1204`, its last landed change's base, until the
  chat's own next change landed: a copy moves only after its own change
  lands (`../domain/copies/offers.md`, 6), and the chat's runs can't
  fetch. Meanwhile the chat read main's code through the forge one
  whole file at a time, and an offer's checks ran against the old main.
- **When:** a landing line of the chat's work
  (`../domain/copies/following.md`, 3, *A landing*: a change of its
  work merged into the repository's landing branch, a goal's landing
  included) makes the copy's replay due. The chat's next turn starts
  with it, as after its own change.
- **What it replays:** the copy's commits that the landed work didn't
  carry, onto the merge commit the line names, merge commits dropped,
  as `../domain/copies/offers.md`, 6 replays. Where the work's way took
  `branch` or `diff`, its offer's commit was carried, so the commits
  after that offer are replayed; where it took neither, every commit
  after the copy's base. With none, the copy is the merge commit.
- **The rest is 6's:** the push under the copy's lease, the record's
  new base, and a conflict keeping the old copy and naming its files.
- **Offers stand:** a work's landing retires no standing offer, since
  an offer stands while its commit does
  ([one-door.md](one-door.md), 4.3). Only the chat's own change's
  landing retires them, as today.
- **After a change of its own:** while a change of the chat's is live,
  a landing of its work leaves the replay due until that change ends,
  so that the change's repairs keep updating it at its held head
  (`../domain/copies/offers.md`, 5). The change's own landing then
  replays onto the newer of the two merge commits.
- **Several lines at once:** the replay goes onto the newest merge
  commit the turn's lines name.

## 3. A pin's contents at hand

- **Seen:** on 2026-12-05 a workspace prepared afresh at the copy's
  commit, with its landing pin at main's `21534c1204`, couldn't run
  `tools/citations/citations.py --base refs/temper/landing`:
  ``invalid object 100644 b182fd0ee4 for
  'temper/docs/design/draft/ways-only.md'``, the pin's version of a file
  the copy had changed. The store is blob-less, and the checkout fetched
  only its start's contents (`../protocol/git-operations.md`, 1.5). The
  run's git can fetch nothing, and the `deliver` hook runs the same
  check against the same pin (`tools/pre-pr/design.md`, 2).
- **The pin's tree too:** a prepare whose landing pin
  (`../domain/worker/checkouts-prepare.md`, 2) or replaced head's pin
  (3 there) is another commit than its start runs
  `../protocol/git-operations.md`, 1.15's last two invocations on the
  pin's tree, as a prepared head's tree does before its push (*A
  prepared head's tree too* there). What the checkout lacks there is
  the pin's contents of the paths the two trees differ in; the rest
  have the start's ids, which its check out fetched.
- **Bounded as 1.15 is:** a batch of ids at a time, under the
  operation's one remote deadline, none entering the store. A fetch
  that fails fails the prepare, classified as a check out's fetch is.

## 4. Upgrades

- **No stored form changes.** A due replay is the copy's record's, as
  today; this draft only adds a reason for it, a landing line of the
  chat's work. A copy whose work landed before this build doesn't move
  for it; its next own landing replays it, as today.

## 5. Tests

Focused and fuzzy suites only; walk = false.

- **The replay** (beside `temper/tests/engine/domain/tests/suite/forge_routes/work/copies/delegate.rs`):
  - a goal started from an offer taking `words` alone lands, and the
    chat's next turn replays every commit after the copy's base onto
    the merge commit;
  - one taking `branch` replays only the commits after its offer;
  - standing offers stay standing;
  - with a change of the chat's live, the replay waits until that
    change ends, then goes onto the newer merge commit;
  - a conflict keeps the old copy and names its files, as 6's tests
    do.
- **The pin's contents** (beside `temper/tests/worker/checkout/tests/suite/real_delivery.rs`):
  a prepare at a start that changed a file reads the pin's version of
  it with no fetch of its own; the fetch asks for the differing paths'
  ids alone; a pin equal to the start fetches nothing.

## 6. Open questions

1. **Whether a copy follows main at every turn,** not only after its
   own work lands. Recommended: no. A replay rewrites the copy's
   commits and forces a push, and a chat's work rarely needs others'
   landings. Revisit if chats keep needing them.
