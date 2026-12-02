# The reach's configuration

The `[reach]` table of `temper.toml` (`file.md`), in the shapes whose
process hosts a worker, the box's and a worker alone's: the facts of a
deployment that a run's reach is built from, the machine's paths, the
toolchains, the caches with their ways and variables, and the scratch's
parent, or the word that its runs are unconfined
(`../../draft/confinement.md`, 4 and 6). What the worker builds from
them, and why, is `../../domain/worker/reach.md`.

## 1. Its keys

| Key | Form and bound | Default | What it says |
|---|---|---|---|
| `reach.unconfined` | a boolean | `false` where the file has a `[reach]` table, `true` where it has none (section 3) | the runs spawn with no reach, no scratch and no variables of their own: they reach what the worker's user reaches |
| `reach.scratch` | an absolute path | `scratch` in the worker's root (`../git.md`, section 2) | the scratch's parent: each run's own directory is made beneath it (`../../domain/worker/reach.md`, section 5) |
| `reach.machine` | a list of 1 to 32 absolute paths | the stock paths (below) | the machine's programs, libraries and files every run reads and executes |
| `[[reach.toolchains]]` `path`, `variables` | 0 to 16 entries: `path` an absolute path; `variables` 0 to 8 names | none | each toolchain, read and executed, and the variables that name its path |
| `[[reach.caches]]` `name`, `way`, `path`, `variables` | 0 to 16 entries: `name` 1 to 64 bytes of letters, digits, `-` and `_`, unique; `way` `"read-only"`, `"workstream"` or `"shared"`; `path` an absolute path, required for `read-only` and `shared` and refused for `workstream`; `variables` 0 to 8 names | none | each cache, by its way (`../../domain/worker/reach.md`, section 6), and the variables that name its path |

