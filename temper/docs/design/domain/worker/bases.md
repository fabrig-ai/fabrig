# A repository's base

The checkout child domain keeps, for each repository whose landing branch's head holds a `warm` hook (`../../protocol/hooks.md`, 4.4), a base: a work tree at that head with what the hook built in it, which a warm job brings to each new head (`jobs.md`, 2, kind 11). This document holds the base as the checkout keeps it: what it is and where it sits, how an update is admitted, runs and ends, how its copies go, what a restart finds and what the worker tells of it. Its git and file operations are `../../protocol/git-bases.md`'s. It builds `../../draft/warm-bases.md`, sections 3, 5.2, 6.2 and 6.3; a run's repository copied from its base is `checkouts-prepare.md`, 1.1.

## 1. In one page

- **One base per repository,** keyed by its remote as its store is, at `bases/<token>` beside `stores/<token>` in the worker's root (section 2).
- **Brought to each head by an update** (section 3), one at a time per base: the update builds the new base in `warming/<token>`, runs the hook there, checks the tree and puts it in place whole with two moves, so `bases/<token>` is always one whole base at one head, or nothing.
- **A head without the hook retires the base,** and costs a fetch and one read of the head's tree, never a copy.
- **Copies clone where the root can,** `cp -a --reflink=always`, and copy bytes where it can't, `cp -a --reflink=never`, as the start's probe found (section 4).
- **Copied into each run's workspace** (`checkouts-prepare.md`, 1.1), in order with its updates' moves: no move while a copy reads it, no copy while a move waits or runs (4.1).
- **Kept across starts,** each read again at the start and set aside where it doesn't read whole (section 5).
- **Told:** the hello names each base by its remote and head, the worker's log each update's steps, and the warm job's answer the head warmed (section 6).
- **No confined run is granted it** (`reach.md`, section 2); the hook that builds it is landed code run unconfined in the worker's account (`../../protocol/hooks.md`, 2.4).

## 2. The base

- **Its key is the repository's remote,** and its token its store's, the first eight bytes of the remote's SHA-256 digest (`checkouts.md`, section 2), so a restart finds each base beside the store it borrows, whatever item named the repository.
- **What it holds:**
  - `tree/`, the work tree at its head with what the hook left in it, its `.git` the run's view (`../../protocol/git-operations.md`, 1.13), so the hook's git sees the head, clean, as a run's would;
  - `git/`, its worker's git directory, bare, borrowing the store's objects as a workspace's does, with its own index, references and the contents of its head's files;
  - `home/`, the hook's `HOME` and `TMPDIR`, private, carried from each update to the next;
  - `head`, the head it is at, its remote and when it was warmed, written last (`../../protocol/git-bases.md`, section 3).
- **Which repositories have one:** those whose last update found the hook at the head. The hook is the only switch (`../../protocol/hooks.md`, 4.4); no setting turns bases on or off.
- **Its references in the store** are its own, `refs/temper/bases/<token>`, each update's fetch moving them, and no workspace's `Make` removes them (`../../protocol/git-operations.md`, 1.1), so the store keeps reaching the base's head.
- **Its store's slot.** The cache keeps at most `checkout.workspaces` times (`checkout.repositories` plus two) stores: for each place, a workspace's repositories and its documents, and one more, which an update may borrow (3.1). A store a hold or an update borrows is never set aside. A remote that finds every slot taken takes the slot of a store that nothing borrows and no base holds; only where each such store holds a base does it take the one whose base was warmed longest ago, and that base goes to `trash` with its store (`../../protocol/git-bases.md`, section 6). So a base lives at least as long as its store's slot, and is given up only to a worker serving more repositories at once than its slots hold. Why: the cache's bound is what proves a free slot for every new remote, and a base outside it would need a bound of its own, a setting that turns bases off past it; a base set aside costs one warm.
- **Kept packed:** its git directory has a count, as a workspace's repository has (`checkouts.md`, section 4): each check out and each fetch of contents an update asks in it counts, from 0 at its first warm and at the worker's start, carried by each update to the base it puts in place, due at 25. Its store's fetches count toward the store's as a prepare's do.
- **Who writes it:** the worker's operations and the hook. No confined run's reach names the worker's root. An unconfined run or job can write it, as it can write anything of the worker account's: the stores, the worker's git directories and the worker's own files (`../../draft/warm-bases.md`, 3.3).

## 3. An update

### 3.1 Admitted as a hold

