# Two trees, walked

Provisional, 2026-12-01, from `../../draft/archive/owner-sign-off.md`, section 3
(`../../draft/archive/owner-sign-off.execution.md`, O1). How the forge reads
which paths differ between two commits from their trees, with the forge
kit's `Tree` reads, on Forgejo and GitHub alike: what the check of
`.temper/` (`temper-dir.md`, 4 and 5) and a rule by path
(`change/gates.md`, 2, *What a change touches*) read in place of a
comparison's paths, which the forge lists only up to a bound.

## 1. In one page

- **Which trees** (2): each question keeps the endpoints it has: a
  change's own edits from its merge base to its head, and at a merge the
  base's pinned tip against the tree that lands.
- **The walk** (3): both root trees read, entry by entry; an entry the
  same on both sides is skipped whole, so a landing of thousands of
  files that leaves `.temper/` alone reads two root pages for it.
  `.temper/` first, then only the folders a rule's path set can match.
- **Bounded, failing closed** (4): `forge.tree_reads` pages and
  `forge.tree_bytes` bytes a walk; past them, or unresolved, the answer
  is *unknown*, and every guard an unknown answer keeps stands.
- **Kept and joined** (5): one walk a pair of trees and patterns, in the
  forge's working set; nothing is stored.

## 2. Which trees

