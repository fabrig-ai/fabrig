# Design documents

Read this if you write or review a tree's `docs/design/`. Design here is kept as maps, plus a few exact contracts; the code and its tests decide everything else.

## What lands

- **Maps:** a tree's `docs/design/README.md`, and an area's `README.md` below it.
- **Contracts:** the few documents whose exact words something outside the code reads.
- **`unbuilt.md`:** beside a map, the work that was asked for and isn't built yet.

Nothing else lands. A plan, a spec or a draft lives with the work that needs it, in a goal's notes or a chat's documents, and is never committed. Write no design document ahead of its code.

## Maps

- **A map says what an area is for and the ideas that outlast its code.** Keep each part short, in this order:
  - **Purpose:** what the area is for and whom it serves.
  - **Ideas:** its core concepts, each named once, with its rules.
  - **Invariants:** what always holds, lifecycles included.
  - **Edges:** what it reads of other areas, and what they read of it.
  - **Decisions:** the choices that shape it and the options turned down, one line each with why.
  - **In the code:** entry crates and key types, by names that rarely change.
  - **Contracts:** the area's contract documents and schema files.
  - **Open questions:** one line each, removed once settled.

  A tree's map has the same parts for the tree, with one line per area.
- **Leave out what the code already holds:** fields, functions, files, steps, layouts and lists. Leave out history and status too, and don't restate another document.
- **Size:** an area's map stays under 8 KB and a tree's under 16 KB. A map that won't fit is an area to split.
- **Keep it true:** a change that alters an area's purpose, ideas, invariants, edges or decisions fixes its map in the same change. A map may leave out detail, but what it says is never false.
- **Links** go to maps, contracts and files that last, never to a section number.

## Contracts

- **A document is a contract when something outside the code reads its exact words:** another process or version (wire and stored formats), a person or project writing against a published surface (`.temper/` files, hooks, the command line, configuration, the client and HTTP interfaces), trust and security, and the code's rules in `skein/docs/foundation/`.
- **Its first line says so,** and what depends on it, for example: `Contract: the stored form of a goal's records; old stores read it.`
- **It stays exact** and changes in the same change as the code. Where a schema file holds a format, the contract points at it and adds only what the schema can't say: meaning, versions, upgrades and why.
- **Size:** under 64 KB. A new concept goes in a document of its own.

## `unbuilt.md`

- **One line per item:** what was asked for and isn't built, in words that stand alone. A decision still waiting on the person starts with `Question:`.
- **The work that builds an item deletes its line,** and the file goes once it's empty. Nothing else changes it.
