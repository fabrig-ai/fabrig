# checkouts: status

2026-11-24. Where the tree's code lags or departs from [checkouts.md](checkouts.md).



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
- **Not yet:** 2 and 4: the cache keeps, for each workspace, a store for each repository and one for its documents, none for a base's update, sets aside a store with no regard to a base, and counts no base's git directory. [in flight: change 41481]
- **Departs:** the whole document and `README.md`, 8: with `TEMPER_INTERNAL_WORKSPACE_REUSE` in the worker's
  environment at its start, a workspace stays as it is between workstreams and
  across a restart; unset, which is the default and the only shipped form,
  `checkouts.md` and `README.md`, section 8 hold exactly. Any value counts as set, and it is read once.
  Set:
  - where `checkouts.md` has a new workstream take the least recently used
    workspace, made again, that workspace keeps its clone when it holds exactly
    the repositories the spec names, by directory and remote, and none starts
    saved. It is fetched and checked out afresh, so an unchanged file keeps its
    mtime. Anything else is made again, as `checkouts.md` has it, a workspace whose
    disk is not known included;
  - where `../../protocol/git.md`, section 2 has a start set `workspaces` and
    `gitdirs` aside, they stay, and a workspace's first hold looks at each
    repository the spec names: one whose worker's git directory holds
    `remote.origin.url` exactly its remote, as `git clone` wrote it
    (`../../protocol/git.status.md`), is treated as cloned; one with a work tree
    and no worker's directory, a checkout made with one git directory
    (*Two git directories*), is given a worker's directory made afresh from its
    store, its `.git` left as the run's, and is treated as cloned. A
    look that finds otherwise makes the workspace again; one that breaks fails
    the prepare as transient, and the next prepare makes it. A look names only
    the spec's repositories, so a directory beside them stays until a make. A
    saved start makes its empty directory as `checkouts.md` has it;
  - where `checkouts.md` does not trust a clone a killed git may have damaged, and
    `README.md`, section 8 has what a worker left behind fail no prepare, a look cannot tell
    a damaged clone from a whole one. The operation that breaks on it fails that
    prepare as transient and spoils it, and the next prepare makes it again, as
    `temper/tests/worker/checkout/tests/fakes/reuse.rs` shows with a stale
    `index.lock`. Damage no operation breaks on stays in use;
  - a kept worker's directory's alternates name the store it was cloned with, by
    token, which is its remote's (`checkouts.md`), so after a restart they
    name the store `stores` kept;
  - a workspace's path stays `<root>/workspaces/<token>/<repository>`, its
    token its place in the order workspaces are made, since none is retired: the
    first `0`, the second `4294967296`. A restart does not bring back which
    workstream held which workspace, so after one a path holds whichever
    workstream's first hold came in that place.

  Because a deployment that runs one trusted person's work on a machine it
  builds on needs a workspace to act as a long-lived build directory, so that
  new work rebuilds only what changed (the user, 2026-11-05). It is off by
  default because a run's command, as the worker's user, can still write the
  worker's git directory or a store itself (*Two git directories*), and a kept
  workspace carries what it wrote to another workstream, whose identity the
  worker's next fetch or push names. The user's request and
  `../../draft/dogfood-hacks.md`, 2.1 name its hooks, which `../../protocol/git.md`,
  section 3's settings hold off, as they hold off whatever the run's own `.git`
  says; what a command writes in the worker's directory, a filter driver or a URL
  rewrite, they do not (`../../protocol/git-later.md`, 1). That is acceptable only for one
  trusted person.
