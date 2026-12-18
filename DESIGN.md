# Design documents

What whoever writes or reviews design must know, beside `AGENTS.md`. Design here is kept as maps, plus a few exact contracts. The code and its tests decide everything else; code doesn't cite design documents by path or section.

## 1. Four kinds of writing

- **Maps:** each tree's `docs/design/README.md`, and each area's `README.md` below it. A map says what the area is for and the ideas that survive its implementation. It is read first, and it is cheap to read (section 2).
- **Contracts:** the few documents whose exact words something outside the code reads (section 3).
- **Work in flight:** a plan, a spec, the shapes a goal's changes share. It lives where its work runs (a goal's report note and specs, a chat's documents) and never lands. New work writes no draft, status file or execution file, and no design document ahead of its code.
- **Unbuilt items, for a while:** an area's `unbuilt.md`, beside its map (section 4).

## 2. Maps

- **What a map holds,** in this order, each part short:
  - **Purpose:** what the area is for and whom it serves.
  - **Ideas:** its core concepts, each named once, with what it's for and its rules.
  - **Invariants:** what always holds, with lifecycles stated as rules.
  - **Edges:** what it reads of other areas and what they read of it.
  - **Decisions:** the choices that shape it and the options turned down, one line each with why.
  - **In the code:** entry crates and key types, by names that rarely change.
  - **Contracts:** the area's contract documents and schema files.
  - **Open questions:** one line each, removed once settled; a line pointing at `unbuilt.md` while it exists.

  A tree's map holds the same parts for the tree, with one line for each area.
- **What a map leaves out:** fields, functions, files, steps, layouts, numbering, lists the code holds, restatements of another document, history, status and section numbers that others cite.
- **Budget:** an area's map stays under 8 KB, a tree's under 16 KB. The size check holds both and skips contracts. A map that won't fit is an area to split.
- **It changes when an idea changes:** a change that alters an area's purpose, ideas, invariants, edges or decisions corrects its map in the same change. A change that only moves code leaves the map alone. A map may be silent on detail, but it is never false on what it says.
- **Links:** a map links to maps, contracts and files that last, never to a section number.
- skein's rules for code (`skein/docs/foundation/programming-model.md`) stand for the shapes a map describes.

## 3. Contracts

- **What qualifies:** a document is a contract when something outside the code reads its exact words:
  - another process, or another version of the same code: wire and stored formats, with their versions and upgrades;
  - a person or another project writing against a published surface: `.temper/` file formats, hooks, the command line and its reference pages, configuration, the client and HTTP interfaces;
  - trust and security: who may do what, how secrets are handled, sandboxing;
  - the code's rules: `skein/docs/foundation/`.
- **Its first line says so,** and what depends on it: `Contract: the stored form of a goal's records; old stores read it.` The foundation's documents are contracts as they stand.
- **It stays exact,** and it changes in the same change as the code. Where a schema file holds a format, the contract points at it and keeps what the schema can't say: meaning, versions, upgrades and why.
- **Shape:** under 64 KB; a new concept goes in a document of its own rather than cutting text to fit.

## 4. `unbuilt.md`

The trees' old drafts and status files held work that was asked for and not built. Converting an area lists that work in `unbuilt.md`, beside the area's map, until the user schedules it or drops it.

- **One line per item:** what was asked and isn't built, in words that stand alone, naming the draft or document it came from by name, not by link. A decision that awaited the user is a line starting `Question:`.
- **Work that builds an item deletes its line.** The file goes once it is empty.
- **It is no status file:** nothing settles it, and no check reads it beyond its links.

## 5. While the trees are converted

The trees' `docs/design/` are converted to maps one tree at a time. Until its tree is converted, an area's old documents, drafts and status files are background:

- read its `README.md`'s first section and trust the code over the rest;
- add to no draft or status file, and fix an old document only where your work makes it misleading.

A draft the user writes in a chat's documents is a request: work that departs from it says so in its report, and asks where it drops or changes what a person sees, reads or can do.
