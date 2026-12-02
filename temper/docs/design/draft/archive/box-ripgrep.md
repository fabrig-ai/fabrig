# ripgrep, fetched by the box

Draft, 2026-12-02, from a session with the user that morning. The user: "I think smith essentially 'depends' on ripgrep to be functional, so 'temper box' wouldn't quite work e2e for coding tasks if ripgrep is not on the machine", and "I'd like us to publish a ripgrep binary, in the same we do for forgejo for instance, and have temper box download it if not found on the machine"; then, on when and how: "go with the box's start when no rg is found", "the box start should not block on that and keep downloading in the background", "there's no need to surface it in the web UI and TUI", and "The only thing I'd surface is an error/warning from smith side if no rg is found when it starts a run that needs it, the run would fail and its error be surfaced via a task error as with other types of errors". How a box on a machine without ripgrep gets one, and what a run that needs one says when there is none.

## 1. In one page

- **Served as Forgejo is** (section 3): ripgrep's own release builds, packed by `zstd -19`, at `https://fabrig.ai/temper/ripgrep/`, each held to a digest temper pins.
- **Fetched at the box's start, where none is found** (section 4): by the rule smith finds `rg` with, on the agents' `PATH`, then `/usr/bin/rg`. A box that finds one fetches nothing.
- **In the background, unseen** (4.2): nothing waits for it, and no page or TUI line shows it. About 1.8 MB, done long before a person's first goal runs.
- **Handed to the agents by `PATH`** (section 5): the cache's directory is appended to the agents' `PATH` at the start, so each run started once the file is there finds it, with no restart.
- **A run that needs `rg` and finds none is refused** (section 6): smith refuses its start, naming ripgrep; jig spends the try and, past the tries, holds the task with those words, shown where any held task's cause is.

## 2. Today

- **smith's `list` and `search` run `rg`** (smith's `smith/docs/design/domain/tools.md`, section 3; `smith/docs/design/protocol/agent.md`, section 2). An agent process finds it once, at its start, as the first executable `rg` in an absolute directory of the commands' `PATH`, else `/usr/bin/rg` whether or not it is there. Where it isn't, every listing and search fails as a spawn that fails, mid-run; `shell` still runs, so a model falls back to `grep` and `find` where it thinks to.
- **The machine is asked for it:** `../../release.md`, sections 1 and 4, list `/usr/bin/rg` among what the machine must have, checked at `temper box`'s start and installed by no one but the person.
- **Forgejo and its runner are fetched** at temper's pins from fabrig.ai, packed, by `temper-fetch`'s machine and `temper-fetch-shell`'s host (`../../protocol/setup/owned.md`, section 6), and Claude Code by the same machine from Anthropic's site.

## 3. Served by fabrig.ai

- **Where:** `https://fabrig.ai/temper/ripgrep/VERSION/rg-VERSION-OS-ARCH.zst`, `OS-ARCH` one of `linux-amd64`, `linux-arm64` and `darwin-arm64`, as Forgejo's are named (`../../protocol/setup/owned.md`, section 6). Each version's directory also holds a `SHA256SUMS` of the unpacked binaries, for a person fetching by hand, and the project's licence files, `COPYING`, `LICENSE-MIT` and `UNLICENSE`.
- **What:** the project's own release builds, unchanged but for the packing: for Linux its static musl builds, so no glibc floor applies, and for macOS its Apple Silicon build, which its linker signs ad hoc, as Apple Silicon needs. No Homebrew build is needed, unlike Forgejo's.
- **The pin,** ripgrep 16.0.0 (2026-11-22), each upstream archive checked against the `.sha256` file its release publishes, and its `rg` taken out whole:

  | `OS-ARCH` | Upstream archive | SHA-256 of `rg` | Bytes | Packed |
  |---|---|---|---|---|
  | `linux-amd64` | `ripgrep-16.0.0-x86_64-unknown-linux-musl.tar.gz` | `a60f4ad2206cb0234c077d9789231fd8a0f9895ff2e2dbbb3d2c944dc14b2613` | 5,220,648 | 1,753,783 |
  | `linux-arm64` | `ripgrep-16.0.0-aarch64-unknown-linux-musl.tar.gz` | `f2d163ba909715818890c754b4faef6cff0d67025b503577a4700f8177b8dc12` | 4,371,944 | 1,531,030 |
  | `darwin-arm64` | `ripgrep-16.0.0-aarch64-apple-darwin.tar.gz` | `de3a7aa933fb5f2ddfcbf6043b4276fe59d0df08bc91d9003e64050e834e4b24` | 3,833,536 | 1,335,312 |

  The files are on fabrig.ai since 2026-12-02, and each was fetched back from there, unpacked and checked against its digest.
- **Where the pin lives:** `temper-fetch`, a `ripgrep` module beside `claude_code`, its version, and for each platform its digest and size. A new version is temper's release, and the pin moves only once that version's three files are on fabrig.ai.

## 4. The fetch

### 4.1 When

- **At the box's start,** once its configuration is read and the agents' environment composed (`../../protocol/configuration/figures.md`, section 6): where that environment's `PATH` holds no executable `rg`, by smith's rule (`smith/docs/design/protocol/agent.md`, section 2), and `/usr/bin/rg` is no executable file, the box fetches the pinned build. Where one is found, nothing is fetched and nothing below applies.
- **The box alone:** a worker alone, a deployment's `temper-agent`, fetches nothing. Its machine gives `rg`, as `../../release.md`, section 4 asks, and section 6 below says what a run there meets without one.
- **Every start decides again.** A build already in the cache is hashed, never fetched again, as Forgejo's is.

