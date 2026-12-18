# The activator, its steward and its builder

## Purpose

A machine's privilege boundary and the two unprivileged processes beneath it. The activator is
root: it owns the machine's slots, boot state, identity and secrets, and carries out a closed
list of typed operations. The steward decides and faces; the builder it spawns works on the
repository and the store. So only the closed operations ever run as root, on inputs that are
what they claim, and secrets never reach the unprivileged side.

## Ideas

- **The activator:** `hearth activator`, started by systemd as root, one loop on skein. It runs
  no IaC code, renders no template and listens to nothing: it spawns the steward and talks to it
  alone.
- **The closed list:** place (prepare), trial, bless, fall back, roll back, the live trial with
  its bless and fall back, facts and drift, identity, secret import, and partition and format at
  bootstrap; later milestones add more. Requests hold typed values (keys, labels, names,
  tokens): the activator derives every path itself, and none names a store path or a device.
- **The link:** a pipe pair between activator and steward carrying sized records, each length
  checked before the body is read. Each request gets one answer: done, refused or failed.
- **Facts:** what the activator knows of the machine, its slots, data, identity's public halves
  and the secrets' names, pushed whenever it changes, each with a higher generation. The slots'
  outputs become the builder's pins.
- **Verification:** a placed output must be a read-only layer of the store, owned by the
  builder's id range, with a record; the activator snapshots the descriptor it checked, and the
  shift's walk recomputes the tree digest, which must equal the record's.
- **Its state:** sized, versioned records in `@hearth.state` (root, `0700`), slots, identity,
  secrets and a journal of the operation in flight among them.
- **Tools as protocols:** every format it reads or writes is a protocol machine of its own; every
  tool is the running system's, by absolute path, with a fixed argument vector and a deadline.
- **The steward:** `hearth steward`, spawned by the activator as user `hearth`, persistent. It
  holds converge, the client's socket, an engine's wire, facts, checks and telemetry, and alone
  talks to the activator. It reads no repository, runs no build tool and opens no layer.
- **The builder:** `hearth builder`, spawned by the steward when a job waits; it runs git,
  render, build, live plans and the store, holds the store's lock for its life, and exits after
  an idle linger.
- **Jobs:** sized records over the builder's standard input and output: fetch, render, build,
  plan live, verify, collect and a client's jobs, each with the desired revision's generation,
  the machine's own one at a time.
- **The bless's render:** before a new slot's steward asks to bless, a builder renders the
  slot's own revision offline; an error falls back, so a release always renders what built it.

## Invariants

- Only the activator and the running system's tools run as root: never a program from the store,
  a slot or the repository, nor a shell, a hook or a template.
- A request that breaks a rule is refused whole, naming the field, and changes nothing; one
  mutating operation runs at a time.
- Every mutating request is keyed (a place by its prepare key, the rest by the steward's attempt)
  or conditional on the facts it was decided from, so a restarted steward that asks again finds
  what the first request made. Each steward gets new pipes and a new epoch.
- Every path in a slot resolves beneath the snapshot's descriptor, following no link and crossing
  no mount; account files are untrusted input to bounded parsers; no error carries a file's
  content.
- Secrets never cross the link, by value or digest: they enter from a root process and leave
  only into a slot. The steward's and builder's uid cannot open the state.
- The journal is written before each step whose effects outlive the process, so a crash or a
  power cut at any step recovers at the next start, whose steps are idempotent.
- An activator reads every state format it wrote and refuses newer ones, and writes none a
  still-blessed older slot cannot read.
- No steward outlives its activator and no builder its steward: the cgroups are delegated and
  emptied before a respawn. Steward restarts back off from 1 to 60 seconds.
- A builder that dies loses its job, which is tried once more; lost twice alone it fails as
  `crashed`, the pass's stage failure, and the steward keeps answering.
- Each builder start runs the store's startup scan; no builder collects before it has pins.

## Edges

- [Slots](../slots/README.md): the lifecycle and effects the operations carry out.
- [Machine](../machine/README.md): the layout, boot state and records it writes; bootstrap runs
  the activator's domain in the client's process.
- [Store](../store/README.md): the layers and records it verifies, the builder's id range, pins,
  collection and the store's lock.
- [Build](../build/README.md) and [render](../render/README.md): the builder's jobs; sandboxes
  and the tree helper live in the builder's cgroup.
- [Client](../../client/README.md): talks to the steward's socket; runs secret import and
  bootstrap as root in-process; hosts the builder's domain where no steward runs.
- skein ([programming model](../../../../../skein/docs/foundation/programming-model.md)): io,
  process trees, ioctls; spawning as another user and `openat2`'s resolve flags are asks of it.

## Decisions

- A small closed root process: IaC's code runs only unprivileged, in the builder's sandboxes.
- Steward and builder split by failure, not privilege: they share a uid, so either compromised is
  both, and root at the next trial; a bad input or a runaway build ends a job, not the watcher.
- The filesystem is the only state, with no key-value store; pipes, not a socket.
- btrfs through ioctls, not the `btrfs` tool's text; no tool walks a slot, since `cp` and `rm`
  resolve paths in the activator's own namespace.
- No sandboxing in the activator's unit: live overlays must land in the host's mount namespace.
- Secret import runs as root in the client's process, never over the link.
- The builder lives for its work, so an idle machine runs two processes.
- The bless's render is offline and builds nothing: building is the lab's to prove.

## In the code

Nothing builds the activator or the steward yet: no `activator`, `steward` or `builder` command,
no link or jobs protocol. What exists:

- the builder's domain, hosted in-process by the client's `render`, `diff` and `build`:
  `hearth-domain-builder` (`Builder`), `hearth-protocol-builder`, `hearth-service-builder`
  (`Service`) and the binary `hearth` (`Client`); it takes the store's lock;
- `hearth-protocol-accounts`: bounded readers of the account files a prepare will resolve;
- `hearth-protocol-tree`: the layer records verification reads.

## Contracts

None yet: the boundary's rules stand above as invariants; the link's, jobs' and state's formats
become contracts with the code that builds them.

## Open questions

- Hashing contents again at every prepare, or trusting landed builders' records.
- Placing only hearth binaries whose digest the activator already holds.
- Signing an engine's orders for the activator.
- Owners from the slot's account files, or from ids build pins.
- Whether flipping the read-only flag moves a subvolume's change generation.
- How many releases back an activator reads its state.
- The steward's traces: its own standard error, or the activator's.
- One generation for the secret store, or per target or secret.
- Whether refreshing the steward's facts tells the activator of an import.
- A long shift's walk in the activator's loop, or in a child.
- How the activator enters a container's mount namespace.
- The linger, job deadlines and builder memory ceiling, from measurements.
- Keeping a crashed builder's last stderr lines with the loss.
- Whether the bless's render should also build a small layer.
- Work asked for and not built: [unbuilt.md](unbuilt.md).
