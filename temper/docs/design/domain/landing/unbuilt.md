# Landing by turn: unbuilt

What landing by turn's old documents and drafts asked for that the code does not build, one item a line, with the document it came from.

- A project's prepare command and key command, named in its landing settings and run as jobs in the landing's prepare at the home's pinned revision, with no model and no forge credentials, the prepare command regenerating derived files and settling the conflicts its rules know; `prepare` and `key` are unknown keys of `[landing]` today (landing-prepare.md, landing-proof.md and their status files; merge-queue.md).
- A baseline at main's tip: when a repository first lands by turn, or a gate is added or changed, and the key at main's tip has no receipt, the gate dispatched once at main's tip on a branch of temper's own, so that a landing whose keys equal main's has a receipt to land on (landing-proof.md and landing-proof.status.md).
- A landing and a tier polling their runs in flight at the forge client's `poll_at` rather than every `poll`, by the plan `forge-polls-quiet` (landing-proof.status.md and after-landing-runs.status.md).
- Adoption's checks under `turn`, said in words: each gate's workflow present at the landing branch's tip with `workflow_dispatch` its only trigger, a reporting gate's workflow declaring `temper_tests`, the forge's autodetect of manual merges, its allowance of a manual merge where a train squashes, and the branch's rules admitting the landing's pull request with the gates' statuses (landing-settings.md, landing-search-by-test.md and their status files; probes-by-test.status.md).
- The turn's merge judging a rule by path against a comparison of the train's tip read afresh and the candidate, so that the rule sees every member's paths; today no comparison is read and a rule by path covers every member (landing-turn.md and landing-turn.status.md).
- GitHub's turn: its ref fast-forwarded, a squashed member's pull request closed there, and its stories on the fake GitHub; `turn` is refused for every repository on GitHub until then (landing.md, landing-turn.md and their status files).
- Batches across repositories: a unit with members in several repositories, pin-only members, `with`, the `pins` and `dependencies_join` members of `[landing]`, and upstream-first turns; such a unit is held today (landing.md and landing.status.md; merge-queue.md).
- A drained landing: one in a draining hold's scope going on through its turn once proving, idle and held while preparing; it waits on jig's drain and project-scoped placed holds (landing.md and landing.status.md).
- `temper ctl repository receipts REPOSITORY [--gate GATE]`: a repository's receipts, newest first, with gate, key, verdict, run, candidate and time (landing.md and landing.status.md).
- Where each change's time went: `temper ctl landing times`, the forge's `Times` read, the client wire's `Times` records, and the fold that splits a change's span from ready to landed or ended into states that don't overlap, with each landing's rounds and the range's totals (landing-times.md and landing-times.status.md).
- The next batch proved on top of the one proving, so that proofs overlap when one at a time runs short (merge-queue.md).
- A goal's branch read back as its changes in the client's goal view: each change's commit, its task and its pull request (squash-in.md).
- A catch-up: a goal asking for main's tip in its branch without a change of its own, a clean merge made by code and a conflicting one becoming a resolution (squash-in.md and squash-in.status.md).
- The top's failing cases run again at the top when every probe by test passed, before its unit is blamed, to tell a flake from a combination (probes-by-test.md).
- A green prefix proved and landed by itself when the units above it have gone red again in a later round (probes-by-test.md).
- One landing per train holding several rounds in flight, once the turn's owner is one record (landing-liveness.md).
- The conversion of the previous build's asks putting every one of the oldest landing's asks in its change's queue, rather than dropping those past the queue's bound of 16 but `landed` (landing-liveness.status.md).
