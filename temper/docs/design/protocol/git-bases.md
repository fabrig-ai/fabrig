# The base's git and file operations

The git component's operations on a repository's base (`../domain/worker/bases.md`), beside a checkout's (`git-operations.md`): what each runs and how it ends, a run's repository copied from its base (2.9), the base's `head` file, the start's probe of how copies go, what the start keeps of `bases/` and `warming/`, and how a store set aside takes its base. Each invocation is shaped as `git.md`, section 3 shapes one, its environment `git.md`, section 5's and its process, deadline and cancel `git.md`, section 7's; each failure is classified by `git.md`, section 6.

## 1. Where they run

- **The base being updated** is `warming/<token>`, the base in place `bases/<token>`, `<token>` its store's token in decimal (`git.md`, section 2). An update's operations name `warming/<token>`; only `Copy` and a workspace's `CopyBase` (2.9) read `bases/<token>`, and only `Place` and `Retire` move it.
- **Named, never found,** as a checkout is (`git.md`, section 3): `--git-dir=warming/<token>/git` and `--work-tree=warming/<token>/tree`, and in the store `--git-dir=stores/<token>` alone.
- **Two relative alternates:** `git/objects/info/alternates` holds `../../../../stores/<token>/objects`, and the view's `tree/.git/objects/info/alternates` holds `../../../git/objects`. `bases/<token>` and `warming/<token>` sit at the same depth, so a move keeps both reading.
- **The view** is written as `git-operations.md`, 1.13 writes a checkout's, after each operation that writes the base's git directory (`Make`, `CheckOut`, `Check`), unless it ends failed, with the alternates above.

## 2. Each operation

| Operation | Invocations | Deadline | Ends in |
|---|---|---|---|
| `Look` | 2, in the store | the forge's | `Looked { hook }` |
| `Copy` | a rename and `cp` | the disk's | `Succeeded` |
| `Make` | 4, a file's write, two directories and the view | the disk's | `Succeeded` |
| `CheckOut` | 3 and the view | the forge's | `Succeeded` |
| `Contents` | 2 or more | the forge's | `Succeeded` |
| `Check` | 2 and the view | the disk's | `Checked { files, cut }` |
| `Pack` | 1 to 4 | the disk's | `Succeeded` |
| `Place` | a file's write and two renames | the disk's | `Succeeded` |
| `Discard`, `Retire` | one or two renames | the disk's | `Succeeded` |
| `CopyBase`, a workspace's | two `cp`, 4 invocations, renames, a file's write and the view | the disk's | `Succeeded` |

`Look`, `CheckOut` and `Contents` name the repository's identity, its token reaching git as `git.md`, section 5 says; no other names one. Any of them may also end failed.

### 2.1 Look

The head fetched into the store, and its tree read for the hook (`hooks.md`, 4.4). In the store, holding its lock shared as a fetch does (`git-operations.md`, 1.14):

```
git fetch --porcelain --verbose --filter=blob:none --no-tags --no-write-fetch-head --no-recurse-submodules -- <url> +<head>:refs/temper/bases/<token>
git ls-tree -z <head> -- .temper/hooks/warm
```

- **The fetch** is read as `Fetch`'s is (`git-operations.md`, 1.3): exit 0 and one porcelain line naming `refs/temper/bases/<token>` at `<head>`; a line naming another reference or another id is `Broken`; its failures are a fetch's, a head the forge lacks `Missing { Commit }`.
- **The read:** exit 0 and nothing on stdout is `Looked { hook: false }`; exit 0 and one entry, its path `.temper/hooks/warm`, is `Looked { hook: true }`, whatever its mode, since the entry is checked in the files once checked out (`hooks.md`, 2.2); anything else is `Broken`. A blob-less store holds every tree it fetched, so the read fetches nothing.

### 2.2 Copy

`bases/<token>` copied to `warming/<token>`, by clone or by bytes as the checkout names (section 4):

`Rename` `warming/<token>` to `trash/<n>` (`git-operations.md`, 1.1), none being nothing to move; then, at the worker's root, one of:

```
cp -a --reflink=always -- bases/<token> warming/<token>      by clone
cp -a --reflink=never -- bases/<token> warming/<token>       by bytes
```

- **Exit 0:** `Succeeded`. Any other exit, or a signal, is `Broken`, its diagnostic `cp`'s standard error's tail; what it left in `warming/<token>` the update sets aside. With no `cp` (section 4) nothing is spawned, and the copy is `Broken`, `no cp on this machine`.
- **`-a`** keeps each file's mode, mtime and links, so the copy's index still matches its files by mtime and size (2.4). **Never `--reflink=auto`** (`../domain/worker/bases.md`, section 4).

### 2.3 Make

