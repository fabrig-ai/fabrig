Contract: what io leaves on disk when it replaces a file and when it keeps a private one: the replace's order and outcomes, its temporaries' names and the modes it gives; hearth's and jig's stores, whose scans tell io's temporaries by name, and every owner that keeps a record or a secret between runs depend on it.

# Files on disk

`skein_io::file`'s `Store` replaces a file whole, and `OpenPrivate`, with
`Load` and `Store` beneath the root it opens, keeps a private one. What
the rest of the file layer does is the area's map, [`README.md`](README.md).
What a file holds, and its name, are its owner's.

## Durable replace

Replacing a file whole is how a service keeps a record it must neither
lose nor tear: a store's file, a configuration it writes, a token record.
It is the kernel's idiom (`Create`, `Write`, `Sync`, `Rename`, then `Sync`
of the directory) as one request, run by io.

- **In order:** `Stat` the old file, opened to read, for its permission
  bits; `Create` the temporary, beside the target in its directory, with
  those bits; `Write` it all; `Sync` it; `Close` it; `Rename` it over the
  target; `Sync` the directory. `Stored` carries the new content's digest.
- **One request, one terminal,** answered `Stored` only after the
  directory's `Sync`: the new content then survives a crash. A reader
  sees the old file or the new, never part of either.
- **The temporary** is named `<target>.skein-<16 hex>`: the target's name
  (its first 230 bytes), `.skein-`, and 16 lowercase hex digits drawn
  from io's seeded randomness. The name's shape is part of the contract,
  so that an owner's scan can tell io's temporaries from its own names. A
  `Create` that finds the name taken (`Exists`) draws another.
- **The mode** is the old file's permission bits, never its setuid,
  setgid or sticky bits. A target that does not exist, or cannot be
  opened to read, is made with `0o666` less the umask. A private file is
  made `0o600` (below).
- **A symbolic link at the target** is replaced by the file, not written
  through: the rename gives the link's own name the new file.
- **The rename is the commit.**
  - Before it, a failure, a deadline, a cancel or a `Conflict` found at
    the recheck removes the temporary before the one terminal, and the
    old file is as it was. So does a rename that does not commit: an
    `Absent` one that finds the target taken, or one whose flag the
    filesystem rejects. If the temporary cannot be removed, as on a file
    system that has turned read-only, the terminal says so and names it,
    and nothing waits on it. The old file is still as it was, the next
    replace of the target does not depend on the temporary, and a scan
    may remove it.
  - After it, the new file is in place. A failure of the directory's
    `Sync`, or its deadline, answers `Failed` saying that the replace
    committed: the new content is what a reader sees, and its durability
    is unknown. Nothing is rolled back, and the same replace done again
    makes it durable.
  - A cancel after the rename is not honoured: the request runs to its
    terminal.
  - Rolling back would need a second copy of the old file, and would
    still leave a window a crash could fall in, so none is kept.
- **What a crash leaves:** the old file or the new, whole, and at most a
  temporary beside the target, named from it. The next replace of the
  target does not depend on it, and a scan may remove it.
- **What the request expects of the target,** one of three, always
  stated:
  - `Any`: replace whatever is there, or nothing. No read of the old file
    is needed, so a target io cannot read is replaced all the same;
  - `Absent`: there must be no target at the final rename. Any entry
    there, including an unreadable file, a dangling link or a directory,
    is answered `Conflict` without replacing it;
  - `Digest`: the target must hold exactly the content with this digest.

  `Any` skips the conditional recheck; opening the old file for its mode
  still applies. For `Absent` and `Digest`, io checks once more before
  the rename. A failed expectation, or a target io cannot read for
  `Digest`, is answered with nothing replaced: `Conflict` or the read's
  fault. `Absent` also commits with `RENAME_NOREPLACE`: even when two
  creators both rechecked a missing target, only one can create it; the
  other answers `Conflict` and cleans its temporary before that terminal.
  A filesystem that rejects the flag with `EINVAL` answers `Failed` with
  `InvalidArgument`, uncommitted, after temporary cleanup; io never
  retries with a replacing rename. `Digest` uses a replacing rename after
  its optimistic recheck: a recheck is not a lock, and an outside writer
  can change the target between that check and the rename.
- **Not here:** updating part of a file, or a set of records larger than
  one write. Those are skein-kv's.

## Private files

A secret a service keeps between runs, such as a token record or a key,
lives in a private directory, readable by the service's user alone. io's
part is the modes and the checks; what the files hold, and their names,
are the owner's.

- **A private root.** The directory is made `0o700` if it is absent, the
  directory it lies in synced, and opened beneath its root as a root of
  its own, without following a link at its name. io stats what it opened
  and refuses it unless it is a directory with no group or other
  permission bits and the expected owner, saying what it found unsafe (a
  link, a non-directory, group or other bits, another owner), so an owner
  tells a planted file from a failed read.
- **Private files are made `0o600`,** less the umask, which only takes
  bits away, and are replaced whole with that mode, never with the old
  file's: a file found with group or other bits is not copied forward.
- **Reading one checks what was opened:** a regular file, reached
  without following a link, with no group or other permission bits, one
  link, and the directory's owner. Anything else is refused unread. It is
  read whole within a stated maximum. If a replace by rename between
  opening and stat leaves the opened file with no links, a private load
  closes it and reopens its path once. It checks the new file's metadata
  by the same rules, then reads that version. A second such replace is
  refused; every other private-file refusal is unchanged.
- **What io does not do:** encrypt, lock, or keep a secret out of memory.
  A secret's bytes are its owner's, which keeps them out of logs, traces
  and `Debug`. io's own `Debug` of a request, an event or `FileIo` prints
  a file's contents as their length.

The checks of owner and links need the kernel's `Stat` to answer both.
The owner they expect is the process's own effective user: the shell
reads it once at startup and gives it to io's file configuration, never
inferred from a path or its parents. A private root or file owned by
anyone else is refused, saying so.

- **A denied open is still named.** A private root or file of another
  user is usually unreadable to this one (`0o700`, `0o600`), so its open
  fails with `Permission` before there is anything to stat. io then opens
  the same path again, beneath the same root, for its path only
  (`OpenHow::PathNoFollow`), which needs no permission on the entry
  itself, stats that, closes it, and answers the refusal it found:
  another owner, a link, a non-directory, group or other bits, in the
  order the checks above take. Only when that stat finds nothing unsafe
  (a `0o000` directory of this user, say), or the path-only open fails
  too, is the answer the first open's `Failed`, unchanged.
- **The path-only descriptor decides nothing.** It is never read and
  never makes a file acceptable: every check that admits a root or a
  file is made on the descriptor that will be read. It only names a
  refusal, so a swap between the two opens can change which refusal is
  told, never let an unsafe file be read. This is why a user who once ran
  the service as root hears that the directory is root's, not that
  permission was denied.
