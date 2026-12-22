# The checkout's git

## Purpose

The worker's io for its checkouts: the git component runs each operation
the checkout domain asks for (a store, a clone, a fetch, a check out, a
merge, a commit, a push, a base's copy and the rest) as a fixed sequence
of git invocations and file operations, and answers with its terminal.
It serves the worker's root, and through it every run, merge job and
landing that touches a repository. Part of
[the protocol layer](../README.md).

## Ideas

- **One component, every operation.** The root asks for an operation
  with a deadline and may cancel it; the component answers each with
  exactly one terminal. It is step code, a child of the worker's
  protocol layer, with its own entrance limits.
- **A fixed sequence per operation:** a few git invocations, each a
  process in a group of its own, under the operation's one deadline.
  Which comes next depends only on what the last said; nothing retries.
- **git as it ships, told exactly what to do.** git runs by an absolute
  path (a repository item's, or the worker's configured one), version
  2.41 or newer, in an environment given whole, with settings on the
  command line that turn off hooks, credential helpers, the file system
  monitor, background maintenance and every transport but HTTP(S).
- **Credentials in the environment alone:** a git identity's token as an
  extra header through git's configuration variables, a commit's author
  through git's author variables; never in an argument, a URL, a
  repository's configuration or a file.
- **The remote is a URL on the command line,** made by the engine from
  the forge's git base, owner and name; a repository's configuration
  never says where git connects, but for the lazy fetch from `origin`.
- **Read by exit status first,** then git's machine output (porcelain
  lines, NUL-separated paths, object ids); standard error, read in the C
  locale, only classifies a failure, its tail kept as a diagnostic.
- **One blob-less store per repository,** a bare repository outside
  every workspace whose objects each checkout borrows; contents a check
  out or a merge lacks are fetched within the operation, so a run's own
  git fetches nothing. A store or a repository past 50 packs is repacked.
- **Two git directories per checkout:** the worker's, named on every
  invocation, its configuration and references the worker's alone; and
  the run's `.git`, a view of the worker's that git never reads back.
- **Bases:** a repository warmed at a head and copied into workspaces,
  by reflink where the start's probe finds `cp` can, by bytes otherwise.
- **Never forced:** a push moves a branch by fast-forward, an expected
  head adds a compare-and-swap, and a branch is created only where none
  exists.
- **The sweep:** what a `Make` or a store set aside moves into `trash`
  is emptied one file operation at a time, passing over and reporting
  once what it can't remove.
- **A delivery's own messages** are read bounded: the commits between
  the pin's merge base and the delivered commit, up to 256 and 1 MiB,
  or no list at all.

## Invariants

- An operation ends only once its processes have closed: a deadline or
  a cancel kills the invocation's group, and nothing of it touches the
  workspace afterwards.
- No identity's value appears in an argument, a URL or a file.
- A base never outlives its store: setting a store aside takes its base.
- A base's `head` file reads only in its exact form and version; any
  other sets the base aside.
- One fetch or pack at a time per store, waiters in order.
- The sweep does nothing once the worker shuts down; what is left is
  swept after the next start.

## Edges

- **The checkout domain** (`temper-worker-domain-checkout`) names the
  operations and their terminals ([the domains' map](../../domain/README.md)).
- **The engine's protocol layer** binds each checkout's remote and
  optional Git program for its workspace item. The Git identity's value
  reaches the worker separately, in a grant.
- **skein's io** runs the processes and file operations.
- **Configuration** names the worker's git and limits
  ([its map](../configuration/README.md)).

## Decisions

- git's plumbing and porcelain output, not a git library: the shipped
  binary is the reference, and its transcripts test the parsers.
- Blob-less stores: one deployment's forge holds 50 MB of commits and
  trees; contents come as a checkout needs them.
- Settings on the command line rather than a repository's configuration,
  so nothing a repository holds runs or redirects git.
- Classified against git 2.47's messages, from 2.41 on; another
  version's wording reads as broken until captured.
- Git LFS is not supported: large files stay pointer files.
- A run's git fetches nothing of its own, since a fetch would put the
  identity's token in its reach.

## In the code

- `temper-worker-protocol-git`: the component (`component`), each
  operation's sequence (`sequence`, `operation`), the invocations
  (`invocation`), the parsers (`output`), bases and copies (`base`,
  `copies`), the sweep (`files/sweep`).
- `temper-worker-domain-checkout`'s `git::Op`: the operations.
- Transcripts of real git: `temper/bin/temper-git-transcripts`, with
  `temper-git-transcripts-tool`; the fake git program:
  `temper-fake-git` and `temper-fake-git-hosted`.

## Contracts

None: git's arguments and output are git's, and the files the component
writes are its own, set aside when another build meets them.

## Open questions

- Containment: git and agents still run as one user.
- How a repack cut short at its deadline, or a store whose repack
  outgrows it, is treated; today it is cut each time.
- Nothing collects a store's or a base's objects over the worker's life.
- A forge whose certificate needs trust of its own for git.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
