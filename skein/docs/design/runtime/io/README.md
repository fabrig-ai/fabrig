# io

## Purpose

`skein-io`, the lowest step layer of every service. It owns sockets,
pipes, files, child processes and the service's own signals, the
operations in flight on them and their receive and send queues, and it
is the only layer that sees a descriptor or a kernel error. Below it is
the kernel boundary (the backends); above it, a service's protocol layer
(the runtime's map, [`../README.md`](../README.md)).

## Ideas

- **Two machines, one kernel.** `Io` runs sockets, pipes, children,
  signals and append streams; `FileIo` runs file requests. A service
  holds both and hands each completion to the one whose operation it
  was: `FileIo`'s tokens carry `file_layer::LANE`, which `Io`'s never do.
- **Entities and owners.** Listeners, sockets, children and their pipes
  share one slab of `Limits::sockets` slots, one namespace of tokens, so
  `Close` and `Abort` name any of them. Every event names first the owner
  the layer above gave; an accepted socket goes to the listener's owner,
  which binds or rejects it.
- **Streams** speak lib's stream vocabulary, the same for a socket, a
  pipe and an append file: one receive in flight while the intake has
  room, one send in flight in order, the rest queued under the output
  cap, a short transfer continued from its offset.
- **Close is graceful:** flush, half-close, discard until the peer ends
  or the close deadline passes, then close, so a refusal mid-upload
  reaches the peer. `Abort` closes at once; `CloseAfterFlush` skips the
  wait. An operation stopped by either stays settling until its
  completion arrives.
- **Addresses, never host names:** an `Addr` is a socket address or an
  in-process `Name`. A connect to a name is joined in memory to a socket
  its listener accepts, with no kernel between them, through the same
  requests and events as TCP.
- **Children are pidfds from the start**, each in a process group of its
  own. Its exit is observed unreaped; closing a child kills its group,
  then reaps it. `SpawnAlone` kills the child alone; `SpawnMeasured`
  reports its usage when reaped. A pipe, a held listener (`Given`),
  `/dev/null` or the service's own 0 to 2 fill its descriptor table. A
  signal carries its `Reason`, which no one acts on. A spawn may carry a
  reach ([`reach.md`](reach.md)).
- **The service's signals** arrive through an adopted signalfd:
  `Shutdown` (naming the live child that sent it, where the backend can
  tell), a hangup, and `Resized`, after which the owner asks `Window`.
- **Files beneath roots.** Every path resolves beneath an open directory
  (`RESOLVE_BENEATH`). Whole files are one request each (`Load`, `Scan`,
  `Store`); open files work at offsets; a directory is listed whole or by
  pages; `Lock` never waits. A record is replaced whole and durably, a
  secret kept privately ([`files.md`](files.md)); a trace or a log is an
  append stream the shell opened and io adopted.

## Invariants

- One terminal per request and one `Closed` per owned entity, the last
  event for that owner; `Failed` and `End` are told at most once.
- An entity is retired only once nothing of it is in flight, so a
  completion always finds it. A request naming a gone or closing entity
  is dropped.
- Each entry point submits at most its `MAX_OUT`; the stage takes ready
  work, then completions, then deadlines, and takes a request only while
  `Io::takes` says it can hold a refusal.
- A transfer the kernel interrupts (`EINTR`) is reissued by the backend
  before io sees it; only a requested cancel answers `Cancelled`.
- A receive is in flight only while the intake has room, a send only
  for queued output under its cap, an accept only while the owner has
  room, at most `Limits::accepts` an iteration.
- A shortage of buffers or descriptors is retried after `Limits::retry`,
  never at once.
- A signal to a child's group never reaches a stranger: the group's id is
  the child's pid, held unreaped until its close.
- A file request ends after every descriptor it opened is closed. An
  operation the kernel cannot cancel answers its own result, whatever the
  deadline; a store gives up only before its rename.
- What io makes by a path (a store, a directory) is durable before it
  answers.

## Edges

- **lib:** the stream vocabulary, `Queue`, `Env`, `Token`, `Time`.
- **The kernel boundary:** the records in `skein_io::kernel` (`Op`,
  `Submit`, `Complete`, `Done`); the backends that run them, ring,
  readiness and macOS in `skein-shell`, the simulator in `skein-sim`.
- **The shell** opens roots, adopts listeners, pipes, append files and
  the signalfd, gives the effective user, runs the reach helper and
  checks at startup whether a reach can be enforced.
- **Above:** every protocol machine; skein-kv's open files and logs;
  skein-oauth-accounts' private files; hearth's and jig's stores, which
  scan for io's temporaries; temper's confined commands.

## Decisions

- No connect timeout and no policy deadlines: the owner holds them. io
  keeps only a close's, a retry's and the write deadline an owner states
  for a file or pipe that may stall.
- io's own `Error`, holding only what the layer above can act on
  (`Refused`, `Unreachable`, `TimedOut`, `Reset`, `Busy`, `Reach`, `Other`).
- `Connecting` hands over the socket at once, so its owner can abort it;
  `Listening` carries the bound address, so port 0 works.
- A refusal for want of a slot is held (`Limits::refusals`) and told on
  the next pass, as there is no entity to hold it.
- `pidfd_spawn`, not `std::process`: the kernel stops a reused pid from
  being signalled.
- A child in its own group, so a terminal's interrupt reaches the
  service alone; closing kills the group, so a timed-out command ends
  within its deadline.
- No rollback after a replace's rename: it would need a second copy and
  still leave a crash window.
- An append stream doesn't sync: what must survive a crash is replaced
  whole.
- Joined sockets carry no TLS and meet none of the simulator's faults.

## In the code

- `skein-io`: `Io`, `Limits`, `valid`, `stage::{up, down}`, `Request`,
  `Event`, `Error`, `Addr` and `Name`; `kernel` for the records, `Spawn`,
  `Reach` and `Unenforced`; `file` and `file_layer` for `FileIo`, its
  `Limits` and `step`.
- Backends and the reach helper: `skein-shell`; the simulator and its
  fake machine: `skein-sim`, `skein-fake-machine`.
- Step tests in `skein-io`'s `src/tests`; io worlds in `skein/tests/io`
  (`skein-io-world`), over the simulator and on the real ring.

## Contracts

- [`files.md`](files.md): what a durable replace and a private file
  leave on disk, the temporaries' names among them.
- [`reach.md`](reach.md): what a spawned tree may reach, and how each
  backend enforces it.

## Open questions

- Whether lib's `Fault` names a stall, so an append stream's owner tells
  a filesystem that stopped from one that refused.
- An operation the kernel cannot interrupt keeps its stream settling and
  its process from ending.
- Whether a world may reset a joined pair, or cut a move short, as it can
  a socket.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
