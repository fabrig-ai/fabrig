# Design documents

What whoever writes or reviews design must know, beside `AGENTS.md`:
how each tree's drafts, design documents, status files and execution
files are written and kept. Whoever writes or reviews design reads
this file; everyone else needs only `AGENTS.md`, section 1: the
design is the contract, cited by path from the repository root and
section.

## 1. Three layers

Each tree's `docs/design/` holds three layers, and each one's status says where the next one lags:

- **Drafts** (`docs/design/draft/`) hold the vision: what the tree is to become. They are the input the design is written from and win over it, unless a draft's status says otherwise. Drafts agree with one another.
- **Design documents** are the contract the code follows. They agree with one another, and with the drafts except where a draft's status records a gap. Every design document closes with a "Later" or "Open questions" section for what it defers or leaves undecided, kept current with its status as the design and the code change.
- **The code** is what is built.

Work that writes code keeps a lasting design, lean as `temper/docs/design/draft/design-economy.md` says: what it keeps and leaves to the code, and where the shapes only its own changes share are written, its section 4; a concept and the note's count, its 5; detail on demand and where each correction goes, its 6. The concept count includes test kits' public types, and the work's notes list each second type kept for a concept, with why. Work that builds design or code never edits a draft's text: where the design departs from a draft, the draft's status says so (section 2).

A design keeps skein's rules for code (`skein/docs/foundation/programming-model.md`, 4.6, 10.2 and 10.3): a contract names no generic item, function pointer or closure for step code; types that share a shape stay concrete, one record where they mean the same thing, in the lowest vocabulary all their users may name, and a record each where they don't; only a mechanism no area owns, a container or an algorithm over one, goes into skein's lib; a layer keeps a type of its own for a concept only where it adds a meaning, a check or a projection, otherwise naming the owner's values, from the owner's vocabulary where a machine names them, and a format's version lives in the code that writes it. Upgrades are supported as far as dev.fabrig.ai needs them (`skein/docs/design/data/codec/README.md`): each build reads the store and talks to the workers of the build dev.fabrig.ai runs, and keeps no code for an older layout; a change no bridge carries is breaking, every part restarting together at the next redeploy, and taking one is the user's.

## 2. Status files

Beside every draft and every design document is its status file, `<name>.status.md`. It is dated and records only the gaps as they stand now, by section of its document, never history: what is built or landed leaves it, and git keeps the record. A document with no gap has a status that says so.

- A design document's status: **Not yet** (designed, not built) and **Departs** (built otherwise, with the reason). Work with no draft also records there, as **Design departs**, where its design departs from what was asked or from a mockup. What the document itself defers (its "Later" or "Open questions") is no gap, and the design text carries no build state.
- **A departure is its requester's to decide** only where it drops or changes a requested or drafted feature, item, user-visible behaviour or guarantee. Where only the letter fails and the intent holds (a missing name or mechanism, draft lines that conflict), the work takes it, with a **Design departs** entry.
- A draft's status: **Design lags** (the design document and section that still say otherwise or say nothing, and what), **Design departs** (what the design does instead, why, and who decided) and **Open** (decisions awaiting the user).
- **In flight:** work that lands as several changes into a branch of its own writes its status up front. A **Not yet** entry for a section one of its changes will build ends with a tag naming that change, `[in flight: change N]`, N the number that names the change where the work is tracked (a task, an issue, a pull request). Once every change has ended, before the branch lands, the tags are settled in every status file, wherever it is, by the close command (`tools/close/`; `temper/docs/design/protocol/tooling.md`, 4.2) or by hand the same way: settling deletes each entry whose change landed into the branch, and drops the tag from each whose change ended without landing, so that the gap stays recorded. A status file left with nothing after its opening gets "No gap.", and one already saying "No gap." keeps it. Such work writes no other entry for a section its changes build, and its draft's status and its execution file's state as they will stand once the branch lands. The citation checker reads a tagged entry as any other.

```
# <name>: status

<date>. Where <the tree's code | the design> lags or departs from [<name>.md](<name>.md).

- **Not yet:** 3.2: ... 5: ...
- **Departs:** 4.1: ..., because ...
```

## 3. Execution files

A draft being carried out may have an execution file beside it, `<name>.execution.md`: the milestones that carry it into the design and the code, each with the draft's part it executes, what it needs, the steps its walk covers and its state, kept current. It designs nothing: each milestone writes its own design from the draft as it runs. It goes when its draft does.

## 4. Keeping them

