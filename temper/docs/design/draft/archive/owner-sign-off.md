# An owner's sign-off, exact and from Needs you

Draft, 2026-12-01, from a session with the user that night, after one door's landing waited on an owner's approval that nothing showed. The user: "can't we have it filter for what it's looking for?", and "can we have the filtering work both in GH and Forgejo? also, can we have this kind of approvals surfaced as temper Needs you instead (or also) of PR approvals?" How temper decides whether a landing touches what its owners guard, and how an owner gives the sign-off it then waits for.

## 1. In one page

- **Exact, not capped** (section 3): whether a landing touches `.temper/`, or a path a project's rule names, is read from the trees, with the forge kit's tree reads, on Forgejo and GitHub alike. Folders whose object ids match are skipped, so a landing of thousands of files that leaves `.temper/` alone is known to leave it alone. The capped comparison no longer decides it. A walk that can't finish keeps the guard: it never clears an owner's check.
- **Asked in Needs you** (4.1): when a landing waits for an owner over `.temper/`, the change's procedure asks the project's owners in temper with jig's approval of a state, the state being the head the owner is asked about. An owner's approval there signs, and an approval on the forge still signs too (4.2).
- **Only a person who owns the project** (4.3): the root admits the answer only from a person, not a service, holding the owner role at the moment it answers, and checks again when the merge is admitted.
- **No forge account needed** (4.4): since an owner can sign in temper, a forge where no owner has a linked account no longer refuses `ci.toml` or holds landings for it.
- **Shown as what it is** (4.5): a landing waiting for an owner reports a `sign-off` wait naming its ask, with its clock, not a step's wait.

## 2. Today

