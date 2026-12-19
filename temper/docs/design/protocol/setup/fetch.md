Contract: how temper fetches the owned tools at its pins (Forgejo, its runner, Claude Code and ripgrep): the paths fabrig.ai serves, the pinned digests and sizes, the checks a fetched file passes and the lines a fetch prints; fabrig.ai's release layout, a host's own units, the box that reads the lines and a person fetching by hand depend on it.

# Fetching the owned tools

## 1. The pins

- **The binaries are checked** by every command that runs them: the
  first line of each one's version equal to temper's pin, Forgejo's and
  the runner's (`skein-forge`'s `VERSION` and `RUNNER_VERSION`, skein's
  `forge/dialects.md`, section 1.3), the versions skein's conformance checks
  (`skein/docs/design/testing/fakes/throwaway.md`, section 2). Another binary refuses the command,
  naming its path and what it printed. A fetched binary is checked so
  too, after its digest at its fetch; temper downloads nothing but by
  `temper-box forge fetch` (section 2).
- **One pin,** `skein-forge`'s, read by owned mode, the throwaway and
  the conformance alike, so the Forgejo temper runs is the Forgejo whose
  facts it checked: the versions, and beside them each fetched
  binary's SHA-256 for each platform and architecture temper fetches for
  (section 2). One version on both platforms: on macOS Homebrew's build is that
  version and another build, so that the version holds there and the
  build the conformance checked, byte for byte, is Linux's.

## 2. Fetching

`temper-box forge fetch [DIRECTORIES] FORGE`, before an owned forge's
preparation, for a forge whose `forgejo` or `runner.binary` is
`"fetched"` ([setup-file.md](setup-file.md)): a once step of the box ([box](box/README.md)), and a command of
its own for any other host.

- **What it fetches,** each binary its setup gives as `"fetched"`, at
  temper's pins (section 1), for the machine's platform, `OS-ARCH`, from
  fabrig.ai, each packed by `zstd -19` into one frame:

  | Binary | From | Into |
  |---|---|---|
  | Forgejo | `https://fabrig.ai/temper/forgejo/VERSION/forgejo-VERSION-OS-ARCH.zst` | `<cache>/forgejo/VERSION/forgejo` |
  | the runner | `https://fabrig.ai/temper/forgejo-runner/RUNNER_VERSION/forgejo-runner-RUNNER_VERSION-OS-ARCH.zst` | `<cache>/forgejo-runner/RUNNER_VERSION/forgejo-runner` |

  `OS-ARCH` is `linux-amd64`, `linux-arm64` or `darwin-arm64`: the
  system the binary's shell was built for, and the machine's
  architecture. Another machine, an Intel Mac among them, refuses,
  naming its architecture, and its binaries are given by path.
- **What fabrig.ai serves** (temper's release): each project's
  own release binary, and on macOS Homebrew's build of it, since
  neither project publishes one, packed and otherwise unchanged, with a
  `SHA256SUMS` of the unpacked binaries in each version's directory for
  a person fetching by hand. The fetch reads no sums: its digests are
  the pins, which temper holds, so a copy that isn't the projects' own
  build is refused whatever the site says. No other site is asked: no
  codeberg.org, code.forgejo.org or ghcr.io, and nothing of Homebrew's
  at run time.
- **One request, one answer.** Each URL answers `200` with the packed
  file, never a redirect: skein-http follows none, and any other status
  refuses, naming the URL and the status.
- **A mirror,** the setup file's `mirror`, absent by default and
  written by no flag of `forge prepare` ([setup-file.md](setup-file.md)): an `https` origin for each binary, in place of
  fabrig.ai's, serving the same paths and the same packed files, held
  to the same pins. A host that keeps its own copies names it; the
  process tier needs none, its binaries placed where the fetch looks.
- **TLS with the machine's roots,** read at the command's start as
  skein's shell reads them (skein's `runtime/shell-startup.md`, 1.2): the bundle
  `SSL_CERT_FILE` names, or the first of the distributions' bundles that
  exists. skein-tls embeds none, so a machine with neither refuses the
  command.
