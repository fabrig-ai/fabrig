# An owner's sign-off, exact and from Needs you

Draft, 2026-12-01, from a session with the user that night, after one door's landing waited on an owner's approval that nothing showed. The user: "can't we have it filter for what it's looking for?", and "can we have the filtering work both in GH and Forgejo? also, can we have this kind of approvals surfaced as temper Needs you instead (or also) of PR approvals?" How temper decides whether a landing touches what its owners guard, and how an owner gives the sign-off it then waits for.

## 1. In one page

- **Exact, not capped** (section 3): whether a landing touches `.temper/`, or a path a project's rule names, is read from the two trees, the base's tip and the tree that will land, with the forge's tree reads both dialects already serve. Identical folders are skipped by their object ids, so a landing of thousands of files that leaves `.temper/` alone is known to leave it alone. The capped comparison no longer decides it.
- **Asked in Needs you** (4.1): when a landing waits for an owner, code asks the project's owners in temper, one person task pinned to the landing's head, saying what it touches that needs them. An owner's "Approve" there is a sign-off, and an approval on the forge still is one too (4.2).
- **Always someone who can sign** (4.3): since every owner can answer in temper, a forge where no owner has a linked account no longer refuses `ci.toml` or holds landings for it.
- **Shown as what it is** (4.4): a landing waiting for an owner reports a `sign-off` wait naming its question, not a step's wait.

## 2. Today

- **The check before landing** (`../domain/forge/temper-dir.md`, section 4) sorts a change by the paths `Read::Compare` gives between the base's tip and its head. The forge lists a bounded number of paths (skein's vocabulary, `Compare`'s `files` past `changed`), so a large comparison is not whole, its category is *unknown*, and it is covered wherever the tree holds temper's method or `ci.toml`.
- **`ci.toml` always waits for an owner** (the same document, section 5), whatever `temper_dir_sign_off` says. So on a base holding `ci.toml`, every landing the forge can't list whole waits for an owner's approval on the forge.
- **Rules by path** (`../domain/forge/change/gates.md`, section 2) match the same comparison's paths, and a comparison that isn't whole touches every set.
- **Who can sign** (`../protocol/temper-dir.md`, 8.2): a person holding the owner role with a forge account the root knows as theirs. Where none has one, `ci.toml` is refused (`../domain/forge/temper-dir.md`, section 5) and every landing onto a tree holding it holds as an inherited fault (section 4).
- **What happened on 2026-12-01:** dev.fabrig.ai's first build reading fabrig's own `ci.toml` found no owner with a linked account, refused the file and held one door's landing and another change. Once the user linked their account, one door's landing, 547 files, waited for an owner's approval on its pull request. Its wait read "step at gating: pull request", and `waits --kind sign-off` listed nothing. An approval on the forge moved it within seconds.

## 3. Exact coverage

### 3.1 The walk

