# Agent guidance for fabrig

Provisional, 2026-10-30. What every agent working here must know, whatever its role. An agent that starts work on a tree also reads that tree's `AGENTS.md`, and no other tree's.

Two files beside this one hold what some work needs; whoever does that work reads its file first:

- **Code and tests:** writing, reviewing or planning code or tests follows `CODING.md`.
- **Design:** writing or reviewing a map, a contract or an `unbuilt.md` in a tree's `docs/design/` follows `DESIGN.md`.

## 1. In one page

- **One repository, five trees, one Cargo workspace:** `skein/` (the io and protocol kit, and the code's rules), `smith/` (the agent kit), `jig/` (the kit for agentic applications), `temper/` (the application), `hearth/` (immutable machines, built on skein alone). One `Cargo.lock`, path dependencies.
- **A tree's layout:** step crates in `crates/*`, their worlds in `tests/*`, shared test harnesses in `testing/*` (`skein/docs/design/testing/layout.md, 1`).
- **Dependencies point one way:** skein names none of smith, jig, temper or hearth; smith names neither jig nor temper; jig never names temper; hearth names skein alone, and nothing names hearth. A missing generic mechanism goes into skein before its smith, jig or hearth consumer. A gate step checks it.
- **fabrig names no tool, machine, session or repository of whoever runs its development;** `tests/boundary/tests/repository/outward.rs` checks it.
- **The code's rules are skein's:** `skein/docs/foundation/programming-model.md` and `testing-strategy.md`, section 1 first, a later section when the work touches it; `notes.md` beside them holds the reasons. Depart only with a reason written in the design or the commit.
- **Design maps, code decides:** each tree's `docs/design/` holds maps: what each area is for, its ideas, invariants and edges, the decisions behind it, where it starts in the code, and its open questions. Read the tree's map and the map of each area you work in. A few documents are contracts and say so in their first line (wire and stored formats, published surfaces, trust and security, skein's foundation): they stay exact. Otherwise the code and its tests are the contract; code doesn't cite design documents by path or section, and new work writes no draft or status file (`DESIGN.md`).
- **On a doubt, stop and ask**; never improvise across a boundary.

## 2. Security

- Never read a key, token, `auth.json`, `.credentials.json`, a credential record or a box's secrets; check such a file by `stat` and sha256 at most.
- A token reaches a request through a 0600 file (a curl config, a header file), never argv; keys sit 0600 in a 0700 directory, never in a worktree or a log.
- No probes against real services or repositories; never read another process's environment (`/proc/*/environ`, `ps e`).

## 3. Git

- Commits are small and say why; merges keep them as they are.
- Throwaway code lives untracked in your worktree and is gone before you push; a tool the work lacks is a question, never a script beside it.
- **A journey's pages have one writer.** Under `temper/docs/design/client/web/journeys/` and `temper/docs/design/client/tui/journeys/`, each page and the files printed beside them are written on main by the journeys' writer alone after each landing (`temper/docs/design/client/journey-writer.md`). A change commits none: it edits a journey's `README.md`, `walk` or `scripts.json` as it edits a test, compares pages by a print into scratch (`cargo run -p temper-client-walk -- print --out DIR`), then restores them; a look request may add a walk, landed as sources. The pre-push check (`CODING.md`, 4) refuses one changed with any other file.