- **The digests are pinned,** one SHA-256 per binary and platform, in
  `skein-forge` beside `VERSION` and `RUNNER_VERSION` (skein's
  `forge/dialects.md`, 1.3), each the unpacked binary's, and required:
  on Linux a fetched binary is the build the conformance checked, byte
  for byte. The packed file has no pin of its own, and the frame's own
  checksum is not what's trusted: the unpacked binary's digest is.
- **Streamed, never held:** the body's chunks are asked for one at a
  time, as the file takes them, each written at its offset into
  `<file>.zst.part`, private, within `setup.fetch_bytes`
  ([the configuration](../configuration/README.md)).
- **Its size is the answer's `Content-Length`.** A body longer than it
  removes `<file>.zst.part` and is refused, naming the URL, as one past
  `setup.fetch_bytes` is. An answer without one, or of none, has no
  size, and its progress is its bytes alone. skein-http delivers no byte
  past the length, so the refusal is the machine's own check.
- **Unpacked, then checked:** at the body's end, `<file>.zst.part` is
  unpacked into `<file>.part`, private, hashed as it is written, within
  `setup.fetch_bytes` too, by the decoder the box download unpacks
  with, `ruzstd`'s ([the client's box download](../../client/README.md)), the
  frame's window held within the same bound. The file is one frame and
  nothing after it; reading it in order, the first fault met refuses,
  naming the URL and saying which:
  - `truncated zstd frame`: the file ends inside its frame, an empty
    file among them;
  - `damaged zstd frame`: any other fault the decoder finds in the
    frame, a wrong magic number, a reserved bit set, a block that
    doesn't decode, or a window or dictionary it won't take;
  - `unpacked file past setup.fetch_bytes`: more unpacked bytes than
    the bound, or a frame whose header declares more;
  - `zstd frame followed by other bytes`: any byte after the frame's
    end, a second frame or a skippable one among them.

  An unpacked digest equal to the pin makes `<file>.part` `0o755`; it
  is synced and renamed over its name, the directory synced, and
  `<file>.zst.part` removed.
- **A wrong digest** refuses, naming the URL, the pinned digest and the
  digest it got.
- **A refusal leaves no staging file:** a body refused removes
  `<file>.zst.part`; a frame or a digest refused removes `<file>.part`,
  then `<file>.zst.part`. Nothing is left under the binary's name.
- **It says how far it has gone on stdout,** a plain line a machine
  reads and a person running the command by hand reads too: `fetched
  BINARY DONE of TOTAL bytes`, or with no size `fetched BINARY DONE
  bytes`, `BINARY` being `forgejo` or `runner`, `DONE` the packed bytes
  written and `TOTAL` the size. One at the binary's start, one at each
  whole percent it passes, at most one for a chunk, and one at its end,
  once each; with no size, one at each MiB in place of the percents. A
  binary already there says nothing, and its unpacking says nothing. A
  line stdout will not take is dropped: no fetch fails for what it says.
- **A file already there is hashed,** never fetched again: its pin's
  digest is nothing to do; another is refused, naming its path, and
  never overwritten, so a binary a person put there stays theirs to
  remove.
- **Staging files an interrupted fetch left** are written again from
  their start.
- **Then the preparation checks its version** as every command that
  runs it does (section 1); a digest is no version.
- **Its code:** the fetch's machine in `temper-fetch`, its requests,
  chunks, writes, digests and lines its inputs and outputs, the
  unpacking one request it makes and the decoder's verdict the event
  that answers it; its host in `temper-fetch-shell`, on skein-io,
  skein-http and skein-tls, unpacking with the one decoder the box
  download's host uses. Forgejo's pins
  stay `temper-forge-setup`'s, and their host `temper-forge-setup-shell`'s,
  which re-export the machine's items and the host's under their own
  paths, and `setup::Origin`. It holds no credential and writes no
  record ([forges.md](forges.md)). The platform is the binary's to say,
  as its shell was built for: the machine is given it.
