# Slots and operating

## Purpose

A slot's life on a machine, and what hearth does on the machine for as long as a target runs.
A slot holds one output prepared for this machine; the activator prepares it, tries it, blesses
it or falls back, rolls back and checks drift, so that a bad output never strands a machine.
Operating is the rest of a running target: the checks that say what healthy means, the facts
sent up, the telemetry kept, the operational effects carried out, snapshots and backups of its
data, and a lab pool host's faults. It serves the steward and an engine, which ask, and the
person who reads the facts. Nothing of it is built yet: this map is the agreed design.

## Ideas

- **A slot:** a read-only root and its own `/var`, two top-level subvolumes labelled `a` or `b`,
  holding one output shifted to real ids, with this machine's identity, secrets, fstab and units
  written in, then sealed. It has a tree digest of its own. A mutable target's slot (its `boot`
  part says `mutable`) stays unsealed and read-write, and nothing changed in it by hand reaches
  another slot.
- **The slot record:** one per slot in the activator's state, with its state, its output, a
  prepare key over everything it was prepared from (output, parts, trial window, units allowed
  to fail, identity and secret store generations), and a manifest of the sealed root. A copy of
  its identity sits in the root, so a running slot knows which it is. Secrets appear by name.
- **Four facts, kept apart:** running (the root subvolume's uuid), the default (what the
  firmware or GRUB boots), the slot on trial (the activator's marker), and the live state
  (hearth's overlays, from the mount table). Read afresh at every start; events are hints.
- **One state machine per slot,** a total table of states (empty, preparing, prepared, trying,
  on trial, on live trial, live-blessed, blessed, fell back) and events, with guards across both
  slots; every cell is a transition, a typed refusal, ignored, a fault, or impossible with why.
- **Prepare:** snapshot the output, shift it while hashing it, split `/var` off as a reflink
  copy, write identity and secrets, write the slot's files (fstab, trial units, a watchdog
  drop-in), write boot files and entries, verify and seal. Every path is resolved beneath the
  snapshot's own descriptor, never through a link the output planted.
- **A trial runs the new slot once,** without moving the default: live when the change is
  eligible, a soft reboot when the kernel, its modules, the initramfs's inputs and the command
  line are unchanged, otherwise a one-shot reboot. It ends in a bless or a reboot into the
  default: `panic=10`, a hardware watchdog, a job timeout, or a dead-man timer.
- **A live change:** a read-only delta of the new, fully prepared slot, overlaid on `/etc`,
  `/usr/local` and `/opt` with an atomic swap, then the declared units reloaded, restarted or
  started. Eligibility is an allowlist; a change that fails it takes an ordinary trial.
- **Bless:** the new slot blesses itself through its own steward, once its boot reached its
  target with no failed unit but those `bless.ignore_failed` lists and its builder rendered the
  slot's own revision; from M5 every blessing check must pass too. A live bless sets the
  one-shot to the slot's trial entry instead of moving the default.
- **Fall back, roll back, drift:** a fall back is a full reboot into the default, recorded by the
  default's activator; a roll back is a trial of the other blessed slot, conditional on the facts
  it was decided from; drift compares the running slot with its record under stable check ids.
- **Containers [M5]:** slots on their host's top level, prepared the same way, activated by a
  restart or live, tried until their unit is stably active, and blessed by the host's hearth.
- **Checks:** a task's named checks (a unit active, a command's exit status in a sandbox, a
  probe of the service as its users see it, possibly from another target by role), each result
  `pass`, `fail`, `error` or `skip`, kept as a fact under a stable id.
- **Operating's effects and data:** small typed facts go up (checks, resource alarms, failed
  units, drift, costs); telemetry stays on the machine in bounded windows; three operational
  effects (roll back, restart a unit, restore data); snapshots by class kept on the machine,
  backups sent encrypted to a peer; faults only on a lab pool host.

## Invariants

- The default always boots a blessed slot, whatever crash or power cut happens at any step.
- A preparing slot is never the default, in the boot order, or named by a one-shot.
- A one-shot exists only while a slot is trying or live-blessed, and names that slot.
- A live state sits on the running slot, which is blessed and the default; the default never
  moves while it runs; its overlays and merged view are what its record says.
- Every trial ends within its window, or at the next start.
- A sealed slot is never changed in place: a fix, a secret or a command line is a new prepare;
  drift is reported, never repaired.
- The activator journals before each step with outside effects and writes the marker before
  each one-shot; recovery at start is idempotent.
- Checks report facts; the one decision hearth takes from them is the trial's bless.
- Nothing secret leaves the activator: secrets by name, backups encrypted before the steward.

## Edges

- [machine](../machine/README.md): the subvolume layout, the ESP, firmware entries, GRUB's
  environment and the boot command line slots live on.
- [activator](../activator/README.md): carries out every transition and owns the records, the
  journal and the marker. The steward asks to place, try, bless, fall back and roll back, and has
  its builder plan a live trial.
- [store](../store/README.md): outputs by key, their tree files and the builder's id range.
- [render](../render/README.md): the `data`, `secrets`, `boot` and `live` parts slots are
  prepared from, and the paths and units the activator owns.
- [the formats](../../protocol/format/README.md): `bless`, `live` and `checks` in a task.
- [testing](../../testing/README.md): domain worlds on the fake machine, and the VM tier.

## Decisions

- Running is the root subvolume's uuid, not `/proc/cmdline`: a soft reboot keeps the old line.
- The new slot blesses itself: a broken hearth release cannot, so it cannot strand a machine.
- Fall back is recorded, not decided: the firmware or a reboot lands on the default.
- The dead-man is armed by a command-line token or a `/run` marker, so no failed mount or
  emergency mode disarms it.
- hearth mounts its own overlays rather than `systemd-sysext` or `systemd-confext`: their
  refresh is not atomic and a mismatched extension is silently ignored.
- A live bless arms the native trial rather than moving the default: the slot still boots
  natively on trial before it becomes the default.
- Fixed files from typed data at prepare, never a template; secrets and identity from a
  root-only store, not copied into every root.
- `/var` splits at prepare, so a layer stays one subvolume.
- No hearth inside a container [M5]: its host prepares, tries and judges it from outside.
- Telemetry stays on the machine and policy is the engine's: no central store to start.

## In the code

Nothing builds slots or operating yet: no `hearth-domain-slots`, `hearth-domain-checks` or
`hearth-domain-backups`, and `hearth-fake-machine` models no slot. What exists feeds them:
`hearth-domain-render` reserves the paths and unit names prepare writes and refuses never-live
consumers, its `live` part carries each path's consumers and actions, and its diff answers
`Rebuild::SlotOnly` when only the slot's own parts change; `hearth-protocol-config` reads
`bless.ignore_failed` and refuses `checks` as a later key.

## Contracts

None: no stored or wire form of a slot is built yet.

## Open questions

The unbuilt work and the open questions are in [`unbuilt.md`](unbuilt.md).