### 4.2 In the background, unseen

- **Nothing waits for it.** The box's steps, its engine, its worker and the welcome journey start as they do today, while the fetch runs beside them (`../../protocol/setup/box.md`, section 1). Its failure stops nothing.
- **Nothing shows it:** no line of it reaches the web or the TUI, and no step's status names it. The box's log says `Fetching ripgrep 16.0.0` at its start and `Fetched ripgrep 16.0.0` at its end, or the failure, naming the URL and the cause.
- **A failure is tried again** while the box runs, after 1 minute, then 5, then 30, then at the next start. Meanwhile runs that need `rg` are refused as section 6 says, and the hold's words say how to give it.

### 4.3 How

- **The machine and the host are Forgejo's** (`../../protocol/setup/owned.md`, section 6): one request and one answer, `200` and no redirect; the body streamed to `<file>.zst.part`; unpacked by the one decoder into `<file>.part`, one frame and nothing after it; the digest checked against the pin; `0o755`, synced and renamed into place; staging files an interrupted fetch left written again from their start; a file already there with another digest refused, naming its path, and never overwritten.
- **Into** `<cache>/ripgrep/VERSION/rg`.
- **Its bound is the pin's size,** as Claude Code's is, not `setup.fetch_bytes`: the size is known.
- **fabrig.ai alone:** no mirror and no other site. A machine that can't reach fabrig.ai installs ripgrep itself, which the hold's words say (section 6).
- **One fetch at a time** per cache, under a lock beside the file, as Claude Code's launcher takes one, so two boxes sharing a cache fetch once.

## 5. Handed to the agents

- **By `PATH`:** where the box fetches (4.1), it appends `<cache>/ripgrep/VERSION` to the agents' `PATH`, at its start, before the file is there. That is the one addition to the agents' environment's rule (`../../protocol/configuration/figures.md`, section 6), in the box alone.
- **Found at each run's start:** each run is its own agent process (jig's `jig/docs/design/domain/hosts/README.md`, 5.1), and smith finds `rg` at the process's start, so every run started once the file is in place finds it, with no restart of the box or its worker.
- **The agents' commands find it too,** on the same `PATH`: a model's `rg` in `shell` runs the same build.
- **Appended, never first,** so it shadows nothing a machine gives.

## 6. A run that needs `rg` and finds none

- **smith refuses the start:** at an agent process's start, where its run is offered smith's own `list` or `search`, the inspect family (smith's `smith/docs/design/domain/tools.md`, section 3), and neither the commands' `PATH` nor `/usr/bin/rg` holds an executable `rg`, the start is refused before any turn, its words within jig's 128-byte reason:

  ```
  ripgrep (rg) not found on the agents' PATH or at /usr/bin/rg; list and search need it
  ```

  `/usr/bin/rg` is the fallback only where it is an executable file, no longer whatever is there. A run offered neither, a chat or a triager with no workspace, is not refused: it never runs `rg`.
- **jig spends the try and holds the task:** the refusal is an assignment its host found invalid, a try of the permanent class, 3 tries from 1 second up to 30 (`jig/docs/design/domain/tasks/lifecycle-holds.md`, section 1; `jig/docs/design/domain/hosts/charters.md`, section 4). Past them the task is held, the hold's words the refusal's, kept as a classified activation failure's reason is. The person sees them where they see any held task's cause, in the web, the TUI and `temper ctl` alike: nothing new is drawn.
- **A box whose fetch hasn't ended:** a run started in the first seconds may spend its tries first. Its task is then held with these words, and released as any held task is once the fetch has ended.
- **A worker alone without `rg`** meets the same refusal at its first such run, where today each listing and search failed mid-run.
- **What stays:** a file that goes after the start still fails that listing or search as a spawn that fails; `smith check` still refuses a missing `rg` as `tools.rg` (smith's `smith/docs/design/shell/commands.md`, section 4).

## 7. What it changes elsewhere

- `../../release.md`: section 1 and section 4, `rg` no longer asked of a box's machine, and no start check for it, the run's refusal in its place; a worker alone still needs it; section 5, ripgrep's files beside Forgejo's on fabrig.ai.
- `../../protocol/setup/owned.md`, section 6: ripgrep's fetch beside Forgejo's and Claude Code's, where it differs from them.
- `../../protocol/setup/box.md`, section 1: the fetch at the box's start, which nothing waits for.
- `../../protocol/configuration/figures.md`, section 6: the cache's directory appended to the agents' `PATH` in a box that fetches.
- `../../protocol/setup/crate-layout.md`, section 1: ripgrep's pin in `temper-fetch`.
- smith's `smith/docs/design/protocol/agent.md`, section 2: the fallback only where it is a file, and the refused start.
- jig's `jig/docs/design/domain/hosts/charters.md`, section 4: a refused start's words kept as the hold's, where they aren't already.

## 8. Open questions

- None the user holds.

## 9. Later

- **A mirror** for ripgrep, as an owned forge's entry names one for Forgejo's, where a box can't reach fabrig.ai.
- **New ripgrep versions,** as temper's releases move the pin.
