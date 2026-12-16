# checkouts: status

2026-12-16. Where the tree's code lags or departs from [checkouts.md](checkouts.md).



`checkouts.md`'s design delivery has no known gap in running the repository's
`deliver` hook and refusing a failed check. Its landing pin stays frozen
for the hold. `checkouts.md`'s delivery retains the checkout's ancestry through
the git snapshot operation (`../../protocol/git-operations.md`, 1.7): staged and committed merges
keep their second parent, checked against the remote, and an unchanged
local commit is delivered intact. The checkout step test holds the request's
remote and account; the git protocol's snapshot tests hold its invocations
and outcomes on scripted output. The checkout world's `suite::delivery`
checks the resulting fake object graph, preserved ids and messages, and
refusal of an unpushed second parent. No deployment replay is on record.

Unchecked saves use the same snapshot. The checkout world's delivery rows
cover both checked and unchecked pushes. A checked delivery after an
unchecked save keeps the fresh-commit requirement even for an equal tree;
the protocol's `a_checked_delivery_after_an_unchecked_save_makes_a_fresh_equal_tree_commit`
checks that replacement and its HEAD update.

`checkouts.md`'s later goal start has no known implementation gap. The checkout
world's three goal stories cover r already contained in g, a clean merge
committed before the run and a conflict retained for the run to settle;
each delivery fast-forwards r and leaves g unchanged. They use fake git
and disk, and do not settle the deployment replay gaps below. A goal's
saved start overtaken by a repair remains deferred (`../forge/README.md`, section 11).

- **Not yet:** the whole document and `README.md`, 8: git's invocations in contained process trees;
  `temper-worker-protocol-git` runs them as plain child processes.
- **Not yet:** 1, 3 and 30: `TEMPER_INTERNAL_WORKSPACE_REUSE`, set in the
  worker's environment at its start, still keeps a workspace's clone for a new
  workstream and `workspaces` and `gitdirs` across a restart, a first hold
  looking at each repository it names; it goes for good
  (`../../draft/warm-bases.md`, section 7). [in flight: change 41710]
- **Not yet:** 1 and 4: a run's repository whose remote has a base is reset
  or made from nothing at each hold, never copied from its base, and its count
  starts at 0 (`checkouts-prepare.md`, 1.1). [in flight: change 41717]