- **Asked by a warm job,** for the repository its item names, at the head its request names (`jobs.md`, 2, kind 11), with the item's remote, program, identity and account. The identity's credential reaches the update's fetches alone, never the hook.
- **It holds one of the cache's places,** as a hold does, but no workspace: holds and updates together are at most `checkout.workspaces`, and a prepare or an update that finds them all taken is refused `Full`. Its store is borrowed from its admission to its end.
- **One at a time per base:** an update asked while another of the same base is in flight is refused `Busy`, as a second prepare of a held workstream is (`checkouts.md`, section 1).
- **Its first steps are a prepare's:** steps 1 to 5 below take a preparation permit (`checkouts.md`, section 7), queued in arrival order with the prepares, and give it back once settled, whatever their end. The hook and the steps after it take none.

### 3.2 Its steps

Each is one operation of `../../protocol/git-bases.md`, under its deadline, the forge's for those that reach it and the disk's for the rest (`checkouts.md`, section 6).

1. **Store:** the store is made if the cache hasn't made it, as a prepare makes it (`../../protocol/git-operations.md`, 1.11).
2. **Look:** the head is fetched into the store under the base's reference, and its tree read for `.temper/hooks/warm`. No entry there: the head has no hook, `Retire` moves the base to `trash`, if there is one, the cache forgets it, and the update ends `no hook`.
3. **Copy, or make:** with a base, `Copy` copies `bases/<token>` to `warming/<token>`, as section 4 says; with none, `Make` makes `warming/<token>` from nothing.
4. **Check out** the head in `warming/<token>`, with git's stat check reduced for that one check out, removing untracked files and keeping ignored ones: git writes only the files whose contents differ, fetching them.
5. **Contents:** every file's contents of the head that neither the base's git directory nor its store holds is fetched, so each copy later finds them in what it copies or in the store.
6. **The hook,** the job's: the update is ready, and the warm job finds, checks and runs `.temper/hooks/warm` in `warming/<token>/tree` (`jobs.md`, 2, kind 11), then tells the checkout how it ended.
7. **Check:** the index is refreshed with git's whole check, then the tracked files that differ from the head are listed. Any is the hook's fault, and fails the update. So a base's index matches its tree by git's whole check, and its tracked files are exactly its head's.
8. **Pack** the base's git directory where its count is due, and its store where the store's is (section 2), as a prepare packs (`checkouts.md`, section 4): a `Pack`'s fault fails nothing.
9. **Place:** once no copy reads the base (4.1), `head` is written, then `bases/<token>` moved to `trash` and `warming/<token>` moved to `bases/<token>`; the first warm has only the second move.

Why the head's tree is read before the copy, where the draft copies first (`../../draft/warm-bases.md`, 5.2): every move of every repository's landing branch sends each worker a warm job, hook or none (5.1), and the draft costs one without a hook at a fetch and one read of a tree. Reading it first keeps that cost, and keeps a byte copy's whole size out of it. The hook's presence read in the tree and in the checked-out files is one answer, since the check out writes the tree exactly (`../../protocol/hooks.md`, 4.4).

### 3.3 How it ends

- **Warmed:** the second move is the update's end. Before it the base is the old one; after it, the new one, at the head the job's answer names.
- **No hook:** the base retired, if there was one, once no copy reads it (4.1), nothing in `warming`.
- **Discarded:** any step that fails before the moves, a hook refused or failed or past its time, a check that finds a tracked file changed, an abort, or the job's deadline or cancel, moves `warming/<token>` to `trash` and leaves the base as it was; the job fails, naming the step or the hook. A refusal at the entrance touches nothing.
- **The moves are never cut:** an abort while they run lets them settle, and the update is answered as they ended, as a push is (`checkouts-push.md`, section 7). A place that fails leaves the base unknown: the cache forgets it, `Retire` sets aside whatever of `bases/<token>` and `warming/<token>` is there, and the next update makes one from nothing.
- **A stop or a crash** leaves `warming/<token>` for the next start to set aside (section 5); one between the two moves leaves no base, and the next update makes one from nothing.
- **Each move into `trash`** wakes the sweep, as a `Make`'s end does (`../../protocol/git-sweep.md`, section 4).

## 4. Copies: by clone or by bytes