A base made from nothing in `warming/<token>`, as `Clone` makes a checkout's repository (`git-operations.md`, 1.2):

1. `Rename` `warming/<token>` to `trash/<n>`; none is nothing to move.
2. `MakeDirectory` `warming/<token>`, then `warming/<token>/home`, mode 0o700.
3. In the store, `git rev-parse --show-object-format`, read as `Clone`'s first.
4. `git init --quiet --bare --object-format=<format> -- warming/<token>/git`
5. The file `warming/<token>/git/objects/info/alternates`, written whole, holding `../../../../stores/<token>/objects` and a newline.
6. In the base's git directory, `git remote add origin -- <url>`.
7. The view, made as `git-operations.md`, 1.13 makes one that is missing, which makes `warming/<token>/tree` and its `.git`.

Exit 0 from each and the file operations done: `Succeeded`; anything else `Broken`. It names no identity: nothing reaches the forge.

### 2.4 CheckOut

The head checked out in the base being updated, keeping ignored files, with git's stat check reduced for this one check out:

```
git update-ref refs/temper/fetched <head>
git -c core.checkStat=minimal -c core.trustctime=false -c remote.origin.promisor=true checkout --force --detach <head>     with the identity's header
git clean -ffdq
```

- **Read as a copy's check out is** (`git-operations.md`, 1.5 and 1.16): the checkout fetches the contents it lacks from `origin` into the base's git directory, under the operation's one deadline; its failures are classified as `CheckOut`'s; `git clean -ffdq` removes untracked files and keeps those git's ignore rules match, `target/` among them; any other exit of the first or the third is `Broken`.
- **Why reduced:** a copy changes every file's inode and ctime and keeps its mtime and size, so git's default check would find every entry of the copied index changed and rewrite every file, defeating the copy. `core.checkStat=minimal` and `core.trustctime=false` compare a file's whole-second mtime and size alone. It is safe here: the copy's files are exactly what the base's index says, which the base's last update checked in full (2.6), and nothing else has written them. A made base's index is empty, and every file is written.

### 2.5 Contents

Every file's contents of the head that neither the base's git directory nor its store holds, as `git-operations.md`, 1.15 fetches a prepared head's tree's:

```
git rev-list --objects --no-object-names --missing=print <head>^{tree}
git -c remote.origin.promisor=true -c fetch.negotiationAlgorithm=noop fetch origin --filter=blob:none --stdin     each batch's ids on stdin, with the identity's header
```

Read and classified as 1.15's: `Succeeded`, nothing missing left. It writes no view.

### 2.6 Check

The tree checked after the hook, with git's whole check:

```
git update-index -q --refresh
git diff-index -z --name-only --no-renames <head> --
```

- **The refresh,** with git's default stat check, re-reads each file whose stat differs from the index and records its own stat, exiting 0, or 1 where a file differs; any other exit is `Broken`.
- **The listing** names each tracked file whose work tree differs from the head, changed, removed or of another type, NUL-separated; untracked files are not tracked files and are not named. Exit 0: `Checked { files, cut }`, the first `checkout.conflicts` paths, each at most `checkout.path_bytes`, and `cut` where there are more, as a merge's conflicts are kept (`git-operations.md`, 1.6); no path is a clean tree. Any other exit is `Broken`.

### 2.7 Pack

`Pack`'s count and repack (`git-operations.md`, 1.14), the store first where the operation names it, holding its lock alone, then the base's git directory, named by `--git-dir=warming/<token>/git`. Exit 0 from each it ran: `Succeeded`; any other `Broken`.

### 2.8 Place, Discard and Retire

- **Place:** the file `warming/<token>/head` written whole, of section 3's form, mode 0o600; then `Rename` `bases/<token>` to `trash/<n>`, none being nothing to move; then `Rename` `warming/<token>` to `bases/<token>`, never replacing. Each done: `Succeeded`; a failed file operation is `Broken`, whichever it was, and the domain takes the base for unknown.
- **Discard:** `Rename` `warming/<token>` to `trash/<n>`; none is nothing to move.
- **Retire:** `Rename` `bases/<token>`, then `warming/<token>`, to `trash/<n>`; each none is nothing to move.
- **The sweep** is woken by each that moved something into `trash`, as at a `Make`'s end (`git-sweep.md`, section 4).

### 2.9 CopyBase

`CopyBase { at, remote, store, head, by }`: a run's or a close job's repository copied from its base, in `Clone`'s place (`git-operations.md`, 1.2; `../domain/worker/checkouts-prepare.md`, 1.1): its work tree, and its worker's git directory's index and objects, copied from `bases/<store>`, by clone or by bytes as `by` names (section 4); its worker's git directory otherwise `Clone`'s; its HEAD detached at `head`, the base's head, which the store holds under the base's reference (2.1). `<token>` and `<dir>` are `git-operations.md`, section 1's. It names no identity: nothing reaches the forge.

