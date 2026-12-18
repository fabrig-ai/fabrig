# hearth: unbuilt across areas

Asked for and not built, where the work spans hearth's areas or falls to another tree, one line each, naming the document it came from. Each area's own work is in the `unbuilt.md` beside its map. The map is [`README.md`](README.md).

## What hearth asks of skein

- A full stat by name without following links: owner group, inode number, change time and the setuid, setgid and sticky bits beside what skein's stat gives (kind, size, permission bits, owner, link count), and reading extended attributes, for the tree helper's walk. From hearth's design overview (`README.md`) and its status file.
- Writing a tree's metadata: symlinks, chmod, chown and extended attributes, for applying change sets. From hearth's design overview (`README.md`) and its status file.
- Setting an entry's times without following links (`utimensat`), for a slot's copied `/var` and, later, the walk's clamp of reproducible builds. From hearth's design overview (`README.md`).
- Spawning as another user with supplementary groups, for the steward under the activator and the builder under the steward. From hearth's design overview (`README.md`) and its status file.
- Contained process trees: id maps through `newuidmap`, a composed root and `pivot_root`, network and uts namespaces, fresh `/proc`, `/sys` and `/dev`, `no_new_privs` and limits, for the build's sandboxes. From hearth's design overview (`README.md`).
- A closed list of synchronous btrfs ioctls in the ring adapter (`GET_SUBVOL_INFO`, `GET_SUBVOL_ROOTREF`, `INO_LOOKUP_USER`, `SUBVOL_CREATE`, `SNAP_CREATE_V2`, `SNAP_DESTROY_V2`, `SUBVOL_SETFLAGS`), for the store and the slots, unprivileged where they can be. From hearth's design overview (`README.md`).
- `statfs`'s filesystem type, for the store scan's subvolume steps on btrfs alone; and `syncfs`, so a layer is durable at its freeze before its record. From hearth's design overview (`README.md`).
- Cgroup v2: making, delegating and moving into subtrees, and `cgroup.kill`, for the sandboxes' limits and the steward's and builder's subtrees (spawning into an already-open cgroup exists). From hearth's design overview (`README.md`) and its status file.
- Unix sockets with peer credentials, for the client's socket to the steward. From hearth's design overview (`README.md`).
- Redialling and identity on the channel's TLS client, for the wire to an engine. From hearth's design overview (`README.md`).
- `openat2` with `RESOLVE_NO_XDEV`, and `FICLONE`, so prepare resolves and copies a slot's paths safely. From hearth's design overview (`README.md`).
- The new mount API (`fsopen`, `fsconfig`, `fsmount`, `move_mount` with `MOVE_MOUNT_BENEATH`, `open_tree`, `mount_setattr`), `umount2` with `MNT_DETACH` and walking a detached mount through its descriptor, for live changes' overlays built aside, verified and swapped; `mknodat` of a 0/0 character device for a live delta's whiteouts; and `setns` into another process's mount namespace from a child, for a container's live swap. From hearth's design overview (`README.md`).
- Generating Ed25519 and X25519 keys in-process, for identity without tools from a slot. From hearth's design overview (`README.md`).
- HTTP ranges and file-backed bodies, for bytes by digest between peers. From hearth's design overview (`README.md`).

## What hearth asks of the factory

- An infrastructure connector speaking hearth's wire, in jig's terms, so an engine can order machines. From hearth's design overview (`README.md`).
- A plane's secret store, and machine identity toward it and toward the engine. From hearth's design overview (`README.md`) and the brainstorm draft (`brainstorm.md`).

## The crate plan

- The daemon's crates not yet built, by the overview's crate plan: the steward's (`hearth-domain-steward`, `hearth-domain-converge`, `hearth-domain-checks`, `hearth-protocol-steward`, `hearth-service-steward`), the activator's (`hearth-domain-activator`, `hearth-domain-slots`, `hearth-domain-boot`, `hearth-domain-disk`, `hearth-domain-backups`, `hearth-domain-faults`, `hearth-protocol-activator`, `hearth-service-activator`), the tree helper's process (`hearth-protocol-helper`, `hearth-service-tree`), the builder's artifacts (`hearth-domain-artifacts`), and the protocol machines `hearth-protocol-dpkg`, `-tail`, `-xattr`, `-link`, `-jobs`, `-state`, `-units`, `-efi`, `-systemd`, `-proc`, `-keygen`, `-grub`, `-wire`, `-probe` and `-http`. From hearth's design overview (`README.md`) and its status file.
- The client's development crates (`hearth-client-domain-dev`, `hearth-client-protocol-incus`, `hearth-client-fake-incus`, `hearth-client-world`, `hearth-client-dev-world`), and `hearth-fake-engine` and `hearth-system-world`, the world joining the builder's, the tree helper's, the steward's and the activator's domains. From hearth's design overview (`README.md`) and its status file.
