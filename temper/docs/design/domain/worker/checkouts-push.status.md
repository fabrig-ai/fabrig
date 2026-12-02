# checkouts-push: status

2026-12-02. Where the tree's code lags or departs from [checkouts-push.md](checkouts-push.md).

- **Not yet:** 4: *Once per repository per push* and *A tip the work
  already contains is no merge*: a catch-up that finds its tip in the
  work commits nothing past the merge and snapshots the same HEAD
  again, asking without end; a save that merged nothing is answered
  `CaughtUpSaved` [in flight: change 30391].

- **Design departs:** 1, from the request of 2026-12-01 to let a change delete what a landed merge brought (finding 2/179), decided by its plan: the request keeps the check off "the HEAD the domain checked out"; the design keeps it off a HEAD at the hold's `pushed` instead. So a resumed run's saved work, checked out but carrying a merge no check has seen, and a copy's tip (section 9) are still checked. The request's case, a change at a goal branch's merge tip, is a HEAD at `pushed`, and the merge's own guard, which the request keeps, needs the rest checked.



- **Not yet:** 4: *It asks*: the worker
  asks the engine nothing and answers its checkout not landed [in
  flight: change 6018].
- **Not yet:** the whole document and `README.md`, 8: git's invocations in contained process trees;
  `temper-worker-protocol-git` runs them as plain child processes.
- **Not yet:** the whole document and `README.md`, 9: a parked producer's delivered and saved edits survive a moved landing
  tip, repeated questions and a save refused for markers in the composed system
  world's two `parked` stories. Those use fake git and a fake disk, and their
  first committed edit is a delivery, not a run's own `git commit`. The
  `resume-told` request asks for proof in a real checkout; none is on record,
  nor its next deployment replay. The clean-merge preparation and the conflict
  advice, including the help page and stock charters, have scripted coverage
  alone; whether real producers and their answerers now read the tree rightly
  awaits that replay, as the request's `walk = false` leaves it.
