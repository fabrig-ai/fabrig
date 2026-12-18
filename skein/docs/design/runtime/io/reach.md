Contract: what a spawned tree may reach, how io admits a reach, which backend enforces it and why a spawn with one fails; temper's confined commands, every service that runs a command it does not trust, and the operators who read `Unenforced`'s words depend on it.

# A spawn's reach

A spawn may carry a *reach*: what the tree it starts may reach, enforced
by the kernel from the command's first instruction, on every process the
command starts, and beyond the tree's power to undo. It is Landlock's, at
its ABI 6, with `no_new_privs`. Whatever a reach does not grant is
refused: a path no rule names is unreachable, and nothing is allowed
because no rule mentions it.

`skein_io::kernel::Spawn`'s `reach` field holds it, a `Reach` of an `abi`
and its `Rule`s, each a root, a path and its `Rights`; none, and the
child reaches what the service does. The kernel's
`kernel::Error::Reach(Unenforced)` and io's own `Error::Reach(Unenforced)`
carry the same value. The rest of a spawn is the area's map,
[`README.md`](README.md).

- **What every reach holds,** beside its rules:
  - **Files:** every file-system right of ABI 6 is handled, so an access
    no rule grants is refused: `Permission`, which the command reads as
    `EACCES`. Rights hold beneath a rule's directory at every depth, and
    add up along a path: an access is granted where a rule on the file
    reached, or on any directory above it, grants it.
  - **Processes:** signals and abstract Unix sockets are scoped to the
    tree. A signal to a process outside it, the service among them, is
    refused, as a connect to an abstract socket made outside it is; and
    the kernel refuses the tree every ptrace access to a process outside
    it: attaching, and reading its memory, environment or descriptors.
  - **Privilege:** `no_new_privs`. Nothing in the tree gains privilege
    by executing a set-user-id or set-group-id program, or one with file
    capabilities.
  - **Descriptors:** the child holds 0, 1 and 2 and the descriptors its
    table names, and no other. A descriptor opened before the
    restriction keeps its access whatever the reach says, so none the
    spawn does not name is left open.
  - **The network** is not a reach's yet: the tree reaches what the
    service does.
- **A rule** names a path beneath a root the service holds, resolved as
  the spawn's directory is: relative, its links followed only while they
  stay beneath the root (`RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS`), the
  empty path the root itself. It names what it finds when the spawn is
  made: a directory, whose rights hold beneath it; or a file, which takes
  only the rights of its set that a file can have (`Rights::FILE`), so a
  rule on a file whose set has none of them adds nothing. A path a rule
  cannot resolve fails the spawn, `Rule { index, errno }`, its index in
  `rules` counted from 0, rather than run the tree with less than it was
  given.
- **Links lead nowhere new.** The kernel checks the file a path reaches,
  not the path: a link in a granted directory that leads out of it
  reaches what it leads to only where a rule grants that.
- **A tree that narrows** is held by both reaches: a process of a
  restricted tree that spawns with a reach of its own starts a tree each
  reach holds, each refusing what it does not grant. A child loses what
  its parent keeps and gains nothing its parent lacks.
- **What it leaves,** at ABI 6: a file's metadata (its mode, owner, times
  and attributes, and whether it exists), so the tree may change the mode
  of a file the service's user owns outside its reach, though not read or
  write it; connecting to a Unix socket named by a path; another
  process's command line and status in `/proc`. Nothing in io closes
  these yet.
- **The ABI** a reach is written at says which rights it can name. io
  admits 6, the floor, alone. A kernel below it fails the spawn,
  `Abi { found, needs }`; a kernel above it enforces ABI 6's rights and
  leaves the rest as the service has them.
- **Bounds,** checked at io's entrance: a reach past one is refused
  before anything is made, io answering `Failed` with
  `Error::Reach(Unenforced::Bounds)`, then `Closed`. The kernel record's
  own validity holds the same bounds but one: it admits any `abi` from 6
  up, so a record written below io's entrance can ask a backend for an
  ABI no kernel has, which the backend refuses `Abi { found, needs }`.

  | Bound | Admitted | Refused |
  |---|---|---|
  | `abi` | 6 (`Reach::ABI`); the kernel record, 6 or above | any other; the kernel record, below 6 |
  | rules | none to 64 (`Reach::RULES`) | 65 |
  | a rule's path | relative, no NUL, at most 4,095 bytes (`Reach::PATH`) | one starting `/`, one holding a NUL, 4,096 bytes |
  | a rule's rights | at least one | none |
  | the command | at most 61,440 bytes (`Reach::COMMAND`) | 61,441 |

  The command's bytes are its program, each argument and each
  environment entry, each counted as its length and four more, and four
  for each descriptor its table names: so the helper's spec fits a
  pipe's 64 KiB whole. A spawn without a reach keeps no such bound.
- **Who enforces it.** Each backend enforces a reach whole or refuses
  the spawn, never running it with less: Linux's ring and its readiness
  backend through the helper, as [runtime's `reach.md`](../reach.md)
  says; macOS refuses every
  spawn with a reach, `Unsupported`; the simulator hands it to the
  machine, which refuses it as the kernel would or plays it. io maps a
  backend's `kernel::Error::Reach(u)` to its own `Error::Reach(u)`,
  unchanged, then answers `Closed`. A spawn alone (`SpawnAlone`) carries
  a reach as any spawn does.
- **Why a reached spawn fails,** each an `Unenforced`: `Bounds`, past
  io's bounds; `Unsupported`, a system that enforces no reach (macOS);
  `Absent`, a kernel without Landlock (`ENOSYS`); `Disabled`, Landlock
  built but not enabled (`EOPNOTSUPP`); `Abi { found, needs }`, a kernel
  ABI below the reach's; `Rule { index, errno }`, a rule that fails;
  `Restrict { errno }`, any other error the kernel answers in reading
  its ABI, or in making or entering the domain; `Helper`, an executable that never ran the
  helper's dispatch.
- **Whether a machine can restrict a tree** is the shell's startup
  check, in [runtime's `reach.md`](../reach.md).
- **Its words.** `Unenforced`'s `Display` says what is missing and what
  an operator can do about it: run Linux 6.12 or later, built with
  Landlock; add `landlock` to the boot's `lsm=`; let a container's
  seccomp profile admit Landlock's calls; have `main` hand its arguments
  to the helper's dispatch first. An error number is named as well as
  numbered where the kernel answers it here (`EPERM`, `ENOENT`,
  `EACCES`, `ENOTDIR`, `EXDEV`, `ELOOP`, `ENAMETOOLONG`, `E2BIG`,
  `EINVAL`, `ENOMEM`, `ENOSYS`, `EOPNOTSUPP`).
