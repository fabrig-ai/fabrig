# The replay's contracts

The shapes the changes of the goal building the `pre-merge` hook share and no other area reads (`tooling.md`, 4.3; `hooks.md`; `git-operations.md`, 1.6 and 1.15), binding while they build: the checkout's two git operations, which one change makes and another asks for, and the hooks' times, which one change reads and another uses. No lasting document cites this one, and the goal's last change deletes it with its status.

## 1. The checkout's git operations

In `temper-worker-domain-checkout`'s `git` module (`src/git.rs`), the vocabulary the checkout asks of io:

- **`Op::Merge { at: Place, theirs: Commit, trees: Option<Trees>, identity: u32, account: Option<u64> }`:** `trees: None` is the merge every caller makes now, unchanged in its invocations, terminals and tests; `Some(trees)` is the merge from given trees (`git-operations.md`, 1.6), ending as a merge does, `Merged` or `Conflicted { files, cut }`, or failed. Every caller that makes a merge now passes `None`.
- **`pub struct Trees { pub head: Commit, pub theirs: Commit, pub base: Commit }`:** the head's tree, theirs' and their merge base's, each a tree object's id in `Commit`'s fixed form, the full id in 32 bytes, made below the domain from the hook's hexadecimal and never looked inside. It derives what `Commit` derives. A tree's id keeps `Commit`'s type, since the domain only carries it and a second id type would add no check.
- **`Op::Contents { at: Place, theirs: Commit, identity: u32, account: Option<u64> }`:** `git-operations.md`, 1.15, ending `Done::Succeeded` or failed, with the faults `git.md`, section 6 gives a check out's fetch.

## 2. The hooks' times

In `temper-protocol-hooks` (`src/lib.rs`): `Times` gains `pub pre_merge: Option<u32>`, the `[pre-merge]` table's `timeout_seconds` as written (`hooks.md`, 2.3), `None` where the file has no such table. The reader's other rules, its faults' words among them, are unchanged.