- **The check before landing** (`../../domain/forge/temper-dir.md`, section 4) sorts a change by the paths `Read::Compare` gives, from the merge base of the base's tip and the head to the head; whether the head contains the base is read from `Commits` (skein's `skein/docs/design/forge/vocabulary.md`, 1.2). The forge lists a bounded number of paths (1.3, `Compare`'s `files` past `changed`), so a large comparison is not whole, its category is *unknown*, and it is covered wherever the tree holds temper's method or `ci.toml`.
- **`ci.toml` always waits for an owner** (the same document, section 5), whatever `temper_dir_sign_off` says. So on a base holding `ci.toml`, every landing the forge can't list whole waits for an owner's approval on the forge.
- **Rules by path** (`../../domain/forge/change/gates.md`, section 2) match the same comparison's paths into `Touched`, and a comparison that isn't whole touches every set.
- **Who can sign** (`../../protocol/temper-dir.md`, 8.2): a person holding the owner role whose forge account the root knows as theirs, from a person's link or an adoption's seed (`../../domain/forge/adoption-person.md`, section 3). Where none has one, the judgement refuses `ci.toml` (`../../protocol/ci-file.md`, section 5, point 5): a change adding or editing it repairs on that fault, a base holding it holds landings onto it as an inherited fault (`../../domain/forge/temper-dir.md`, section 4), and a change removing a file no tree took waits for no one.
- **Needs you today** shows approvals the forge waits for as a read, not a task (`../forge-identity.md`, section 8), where that draft's card is built.
- **What happened on 2026-12-01:** dev.fabrig.ai's first build reading fabrig's own `ci.toml` found no owner with a linked account, refused the file and held one door's landing and another change. Once the user linked their account, one door's landing, 547 files, waited for an owner's approval on its pull request. Its wait read "step at gating: pull request", and `waits --kind sign-off` listed nothing. An approval on the forge moved it within seconds.

## 3. Exact coverage

### 3.1 Which trees

Each question keeps the endpoints it has today, read from trees where it read paths:

- **Readiness and a member's attribution:** the change's own edits, from the merge base to the head, so the landing branch's own edits since the branch point select no rule, while a head is behind as after its update. The merge base is the one `Compare` names.
- **Admission:** the pinned base tip against the tree that lands, the change's head once it contains that tip under the queue, the round's candidate or green prefix under a turn (`../../domain/forge/temper-dir.md`, section 4, *The tree that will land*). Each member's evidence is kept with it for blame and for its sign-off.
- **A base that moves** after the walk and before the write voids the proof: the merge is admitted only against the base tip the walk read, as a merge is pinned to its checked base today, and a moved base is walked again.

### 3.2 The walk

- **Reads:** `Tree { object, page }` (skein's vocabulary, 1.2 and 1.6), from each side's root tree, page by page to a verified end of the listing.
- **Compared by entry:** name, kind, mode and object id. Two entries that agree on all four are the same, and a folder that agrees is not read. A file that differs is a changed path. A rename is a removal and an addition. An added or removed folder is walked on the side that holds it. A file on one side and a folder on the other are both read. A symlink and a submodule are leaves, compared by mode and id.
- **Paths are bytes,** relative to the repository's root, matched case-sensitively, with no case folding or Unicode normalization, as git keeps them.
- **Only where it matters:** `.temper/` is one folder, walked first. A rule's path set prunes a folder only when no path below it can match any remaining pattern segment, `*` matching one segment and `**` zero or more. A pattern starting with `**` enters every folder.
- **What it gives:** `Touched` as today, `sets` and `way_rules`, a set the classes don't hold counting as today (`../../domain/forge/change/gates.md`, section 2), and `.temper/`'s categories (`../../domain/forge/temper-dir.md`, section 4: the method, `ci.toml`, `.temper/` alone, nothing).
- **Kept once:** by the pair of trees, in the forge's working set, as the comparison and `Touched` are. Nothing is stored.

### 3.3 Bounded, and failing closed

- **The budget,** `forge.tree_reads` and `forge.tree_bytes`, new limits of the forge's, counts every page read, root pages included, and their bytes. `.temper/`'s walk has its own share, read before any rule's, so a wide repository can't spend it first.
- **A read that fails** waits and is read again at the next step, as a failed probe does today; a forge's backoff is the client's (skein's vocabulary, 1.4 and 1.7), and a walk joins one already in flight for the same pair.
- **Past the budget, or unresolved,** the answer is *unknown*, as the comparison's is today, saying it stopped at its bound. Every rule it could touch stays in force, and `ci.toml`'s owner check stands, even with `temper_dir_sign_off` off.

### 3.4 Both forges

- **Forgejo** serves `Tree` paged. Its client ends a listing only where the design says it ends, a short page, and reads on past a truncated one; the two are made to agree (skein's `skein/docs/design/forge/forgejo-operations.md`, section 1).
- **GitHub** has `Tree` in its dialect's design (`skein/docs/design/forge/github-operations.md`, section 1), answered whole up to GitHub's own cut, `truncated` past it being `TooLarge`; the client doesn't serve it yet, and this draft's goal builds it. `TooLarge` is *unknown*, as in 3.3.

## 4. The sign-off in Needs you

### 4.1 The ask

- **When:** a covered change waits for an owner over `.temper/` (`../../domain/forge/temper-dir.md`, section 5, the setting's sign-off and `ci.toml`'s alike), and no sign-off counts yet at its head.
- **What:** the change's procedure opens one person task addressed to the project's owners, role 0, with jig's approval contract (`jig/docs/design/domain/people/README.md`, section 7): the state it asks about is the project, the repository, the change and its head, carried as bytes the core compares and never reads. Its words:

  ```
  Approve this change's landing as an owner?

  "TITLE" touches .temper/ci.toml, which decides the project's gates and tiers. Its head is H, pull request #N.
  ```

  The second line names what needs an owner: `.temper/ci.toml`; temper's method, with its first paths; or, where the walk was *unknown*, "more than temper could read through, so it may touch .temper/".
- **Its answers:** an approval of that state signs; "cannot do it", with words, is a request for changes, and repairs with those words as an owner's request for changes on the forge does (the same section 5).
- **One at a time:** the procedure finds its open ask before it opens one, so a restart or a retried decision opens no second. The change keeps a durable link to it, the task's number and revision.
- **Withdrawn** in the decision that supersedes it: a new head, from an update, a repair or a resolution; the change landing, ending, or leaving its landing for good; or an approval on the forge counting first. That decision clears the link and cancels the task. A change that only leaves a turn and stays eligible keeps its ask.
- **Out of the line:** a change waiting on its ask holds no queue place and no turn slot, as a change waiting for a sign-off today waits out of the queue (`../../domain/forge/queues.md`). The answer is news for the change, which steps on it.

### 4.2 What counts

- **Either:** an approval on the forge by a person holding the owner role, at the head or one its clean updates led through, as today; or an owner's approval of the ask's state, at that head.
- **Once:** an answer is admitted once, naming the task's revision, while the ask and the change are live. An answer for an older head is refused as moved by jig's comparison of the states. One after the change landed, ended or withdrew the ask is refused as the task's, before it can sign or repair.
- **A turn's candidate:** a member's sign-off at its head covers what that head brings to `.temper/`. A candidate whose `.temper/` differs from the members' own, a merge resolution that edits it, asks again.
- **A request for changes wins:** an owner's request for changes, on the forge or in temper, at the current head, stands over an approval at the same head, as the forge's veto stands today.
- **Recorded:** a sign-off in temper is the change's evidence, its person, head and time, held until the merge's admission reads it, as the counted `SignOff` the change's evidence holds today (`../../domain/forge/change/gates.md`, section 2), and shown where the change's approvals are shown.

### 4.3 Only a person who owns the project

- **At the answer:** the root admits it only from a person, not a service, holding role 0 in the project at that moment; a party that took the task and lost the role, or a service holding role 0, is refused, and a take by anyone else is refused before it holds the task.
- **Through pass-up:** a stalled ask is offered on as jig offers any person task, and the same check applies to whoever it reaches. Where no person holds role 0, the ask is blocked, a hold on the change saying so, not offered to anyone else.
- **At admission:** the merge reads the sign-off again and admits it only while its person still holds role 0, under the queue and under a turn alike.
- **The guard stays the owners':** no agent, procedure, service or temper's writer on the forge can sign, so no landing by an agent alone loosens a gate.

### 4.4 No forge account needed

- **The refusal goes** where 4.3 holds: `ci.toml` is no longer refused because no owner has a forge account the root knows, or because the forge is a playground's (`../../protocol/ci-file.md`, section 5, point 5; `../../protocol/temper-dir.md`, 8.2). A project with no person in role 0 still can't sign, and its covered changes hold as 4.3 says.
- **What stays:** the forge's identity map, still how an approval on the forge counts (`../../domain/forge/adoption-person.md`); `temper_dir_sign_off`, the owners' choice of whether the method's and `.temper/`'s changes wait at all; `ci.toml`'s sign-off whatever it says; and Needs you's read of approvals ordinary rules wait for (`../forge-identity.md`, section 8). This draft changes only the `.temper/` guard.

### 4.5 Shown as a sign-off

- A change waiting on its ask reports a `sign-off` wait (`../../domain/forge/waits.md`, section 2): its object the ask's task, its since the ask's opening, its clock and outcome the sign-off's figure as today, overdue past it. It is listed before the person task's own `party` wait, which names the same blocker.
- Needs you shows the ask as any person task with an approval contract is shown, with the approve and cannot-do answers clients already offer for one. No page changes.

## 5. Upgrades

- **Into the new build:** a store an earlier build wrote holds no ask and no sign-off record; a change already waiting for an approval on the forge is asked at its next step, and an approval already given on the forge still counts.
- **The new record,** the sign-off held in temper and the change's ask link, is a new family member registered as the store registers each, with no version moving. An earlier build refuses to open a store holding one, as `../../domain/forge/temper-dir.md`, section 6 has it for that draft's rows; a redeploy back across it needs the user's word, as any breaking one does.
- **Clients and workers:** the ask is an ordinary person task with an approval contract, which earlier clients show and answer. No worker message changes.

## 6. What it changes elsewhere

- `../../domain/forge/temper-dir.md`: section 4 (coverage from the walk), section 5 (the ask, who may answer, no refusal for want of a forge account), section 6 (upgrades) and its tests.
- `../../protocol/temper-dir.md`, 8.2, and `../../protocol/ci-file.md`, section 5, point 5: the refusal for want of a forge account goes.
- `../../domain/forge/change/gates.md`, section 2: `Touched` from the walk, and the sign-off held in temper beside the forge's.
- `../../domain/forge/waits.md`, section 2: the `sign-off` wait's object and order.
- `temper-dir-settings.md`, sections 3.4 and 5: the guard on `ci.toml` signed in temper too.
- skein's `skein/docs/design/forge/forgejo-operations.md`, section 1 (`Tree`'s end of listing) and `skein/docs/design/forge/github-operations.md`, section 1 (GitHub's `Tree` served).

## 7. Open questions

- None the user holds. The walk's bounds are set by its goal from a measured walk of fabrig's tree.

## 8. Later

- **Past the bound,** a worker's `git diff` restricted to the patterns, where a project's rules need an exact answer for a landing larger than the walk's bounds.
- **A released change that waits for news nobody sends,** seen the same night, is a separate repair of how a released change resumes, not this draft's.
