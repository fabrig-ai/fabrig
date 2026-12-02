# settings-catalogue: status

2026-12-02. Where the tree's code lags or departs from [settings-catalogue.md](settings-catalogue.md).

- **Not yet:** 1, *A charter's models are names, resolved*: there is no named part, and a run's charter takes the whole resolution, the rest included [in flight: change 30884].
- **Not yet:** 1, *A charter's models are names, resolved*: the room takes the whole resolution, the rest included, not the named part [in flight: change 30887].

- **Not yet:** 2: a read changing only the displayed omitted count
  does not mark `me`. `routing/lists.rs`, `answered`, compares good-read
  presence and `names`, but not `left_out`; `documents/small.rs`, `frame`,
  adds the visible accounts' largest `left_out` to each project's count.
  Settings can therefore keep the old count until another Frame mark. The field is computed correctly on a fresh read.
  The mark table has no row for this case; this finding is by reading,
  with no runtime result supplied. No reason for the omission is recorded.