1. `Rename` `workspaces/<token>/<dir>`, then `gitdirs/<token>/<dir>`, to `trash/<n>`; none is nothing to move. So a workstream's later hold copies afresh over its cached repository.
2. At the worker's root, the tree, as `Copy` copies (2.2):
   ```
   cp -a --reflink=always -- bases/<store>/tree workspaces/<token>/<dir>      by clone
   cp -a --reflink=never -- bases/<store>/tree workspaces/<token>/<dir>       by bytes
   ```
3. `Rename` `workspaces/<token>/<dir>/.git` to `trash/<n>`: it is the base's view, which the hook's git could write; the view (step 7) makes the run's afresh. None is nothing to move.
4. `Clone`'s first two steps: the store's format, then `git init --quiet --bare --object-format=<format> -- gitdirs/<token>/<dir>`.
5. At the worker's root, the base's index and objects, with the tree's flag:
   ```
   cp -a --reflink=always|never -- bases/<store>/git/index bases/<store>/git/objects gitdirs/<token>/<dir>
   ```
   the whole of `objects`, each pack with the files git keeps beside it (`.idx`, `.promisor` and the rest) and any loose object, into the directory `init` made.
6. `Clone`'s third and fourth steps on its directory: the alternates written whole, after the copy, so they are the workspace's own, then `git remote add origin -- <url>`; then `git update-ref --no-deref HEAD <head>`, so HEAD is detached at the base's head, the commit the copied index is of.
7. The view, made as `git-operations.md`, 1.13 makes one that is missing: the run's `.git` afresh, holding the copied index and HEAD.

- **Exit 0 from each and the file operations done:** `Succeeded`. Any other exit, a signal, or a failed file operation is `Broken`, `cp`'s diagnostic its standard error's tail; with no `cp` (section 4) nothing is spawned, and it is `Broken`, `no cp on this machine`. Its deadline is the disk's, the local one (`git.md`, section 7).
- **However it ends failed,** a time-out and a cancel among them, it then renames `workspaces/<token>/<dir>` and `gitdirs/<token>/<dir>` to `trash/<n>`, each where it exists, and wakes the sweep, so the hold's `Clone` finds neither (`../domain/worker/checkouts-prepare.md`, 1.1). A rename that fails there leaves the fault as it was.
- **What it carries:** the base's index, which matches the base's tree by git's whole check (2.6), and every file's contents of the base's head that the base's git directory holds; the rest is in the store (2.5), which the workspace borrows as the base does. So the check out that follows, `CheckOut` with `copied_index` (2.10), writes only the files whose contents differ from its start's, and fetches only the contents its start adds. Copying the objects, rather than borrowing the base's through alternates, keeps the workspace whole when an update moves the base out from under it.
- **Why the check out checks less:** a copy changes every file's inode and ctime and keeps its mtime and size, so git's default check would find every entry of the copied index changed by its stat, and a forced check out would rewrite every file, defeating the copy. `core.checkStat=minimal` and `core.trustctime=false` compare a file's whole-second mtime and size alone. It is safe for that one check out: the copy's files are exactly what the base's index says, which the base's update checked whole (2.6), and nothing else has written them. The refresh after it re-reads each file whose stat changed, about 7 s for fabrig's tree, once per hold, so the index records the copy's own stat, and every later git of the hold, a delivery's and a save's commit among them (`git-operations.md`, 1.7), and the run's through its view, checks as git does by default. No delivery rests on the reduced check.
- **In order with the base's moves,** which the checkout keeps (`../domain/worker/bases.md`, 4.1): no `Place` or `Retire` of the base runs while a `CopyBase` reads it.
- **Recorded against real git,** as a fact of `temper-git-transcripts` (`git.md`, section 9): after the copy, the seeded HEAD, the reduced check out and the refresh, an unchanged file keeps its mtime, a changed or deleted one is the start's, nothing is staged, `git status` is clean, and a commit after an edit made within the refresh's second holds the edit.

### 2.10 A copied repository's check outs

`CheckOut` (`git-operations.md`, 1.5) has one more field, `copied_index`, beside `clean` and `keep_ignored`, and false but here: true for the first check out of a repository `CopyBase` made, always asked with `clean` and `keep_ignored`, it runs:

```
git -c core.checkStat=minimal -c core.trustctime=false -c remote.origin.promisor=true checkout --force --detach <commit>     with the identity's header
git clean -ffdq
git update-index -q --refresh
```

then the view, as every `CheckOut`'s.