- **What it compares:** the base's tip with the tree that will land, the change's head once it contains the base's tip under the queue, the round's candidate under a turn (`../domain/forge/temper-dir.md`, section 4, *The tree that will land*). Where the tree that will land isn't known yet, a head behind its base before its update, the step waits for the update as it does today.
- **How:** `Tree { object, page }` reads (skein's `skein/docs/design/forge/vocabulary.md`, 1.2 and 1.6), from each commit's root tree. A folder whose entries carry the same object id on both sides is the same, and nothing below it is read. A differing folder is read on both sides and compared by entry; a differing file is a changed path; an entry on one side alone is an added or a removed path.
- **Only where it matters:** the walk enters only folders a question could match. `.temper/` is one folder. A rule's path set enters the literal prefix of each pattern, the whole tree for a pattern starting with a wildcard.
- **Both dialects:** `Tree` is a call of the forge kit for Forgejo and GitHub alike. No new call, no worker, no checkout.
- **Bounded:** at most `forge.tree_reads` reads for one pair, a new limit of the forge's. Past it, the walk's answer is *unknown*, as the comparison's is today, saying it stopped at the bound. A `.temper/` folder within section 2's read limits always fits.
- **Kept once:** by the pair of commits, in the forge's working set, as the comparison and `Touched` are (`../domain/forge/change/gates.md`, section 2). Nothing is stored.

### 3.2 What it decides

- **The `.temper/` check:** the categories of `../domain/forge/temper-dir.md`, section 4 (the method, `ci.toml`, `.temper/` alone, nothing) are read from the walk under `.temper/`, which is always whole within the bound. *Unknown* is left for a walk past its bound.
- **Rules by path:** `Touched.sets` holds the sets the walk's changed paths match, and `whole` is false only past the bound.
- **The comparison stays** for what else reads it: whether the head contains the base, and its counts.

## 4. The sign-off in Needs you

### 4.1 The ask

- **When:** a covered change waits for an owner (`../domain/forge/temper-dir.md`, section 5, the setting's sign-off and `ci.toml`'s alike) and no sign-off counts yet at its head.
- **What:** code makes one person task addressed to the project's owners, role 0, as an escalation's is made (`../domain/escalations.md`, section 3), in the same line form:

  ```
  Approve this change's landing as an owner?

  "TITLE" touches .temper/ci.toml, which decides the project's gates and tiers. Its head is H, pull request #N.

  Choice: Approve this version
  Choice: Request changes
  ```

  The second line names what needs an owner: `.temper/ci.toml`; temper's method, with its first paths; or, past the walk's bound, "more files than temper could read through, so it may touch .temper/".
- **Pinned to the head:** the ask names its head. A new head, from an update, a repair or a resolution, withdraws an open ask and makes the next. An answer for an older head counts for nothing.
- **One at a time,** per change. It is withdrawn when the change lands, ends or leaves the landing, or when an approval on the forge counts first.

### 4.2 What counts

- **Either:** an approval on the forge by a person holding the owner role, as today; or an owner's "Approve this version" in temper, at that head.
- **Recorded:** a sign-off in temper is the change's evidence, held with its head, its person and its time, and shown where the change's approvals are shown.
- **"Request changes"** repairs, with the owner's words, as an owner's request for changes on the forge does (section 5 of the same document).
- **Only owners:** the task is a person's, so only a person holding the owner role answers it, signed in to temper. No agent and no service answers it, and temper's writer on the forge still counts for nothing.

### 4.3 What goes away

- **"Where no owner can sign"** (`../domain/forge/temper-dir.md`, section 5) and the signers the root gives (`../protocol/temper-dir.md`, 8.2): a project's owner can always sign in temper, so `ci.toml` is never refused for want of a signer, and no landing holds for it.
- **The playground** signs the same way: it has no accounts, but its owners answer in temper.
- **What stays:** `temper_dir_sign_off`, the owners' choice of whether the method's and `.temper/`'s changes wait at all, and `ci.toml`'s sign-off whatever it says.

### 4.4 Shown as a sign-off

- A change waiting for an owner reports a `sign-off` wait (`../domain/forge/waits.md`, section 2), its object the person task and its bound the task's pass-up, not a step's wait. Needs you shows the task as it shows any person task.

## 5. Upgrades

- **The store:** the sign-off held in temper is a new record of the forge's family, registered as the store registers each, with no version moving. A store an earlier build wrote holds none.
- **The person task** is an ordinary one, so an older client shows it as any other.
- **On a redeploy,** a change already waiting for an approval on the forge is asked in temper at its next step. An approval already given on the forge still counts.

## 6. What it changes elsewhere

- `../domain/forge/temper-dir.md`: section 4 (coverage from the walk), section 5 (the ask in temper, no refusal for want of signers), and its tests.
- `../protocol/temper-dir.md`, 8.2: retired, or kept only for the forge's own approvals.
- `../domain/forge/change/gates.md`, section 2: `Touched` from the walk.
- `../domain/forge/waits.md`, section 2: the `sign-off` wait's object.
- `../domain/forge/adoption-person.md`, section 5: a person's link on GitHub is no longer needed to sign.
- fabrig's `.temper/ci.toml` (`temper-dir-settings.md`, section 7) can stay on main without holding large landings for an owner.

## 7. Open questions

- None the user holds. The walk's bound, `forge.tree_reads`, is set by its goal from a measured walk of fabrig's tree.

## 8. Later

- **Past the bound,** a worker's `git diff` restricted to the patterns, where a project's rules need an exact answer for a landing larger than the walk's bound.
- **A released change that waits for news nobody sends,** seen the same night, is a separate repair of how a released change resumes, not this draft's.
