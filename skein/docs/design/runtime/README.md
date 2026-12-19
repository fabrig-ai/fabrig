# skein's runtime

## Purpose

What a service's process stands on below its own steps: `skein-lib`, the building blocks
every step crate shares; the kernel boundary io submits to and the backends that carry it
out; and `skein-shell`, the kit a binary's `main` starts, loops and ends with. It serves
every step crate and every binary of every tree. io's step layer is a sub-area of its own,
[io](io/README.md). What was asked and isn't built is in [`unbuilt.md`](unbuilt.md).

## Ideas

- **lib:** what step code needs and the subset doesn't give it: handles (`Id`, `Slab`,
  `Token`), containers, owned bytes and their readers and writers, `Secret`, base64,
  SHA-256 and HMAC, SHA-1 for git's names, a line diff, the stream vocabulary, time
  (`Time`, `Wall`, `Civil`, `Deadlines`), `Rng` and `CryptoRng`, `Env`, `Lifecycle`, state
  digests, the journal and the request table. Missing mechanism goes into lib.
- **Limits at the edges, growth inside:** a capped container refuses past its cap, handing
  the value back, and prices what it allocates; an uncapped one grows, for what no peer
  can push in.
- **The journal:** a commit barrier; outputs held behind a numbered commit leave once it
  is durable. **The request table:** keyed requests kept before sent, one attempt in
  flight, retried with backoff, parked while the link is down, retired past retention.
- **Records, not calls:** io submits a record and gets it back with its result; buffers
  move inside the record. Kernel structures and error numbers stay in the backend.
- **Three backends, one contract:** the ring (io_uring), the readiness backend (each call
  made without blocking, then waited for on epoll or kqueue; files run at submit), and the
  simulator.
- **Files beneath a root:** a root is an open directory; only `Open` takes a path,
  resolved beneath it; every other operation names one entry of an open directory.
- **The kit:** `Kernel`, `Clock`, the seeds, and `drive`, the loop over a service's
  `Host`. Startup is each `main`, step by step, with the kit's functions: settings, files
  and secrets read before io, roots, trust roots, terminal modes, listeners, a durable
  file.
- **A binary's table:** its commands, settings and variables, each in its set; help,
  version line, refusals and reference documents are rendered from it.
- **A reach:** a spawn confined by Landlock through a helper, the service's own executable.
- **Fail-stop:** `skein_fail_stop::install`, first in every `main`, aborts on a panic with
  one forced backtrace, its `panicked at` line repeated at the end.

## Invariants

- lib depends on nothing, is `no_std` with `alloc`, and builds for `wasm32` too.
- Every operation completes exactly once, cancelled or not; a cancel is an operation and
  completes too. Single-shot only, so the completion queue can't overflow.
- A synchronous operation runs at submit and completes at the next reap; io can't tell.
- Sockets behave as Linux's do on every backend and in the simulator.
- The ring is taken unless io_uring is refused outright (`ENOSYS`, `EPERM`); then the
  readiness backend, and `Kernel::chosen` says why. Nothing a binary is given chooses.
- One floor, no feature checks: Linux 6.12; macOS 15 on Apple Silicon. Below it, or with
  invalid edge limits, the service doesn't start.
- The loop ends when the service holds nothing, bounded only by io's deadlines; a signal
  after the last word turns graceful closes into aborts. Nothing outlives the loop.
- A crash closes nothing: children outlive it, but for one started to die with its parent.
- `Secret` and `Buffer` print lengths, never bytes. A secret read at startup is a private
  file (no link, no group or other bits, one link, owned by the effective user), or it is
  refused unread.
- What must not be guessed comes from `CryptoRng`, keyed from the kernel at start; a fixed
  start (`FixedStart`) replays a walk and guards no real account.
- Trust roots are the machine's bundle (`SSL_CERT_FILE`, else the distributions' known
  paths) or one DER file, read as bytes within configured bounds; a malformed block is
  skipped and counted, and the counts go to the caller.
- Terminal modes set at startup are restored at the end and before a panic's report.
- A reached spawn never runs with less than its reach.

## Edges

- [io](io/README.md) alone uses the kernel records; a service uses lib, `Host` and `drive`.
- skein's [testing](../testing/README.md): the simulator, the conformance suite every
  backend meets, the world harness hosting the shell's own `Host`, the counting allocator.
- `skein-tls` turns the trust roots' bytes into its configuration.
- The foundation's [programming model](../../foundation/programming-model.md) is what lib
  and the loop carry out; [cli.md](../../foundation/cli.md) is what the table renders.
- Every tree's binaries take the table; their reference documents sit beside it in each
  crate's `reference/`.

## Decisions

- Records that carry their memory, not calls: no other code can name a buffer the kernel
  holds, and a backend needs nothing but the records.
- A readiness backend, rather than refusing hosts without io_uring: containers on
  Docker's default profile, and macOS.
- No fallback on want of memory: it would keep the process on the weaker backend for life.
- `Open` follows links that stay beneath its root, not `RESOLVE_NO_SYMLINKS`: a
  workspace holds them.
- An operation newer than the floor stays synchronous until the floor moves.
- Optimisations (multishot, registered buffers, fixed files, zero copy, batched submits,
  kernel TLS) wait behind the records until measured.
- The helper is the service's own executable: one file to ship, no version to skew.
- `Host`, settings and the table are portable to `wasm32`, fenced by target, not feature.
- The kit holds no startup function: each `main` reads, then calls `drive`.
- The request table stays in lib though jig is its one user outside skein: it is generic,
  as no jig step crate may be.
- No common environment page: each binary's document depends on its own table alone.

## In the code

- `skein-lib`; `skein-io`'s `kernel` module, the records and `Routes`, whose documentation
  states each record's rules.
- `skein-shell`: `Kernel`, `Backend`, `Clock`, `drive`, `Host`, `startup`, `settings`,
  `Table`, `helper`; per system `linux`, `darwin` and what they share in `posix`; `keeper`
  for harnesses alone.
- `skein-fail-stop`.

## Contracts

- [`shell-table.md`](shell-table.md): what a binary's table prints and reads.
- [`reach.md`](reach.md): how a reach confines a spawned command.

## Open questions

- Each is a `Question:` line in [`unbuilt.md`](unbuilt.md).