- A retired or superseded draft is deleted, not marked. A draft whose vision the design now carries in full is deleted or moved to `draft/archive/`: its status has no **Design lags** and no **Open** entry, and its execution file, if it has one, no milestone left to run. A draft with **Design departs** entries is archived, and they go with it, since they say why the design reads otherwise.
- Documents and sections move with `tools/citations/move.py`, from a map of where each goes: it moves the text and rewrites every citation to match, so sections are renumbered freely through it (`tools/citations/README.md`). Whoever moves one repairs what the tool lists under **By hand**. A merge conflict where a split moved a design document resolves by the split's map in `tools/citations/maps/`: the edit goes where its section went, keeping the line naming where it went (section 5). A section removed outright leaves its number unused, and whoever removes it fixes every citation to it.
- Citations are checked by code, not by hand: a branch with a broken path, section or status-label citation does not land (`tools/citations/`). Before pushing, run `python3 -I -B tools/citations/citations.py --base origin/main` from the repository root, which lists each broken one by file and line, and spend no review on hunting them.
- **A draft is reviewed before it is shown,** unless whoever asked for it said not to: by a second reader, another agent on another model where one is available, briefed on its own with the draft's path, this file and the sections the draft cites, and asked what is wrong, missing or at odds with the design or the code, and what its builders couldn't build from it. The draft's writer takes what holds into it, then tells whoever asked what the review found, what it changed and what it didn't, and why. With no second reader at hand, the writer says so and asks whether to go on without a review.
- A draft's reasons go beside it, as `<draft>.notes.md` (`test-budgets.notes.md`, for one), and go with it. Reviews, reports and debt inventories go in the tree's `docs/development/`, never in `docs/design/`.
- Each tree's `docs/design/STATUS.md` is the fixed page `tools/citations/status.py --page TREE` prints: where the status files are and how to roll them up. Nothing else is written there: a gap goes in its document's status file (`tools/citations/README.md`). At a merge the fixed page stands and any other page text is dropped, since the branch's own status files hold its gaps.

## 5. Their shape

A tree's `docs/design/` is read by its directory and file names before any document is opened, so it keeps the shape of the system, not the order it was written in:

- **The tree mirrors the system.** Its layers are directories (`domain/`, `protocol/`, `client/`, `shell/`). Inside one, a part with several documents is a directory named for that part, whose `README.md` is its one page and lists its documents. The design root's `README.md` gives the tree in one page, the reading order, and a line for each file below it.
- **One concept per document, named for it:** a slot's trial is a `trial` document in a `slots/` directory, not a section of a document about slots. The same name in two layers is one subject seen from each, never two subjects.
- **Small enough to read whole.** A document stays under 64 KB, and most are 10 to 40. One past 48 KB is due a split: the change that takes it past 48 KB splits it then, and one already past it, or at the limit, splits the same way. It splits along its concepts with `tools/citations/move.py`, each piece under 40 KB, or the new text goes in a document of its own where it is a new concept. A concept that can't be brought under 40 KB stays under 48 KB; one that can't be brought under 48 KB stays whole, and its change says why. A split is a design edit: one who may not edit design asks one who may.
- **Its text is in numbered sections.** A document opens with a paragraph or a short list saying what it is; everything else is in its numbered sections, the units that are cited and moved. An opening past 8 KB is due to be numbered, as a document past 48 KB is due a split: its text goes into sections under headings of its own, unchanged, and a `renumber` entry of `tools/citations/move.py` numbers them with the sections after them, so that every citation follows.
- **A split only moves text.** No text is cut just to pass the limit. Text that is wrong, out of date or not the design's to say is removed for that reason, in a change of its own, so that each change is reviewed as what it is. The document left behind keeps its section numbers, with one line where each moved section was naming where it went, until the next split removes those lines, with their headings, and points what still cites them at where the text went. Meanwhile the citation checker refuses a citation to a section that holds only such a line, saying where the text went, so none is written (`tools/citations/README.md`).
- **The limit and the mark:** in the trees `tools/citations/sized.txt` lists, the citation checker refuses a Markdown file under `docs/design/` that crosses the limit, or one already over it that grows. Where the check has a base (`--base`, or `--mark-base` beside `--all`), as before pushing, it also refuses one that crosses the 48 KB mark: at or under it at the base, over it at the head. A document already over the mark at the base, a draft (anything under `draft/`), and a status, notes or execution file are held to the limit alone, and so is a check run with no base, the landing's gate among them (`tools/citations/README.md`). A tree joins that list once its layout keeps every file under the limit.
- **New text goes where it belongs.** Whoever adds it first finds the document and section it belongs in, and moves or renumbers what it must (section 4), rather than appending, and never as one more item of the opening. Nothing follows a document's "Later" or "Open questions" but more of them. A change that would leave a document over the limit, one concept spread across documents, or a directory whose names no longer say what it holds restructures in the same change, with a map.
- **Testing:** a tree's testing design is at its design root, as `hearth/docs/design/testing/README.md` or `testing/`, since it crosses the layers. A part whose tests are its own alone, such as a client's, keeps them in its directory.
