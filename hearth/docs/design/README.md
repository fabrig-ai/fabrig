# hearth's design

## Purpose

hearth makes a machine's outputs from an IaC repository, keyed by digest, and runs them in
slots: one daemon on every machine (hosts, the lab's pool hosts and its builders) and one
command-line client. It replaces os's four tools (`manifest`, `deploy`, `provision`, `ek`)
with one domain built on skein. It serves the people and agents who write a fleet's
repository and review its rendered diff, whoever installs or develops a machine, and, later,
an engine that orders machines. Today the client renders, diffs and plans builds in its own
process; the daemon's processes and slots are agreed design, listed in each area's
`unbuilt.md`.

Its areas, one line each:

- [The IaC format](protocol/format/README.md): the repository people and agents write, its
  targets, tasks, schemas, templates and exports; a published contract.
- [Render](domain/render/README.md): a revision and a target to a spec of parts with digests,
  and two revisions to a rendered diff.
- [The store](domain/store/README.md): the builder's layers, records, resolutions and cache on
  btrfs, the canonical encoding and the tree helper.
- [Build](domain/build/README.md): a spec to an output, three layers by cumulative key, each
  made by sandboxed steps from the one beneath.
- [Machines](domain/machine/README.md): the disk, its top level of subvolumes, how each kind
  of machine boots, bootstrap and development machines.
- [Slots and operating](domain/slots/README.md): a slot's life (prepare, trial, live change,
  bless, fall back, drift), containers, checks, facts, snapshots and backups.
- [The activator, its steward and its builder](domain/activator/README.md): the privilege
  boundary and the two unprivileged processes beneath it.
