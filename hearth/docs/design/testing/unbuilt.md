# Testing hearth: unbuilt

What hearth's old testing documents asked for and the code doesn't build, one line each, with the document it came from: the testing README, the fake-machine, tool-fakes, real-builds, VM and worlds documents, and their status files.

## Tiers and worlds

- A system world, `hearth-system-world` under `hearth/tests/system`, joining the builder and the real tree helper on one fake machine: the layers the helper snapshotted, froze and emptied are the ones the builder named, and the change set it computed is the one the builder records. (testing README; its status file)
- The system world's second half: the activator, the steward it starts, the builders the steward spawns and the tree helper, across reboots, power cuts and builders lost at any job; the output placed is one a builder built, and the slot blessed is the one running. (testing README)
- Protocol worlds beyond the builder and the tools' fakes: the builder and its tree helper; the steward and the activator over the link, the steward and its builder over the jobs, the client and the steward; the steward and the engine's fake over skein's channel; two machines exchanging bytes by digest. (testing README; its status file)
- Simulated worlds of every process: the activator spawning the steward, the steward its builder, the builder its tree helper; a reboot ending every process, the fake firmware booting a slot and its PID 1 starting the activator from its records. (testing README; its status file)
- The tree helper's real loop: walking, hashing, applying and emptying a scratch tree in a user namespace that maps only the test user's own id. (testing README; its status file)
- A real-loop test of a real program that never exits, stopped by signals to its process group. (testing README; its status file)
- The client on a Unix socket in the real loop, and end to end with the steward as a daemon, the builders it spawns and the client talking to it. (testing README)
- Machine worlds for the later protocol machines, each fuzzed: dpkg's (`apt-helper`'s `Get:` and `Err:` lines, `dpkg-query`'s fields); link, jobs, efi (efivarfs's variables as OVMF and x1-prod's firmware write them), systemd, keygen, client and proc; grub's environment blocks and incus; the wire. (testing README)
- Coverage-guided fuzz targets for each of hearth's protocol machines and decoders alone, beside the seeded fuzzy sweeps. (testing README; worlds document)
- Domain worlds `hearth-store-world` (the store on fake btrfs) and `hearth-build-world` (plans and steps on the fakes of `apt-helper`, mmdebstrap, dpkg-query and the target's tools, in sandboxes), and the tree helper's domain in `hearth-tree-world` on files with namespace ids. (worlds document; its status file)
- Domain worlds `hearth-steward-world`, `hearth-converge-world`, `hearth-slots-world`, `hearth-boot-world`, `hearth-disk-world`, `hearth-activator-world` and `hearth-client-world`, each with its other processes scripted, including builders that die, hang or answer for a stale generation, and a steward whose store lies. (worlds document; testing README)
- Domain worlds `hearth-client-dev-world` under `hearth/tests/dev` on `hearth-client-fake-incus`, `hearth-checks-world`, `hearth-backups-world` and `hearth-artifacts-world`. (worlds document; VM document)
- A reboot or a power cut in a domain world ending every domain, the world building each again from what the fake machine holds, as its startup reads it back. (testing README)

## The worlds' checks

- Scenarios set up in the fakes' terms with test repositories whose tasks install real units: `test-panic`, `test-hang`, `test-mount-fails`, `test-unit-fails`, `test-reload-fails`, `test-dies-later` and `test-service`, which the fake PID 1 plays by name and the VM tier meets for real. (worlds document)
- The referee's stimuli: a power cut, a reboot, a builder killed at any job, the steward killed, the client gone, the engine's channel dropping. (worlds document)
- The invariant that every crash leaves the default booting a blessed slot whose tree equals its record, and its container form. (worlds document)
- The invariant that the four facts (running, default, trial, live) agree with the fake machine's ground truth at every settle. (worlds document)
- The invariant that no secret, machine-id or key appears in any layer, record, fact, event, trace or argument vector, and that two machines with different identities build one spec to equal tree digests. (worlds document)
- The invariant that a sealed layer's change counter stays put until it is retired, and its tree digest equals its record. (worlds document; its status file)
- The invariant that the activator never places an output it hasn't verified, against an injected lying builder and checked by a naive shift. (worlds document)
- The invariant that every order gets exactly one answer, from the client and the engine across restarts, and every job of the steward's builder one answer or one loss. (worlds document)
- The invariants that trials always end by their bound, and that a trial is a soft reboot exactly when the kernel, its modules and the initramfs's inputs are unchanged. (worlds document)
- The invariant that build steps stay in their sandbox: a step reaches only its view, and no network. (worlds document; its status file)
- The invariants that a trial is live exactly when the live rules hold, and that a live state never moves the default. (worlds document)
- The invariants that the steward stays in view whatever its builder does, opens nothing beneath `layers/` or `repo/` and spawns no build tool, as the fake machine's ledger shows. (worlds document; fake-machine document)
- The invariant that no slot is blessed by its own steward before a builder of that steward has rendered the slot's revision. (worlds document)
- The worlds document's named scenarios for slots, boot, activator and system: a mount failing in a trial, a failed unit, a cut in the bless, both GRUB saves failing, a blessed default that panics, hostile tree shapes, a snapshot bump that keeps the kernel, a failed reload, a cut at every live phase, a later live change that falls back, a soft reboot while live, an entry that changes class, a cut while seeding. (worlds document)
- The worlds document's named scenarios for store and build: a cut between walk and record and a corrupt published layer, and `systemd-container`'s nested subvolume. (worlds document; its status file)
- The worlds document's named scenarios for the steward and backups: a revision that crashes the builder, a builder killed for memory, a builder that hangs, the bless's render failing, a release that renders another output, a steward that dies with a builder running, a snapshot across two services, restoring one entry. (worlds document)
- A fuzzy sweep of a small prepare, trial and bless cut at every one of its operations. (testing README)
- Transition coverage: `cargo llvm-cov` over both suites listing the handlers no scenario reaches. (worlds document)
- The shift checked against a naive shift. (worlds document)

## Costs

- Worlds computing once what a seed doesn't change, where they still repeat it per seed, as `rendered_keys` in the builder's domain tests does. (testing README's status file)
- Cost facts checked against what changed: a config change runs the config step alone, a second build of one key runs nothing, the walk hashes only changed files, a second fetch of one .deb is a hit. (testing README; its status file)
- Build, fetch and layer costs checked against the fake machine's counts, and ceilings on counts such as programs run per build and bytes read per walk. (testing README; its status file)
- The real tier keeping each test's cost facts beside the mirror digest, and reporting a step slower than its last run by more than a margin as a finding with both figures. (testing README)
- The lab benchmarking hearth run over run, a regression in its efficiency a finding. (testing README)
- A `measure` profile running both suites with `-j 1`, timing each test. (testing README; its status file)

## The fake machine

- Files of every kind and their full metadata: FIFOs and device nodes; setuid, setgid and sticky bits; extended attributes; inode numbers per subvolume with btrfs's reuse; ctime and mtime at the scenario's granularity; a change counter per subvolume. (fake-machine document; its status file)
- Contents shared between snapshots by handle, subvolume inode rules, and all of `openat2`'s resolve flags answered as Linux answers them; access by mode bits and namespace capabilities; the kernel's rename rule and a frozen root refusing writes. (fake-machine document; its status file)
- btrfs under the kernel's unprivileged rules: subvolumes made, snapshotted, frozen, thawed and removed, with ownership deciding who acts on a layer. (fake-machine document; its status file)
- Subordinate ranges, user namespaces with id maps of several extents, chown clearing setuid and capabilities, capabilities and ACL ids in a namespace. (fake-machine document; its status file)
- Processes with credentials, `no_new_privs`, namespaces, mount views and cgroups with memory and process limits; build sandboxes as views; the fetch outside any sandbox; stopping by signals then a cgroup's kill. (fake-machine document; its status file)
- Programs run only from the process's view, as installed by their packages, and the escape hatches interpreted in temper's shell subset. (fake-machine document)
- The universe's installed side: package files, dpkg's database, maintainer scripts' effects, users made by postinsts, conffiles, setuid files and capabilities, a kernel package and fake initramfs, hearth's own tools as packages. (fake-machine document; its status file)
- Firmware and boot: the machine kinds `efi`, `efi-ovmf`, `efi-forgetful` and `bios`; efivarfs, `Boot####` options, `BootNext`, OVMF's pruning, a full variable store; GRUB on FAT with its environment pair; the kernel and PID 1. (fake-machine document)
- Reboots, `reboot -ff`, soft reboots, panics, three kinds of hang and the watchdog. (fake-machine document)
- Power cuts with a crash model per kind of write; the simulator seam still refuses `PowerLoss`. (fake-machine document; its status file)
- Filesystem capacities answering ENOSPC, the simulator's disk faults, and out-of-memory kills within a cgroup; the byte bound now asserts a scenario limit instead. (fake-machine document; its status file)
- The generic half moved into skein as a kit beside `skein-fake-checkout`, with hearth its first user and temper its next. (fake-machine document; its status file)
- Containers: nspawn as a unit, a container as a view and a PID 1, reached from its host, across host reboots. (fake-machine document)
- Mount namespaces and propagation, the new mount API, overlayfs and live changes. (fake-machine document)

## The tools' fakes and recordings

- mmdebstrap's bootstrap fake: `--mode=unshare` as the root of the sandbox's namespace, chrooted into `/target`, its hooks and the `file-mirror-automount` hook, what it copies in and cleans up, its verbose output and failure tail, and its faults of a failing maintainer script, a full disk and a kill. (tool-fakes document; its status file)
- Fakes of `apt-helper download-file`, dpkg-query, and the target's `systemd-sysusers`, `systemd-tmpfiles`, `systemctl preset-all` and `tar`. (tool-fakes document; its status file)
- Fakes of efibootmgr, systemctl at run time, systemd-tmpfiles and nscd at run time, ssh-keygen, and the activator's mount, umount, cp and disk tools. (tool-fakes document)
- Fakes of systemd-run, grub-editenv and grub-install, incus (`hearth-client-fake-incus`) and wg. (tool-fakes document)
- `hearth-fake-engine`, the engine at the wire's far end, with a domain face and a face over `skein-fake-channel`. (tool-fakes document)
- Fake git's fetch for standalone mode, a remote the world owns, and its faults of an unreachable remote and a rewritten branch. (tool-fakes document)
- Recordings of the M2 tools and of faults: a 404 and a hash mismatch from the mirror, a failing postinst from the extras, a full disk and a full variable store; firmware recorded as bytes, efivarfs on OVMF and GRUB's environment pair on SeaBIOS. (tool-fakes document; its status file)

## Conformance

- Conformance run when a fake or a recording changes, when a tool moves and before a milestone lands: neither the gate nor the after-landing tier runs `conformance-hearth`, and nothing records `conformance_*`. (testing README's status file)
- Conformance scenarios resolving in both modes, chrootless and unshare, for every variant, and comparing the two closures. (testing README; its status file)
- Conformance scenarios for fetch, bootstrap in unshare and root mode, installing the extras, dpkg-query and the target's tools. (testing README; its status file)
- Conformance scenarios for host keys, the env file, firmware in an Incus VM on OVMF, and GRUB on SeaBIOS. (testing README)
- The fake machine's btrfs, ownership, id, capability, ACL and overlay rules held to the kernel on the real tier's btrfs. (testing README; its status file)

## Real builds, the boot test and the VM tier

- The real-build tier: the builder, the tree helper and the real tools on real btrfs as a regular user, under a `real` profile. (real-builds document; its status file)
- The mirror's M2 parts: the closure's .debs fetched through hearth's own fetch step, and the extras packages built with `dpkg-deb`. (real-builds document; its status file)
- The base layer built once per mirror digest by a setup step that pins it, so a second run builds nothing. (real-builds document; its status file)
- The real tier's prerequisite checks: unprivileged user namespaces, `newuidmap`, a delegated cgroup v2 subtree, a subordinate range and a btrfs filesystem with `user_subvol_rm_allowed`, refusing to start naming what is missing. (real-builds document; its status file)
- Each real test paying only for its own step, both ways of making a packages layer, and each asserting its own cost facts. (real-builds document; its status file)
- The boot test: `test-boot`'s root, kernel and initramfs booted in QEMU on OVMF from a btrfs subvolume made unprivileged, under a `boot` profile. (real-builds document; its status file)
- The VM tier: Incus VMs with their own disk, OVMF with Secure Boot off, an iTCO watchdog and a serial console, SeaBIOS for BIOS, containers inside a VM, under a `vm` profile. (VM document)
- The VM tier's harness: a regular user serving the mirror and the binary under test on the Incus bridge, driving each VM with `incus exec`, checking hearth's facts independently, and cutting power with `incus stop --force`. (VM document)
- The VM tier's scenarios: bootstrap, trials, every fallback, power cuts, builders killed, data classes, backups and live changes. (VM document)
- A VM bootstrapped once per mirror digest and binary, then snapshotted for each scenario. (VM document)
- The development loop's scenarios on the VM tier: a mutable slot, capture, the round trip, a working tree, a config change after exploring, `hearth dev up`, several instances, a cluster and a container in development. (VM document)

## Questions

- Question: when the fake machine's generic half moves into skein, and its name there; it depends on when temper builds its machine. (testing README)
- Question: how much shell the fake machine interprets: temper's subset, plus which file commands. (testing README)
- Question: the crash model's open guarantees: whether btrfs's subvolume create, delete and read-only flag are final once the call returns, whether a rename on FAT is atomic, whether edk2's variable writes never tear. (testing README)
- Question: whether the watchdog stays armed across a soft reboot, and how to cause in a VM a hang only the watchdog ends. (testing README)
- Question: whether a restricted per-user Incus project allows Secure Boot off, CSM and snapshots, and whether a copy carries `qemu.nvram`. (testing README; VM document)
- Question: how the VM tier causes firmware that forgets its variables. (testing README)
- Question: whether `systemctl reboot -ff` syncs, to verify before the fake settles. (testing README)
- Question: whether unshare mode resolves or builds differently from chrootless or root mode, to settle the build area's choice of mode. (testing README; tool-fakes document)
- Question: the ceilings of the profiles outside the gate, provisional until measured. (testing README)
- Question: what the workspace's global timeouts hold for hearth's suites, and whether `hearth-render-world` stays on every change; it awaits the user's ruling on the measurements. (testing README; its status file)
- Question: whether what is left of the focused suite's repairs is needed to hold it under its 30 CPU-second figure; measurements of any overrun go to the user. (testing README)