- **A change's own edits,** for its readiness at a step and for a turn's
  member's attribution: from its merge base with the landing branch to
  its head, so the landing branch's own edits since the branch point
  select no rule, and a head behind its base reads as after its update.
  The merge base, in this order:
  - the base's tip, where the head contains it: the step's comparison
    says `behind` 0 (`skein/docs/design/forge/vocabulary.md`, 1.3), or the change
    is up to date;
  - the merge base the head's delivery read, where the change keeps one
    at that head (`change/direct.md`, 7);
  - the comparison's `base`, where the forge's comparison names it
    (GitHub's);
  - the pull request's `merge_base` at that head, where the forge's pull
    request names it (Forgejo's; `skein/docs/design/forge/vocabulary.md`, 1.6), from the pull
    request read the same step made, its head the one walked;
  - else the base's tip: a walk from it may count the landing branch's
    own edits since the branch point as the change's, so it may cover
    more, never fewer, than the change's edits, but for a path the
    change and the base edited alike. On GitHub a comparison past its
    300 files is `TooLarge` (`skein/docs/design/forge/github-operations.md`, 1.1) and names none,
    so a large change behind its base walks from the tip there.
- **At a merge:** the pinned base tip against the tree that will land
  (`temper-dir.md`, 4, *The tree that will land*): under the queue the
  change's head once it contains that tip, under the turn the round's
  candidate, or a green prefix where the blame probes one. Each member's
  own walk is kept with its evidence for blame and for its sign-off.
- **A base that moves** after the walk and before the merge voids it:
  the merge is admitted only against the base tip the walk read, as a
  merge is pinned to its checked base today; a moved base is walked
  again.

## 3. The walk

- **Reads:** `Tree { object, page }` (`skein/docs/design/forge/vocabulary.md`, 1.2),
  each side's root by its commit, a folder by the id its parent's entry
  names, page by page from 1 until a page says no more follows
  (`skein/docs/design/forge/forgejo-operations.md`, 1; `skein/docs/design/forge/github-operations.md`, 1.5). One read of
  a walk is in flight at a time.
- **Compared by entry:** name, kind, mode and object id. Two entries
  that agree on all four are the same, and a folder that agrees is not
  read. A file that differs, or is on one side alone, is a changed path.
  A rename is a removal and an addition, so both paths change. An added
  or removed folder is walked on the side that holds it, each path in it
  changed. A file on one side and a folder on the other are both
  changed: the file's path, and the folder walked on its side. A
  symbolic link and a submodule are leaves, compared by mode and id.
- **Paths are bytes,** relative to the repository's root, joined with
  `/`, matched case-sensitively, with no case folding or Unicode
  normalization, as git keeps them.
- **`.temper/` first:** the roots' `.temper` entries are compared before
  any other, and where they differ `.temper/` is walked whole, before
  any folder a rule needs.
- **Then only where a rule can match:** a folder is walked only where a
  path below it could match some pattern of the path sets its readers
  match (`change/gates.md`, 2: each reading change's way rules), `*`
  matching one segment and `**` zero or more;
  a pattern starting with `**` enters every folder. With no such
  pattern, only `.temper/` is walked.
- **What it gives:** the changed paths it found, and two answers of its
  completeness: whether `.temper/` was read whole, and whether every
  folder the patterns could match was. From them the readers make what
  they made from a comparison's paths: `.temper/`'s category
  (`temper-dir.md`, 4: the method, `ci.toml`, `.temper/` alone,
  nothing, or unknown where `.temper/` wasn't read whole), and
  `Touched` (`change/gates.md`, 2), `whole` where every folder the
  patterns could match was read.

## 4. Bounded, and failing closed

- **The budget:** a walk reads at most `forge.tree_reads` pages, root
  pages included, and `forge.tree_bytes` bytes of answers, as the forge
  client measures an answer (`skein/docs/design/forge/vocabulary.md`, 1.7)
  (`../../protocol/configuration/limits.md`, 2). `.temper/` is read
  first, so no rule's folders spend its share.
- **Past the budget,** a part not read whole is *unknown*, as a
  comparison that isn't whole is: every rule it could touch stays in
  force (`Touched::UNKNOWN`'s sets), `.temper/`'s category is unknown,
  covered where either tip holds what `temper-dir.md`, 4 and 5 name,
  and `ci.toml`'s owner check stands, the owners' sign-off off or on.
- **A read that fails,** or answers another call, ends the walk failed,
  not unknown: the step that needed it waits, the check still to pass,
  and the next step walks again, as a failed probe waits today
  (`temper-dir.md`, 4). A forge's backoff is its client's
  (`skein/docs/design/forge/vocabulary.md`, 1.4). A walk never decides on a read that failed.
- **`TooLarge`** for a tree (GitHub's own cut, or a page past what the
  client holds) ends that part *unknown*, as past the budget.

## 5. Kept and joined

- **One walk a pair:** a walk is keyed by its two commits and the
  patterns it walks for. A step or a landing that needs a pair whose
  walk is in flight joins it; one whose patterns another walk of the
  same pair covers reads that walk's answer. A walk with fewer patterns
  is walked again for a reader that needs more.
- **Kept** in the forge's working set, as the comparison's answer and
  `Touched` are (`change/gates.md`, 2, *At that exact head*): a change's
  readiness walk by its head and base, dropped as its review facts are;
  a landing's by its candidate and base, dropped as its round ends. What
  is kept is at most the walk's bytes. Nothing is stored: after a
  restart a pair is walked again.

## 6. Upgrades

- **Nothing stored, nothing sent:** the walk is the forge's memory, and
  `forge.tree_reads` and `forge.tree_bytes` are new limits with their
  stock figures, which no deployment overrides yet. No store layout and
  no wire moves.
- **dev.fabrig.ai:** a landing of more files than the forge lists that
  leaves `.temper/` alone reads two root pages for `.temper/`, and
  isn't covered by it.

## 7. Testing

The forge domain's focused tests over scripted tree answers, and fuzzy
where it says; the stories crossing the root in temper's world over the
fake forge's trees.

- **The walk alone:** two trees differing in a file, a folder added, a
  folder removed, a rename, a file turned folder, a mode change, a
  symlink and a submodule, each giving its changed paths; equal folders
  read never; a folder of three pages read to its end on Forgejo's
  short-page rule and GitHub's sliced pages; `.temper/` read before any
  other folder; a pattern `docs/*.md` walking `docs/` and no other
  folder, `**/x` entering every differing folder; the budget's pages and
  bytes each one short and exact, past them unknown with `.temper/`
  still whole where it was read first; a failed read failing the walk.
- **The readers:** a change of 547 files outside `.temper/` with
  `.temper/` at both tips not covered and asking no owner; the same
  change editing `.temper/ci.toml` covered as `ci.toml`; a head behind
  its base walked from the comparison's `base`, then from the pull
  request's `merge_base`, the base's edits selecting no rule; a turn's
  candidate walked against the round's base, each member's own walk
  attributing its `.temper/` edits; a moved base walked again.
- **Fuzzy:** two random trees within the bounds, the walk's changed
  paths equal to a flat comparison of every path of both, and with
  patterns equal to that comparison's paths a pattern matches; any
  budget giving that answer or unknown, never another.

## 8. Later

- **Past the bound,** a worker's `git diff` restricted to the patterns,
  where a project's rules need an exact answer for a landing larger than
  the walk's bounds (`../../draft/archive/owner-sign-off.md`, section 8).
