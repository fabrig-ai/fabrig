# The checkout's git operations: commit messages

Provisional, 2026-12-06. How `temper-worker-protocol-git` reads the
messages of a checked delivery's own commits. The settings and failure
terminals are those of [`git-operations.md`](git-operations.md), section 1.

## 1. CommitMessages

| Operation | Invocations | Ends in |
|---|---|---|
| `CommitMessages` | 2 or 3 | `CommitMessages { messages }` |

- **Input:** a repository, its pinned landing commit, and the proposed
  delivery's commit. The worker's git directory is read without touching
  the checkout or the forge.
- **Its range:** `git merge-base <pin> <commit>`, the same base as the
  check reads (`../domain/forge/reds.md`, 5.2), with the delivered commit
  in place of HEAD. With no common base the operation fails. `git
  rev-list --max-count=257 <commit> ^<base> --` names commits reachable
  from the delivered commit, excluding the base and its ancestors. An
  empty listing returns an empty list; a 257th commit returns no list.
- **Its messages:** give those ids on stdin to `git cat-file
  '--batch=%(objectname) %(objecttype) %(objectsize)'`. Read its frames in
  order, taking the bytes after each raw commit's headers. Count up to
  1 MiB of messages in all, not counting the framing or commit headers.
  Past that bound, stop and return no list, never a partial list. A bad
  frame, missing object or failed command fails the operation.
- **Its caller:** a checked change with a pin uses the messages before
  asking for push admission (`../domain/finding-proofs.md`, 4). No list
  refuses the push: `the change's claims: its commits are past what the
  worker reads`.

## 2. Open questions

None.
