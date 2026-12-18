# The client and hearth's faces

## Purpose

How people, scripts and, later, an engine reach hearth. Today that is the
`hearth` binary's command line: `render`, `diff` and `build`, run
in-process by any user on a developer's machine or in CI, over a local
repository and a store of the user's own. The faces designed around it
(the steward's socket, root-only commands, standalone mode, the wire to an
engine) are unbuilt and listed in [`unbuilt.md`](unbuilt.md).

## Ideas

- **The client** is the `hearth` binary's face. It holds no state: it
  makes one call, prints the records that answer it, and exits with a code.
- **In-process:** the client hosts the builder's domain and protocol layer,
  the code a daemon's builder will run, in its own loop. Its shell reads
  the arguments and two environment variables, opens the store's
  directories as roots, adopts standard output and standard error as
  streams, and returns the outcome's code.
- **A call** is `render`, `diff` or `build`, a value of the builder's
  vocabulary; the binary's argument reader makes it.
- **Records, printed:** every answer is a stream of typed records the
  domain sends; the client's protocol layer prints them. A spec, a change
  and an error are render's values; the records crate keeps types of its
  own only for what render lacks: the refusal before an answer, progress,
  a build's layers, the outcome.
- **Two forms, two streams:** text for people, JSON lines for scripts;
  the answer on standard output, progress and refusals on standard error,
  each stream with its own version line in JSON.
- **The outcome:** the terminal record, worst over the whole answer,
  mapped to the exit code by one total function.
- **Faces, as designed:** one domain behind three faces, the local
  client, standalone mode and an engine over the wire. The steward is
  the face; the activator has none and hears only its steward. A machine
  converges on its own or follows its engine, never both.

## Invariants

- A revision is always a commit: what is not committed is not rendered.
- Standard output holds only the answer; a refusal before an answer
  prints nothing there.
- Within a major version of the printed records, records and fields are
  only added.
- The client reads no configuration file, and of its environment only
  `XDG_CACHE_HOME` and `HOME`; the store's directories it makes are mode
  0700.
- A record the printer refuses fails the answer; a stream that breaks
  ends it with "try again".
- The worst outcome wins: usage, then failed, then try again, then a
  negative answer, then done.

## Edges

- **Reads:** the builder's service, domain and protocol layer, which
  render, resolve and plan builds over the store
  ([render](../domain/render/README.md), [store](../domain/store/README.md),
  [build](../domain/build/README.md)); render's vocabulary for the
  values it prints; git and mmdebstrap at fixed paths.
- **Read by:** people; scripts and CI, which read `diff --json`; the
  builder's worlds and the binary's end-to-end tests, which run it as a
  process ([testing](../testing/README.md)).
- **As designed:** the steward serves the client's socket and dials an
  engine; the activator runs the root-only commands' code
  ([activator](../domain/activator/README.md),
  [slots](../domain/slots/README.md), the tree's [map](../README.md)).

## Decisions

- Records, not text: the domain never formats, so every face prints the
  same values; the tab-separated lines of the tools hearth replaces go.
- One owner for each record's values: the printer maps render's types to
  version 1's names, so no second set of types holds the version, and a
  new version moves without a bridge.
- Exit codes: 0, 1 and 2 keep the replaced tools' meanings (1 an answer,
  2 a failure); the rest are `sysexits.h`'s, so a script can tell a
  missing daemon or a refusal from a failed build. Folding them into 2
  was turned down.
- A local repository is always rendered in-process, as the user who
  asked: a daemon cannot read a user's checkout (a home is often 0700,
  and git refuses a repository another user owns).
- Nothing configures the in-process client: built-in limits, no proxy;
  the builder's configuration is a value its host makes, and the test
  tiers make their own.
- One binary, one command set: the replaced tools' commands fold into
  `hearth`, and a fix is a new slot, never a patch in place.
- Every effect is keyed or conditional, even from the client, so the
  local face already proves what the wire relies on.
- Generic at the wire, Debian inside: an engine sees targets, revisions,
  slots, keys and parts by name and digest, never a package, a layer or a
  subvolume; another backend is another daemon speaking the same wire.
- hearth dials out to its engine, so machines need no inbound port; a
  reboot is a redial, and the hello after it tells what held.
- Agents only read: facts, events and telemetry are reads, and the
  engine's orders the only writes; `shell` stays local and read-only.
- Standalone mode follows a desired revision set locally, a commit or a
  branch to follow, with `trial: auto|manual`, so a laptop reboots into a
  new slot only when its user chooses.
- A failed pass falls in one of three classes: a configuration error
  waits for another commit; an operational failure (git, a resolution, a
  fetch) is retried with backoff; an output that failed to build, verify
  or hold is refused.
- Refusals are keyed by the prepare key (output, slot parts and
  generations), never the output alone, so a new secret or identity
  tries again; a corrupt layer is built again, not refused; the client
  can clear a refusal.

## In the code

- `hearth` (`hearth/crates/hearth`): the binary; `main.rs` the shell,
  `argv` the argument reader, `Client` the host, `Invocation`.
- `hearth-client-protocol-records`: `records::Record`, `form::print`,
  `printer`, `outcome::{Outcome, code}`, `startup::Startup`,
  `CLIENT_VERSION`.
- `hearth-protocol-builder`'s `client` module: the ordered record stream
  and its terminal outcome; `hearth-service-builder` wires the builder
  for the client.
- Tests: the binary's `tests/end_to_end.rs` and `tests/refusals.rs`; the
  records crate's pins of every printed form.

## Contracts

- [`cli.md`](cli.md): the command line, its printed records and its exit
  codes.

## Open questions

- What was designed and isn't built, and the questions it left:
  [`unbuilt.md`](unbuilt.md).
- The binary predates skein's [command-line conventions](../../../../skein/docs/foundation/cli.md)
  (one table, help, reference pages, `bin/hearth`); hearth's round of
  them is to come.
