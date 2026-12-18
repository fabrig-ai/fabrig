# Design documents

What whoever writes or reviews design must know, beside `AGENTS.md`.

## 1. Maps

Each tree's `docs/design/` is a map of the system at a high level: what each area is for, its main types and files,
its invariants, and its open questions. The code and its tests are the contract. Code doesn't cite design documents
by path or section.

- **New work writes no draft, status file or execution file,** and no design document ahead of its code. Its plan
  lives where its work runs: a goal's report note, a chat's documents.
- **A map changes when code makes it false:** the work's last piece corrects it in a few lines, saying what the area
  is now. No history: git keeps it.
- **The drafts, status and execution files already there** stay until their area is next worked on. That work may
  trim or delete them, and say so in its report.
- **A draft the user writes** is a request: work that departs from it says so in its report, and asks where it drops
  or changes what a person sees, reads or can do.

## 2. Shape

- A map reads in a few minutes: sections by area, plain words, the names a reader searches for. A document stays
  under 64 KB; a new concept goes in a document of its own rather than cutting text to fit.
- Open questions at the end, one line each, removed once settled.
- skein's rules for code (`skein/docs/foundation/programming-model.md`) stand for the shapes a map describes.
