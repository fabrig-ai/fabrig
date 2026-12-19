# A work's documents

## Purpose

What a piece of work writes for itself or hands on and the project
doesn't keep: a goal's plan and the shapes its changes share, a chat's
drafts and notes. They live in a git ref of the work's own under
`refs/temper/`, on no branch, in no history and in no pull request. They
serve a goal's design writers and its changes, a chat and the work its
offers start, and the person reading any of them.

## Ideas

- **Whose:** a goal, written by its design writers' runs and read by its
  changes; and a chat holding a copy, written by its runs, holding its
  drafts where the project's guide names no place for them. No other
  work holds any.
- **The ref:** `refs/temper/<prefix><root>/d<task>` on the project's
  home, made by the first save at no base. A work that never writes one
  has none. Not listed as a branch, but readable by whoever can read
  the repository.
- **A source:** a work started from a chat's offer that takes
  `documents` starts at the offer's documents commit, read from the
  chat's ref until its own first save makes its ref.
- **A directory of the run's workspace,** beside its repositories and
  in none, named in the brief (`documents`, or `documents-2` and on where
  a repository takes the name): regular Markdown files at its top
  level, at most 32, each at most 65,536 bytes, 262,144 in all, the
  same bounds and scan as a goal's `.goal/`. smith is given it as a plain
  directory; the brief's line, the engine's words, says what it is.
- **Saved by the host alone,** as each delivery is made and as each run
  ends: a commit of the directory onto the ref's head, pushed by the
  worker under a lease at the head temper keeps. A save whose files are
  the head's makes nothing. The worker tells the engine how each
  documents push ended, since a ref outside `refs/heads/` fires no push
  event; a forge read of the ref's tip settles a push only the forge
  can show.
- **Save failures:** refused (a file past the bounds: a delivery is
  refused whole, naming it), stale (the ref moved outside temper; each
  later save stale until a person puts it back) or failed (retried as
  any push). Each keeps the last saved commit and reaches the work; a
  run's-end failure after one that didn't fail starts the holding
  `unsaved documents`.
- **Read by a goal's changes,** read-only, at the goal's head as each of
  their runs is assigned; a new head reaches each live agent task that
  ran on the goal's changes as news, with the files changed and the
  diff. A change handed documents by an offer reads that commit, which
  never moves.
- **An offer keeps their commit,** beside its commit of the copy, bound
  by its receipt, pinned by the work's ref itself.
- **Kept:** the ref stays once the work ends; its last version is read
  into the work's kept documents as its release begins.
- **Read through `temper ctl`:** `documents show`, `documents versions`
  and `documents change`, from the forge pinned to commits, uncached;
  `task show` adds the documents' line.

## Invariants

- The host is the ref's one writer, for the work's own live attempt, at
  the head the work's record keeps; the engine refuses any other push,
  and temper deletes no documents ref.
- The ref only moves forward, each save a child of the last, so every
  commit an offer kept stays reachable.
- A delivery's documents push settles before its other pushes, so a
  change cut after it and an offer kept from it find that commit as the
  record's head; no other push of an attempt is admitted while its
  documents push is admitted and untold.
- A change's runs read documents and never save them.
- A run that ends with a landed change, or whose agent never started,
  is not saved as it ends: jig's hosted run asks no save then.

## Edges

- **The worker** ([../worker/README.md](../worker/README.md)) prepares
  the directory at the assigned commit, saves and pushes it, and tells
  the engine.
- **The forge** ([../forge/README.md](../forge/README.md)) keeps the
  documents' record and the kept documents, admits the push, names the
  ref and makes the correction news; a goal's brief names its plan as
  its documents.
- **The copies** ([../copies/README.md](../copies/README.md)): a chat's
  documents are saved with its copy; its offers keep their commit; its
  goals file is read from them.
- **jig:** the holding `unsaved documents`, the news subscription.
  **smith:** the plain directory and a delivery of documents alone.
- **skein:** the line diff the save and `documents change` share; the
  forge's `Ref` read.

## Decisions

- A ref of the work's own rather than a branch or `.goal/`: no history,
  no pull request, no catch-up breaking on a plan taken out.
- Saved at each delivery too, not only at a run's end: a change cut
  after a delivery and an offer kept from it find what it saved.
- A goal's change reads the goal's head at each run's assignment, not
  once at its start, so repairs read corrections.
- The ref is kept once its work ends: Forgejo's API deletes no ref
  outside `refs/heads/`, and the versions stay readable.
- An offer's documents commit is pinned by the work's own ref, not a
  ref per offer.
- The worker tells the engine each documents push's end rather than a
  forge read after each: one exchange where a read costs a request.
- A goal of the build before whose hold says `goal` keeps its plan in
  `.goal/` until it closes: a commit on its branch taking the plan out
  breaks its catch-ups and repairs.
- A push event naming a ref outside `refs/heads/` and `refs/tags/` is
  dropped, logged once.

## In the code

- `temper-worker-domain-checkout`, `documents` and `goal_plan`: the
  directory, its bounds and its save.
- `temper-engine-domain-forge-vocabulary`: `Documents`, `KeptDocuments`,
  `DocumentsBrief`, `HandedDocuments`, `PendingDocumentsChange`, and
  `routing`'s documents ref.
- `temper-engine-domain-forge`: `domain::writes::documents`,
  `goal_plan`, `dot_goal`, `brief_document`.
- `temper-engine-domain`'s route `documents_read`; the client's
  `temper-client-tools`, `documents`.

## Contracts

None of its own: the ref, the records and the reads are the code's and
the wire schemas'.

## Open questions

- Unbuilt work: [unbuilt.md](unbuilt.md).
