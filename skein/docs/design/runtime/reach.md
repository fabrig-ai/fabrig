Contract: how `skein-shell`'s Linux backends enforce a spawn's reach: what a reached command may touch, what it inherits, and that it never runs with less. Every service that starts a command under a reach relies on it.

# The kernel boundary: a reach and its helper

A reach is io's: Landlock rules beneath roots a spawn names, at a
Landlock ABI, with io's bounds on them and the reasons a spawn fails
(`Reach`, `Unenforced`, in `skein-io`'s kernel records; see
[io's map](io/README.md)). This document is how the backend enforces
one. The ring and the readiness backend on Linux share it, as they share
the rest of a spawn.

## The helper

- **A spawn that asks for a reach starts the helper as the child,** and
  the helper starts the command. The helper is the service's own
  executable, `/proc/self/exe`, with the marker argument
  `--skein-reach-v1`, which `main` hands first to
  `skein_shell::helper::dispatch()`, before it reads any configuration:
  one file to ship, and no version between the service and its helper
  to skew. Without the marker, `dispatch` returns at once; with it, the
  process is a helper and never returns into `main`.
  `Kernel::set_helper` names another executable whose `main` does the
  same, as a test binary names a fixture of its suite.
- **Never with less.** A spawn whose reach the backend cannot enforce
  fails `Reach(Unenforced)` before anything is spawned, or once the
  helper has said why, and never runs unrestricted. A service that
  needs the helper and leaves its dispatch out has every reached spawn
  fail `Reach(Helper)`. macOS fails every reached spawn, `Unsupported`.
- **The helper's own descriptors and layouts** (the spec it reads and
  the report it writes) are private to the one executable, and no
  contract.

## A reached spawn, in order

1. **The ABI.** The backend reads the kernel's Landlock ABI once, at its
   first reach (`landlock_create_ruleset` with
   `LANDLOCK_CREATE_RULESET_VERSION`): `ENOSYS` is `Absent`,
   `EOPNOTSUPP` is `Disabled`, any other error `Restrict { errno }`, and
   an ABI below the reach's fails the spawn, `Abi { found, needs }`.
2. **The domain,** built in the service, where a failure is its own to
   answer. It creates a ruleset that handles every file-system right of
   ABI 6 and scopes signals and abstract Unix sockets
   (`LANDLOCK_SCOPE_SIGNAL`, `LANDLOCK_SCOPE_ABSTRACT_UNIX_SOCKET`), and
   no network right. For each rule in order, it opens the rule's path
   beneath its root (`openat2`, `O_PATH | O_CLOEXEC`, `RESOLVE_BENEATH
   | RESOLVE_NO_MAGICLINKS`, the root itself for an empty path), adds it
   (`LANDLOCK_RULE_PATH_BENEATH`) with its rights, or with those of them
   a file can have where it opened no directory, skipping it where none
   remain, and closes it. A rule that fails, opened or added, fails the
   spawn, `Rule { index, errno }`, and nothing is spawned.
3. **The spec:** the command's program, its arguments, its environment
   and the child descriptors its table names, written whole into a pipe
   before the spawn, at most 64 KiB, the pipe's capacity raised to hold
   it, so the write never waits.
4. **The spawn:** `pidfd_spawn` of the helper, as any spawn, in its group
   and at its directory, with the pipes and given descriptors at their
   numbers, and above them three of its own: the spec's read end, the
   report's write end and the ruleset. Its arguments are the marker and
   those three numbers; its environment is empty, so nothing of the
   command's environment acts on the helper before it is restricted, and
   none of it reaches a command line, which any user may read.
5. **The helper** exits 127 at once unless its three numbers are
   distinct descriptors above 2 that are open. It reads the spec whole
   and closes it; sets `no_new_privs` (`PR_SET_NO_NEW_PRIVS`);
   restricts itself (`landlock_restrict_self` with the ruleset) and
   closes the ruleset; closes every descriptor but 0, 1, 2, those the
   spec names and the report (`close_range` over each gap); writes
   `Restricted` on the report; marks the report close-on-exec; and
   executes the command (`execve`, the spec's program as its path and
   its first argument, with the spec's environment). A step that fails
   writes one record, its stage (`Restrict` up to writing `Restricted`,
   `Command` for marking the report or the `execve`) and the error
   number, and exits 127.
6. **The backend reads the report to its end,** and answers:
   `Restricted` then end of file is `Spawned`; `Restricted` then a
   `Command` record is the error a spawn without a reach answers for that
   error number, the helper reaped; a `Restrict` record is
   `Reach(Restrict { errno })`, the helper reaped; anything else is
   `Reach(Helper)`: the executable never ran the helper's dispatch. The
   backend waits for the report as glibc's `pidfd_spawn` waits for its
   child's `exec`, so a reached spawn holds the loop for the helper's
   start, a few system calls and an `execve`.

The command so starts in the domain from its first instruction, with
nothing open but what the spawn named, and every process it starts
inherits the domain and `no_new_privs`. A restricted service that spawns
with a reach of its own stacks a second domain beneath the one it is in,
which Landlock allows a process with `no_new_privs`.

## The startup check

A service whose spawns carry a reach calls `Kernel::can_restrict` once
its kernel is open, before it serves. It is the same spawn with no
command: a reach at ABI 6 with no rule and a spec whose program is
empty, which io never admits for a spawn; the helper writes
`Restricted` and exits 0. It answers `Ok` where the helper restricted
itself and exited 0, and the `Unenforced` met otherwise, whose words say
what an operator can do; macOS answers `Unsupported` at once. The probe
reports capability, not policy: a service that accepts both kinds of
work may still start unrestricted children when it fails, but it refuses
work that requires restriction, and never retries it unrestricted.
Inside a container, whether its seccomp profile admits Landlock's calls
is this check's to find.
