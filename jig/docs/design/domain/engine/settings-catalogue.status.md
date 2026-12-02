# settings-catalogue: status

2026-12-02. Where the tree's code lags or departs from [settings-catalogue.md](settings-catalogue.md).

- **Not yet:** 1: a stock model's return for its name: the left-out
  defaults kept, the items completed before every check, the own model's
  change erased and the stock default stored, and the moves the decision
  holds [in flight: change 31074].
- **Not yet:** 1: live work following a return: live tasks' choices,
  authorities and pending proposals' members, live projects' policies,
  and the rows saved [in flight: change 31075].
- **Design departs:** 1: from the request of 2026-12-02 that an own
  model give its name back. A task's stored choice follows the name
  because the returning decision saves its live row, not "as a restart's
  remap already does": the store keeps a task's choice by its number,
  and a restart remaps only masks and template choices by name
  (`../../protocol/store/records.md`, 1). Decided by the goal's design.
- **Design departs:** 1: from the same request's "a running task keeps
  what it runs with until its run ends". That holds for a change that
  moves running work. A task the change leaves on its revision runs, at
  the stock model's number, with its charter version's record of the
  name until it moves (`settings.md`, 4), as after any change of a
  model, since revisions alone decide what a task's runs are given.
  Decided by the goal's design.

- **Not yet:** 2: a read changing only the displayed omitted count
  does not mark `me`. `routing/lists.rs`, `answered`, compares good-read
  presence and `names`, but not `left_out`; `documents/small.rs`, `frame`,
  adds the visible accounts' largest `left_out` to each project's count.
  Settings can therefore keep the old count until another Frame mark. The field is computed correctly on a fresh read.
  The mark table has no row for this case; this finding is by reading,
  with no runtime result supplied. No reason for the omission is recorded.