- **Two kinds of copy:** an update's, `Copy`, of `bases/<token>` into `warming/<token>` (3.2), and a run's, `CopyBase`, of its tree, index and objects into a workspace (`checkouts-prepare.md`, 1.1; `../../protocol/git-bases.md`, 2.9).
- **Known at the start:** the git component clones a file within the worker's root at its start and hands the checkout its answer, clone or bytes and why, which the worker's log says once (`../../protocol/git-bases.md`, section 4). The checkout names that answer in each copy.
- **Where the root clones,** each copy is the machine's `cp -a --reflink=always`: seconds for fabrig's base, and almost no space until a run writes. A clone that fails there fails the update, the base staying where it was, or makes a run's repository from nothing (`checkouts-prepare.md`, 1.1), the log saying why either way, so a fault never quietly costs a byte copy's space.
- **Where it can't,** each copy is `cp -a --reflink=never`, a copy of every byte. It is still warm: `cp -a` keeps each file's mode and mtime, so a build finds the hook's outputs fresh, at the cost of the whole tree in time and space at each update and each workspace's copy. A deployment whose disk copies fabrig's base slower than the disk's deadline, `checkout.local_timeout_ms`, raises it.
- **Never `--reflink=auto`,** which falls back to bytes file by file without a word: on a root that clones, a fault would then cost a byte copy unseen.

### 4.1 Copies and moves in order

The checkout starts every copy of a base itself, so it knows which are reading each base, and orders them with the update's moves of `bases/<token>`, its `Place` and its `Retire` (3.2, 3.3), so that no copy reads a base half moved and no workspace holds half of two heads:

- **A move waits for the copies in flight:** an update that reaches `Place` or `Retire` while a run's `CopyBase` of the base is in flight asks it once the last one has ended. Its `Copy` of the base, at the update's start, reads it as a run's copy does and needs no wait: neither moves it.
- **A copy waits for a move:** a run's copy asked while a move of its base waits or runs waits, with no operation in flight, until the move ends, then copies the base then in place at its head then, or, with none left, goes on as with no base (`checkouts-prepare.md`, 1.1). New copies never pass a waiting move, so a stream of holds can't hold an update back for ever.
- **Each wait counts against its operation's deadline,** fixed when the wait begins, the disk's for each (`checkouts.md`, section 6), and the operation is asked with it once the wait ends. One whose deadline has passed by then is never asked: a `Place` ends its update discarded, the base as it was; a `Retire` leaves the base to the next update; a copy's repository goes on as with no base, nothing having set it aside, and the worker's log tells it as a failed copy (`checkouts-prepare.md`, 1.1). Copies in flight were asked before the move and end by their own deadlines, so a move waits at most one disk deadline: seconds where the root clones.
- **An abort or a release** ends a waiting copy's prepare aborted at once, as a prepare waiting for another's store does (`checkouts.md`, section 7), and a waiting `Place`'s update discarded. The moves themselves are never cut (3.3).
- **No file lock:** only a reader outside the worker needs one, CI's (`../../draft/warm-bases.md`, section 9).

## 5. Across a restart

- **Kept, as a store is** (`../../protocol/git.md`, section 2): a cache whose loss costs one warm. At each start the git component sets `warming` aside whole, as it sets aside `making`, and reads each `bases/<token>`: it keeps one whose `head` reads, names a remote whose token is the directory's, names the commit its git directory's `HEAD` is at, whose `tree` and `git` are directories and whose store is there; it sets aside any other (`../../protocol/git-bases.md`, section 5).
- **The cache starts with each kept base,** its store's slot taken under its remote, newest warm first, as many as its slots hold; one past them is forgotten, and its remote's next update, finding it, sets it aside as it puts the new one in place. Every count starts at 0.

## 6. Told

- **The hello names each base the cache holds,** by its remote and head, the most recently warmed first, at most 256, in temper's `Bases` record carried as the hello's application bytes (`../../protocol/channel.md`, section 2; jig's `protocol/channel/records.md`, 1), so the engine can bring a worker that was away up to each branch's newest head (`../../draft/warm-bases.md`, 5.1).
- **The warm job's answer** says the head warmed or that the head has no hook, or fails naming the step or the hook (`jobs.md`, 2, kind 11), so the base stays at its previous head and later workspaces pay the difference; a place that fails is the exception, leaving no base until the next update makes one from nothing (section 3.3).
- **The worker's log** has one line at each update's end: the base's token and remote, the heads it moved from and to, each step's time, and how it ended; and one at the start saying how copies go (section 4).

## 7. Later

- CI reading a base is the draft's (`../../draft/warm-bases.md`, section 9); a base per goal branch, jobs' checkouts copied from a base, skein's files cloning each file, and the rest are its section 11.
