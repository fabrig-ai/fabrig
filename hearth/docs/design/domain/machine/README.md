# Machines

## Purpose

What a machine looks like to hearth: the kinds it runs on, the disk a slot lives on, how
each kind boots a slot, the kernel's command line and initramfs, bootstrap from a live
system, and development machines that an agent or a person changes before anything lands.
It serves the activator, render and whoever installs or develops a machine. Little of it
is built: what follows is agreed design, and [`unbuilt.md`](unbuilt.md) lists the work.

## Ideas

- **Kinds of machine:** bare metal on EFI, Incus VMs with a disk of their own (the test
  machines), IaaS VMs on BIOS, and containers on a host's disk. Placement, data of the
  environment, says which: `kind`, `firmware`, `hardware`, `on` and `mutable`.
- **One disk:** a FAT boot partition (the ESP on EFI; GRUB and its environment on BIOS) and
  one btrfs filesystem. Its top level holds only subvolumes named by target: two slots, each
  a root and a `/var`; up to three data classes, `core`, `data` and `cache`; the builder's
  store; the activator's state; snapshots and received backups.
- **Persistent data:** a directory per `data` entry in its class's subvolume, bound at the
  path its task declares, beneath `/srv`, `/var` or `/home`.
- **fstab is the activator's,** written at prepare from typed data, a bind per entry.
- **EFI boot:** each slot's kernel and initrd are flat files on the ESP, loaded by the EFI
  stub from two entries at fixed numbers, normal and trial. The normal one enters
  `BootOrder` at bless; a trial is `BootNext` to the trial one, checked by `BootCurrent`.
- **BIOS boot:** GRUB in the post-MBR gap and on the FAT partition, with a fixed `grub.cfg`,
  a fragment inside each slot and an environment pair it can write, so `next_entry` is a
  real one-shot and a boot counter falls back to the previous blessed slot.
- **The command line:** hearth's tokens (`initrd=` on EFI, `root=UUID=`,
  `rootflags=subvol=`, `ro`, `panic=10`, and `hearth.trial=` on a trial), then the `boot`
  part's parameters in their order. It is written at prepare only.
- **The initramfs:** Debian's tiny-initramfs, configured by the packages part: no automatic
  modules, the hardware profile's explicit list, microcode `generic` on metal and none on a
  VM. It finds the root by UUID and panics on any error; `panic=10` makes that a reboot.
- **Bootstrap:** one command, run as root from a live or rescue system: it checks the
  machine, partitions, formats, builds as the unprivileged `hearth` user, places the output
  into slot `a` and makes it the default. It writes the machine's configuration once.
- **Development machines:** an Incus VM cloned from a bootstrapped base image and given its
  own target, driven by `hearth dev` (up, shell, diff, apply, down), a client outside the
  daemon. The loop runs: up, explore, capture, encode in the IaC, apply the working tree,
  land. A `mutable` target gets an unsealed, read-write root to explore by hand. Capture
  (`hearth diff --running`) is drift's walk with contents, shown as a diff; `--suggest`
  drafts task fragments. A working tree is applied as a commit on no branch, in a git bundle.

## Invariants

- The top level holds only subvolumes; slots and classes are siblings, never nested, and
  exist once prepared or used. Only the activator mounts the top level; its default
  subvolume stays 5, and no filesystem-wide mount option is set.
- A root is read-only twice over: sealed when prepare ends, and mounted `ro`. A mutable
  target is the one exception, and every other rule holds for it.
- A machine accepts mutable targets only if its bootstrap said so, and no socket command
  changes that. The activator refuses a mutable `boot` part elsewhere; the run side never
  deploys one; a container placement can't say `mutable`.
- On EFI, hearth touches only its own entry numbers, and writes an entry only when it
  differs.