- **A path** is at most 4,095 bytes with no NUL, as a reach's rule's
  (skein's `skein/docs/design/runtime/io/processes.md`, 6).
- **A variable's name** is not empty and holds no `=` or NUL, as
  `[environment]`'s; across the table each is named once, and none is
  `HOME` or `TMPDIR`, which name the scratch, or starts `SMITH_`, which
  is smith's. A variable named here takes, for each run, its entry's
  path, a workstream cache's the run's own directory of it, over an
  `[environment]` entry of the same name.
- **The stock machine paths** are the draft's
  (`../../draft/confinement.md`, 6.2): `/usr` whole; `/bin`, `/sbin`,
  `/lib`, `/lib32`, `/lib64` and `/libx32`; and in `/etc` the
  certificates (`/etc/ssl`, `/etc/ca-certificates`, `/etc/pki`), the
  resolver (`/etc/resolv.conf`, `/etc/hosts`, `/etc/host.conf`,
  `/etc/gai.conf`), the name service (`/etc/nsswitch.conf`,
  `/etc/passwd`, `/etc/group`), the locale (`/etc/locale.alias`), the
  time zone (`/etc/localtime`, `/etc/timezone`), the loader
  (`/etc/ld.so.cache`, `/etc/ld.so.conf`, `/etc/ld.so.conf.d`) and the
  alternatives (`/etc/alternatives`). A stock path the machine lacks is
  left out; one the file names is not. A list the file gives replaces the
  stock one whole, so help prints the stock list to start from.
- **`/opt` and a toolchain are named, never stock:** `/opt` holds what
  someone installed, and a home holds keys beside its toolchains.
- **The devices, `/proc`, the run's own directories and the agent's
  files** are the worker's to grant, never the file's
  (`../../domain/worker/reach.md`, section 2).

## 2. Checked at the start

Each refusal names the key and what it found, as every start's refusal
does (`file.md`, section 6), and the binary does not start:

- **By the table,** as the file is read: a form or bound broken, a
  workstream cache with a path, a read-only or shared one without, a
  name or a variable named twice.
- **Against the machine,** once the three directories are known
  (`directories.md`):
  - **each path the file names exists,** and is resolved to the path it
    leads to, links and all (`../../domain/worker/reach.md`, section 3):
    `temper.toml: reach.machine[3]: /opt/tools: no such file or
    directory`;
  - **none is, holds or lies beneath** the configuration directory, the
    data directory or the programs directory:
    `temper.toml: reach.toolchains[0].path: /var/lib/temper holds the
    data directory /var/lib/temper/.local/share/temper`;
  - **the scratch's parent,** where the file names one, is checked so
    too, and made private (0o700) if absent; an existing one must be the
    process's user's, private, and not reached through a link at its
    name, as the worker's root is (`worker.md`, section 1);
  - **within skein's bounds:** the rules a run can need, and its spawn's
    environment, as `../../domain/worker/reach.md`, section 4 counts
    them: `temper.toml: reach: a run may need 71 rules, past skein's 64;
    name fewer paths`.
- **With `reach.unconfined = true`** the rest is still checked, so a
  configuration that turns confinement on again is known to be good.

## 3. A file written before the reach

- **A file with no `[reach]` table reads as `reach.unconfined = true`,**
  as every file written before this step: the build that brings the
  reach changes no deployment's runs by itself, and a deployment turns
  confinement on, and off again, by its file alone. The worker's start
  line says its runs are unconfined, and that the file has no `[reach]`
  (`../../domain/worker/reach.md`, section 9); the read prints no notice
  of its own, so a deployment's output is unchanged until it starts.
- **A file with a `[reach]` table is confined** unless it says
  `unconfined = true`. `init` writes the table, with its comment, so a
  file written new is confined unless it says otherwise; help's examples
  show it.
- **The frozen fixtures stay** (`file-formats.md`, section 7): format
  1's, with no `[reach]`, read as unconfined, which is what they meant.
- **Whether this reading moves the format** is open (section 5).

## 4. A worked example

A Linux box serves as a worker alone, under an account of its own,
`temper` (`../service-routing.md`, section 2), whose home is
`/var/lib/temper`; its three directories are their defaults beneath that
home: the configuration `/var/lib/temper/.config/temper`, the data
`/var/lib/temper/.local/share/temper` and the cache
`/var/lib/temper/.cache/temper` (`directories.md`). Its operator installed,
as that account, rustup and Cargo (`~/.rustup`, and `~/.cargo/bin` for
their proxies and installed tools), Claude Code per user
(`~/.local/bin/claude`, a link into `~/.local/share/claude/versions/`),
and a compile-cache wrapper, sccache, in `~/.cargo/bin`, with its cache
in `~/.cache/sccache`:

```toml
# temper's worker. `temper-worker help config` says what each line does.

engine = "127.0.0.1:8369"
name   = "w1"

[programs]
claude = "/var/lib/temper/.local/bin/claude"

[environment]
PATH                = "/var/lib/temper/.cargo/bin:/usr/local/bin:/usr/bin:/bin"
LANG                = "C.UTF-8"
RUSTC_WRAPPER       = "sccache"
DISABLE_AUTOUPDATER = "1"

[reach]                       # the stock machine paths

[[reach.toolchains]]          # rustup's toolchains, read where HOME isn't
path      = "/var/lib/temper/.rustup"
variables = ["RUSTUP_HOME"]

[[reach.toolchains]]          # rustup's proxies, sccache: on PATH
path = "/var/lib/temper/.cargo/bin"

[[reach.caches]]              # Cargo's downloads, a workstream's own
name      = "cargo"
way       = "workstream"
variables = ["CARGO_HOME"]

[[reach.caches]]              # compiled crates, shared: a gap, said at each run
name      = "sccache"
way       = "shared"
path      = "/var/lib/temper/.cache/sccache"
variables = ["SCCACHE_DIR"]
```

- **Read-only:** the stock machine paths; `~/.rustup`, whose
  `RUSTUP_HOME` lets rustup find its toolchains though `HOME` is the
  run's scratch; `~/.cargo/bin`, on the commands' `PATH`. Not `~/.cargo`
  whole: a registry's token may sit in its `credentials.toml`. A
  repository's pinned toolchain (`rust-toolchain.toml`) is installed
  beforehand, since a run cannot write `RUSTUP_HOME`.
- **The coding program** is no toolchain: `[programs]` names it, and a
  run on a program source is granted its executable, through its link
  into `~/.local/share/claude/versions/`, by the worker
  (`../../domain/worker/reach.md`, section 2). A run cannot write that
  install, so its updater is off.
- **Writable per workstream:** Cargo's home, `CARGO_HOME`, so a change's
  runs share their downloads and no other workstream reads them. Each new
  workstream fetches its crates again; a deployment that would rather not
  names a read-only registry it fills itself, or a shared one, the gap
  said.
- **Writable and shared:** the compile cache, `SCCACHE_DIR`, whose worth
  is sharing; each run's start event names it as writable between
  workstreams. A wrapper that keeps a server between commands serves
  later runs from the reach of the run that started it, so it is set to
  keep one per run, or none.
- **The scratch:** `HOME` and `TMPDIR`, beneath `scratch` in the
  worker's root, made at each run's start and removed at its end.
- **Never reached:** `/var/lib/temper` itself, which holds the
  configuration and the data (naming it is refused), `~/.ssh`,
  `~/.config/temper`, `~/.local/share/temper` but each run's own
  directories there, and every other home.
- **A first start says what is missing:** a directory of `PATH` outside
  the reach, `~/.local/bin` had it been named there, is warned of in the
  worker's journal, and a command that reaches past its reach reads
  *permission denied*.

## 5. Open questions

- **A format for the reach** (`file-formats.md`, section 3): this design
  reads a file with no `[reach]` table as unconfined, and moves no
  format, as no format moves before temper's first release (the user,
  2026-12-01). Moving `temper.toml` to format 2 would read every format 1
  file as `reach.unconfined = true`, converted with a notice, and a
  format 2 file as confined unless it says otherwise, so a file written
  new without the table would be confined too. Asked of the user,
  2026-12-02.
