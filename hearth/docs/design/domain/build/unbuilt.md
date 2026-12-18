# Unbuilt: building outputs

Asked for by the build area's old documents and not built, one item a line, until scheduled
or dropped. The map is [`README.md`](README.md).

## Recipes, the plan and steps

- From the old build README: a step runner for every step of the rootfs recipe, so that a build produces an output through the builder service; today the protocol layer answers every step unavailable and the binary's store refuses to stage, seal or discard a layer.
- From the old build README: a host builds its containers' outputs with the rootfs recipe in its own store, a container's output differing only by its parts (the containers' variant, no initramfs configuration, no kernel, so an empty `boot` in its tree file).
- From the old build README: a plan pins its chain of layers in the store while it runs.
- From the old build README: the packages layer reconciled by default from a base (the target's previous packages layer, or else the published one of the same suite, architecture and variant sharing the most packages), offline, with `apt-get install --allow-downgrades` of the whole closure, `apt-get purge` of names it no longer holds (never `autoremove`) and `dpkg --configure -a`, then verification, cleanup and scan as after a scratch build.
- From the old build README: the layer record's `how` (scratch or reconcile), `base` and `depth`; a scratch build instead of a reconcile when there is no base, when suite, architecture or variant changes, when a reconcile fails (retried at once from scratch), or when the line's depth reaches a bound (8 by default) or its last scratch build is older than a period (30 days by default), both settings of the hearth task.
- From the old build README: a fetch failure (the network, a 404, a digest mismatch) is transient, while a step's exit, a limit, a failed verification or a scan finding fails the key, in the wire's failure classes.
- From the old build README: one build per key with different keys at once within the builder's limits: one packages step at a time, other steps 4 at a time, 8 builds in flight by default, one fetcher per source host; a build waits on a key already in progress.

## The software and config layers

- From the old build README: downloads fetched by SHA-256 into the store's cache unless held, and the software layer's record listing each placed download's SHA-256 so that collection keeps them.
- From the old build README: a `file` download placed by a tree helper put with its path, mode, owners and digest, owners resolved by name in the layer; a `tar` download unpacked by the target's `tar --extract --no-same-owner [--strip-components]` in a sandbox pivoted into the layer, the archive bound read-only at `/run/hearth/download`.
- From the old build README: each task's `software.sh`, after every download is placed and in the software part's order, in a sandbox of its own as `/bin/sh -eu /run/hearth/script`, offline, with the target's shell and tools.
- From the old build README: the config layer's order: users, file tree, tmpfiles, presets, `customize.sh`, each in a sandbox of its own but the file tree, which the tree helper applies.
- From the old build README: the part's groups, users and memberships written as sysusers lines to `/etc/sysusers.d/hearth.conf` and applied by the target's `systemd-sysusers`, with fixed ids where the format requires them, no line for a package user, and passwords locked (`!*`).
- From the old build README: the file tree applied by the tree helper with exactly the part's modes and owners, owners resolved against the layer's own `/etc/passwd` and `/etc/group`, missing parents made 0755 root, and a path through a link refused.
- From the old build README: the part's tmpfiles lines written to `/etc/tmpfiles.d/hearth.conf` and applied to paths in the image by `systemd-tmpfiles --create -E --exclude-prefix=/tmp --exclude-prefix=/var/tmp`, hearth's file alone at build.
- From the old build README: the part's presets written to `/etc/systemd/system-preset/00-hearth.preset` and applied by `SYSTEMD_OFFLINE=1 systemctl preset-all`.
- From the old build README: each task's `customize.sh`, last, in the part's order, in a sandbox of its own, offline, seeing the layer and nothing of the builder; a target without a needed tool fails its step with "not found".

## Nothing unique, nothing secret

- From the old build README: scan rules as data in `hearth-domain-build` (a path exact, a prefix or a last-component pattern; a predicate; a class; a reason with its Debian bug), checked in the tree helper's walk after every layer over what the layer changed, the helper judging contents through `hearth-protocol-accounts`, a finding naming the layer, the path and the rule, never contents, and failing the layer.
- From the old build README: the offenders refused by the scan: a non-empty `/etc/machine-id`, a `/var/lib/dbus/machine-id` that is not a link to it, SSH and dropbear host keys, a non-empty `/etc/ssl/private`, random seeds, `credential.secret`, unlocked password fields in `shadow`, `gshadow`, `passwd` and their backups, a non-empty debconf `passwords.dat`, apt lists and caches, non-empty logs, etckeeper's `/etc/.git`, anything in `/dev`, `/proc`, `/sys`, `/run`, `/tmp` or `/var/tmp`, sockets, and owners outside the range.
- From the old build README: above packages, a change under `usr/` outside `usr/local/`, or to `boot/`, `usr/lib/modules/` or `etc/tiny-initramfs/`, is a finding.
- From the old build README: the scan rules' digest recorded in the layer's record.

## Tools as protocols

- From the old build README: the build-mode mmdebstrap machine: its stages from `I:` lines (update, download, extract, essential, remaining, a hook, cleanup, done), progress from dpkg's `Setting up` lines against the closure's size, and a classified failure tail (a maintainer script failed, no space, a package missing, other) of the last 20 matching lines, each cut at 160 bytes.
- From the old build README: `hearth-protocol-dpkg`, holding `apt-helper download-file`'s machine (at most 256 triples; `Get:` and `Err:` lines to events: started, not found, mismatch, network, other) and `dpkg-query`'s installed-set machine (four tab-separated fields, lines at most 1 KiB).
- From the old build README: `hearth-protocol-tail`, a machine crate keeping the exit status and last 20 lines of the target's tools and scripts (`systemd-sysusers`, `systemd-tmpfiles`, `systemctl`, `tar`, `software.sh`, `customize.sh`).
- From the old build README: recordings of real runs of every build tool by the conformance tier on the local mirror, which the machines are tested against.

## Caches, costs and the world

- From the old build README: fetched packages and software cached through their build steps, and published layers reused by real builds; an optional apt proxy for the fetcher from the builder's configuration, never in a key.
- From the old build README: cost facts per step and per build (wall and cgroup CPU time, peak memory, bytes fetched and written, entries walked, files and bytes hashed, cache hits and misses) kept in the layer's record, which today holds empty tool and cost lists.
- From the old build README: the build world with the recipe's real step behaviour: fakes of mmdebstrap, the fetcher, `dpkg-query`, the target's systemd tools and `tar`; faults (a fetch 404, mismatch or stall, a failing maintainer script, a full disk, a deadline, an offender left, a power cut); invariants (no offender published, each step saw only its view and no network, a packages layer's installed set is its closure, every step reports its costs); and real builds against the local mirror.

## The packages layer

- From packages.md: the fetch of each `.deb` of the closure not yet cached, by `apt-helper download-file <uri> <target> SHA256:<hex>`, `http` and `https` only, checked before kept, one fetcher per source host serially, in a cgroup of its own with no sandbox and the builder's own apt configuration.
- From packages.md: a sparse local repository of hard links to the kept indices and fetched `.deb`s, indices at their plain paths, bound read-only at `/run/hearth/repo`.
- From packages.md: mmdebstrap's offline packages build: `--mode=unshare --format=directory --verbose`, the variant, `--architectures`, the whole closure pinned as `name=version`, the part's apt option and hearth's, `--dpkgopt=force-confold`, the file-mirror-automount hooks, no `--skip`, a fixed environment, inputs read-only in `/run/hearth/input`.
- From packages.md: the hooks: a setup hook placing the initramfs configuration and preseeds, an extract hook seeding fixed ids into `passwd` and `group`, an essential hook loading preseeds with `debconf-set-selections`, and apt's configuration entering as `--aptopt`.
- From packages.md: cleanup beyond mmdebstrap's: the part's sources in place of the local repository, `resolv.conf` and `hostname` removed, host keys and the snakeoil pair removed, logs mmdebstrap misses removed or emptied, an empty `/etc/machine-id`.
- From packages.md: verifying the installed set with the target's `dpkg-query` against the closure exactly (name, architecture, version, status), a difference failing the layer with the missing, extra and different listed.
- From packages.md: boot digests per kernel the packages layer holds (version, kernel content digest, modules subtree digest, initramfs input digest hashing the kernel package, tiny-initramfs-core's version, its configuration's digest, the kernel version and the microcode packages), computed after the walk and carried up unchanged by the layers above.

## Sandboxes

- From sandboxes.md: every build step in a sandbox of user (ids `0 <base> 65536` by `newuidmap` and `newgidmap`), mount (`pivot_root`, private propagation), pid, ipc, uts (hostname `localhost`) and network namespaces, with `no_new_privs` and no core dumps.
- From sandboxes.md: two views: the packages step in a tool root (the builder's `/usr` read-only, a composed `/etc`, the layer at `/target`, the local repository and inputs read-only) chrooting into the layer; every other step with the layer as its writable root, `/run`, `/tmp` and `/var/tmp` on tmpfs, inputs read-only under `/run/hearth/`; nothing else visible.
- From sandboxes.md: mmdebstrap run inside the sandbox as its root in unshare mode, making no user namespace of its own.
- From sandboxes.md: a new procfs for the sandbox's pid namespace, a read-only sysfs, and a tmpfs `/dev` with only the builder's `null`, `zero`, `full`, `random`, `urandom` and `tty` bound in, a new `devpts`, a tmpfs at `shm` and the `fd` links.
- From sandboxes.md: offline steps: a network namespace with loopback only, the fetch alone reaching the network.
- From sandboxes.md: each step's environment given whole, fixed and covered by the key, never holding the target's name, the revision, the builder's hostname or a secret.
- From sandboxes.md: limits per step (memory 4 GiB for packages and 2 GiB otherwise, 4096 processes, wall time 60 and 15 minutes, 10 minutes with no output, the store's free-space floor), the domain's deadlines, the builder's cgroup leaves under a delegated subtree, and stopping in skein's three steps with proof of an empty process tree.
- From sandboxes.md: what it asks of skein: a view that is only what is given, user namespaces mapped by `newuidmap` and `newgidmap`, a new `/proc` and `/sys`, a minimal `/dev`, `no_new_privs` and rlimits.

## Artifacts

- From artifacts.md: the artifact recipe, in `hearth-domain-artifacts`: a recipe file read at a commit of the repository it builds, naming a build environment (a rootfs target), sources (paths of a commit, submodules not followed), declared inputs by digest, a command run as an argument vector, and declared outputs, a missing one failing the build.
- From artifacts.md: an artifact's key from the environment's identity, the sources' tree digest (exported from the commit's objects and remembered by its listing), the command and the declared inputs and outputs, never the commit; built once per key until builds reproduce.
- From artifacts.md: an artifact kept as a read-only subvolume named by its key with its tree digest and a record, pinned, collected and served to peers within a plane as layers are.
- From artifacts.md: the command run offline in a sandbox whose root is the environment's output, read-only, sources read-only beside it, as id 1000 with no capabilities, under the recipe's limits within the builder's ceilings, its output kept capped beside the record and its costs reported as facts; two orders for one key join one build.
- From artifacts.md: who asks for an artifact: a target's build plan whose software pins one, an engine over the wire, and the client resolving a recipe at a commit to its key.
- From artifacts.md: compile caches as writable subvolumes per environment and project, never in the key, cold for a new environment, sources patched from the ones the cache saw last so mtime-based tools rebuild what changed, one holder at a time, capped and collected, kept after a failure, named by trust class, and builds cold unless the order asks for warm.
- From artifacts.md: IaC pins an artifact by key (a software entry with `artifact`, the repository, commit and recipe), the key a lock that the builder checks, bumped by a change; "built from this head", the software part naming the recipe and its sources' listing with the resolved key entering the software layer's key; the artifact's tree applied into the software layer, whose record names its tree digest.

## Reproducible builds

- From reproducible.md: `SOURCE_DATE_EPOCH` per layer, from the Debian snapshot's timestamp, never the commit's time, set in every step's environment, then mtimes clamped once per layer in the tree helper's walk.
- From reproducible.md: sealed steps: hostname `localhost`, `TZ` UTC, `LC_ALL` `C.UTF-8`, umask 022, the step's fixed variables, the same paths in every build, the user and no network, set by the sandbox; the clock and randomness are not sealable, processors and the kernel version not sealed.
- From reproducible.md: a normalised list as data in `hearth-domain-build`, in the form of the scan's rules, a closed list of actions (remove a path, empty a file, replace a file with fixed bytes, refuse a package) each with its reason and Debian bug, a constant of the encoding's version, starting from the scan's day-one treatments.
- From reproducible.md: the lab's gate: each new layer key built twice from scratch on two builders, varying what should not matter (machine, kernel, directory order through disorderfs), compared by tree digest, diffoscope on differing files only, a finding blocking the change, a layer degrading alone to "built, not reproduced", findings sent upstream.
- From reproducible.md: once keys reproduce, the lab's and the run side's tree digests for a key compared as facts across planes, verification by rebuilding, and an initramfs judged by its bytes.

## Open decisions

- Question: from the old build README: are a reconciled line's bounds of depth 8 and 30 days right, given the lab's comparison of reconcile and scratch and how often snapshots are bumped?
- Question: from the old build README and packages.md: preseeds where no essential hook runs (the `custom` variant if containers take it, `Essential: yes` packages), and whether the extract hook can load them with an unconfigured debconf.
- Question: from the old build README and packages.md: mmdebstrap's argument vector lists setup, essential and customize hooks while the seeding of fixed ids needs an extract hook; which of the two changes?
- Question: from the old build README and sandboxes.md: `--mode=unshare` or `--mode=root` for mmdebstrap inside the sandbox, by the conformance tier's comparison.
- Question: from the old build README: does apt ask a `file:` source for a by-hash path or a compressed index before the plain `Packages`, and is `trusted=yes` needed?
- Question: from the old build README: should the builder's tool versions (mmdebstrap, apt, `dpkg-deb`) enter the packages key, or only be recorded?
- Question: from the old build README and packages.md: is the snakeoil pair removed, or made per machine by the activator as identity?
- Question: from the old build README: are setuid, setgid and capabilities added above packages allowed, or refused unless declared?
- Question: from the old build README: which nested subvolumes does a bootstrap make beyond `/var/lib/machines` and `/var/lib/portables`, to confirm on trixie's systemd 257?
- Question: from the old build README and sandboxes.md: should the sandboxes' hostname be `localhost`, or something a scan can find in files?
- Question: from the old build README: seccomp in sandboxes, depending on skein's contained trees.
- Question: from the old build README: the limits' defaults, depending on the real tier's costs.
- Question: from artifacts.md: credentials for private repositories, depending on the wire and the plane's secret store.
- Question: from artifacts.md: lockfiles as declared inputs (cargo's `Cargo.lock`, npm's SHA-512), or recipes listing their inputs?
- Question: from artifacts.md: caches served over a socket (sccache, a registry mirror) bound into the sandbox, depending on measured cold-build costs.
- Question: from artifacts.md: per-build disk quotas through unprivileged btrfs quota groups, or the free-space floor alone?
- Question: from artifacts.md: publishing an artifact outside hearth as a canonical archive (a forge release), and which plane builds it.
- Question: from artifacts.md: "built from this head" beyond the lab: may a landed revision build its own product for run-side targets, and who makes the pin change when IaC is in another repository?
- Question: from artifacts.md: signing artifacts and kernels for Secure Boot, when a signing key is a secret the sandbox holds none of.
- Question: from artifacts.md: should an in-tree build's working tree persist in its cache, and can cargo take a plain export once its checksum freshness is stable?
- Question: from artifacts.md: artifacts on small standalone hosts, which build the environment and the artifact themselves until peers.
- Question: from reproducible.md: does mmdebstrap pass `SOURCE_DATE_EPOCH` to apt, dpkg and maintainer scripts in directory mode, or must hearth export it?
- Question: from reproducible.md: which tools honour `SOURCE_DATE_EPOCH` on trixie (systemd-sysusers, shadow, dh-python's `py3compile`)?
- Question: from reproducible.md: the initramfs: a fix to mktirfs sent to Debian, or hearth clamping the tree mktirfs packs?
- Question: from reproducible.md: are depmod's `modules.dep.bin` and siblings the same for the same modules?
- Question: from reproducible.md: does btrfs readdir return entries in creation order, and does disorderfs run over a layer in the builder's user namespace?
- Question: from reproducible.md: the clock beyond seconds, and whether two builders a day apart are worth the wait.
- Question: from reproducible.md: who compares digests across planes, and does the run side refuse to activate or report and continue on a mismatch?
- Question: from reproducible.md: may "built, not reproduced" reach production, or only once its finding is accepted?
- Question: from reproducible.md: does one closure install in one order, so that system users get the same ids on every build?
- Question: from reproducible.md: may a task add its own entries to the normalised list, and how does render show them in the rendered diff?