- The `boot` part never sets the activator's keys (`root`, `rootflags`, `ro`, `rw`,
  `initrd`, `panic`, `hearth.*`), nor keys that change how tiny-initramfs finds or starts
  the root (`rootfstype`, `rootwait`, `rootdelay`, `init`). Its tokens are printable ASCII
  without spaces, quotes or GRUB's script characters. The whole line, counted as an EFI
  entry carries it, is at most 2048 bytes with its NUL, on BIOS too. A container takes no
  parameters and no initramfs modules. Render refuses each; the activator is to refuse
  them again.
- Nothing reads `/proc/cmdline` to learn which slot runs. Secure Boot is off.
- Bootstrap ends with one blessed default slot, or a typed failure and a disk a second run
  can finish. A host's containers are never bootstrapped.
- Every development apply prepares a fresh slot from the IaC's output, so what wasn't
  captured is gone. Nothing in the daemon depends on Incus.

## Edges

- Reads placement from the [format](../../protocol/format/README.md)'s environments, and
  the `boot` part and the initramfs's configuration from [render](../render/README.md).
- [Slots](../slots/README.md) own a slot's life on this layout: prepare, trials, bless,
  fall back and drift, which capture reuses. The [activator](../activator/README.md) writes
  the layout, fstab and boot state, and keeps the machine record (target, entry numbers,
  `mutable`).
- The [store](../store/README.md) is `@hearth.store` on the same filesystem; the
  [build](../build/README.md) is to install the initramfs's configuration before the
  kernel's postinst runs.
- The [client](../../client/README.md) holds the command lines: bootstrap, `dev`, `diff`.
- [Testing](../../testing/README.md): the fake machine is to model disks, firmware, GRUB and
  boots; the VM tier runs the real tools.

## Decisions

- A subvolume per class, not per entry: a snapshot is a policy's unit, atomic across its
  services, with three subvolumes to snapshot and mount and one bind per entry.
- Direct EFI-stub entries, not a boot loader, on EFI; a separate trial entry carries
  `hearth.trial=`, so the dead-man arms before any mount.
- GRUB's environment on FAT, as a pair: on btrfs GRUB can't write it, so no one-shot; and
  `grub-editenv` truncates a file, so one torn save must leave the other whole.
- `panic=10` always: Debian's kernel hangs on a panic, and a trial must end in a reboot.
- tiny-initramfs as Debian ships it, with `AUTO_MODULES=no`: inside a build, automatic
  modules would inspect the builder's root; no build host's microcode either.
- The device leaves the output: `UUID=` comes from the machine record at prepare.
- Secure Boot off: a Debian kernel can't boot from a direct entry under it.
- Development machines are Incus VMs with a disk, not virtiofs roots: they boot and try
  slots as production does.
- `mutable` sits in the `boot` part, which enters no layer key: a mutable target builds the
  very output its sealed twin would.
- No build from scratch in the loop, the user's decision: a first boot from nothing, the
  upgrade from production and a sealed root are the lab's, at QA or the landing gate.
- The working tree ships as a commit on no branch, with fixed names and dates: the
  checkout is untouched, and applying one tree twice changes nothing.

## In the code

- `hearth-protocol-config`: placement (`Placement`, `Runs`, `Firmware`, `mutable`).
- `hearth-domain-render`: the `boot` part (`parts::boot`), the command line's reserved keys
  and length (`reserved::words`), reserved paths such as hearth's state and the initramfs's
  configuration (`reserved::paths`), and the generated `tiny-initramfs.conf`
  (`call::templates::additions`). `hearth-client-protocol-records` words the refusals.
- `hearth/testing/hearth-fake-machine` models no disk, firmware, GRUB or boot yet.
- Nothing builds disks, boot entries, GRUB, bootstrap or development machines yet.

## Contracts

None yet. The on-disk layout (partitions and the top level's names) becomes one when the
code builds it, since another version reads it.

## Open questions

- Each is a `Question:` line in [`unbuilt.md`](unbuilt.md), beside the work not yet built.