- [The client and hearth's faces](client/README.md): the `hearth` command line, standalone
  mode and the wire to an engine.
- [Testing](testing/README.md): skein's strategy applied to hearth, the fake machine, the
  tools' fakes, recordings, conformance and the tiers.

## Ideas

- **Outputs from inputs, keyed by digest:** every piece of work is keyed by the digests of its
  inputs and redone only for the parts whose digests changed.
- **Render is a pure function** of a revision and a target, exports included. It runs in full
  in milliseconds, so specs are never stored, any hearth renders any target, and the rendered
  diff of a change is what its reviewers read.
- **Outputs are layers:** packages, then software, then config, each a read-only btrfs
  subvolume named by its cumulative key; a change rebuilds from the lowest layer whose key it
  changed, on a snapshot of the layer beneath. A tree digest records what was built.
- **Three processes, two split by privilege and two by failure:** the activator, root and
  small, owns slots, boot state, identity and secrets and does a closed list of operations;
  the steward, unprivileged and persistent, decides and faces; the builder it spawns for work
  runs git, render, builds and the store. The client hosts the builder's domain in-process
  where no daemon runs, and always for a local repository.
- **Immutable roots:** a slot is a read-only root and its own `/var`; state that outlives a
  slot lives in data entries of the target's `core`, `data` and `cache` subvolumes. A fix is
  a new slot, prepared beside the running one.
- **Slots try before they commit:** a new slot runs once on trial, and the boot default moves
  only when the slot's own hearth blesses it; any failure ends in a reboot into the default.
  A change confined to `/etc`, `/usr/local` and `/opt` over the same packages goes live, as a
  delta of the new slot mounted over the running one, and its bless arms a native trial.
- **Nothing unique and nothing secret in an output,** so outputs are shared between machines;
  identity and secrets are written into a slot at prepare from a root-only store.
- **The engine decides, hearth carries out:** behind an engine, hearth prepares and activates
  on orders and reports facts; with none it converges on its own to a desired revision.
- **Built on skein:** one loop, sans-io step machines, every tool a protocol machine of its
  own, and a domain complete enough to run whole on a fake machine.
- **Crates by layer:** `hearth-lib` (the canonical encoding and `H`, the tree's one lib crate,
  since domains in three processes need it), `hearth-domain-*`, `hearth-protocol-*`,
  `hearth-service-*`, the binary `hearth`, and fakes, kits and worlds under `testing/` and
  `tests/`. A crate that exists for the client alone is `hearth-client-<layer or kind>-<name>`.
  The crate graph is the role graph.
- **Agents develop on throwaway machines:** Incus VMs cloned from a base image, roots they may
  change by hand, a capture of what they changed, and their working tree applied as a
  revision.

## Invariants

- hearth names skein alone of the other trees, and nothing names hearth.
- Step code depends on skein's crates and hearth's own, nothing else: no serde and no template
  engine, so hearth parses its own JSON documents and templates.
- A spec is a function of the revision and the target alone; no byte of a secret or of
  identity is in a repository, a spec or an output.
- Only the activator and the running system's tools run as root, never code from the store,
  a slot or the repository.
- The activator's domain never depends on the steward's, nor the steward's on the builder's:
  the link's records and the jobs' are the only vocabularies they share. The builder's
  children and the steward's are siblings that share no types; each root translates.
- Render's values have one owner, `hearth-domain-render-vocabulary`; a layer keeps a type of
  its own only where it adds a meaning, a check or a projection.
- Every format is a machine crate of its own, which a process's protocol layer composes; the
  domain never sees a tool's text.
- Every effect is keyed or conditional, even while the client is the only one to ask.
- Nothing on a running machine is changed in place; drift is reported, never repaired.
- The default always boots a blessed slot, whatever crash or power cut comes at any step.

## Edges

- **skein:** the code's rules, its
  [programming model](../../../skein/docs/foundation/programming-model.md) and
  [testing strategy](../../../skein/docs/foundation/testing-strategy.md); io, the simulator and
  the worlds. A generic mechanism hearth lacks goes into skein first, with hearth as its first
  user; the asks are in [`unbuilt.md`](unbuilt.md).
- **temper:** the fake machine's generic half is meant to move into skein as a kit when temper
  needs a machine of its own; hearth's half stays here.
- **The factory:** an engine, the run side's or the lab's, orders machines over hearth's wire
  through an infrastructure connector in jig's terms; a plane's secret store and machine
  identity face it. None is built.
- **The repository's tools:** the lint profiles (`tools/lints/`) and the tiers
  (`tools/tiers/`) that run hearth's tests.

## Decisions

Decided with the user's input:

- The builder stays unprivileged: its layers are owned on disk by its subordinate id range and
  hashed with the ids seen inside its namespace, so digests agree across machines; the
  activator shifts owners to real ids at prepare, rewriting metadata only.
- Secrets and identity are written into the slot at prepare, from a root-only store on the
  machine: outputs stay shareable, and rotating a secret is a new slot of the same output.
- A slot is a read-only root and its own `/var`, copied from the output at prepare, so dpkg's
  database travels with its slot; what outlives a slot is declared data.
- Persistent data by class, one subvolume per target and class, an entry a directory bound at
  its task's path: a snapshot is atomic across a class's services; a subvolume per entry was
  turned down.
- Live changes through hearth's own overlays and the new mount API, not `systemd-sysext` or
  `systemd-confext`, whose refresh isn't atomic and whose mismatches are silent; a live bless
  arms the native trial, so every slot still boots natively before it becomes the default.
- The development loop is up, explore, capture, encode, apply the working tree, land, on Incus
  VMs driven by `hearth dev`; builds from scratch stay out of it, the lab's at QA or the gate.
- Boot follows os and adds the trial: direct EFI-stub entries, a `BootNext` trial and a
  `BootOrder` bless on EFI; GRUB with its environment pair on a FAT partition on BIOS, so a
  one-shot exists there too.
- Above the packages layer, `/usr` is written only under `/usr/local`, hearth's binary
  included: `/usr/lib` stays Debian's, and a live change never overlays the `/usr` every
  process maps.
- Steward and builder split by failure: a revision that trips a hearth bug loses a builder's
  job, reported by a steward that stays in view; the bless needs a render of the slot's own
  revision, so a release that can't render what built it never becomes the default.

Others:

- SHA-256 for every digest: skein has it, and Debian's archive and snapshot service speak it.
- Everything starts from scratch: configurations are written again and machines, `x1-prod`
  included, installed fresh by bootstrap with new identity; nothing migrates os's data.
- Root tests run on Incus VMs with their own disk and OVMF until the lab exists: the gate
  stays root-free.
- A bless can be held by an engine while a canary bakes; a timer that doesn't depend on hearth
  ends a hold past its ceiling, so a lost engine never pins a trial.
- A bless records the slot blessed before it moves the default, so a cut leaves a blessed slot
  that a re-bless makes the default.
- A data entry is seeded once, from the output's tree at its path, when its directory is first
  made, so its bind never hides what packages put there.
- The steward reads the journal itself, with `hearth`'s supplementary groups and no
  capabilities; its builder runs with none.
- Identity starts as SSH host keys made by `ssh-keygen`; WireGuard keys wait for in-process
  generation, so no slot tool makes them.
- The repository's read credential is the builder's own, imported at bootstrap and kept in its
  store, never in the secret store: the builder alone fetches.
- A container is its host's: its host builds, prepares and judges it from outside, with no
  hearth inside, so a container's failure never fails its host's bless; its parameters
  (id range, binds, capabilities, network) are placement fields in its `boot` part, so a
  change is a new slot of the same output.
- A container's `/var` is per slot, as a host's, its identity and secrets its own target's;
  its journal goes to its host's under its own machine-id; a held bless past its ceiling ends
  in a fall back by the host's activator.
- A container dropped from its host's spec is stopped and its slots deleted; its data stays,
  orphaned, until a person deletes it.
- Drift is the activator's: it wrote the slot record and alone can read every file of a slot.
- `hearth-domain-tree` has two parents in two processes, the tree helper's service and the
  activator's slots domain, whose shift walks every inode and hashes as it goes.
- `hearth-lib` moves into skein's lib if another service needs the encoding.
- Client crates live under one prefix, as jig's do, so everything the client alone needs sits
  together; a crate the daemon runs too keeps the daemon's name.

## In the code

- `hearth/crates/hearth`: the binary and its shell; `hearth-client-protocol-records` prints.
- The builder: `hearth-domain-builder` over `hearth-domain-render`, `hearth-domain-store` and
  `hearth-domain-build`; `hearth-protocol-builder` routes its machines
  (`hearth-protocol-config`, `-template`, `-git`, `-mmdebstrap`, `-tree`, `-accounts`);
  `hearth-service-builder` runs it.
- `hearth-lib`, `hearth-domain-render-vocabulary` and `hearth-domain-tree`, shared.
- `hearth/testing/`: the fake machine, the tools' fakes and the test kits; `hearth/tests/`:
  the worlds.

## Contracts

- [`client/cli.md`](client/cli.md): the command line, its printed records and exit codes.
- The IaC format's documents, listed in [its map](protocol/format/README.md).
- [`domain/render/spec.md`](domain/render/spec.md): the spec's parts, digests and keys.
- [`domain/store/digests.md`](domain/store/digests.md) and
  [`domain/store/records.md`](domain/store/records.md): the encoding, keys and stored records.

## Open questions

- Each area keeps its own in its map and its `unbuilt.md`; what spans areas, and the asks of
  skein and the factory, are in [`unbuilt.md`](unbuilt.md).
