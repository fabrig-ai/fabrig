# The base's git and file operations

The git component's operations on a repository's base (`../domain/worker/bases.md`), beside a checkout's (`git-operations.md`): what each runs and how it ends, the base's `head` file, the start's probe of how copies go, what the start keeps of `bases/` and `warming/`, and how a store set aside takes its base. Each invocation is shaped as `git.md`, section 3 shapes one, its environment `git.md`, section 5's and its process, deadline and cancel `git.md`, section 7's; each failure is classified by `git.md`, section 6.

## 1. Where they run

- **The base being updated** is `warming/<token>`, the base in place `bases/<token>`, `<token>` its store's token in decimal (`git.md`, section 2). An update's operations name `warming/<token>`; only `Copy` reads `bases/<token>`, and only `Place` and `Retire` move it.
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
- **Told once,** in the worker's log: `<binary> worker: copies by clone`, or `<binary> worker: copies by bytes: WHY`. The answer goes to the checkout with the kept bases (section 5), which names it in each `Copy`.

## 5. At the start

Beside what `git.md`, section 2 lays out at each start:

- **`bases`** is made, private (0o700), where absent, and kept.
- **`warming`** is renamed into `trash` where it exists and made afresh, private, as `making` is.
- **Each entry of `bases`** is kept as a base only where its name is a token in decimal, as a store's is; its `head` reads (section 3); the token of the remote it names is its name; its `git/HEAD`, a regular file read without following a link, holds exactly the head's id and a newline; its `tree` and `git` are directories; and `stores/<token>` is a directory. Any other is renamed into `trash`.
- **Each base kept** is handed to the checkout with its remote, head and time, and the probe's answer (section 4), before the component says it has started, so the worker's first hello names them (`../domain/worker/bases.md`, section 6).

## 6. A store set aside takes its base

`Store`'s first step (`git-operations.md`, 1.11), which renames `stores/<aside>` into `trash`, then renames `bases/<aside>` and `warming/<aside>` there too, each where it exists, so no base outlives its store, whatever the checkout knew of it.

## 7. Tested

- **In the git component's world** (`temper/tests/worker/protocol-git`), on scripted processes and file operations: each operation's invocations, file operations and readings, its failures and what it leaves; the start keeping a whole base, setting aside `warming` and each base that doesn't read whole; the probe's two answers and the flag each copy then names; and a store set aside taking its base.
- **In the checkout world** (`temper/tests/worker/checkout`), on fake git and disk: the update's order and its ends (`../domain/worker/bases.md`, section 3), as the checkout asks these operations.

## 8. Open questions

- **Recorded against real git:** the readings of `ls-tree`, `update-index --refresh` and `diff-index` above follow git's documented output and are checked by step tests; recording them in `temper-git-transcripts` waits until a base's update runs against real git in the process tier. Default: step tests alone.