- **The checkout** compares a copied file's whole-second mtime and size alone (2.9) and writes only the files whose contents differ from the index's; it fetches the contents it lacks as `git-operations.md`, 1.5 has it, and its failures are classified as there. **The clean** removes untracked files, which the base's tree may hold, and keeps those git's ignore rules match (`git-operations.md`, 1.16). **The refresh,** with git's default stat check, re-reads each file whose stat differs from the index and records its own; its exit 0 is `Succeeded`, any other `Broken`: a file still differing from the index after the check out is one the copy and the base's index disagree on, which the base's update rules out (2.6). A failure names the invocation it ended in, `checkout`, `clean` or `update-index`.
- **Every later check out of the repository in its hold** is `CheckOut` with `keep_ignored` and without `copied_index`, so it keeps ignored files as a chat's copy's does (`git-operations.md`, 1.16), with git's default check, the index being the copy's own since the refresh.

## 3. The base's `head`

`bases/<token>/head` says which head the base is at, its remote and when it was put in place:

```
temper-base 1
<remote>
<head>
<when>
```

- **Each line** ends with a newline: the format's name and version; the remote's bytes, which hold neither a newline nor a NUL; the head, 40 or 64 lowercase hexadecimal digits (`git.md`, section 3); the wall time of its place, in nanoseconds since the Unix epoch, in decimal digits.
- **It reads** only as exactly those four lines, a regular file of at most 4,096 bytes read without following a link. Its first line is its version: a build that meets another sets the base aside, as one that meets a newer kept mark does (`../domain/worker/checkouts.md`, section 26).

## 4. Copies: the start's probe and `cp`

- **`cp` is the machine's,** the first executable `cp` on the worker's own `PATH` at its start, run by that absolute path, as git is found where `temper.toml`'s `[programs]` names none (`configuration/file.md`, 3): no setting names it. It is run as git is: at the worker's root, in section 5's environment of `git.md`, a process group of its own, killed at its deadline or its cancel and waited for (`git.md`, section 7). None found, every copy is `Broken` (2.2).
- **The probe,** once at the start, after the layout (section 5) and before the component says it has started: `warming/probe` written, one byte, then `cp --reflink=always -- warming/probe warming/probe-clone`, under the disk deadline. Exit 0 is `clone`. Anything else is `bytes`, its why the last line of `cp`'s standard error, as `cp: failed to clone 'warming/probe-clone' from 'warming/probe': Operation not supported`; no `cp`, or the probe's file not written, is `bytes` too, its why saying so. Both files then go to `trash`; a move that fails leaves its file, the answer stands, and the next start sets `warming` aside whole (section 5).
- **Told once,** in the worker's log: `<binary> worker: copies by clone`, or `<binary> worker: copies by bytes: WHY`. The answer goes to the checkout with the kept bases (section 5), which names it in each `Copy` and `CopyBase`.

## 5. At the start

Beside what `git.md`, section 2 lays out at each start:

- **`bases`** is made, private (0o700), where absent, and kept.
- **`warming`** is renamed into `trash` where it exists and made afresh, private, as `making` is.
- **Each entry of `bases`** is kept as a base only where its name is a token in decimal, as a store's is; its `head` reads (section 3); the token of the remote it names is its name; its `git/HEAD`, a regular file read without following a link, holds exactly the head's id and a newline; its `tree` and `git` are directories; and `stores/<token>` is a directory. Any other is renamed into `trash`.
- **Each base kept** is handed to the checkout with its remote, head and time, and the probe's answer (section 4), before the component says it has started, so the worker's first hello names them (`../domain/worker/bases.md`, section 6).

## 6. A store set aside takes its base

`Store`'s first step (`git-operations.md`, 1.11), which renames `stores/<aside>` into `trash`, then renames `bases/<aside>` and `warming/<aside>` there too, each where it exists, so no base outlives its store, whatever the checkout knew of it.

## 7. Tested

- **In the git component's world** (`temper/tests/worker/protocol-git`), on scripted processes and file operations: each operation's invocations, file operations and readings, its failures and what it leaves, `CopyBase`'s set-aside after a failure among them; the start keeping a whole base, setting aside `warming` and each base that doesn't read whole; the probe's two answers and the flag each copy then names; and a store set aside taking its base.
- **In the checkout world** (`temper/tests/worker/checkout`), on fake git and disk: the update's order and its ends (`../domain/worker/bases.md`, section 3), and a run's copies (`../domain/worker/checkouts-prepare.md`, 1.1) in order with them, as the checkout asks these operations.
- **Against real git:** 2.9's fact, recorded by `temper-git-transcripts`.

## 8. Open questions

- **Recorded against real git:** the readings of `ls-tree`, `update-index --refresh` and `diff-index` above follow git's documented output and are checked by step tests; recording them in `temper-git-transcripts` waits until a base's update runs against real git in the process tier. Default: step tests alone.