- **Why fabrig.ai, and packed** (the user, 2026-11-26): when
  codeberg.org dropped out of DNS on 2026-11-17, every new box failed
  its forge's set-up. temper's own site already serves the box
  ([the client's box download](../../client/README.md)), and `zstd -19` packs the six files
  into 130.7 MB, against 288 MB plain. macOS's fetch is Linux's: the
  bottles went, with their archive digests, their `tar`, their token and
  their redirect. The pins stay the upstream builds', so the site is
  trusted to serve them and for nothing more.
- **Claude Code,** an agent document's `programs.claude_code.path` of `"fetched"`:
  temper's pinned build, by this section's machine and host, in what
  follows only where it differs from Forgejo's binaries. No step of the
  box and no `temper-box forge fetch` runs it: the first command of its
  source that needs it does, its
  sign-in, its status or a run, so a machine that never chooses Claude
  never downloads it. Declaring a source has each host report its login
  (jig's `domain/accounts.md`, 5), so the fetch may begin with a status,
  before any sign-in: declaring is choosing Claude.

  | Binary | From | Into |
  |---|---|---|
  | Claude Code | `https://downloads.claude.ai/claude-code-releases/VERSION/PLATFORM/claude` | `<cache>/claude-code/VERSION/claude` |

  - **The pin:** a `VERSION` of Anthropic's stable channel, and for
    each `PLATFORM` a SHA-256 and a size, from that release's
    `manifest.json`, in `temper-fetch`'s `claude_code` module; a new pin
    is temper's release:

    The pinned version and each `PLATFORM`'s SHA-256 and size are listed in `temper/crates/temper-fetch/tests/owned_pins.txt`.

    The binary says its platform, as its shell was built for: its
    system, its architecture and, on Linux, whether it was built for
    musl. Another machine refuses, naming its architecture; a `claude`
    on `PATH`, or the path the box's file names, answers it.
  - **One form everywhere:** the same URL shape on Linux and macOS, one
    request and one answer, the build served as it is, not packed, and
    no mirror: a machine that cannot reach it uses its own `claude`.
  - **Its bound is the pin's size,** not `setup.fetch_bytes`: no
    document is at hand, and the size is known. A body past it removes
    the part file and refuses, naming the URL.
  - **Its launcher:** smith takes an absolute program path, and the
    worker's agent runs with neither temper's directories nor an
    environment. So every read of `agent.json` hands smith, in place of
    `"fetched"`, the launcher's path, `claude-code/claude` beside the
    programs directory (`<data>/claude-code/claude` as init writes it),
    a symbolic link to the worker's agent's program, its `agent` member's
    `program` ([the configuration](../configuration/README.md)): the box's `temper-box`, or a
    deployment's `temper-agent`, and smith, jig and the agent never meet
    the word. A
    `temper-box` or a `temper-agent` run by the name
    `claude`, as the playground's git is ([playground](playground/README.md)), is the launcher: it takes
    the cache from `cache` beside it, a symbolic link to the cache
    directory,
    fetches the build if it is missing, and replaces itself with it,
    its arguments unchanged. `temper-box serve`, a worker alone and `temper-box
    program-login` each write both links at their start, when the path
    is `"fetched"`, in that directory, private: a link pointing elsewhere
    is replaced by a new one and a rename, and a right one left as it is,
    so that two starts at once are harmless and a person's own command
    never fetches by a stale name. The launcher, the placing of its
    links and the substitution are `temper-launcher`'s,
    which a worker's commands and the agent's binary both link and which
    checks the links' directory private through smith's
    `smith-agent-document`, never smith's agent. Claude Code's fetch
    beneath it is `temper-fetch-shell`'s, the fetch's host the forge's
    setup links too, which links no smith crate, so the engine links no
    launcher. The `claude` link names the agent's
    program, whichever binary places it, so that the program it runs is
    the one the worker's agents run.
  - **Found by its size:** every command of the source passes through
    the launcher, so it hashes nothing it finds. A file at the pin's
    size runs; one of any other size is refused, naming its path, and
    never overwritten. The digest is checked when the build is fetched,
    byte for byte; a wrong one removes the part file, refuses, and
    leaves nothing under the binary's name.
  - **At most once at a time:** the launcher waits for the holder of
    `<cache>/claude-code/VERSION/claude.lock` to release the lock or exit,
    then takes the lock and checks the cache again. If the holder
    fetched the build, the waiter finds it. A command
    killed at its own deadline, a status's or a run's, fails as that
    command, and leaves its part file to the next, which writes it again
    from its start; `temper-box program-login`, which has no deadline,
    finishes it.
  - **It says so on stderr,** stdout being the command's own: `fetching
    Claude Code`, then this section's lines, `BINARY` being
    `claude-code`. `temper-box program-login`'s terminal shows them.
  - **Its own updates off:** the launcher sets `DISABLE_AUTOUPDATER=1`
    and `DISABLE_UPDATES=1` in the build's environment, so the pin stays
    the pin: the first stops Claude Code's background check alone, the
    second every way it updates itself, `claude update` among them. A `claude`
    found on `PATH` is the person's, and keeps its own.
- **ripgrep,** the `rg` smith's `list` and `search` run (smith's
  `smith/docs/design/protocol/agent.md`, section 2), where the box's
  agents would find none ([box](box/README.md)): temper's pinned build, by this
  section's machine and host, in what follows only where it differs from
  Forgejo's binaries. No forge
  and no setup file name it: the box's own try runs it, `temper-box
  internal fetch-ripgrep DIRS`, in the background, and no
  `temper-box forge fetch` does. A worker alone fetches nothing: its
  machine gives `rg`.

  | Binary | From | Into |
  |---|---|---|
  | ripgrep | `https://fabrig.ai/temper/ripgrep/VERSION/rg-VERSION-OS-ARCH.zst` | `<cache>/ripgrep/VERSION/rg` |

  - **The pin:** a ripgrep release of the project's, and for each
    `OS-ARCH` the unpacked `rg`'s SHA-256 and size, in
    `temper-fetch`'s `ripgrep` module; a new pin is temper's release,
    and moves only once its version's three files are on fabrig.ai:

    The pinned version and each `OS-ARCH`'s SHA-256 of `rg` and size are listed in `temper/crates/temper-fetch/tests/owned_pins.txt`.

    `OS-ARCH` is said as Forgejo's is, and another machine, an Intel
    Mac among them, refuses, naming its architecture.
  - **Packed as Forgejo's,** one `zstd -19` frame, streamed to
    `<file>.zst.part`, unpacked by the one decoder into `<file>.part`
    and held to the pin's digest, as above.
  - **Its bound is the pin's size,** as Claude Code's is, not
    `setup.fetch_bytes`: the packed body and the unpacked file alike.
    Past it is refused, naming the URL, `unpacked file past the pinned
    size` for the unpacked file.
  - **fabrig.ai alone,** with the machine's roots: no mirror. A machine
    that cannot reach it installs ripgrep itself.
  - **A file already there is hashed,** as Forgejo's is, never fetched
    again: its pin's digest is nothing to do; another is refused, naming
    its path, and never overwritten.
  - **At most once at a time,** under `<cache>/ripgrep/VERSION/rg.lock`,
    as Claude Code's launcher takes its lock: the try waits for the
    holder to release it or exit, takes it, and hashes the cache again,
    so two boxes sharing a cache fetch once.
  - **It says nothing as it goes:** no progress line on stdout or
    anywhere; a refusal is one line on its stderr, naming the URL and
    the cause as each refusal above does, and the try exits 1. The box
    puts its words in its own log alone ([box](box/README.md)).
  - **Its code:** the pin in `temper-fetch`'s `ripgrep` module, beside
    `claude_code`, and its fetch under the lock in `temper-fetch-shell`.
