# keeping-up: status

2026-12-15. Where the tree's code lags or departs from [keeping-up.md](keeping-up.md).




- **Design departs:** 2, *Events first* and *Hints*: a change's fresh read of its base, finding the keep's watch of that branch behind, hands the client a hint of its own (`temper-engine-domain-forge/src/domain.rs`, `StepStage::Base`), and that hint keeps its repository hearing though no delivery arrived. A repository with no hook and no App log can so take `fallback` for its timed reads, and its checking changes' pulls rest `poll` doubling to `poll_max`, unstretched, as a hearing one's do. The GitHub rate stories (`temper/tests/engine/protocol-forge/tests/suite/rate.rs`, `busy`) measure that state; counting only deliveries as hearing would restore the unhooked paces and raise their traffic several-fold.
- **Design departs:** 2, *Where a change waits, nothing falls back*: Free Ekanayaka's request of 2026-12-15 asks a change waiting on its CI to read at the hinted pace while deliveries arrive; its pull rests `poll` doubling to `poll_max`, unstretched, instead. Reading CI at `hinted` would break the checking change's pinned request budget (*A checking change's pace*), while `poll_max` still bounds a lost delivery's cost to 30 seconds, seconds and not minutes as asked. An update's look does read at `hinted` doubling to `poll`.

- **Not yet:** 1: at `forge.client.resources` pull observations, a new
  pull observation gets no refusal; the connector saves no row and
  publishes no pull news.

- **Not yet:** 1: follows own watches too [in flight: change 105].

- **Not yet:** 1, 2: a branch nothing has pushed: a change with no head reads its branch, its `PullFor` and its base's CI at every step; every commit's and item's hint concerns it; a hint matching no change wakes every change; its wait is `queue_window`; and a branch never there rests at `slow` (`temper-engine-domain-forge/src/domain/hints.rs`, `concerns`; `src/domain.rs`, `step_change`, `wait_change`; skein-forge-client's `keep/answer.rs`).
- **Not yet:** 2, 3: a gather reads its pull request with its head's CI and the head's checks again, every pull read reads CI, and a commit's hint reads its pull request in the client beside the commit's news (`src/domain.rs`, `step_read`).
- **Not yet:** 3: the repository's own facts: `Settings` reads the forge each time, and a `PullFor` that finds none drops the component's row, so the next call reads the repository again.
- **Not yet:** 2, 3: a landing's waits and a tier's flights poll at `poll`, never `Domain::poll_at`; a landing's gather reads a branch once for each member naming it; and no fresh read is shared (`src/landing.rs`, `wait_landing`; `src/tiers.rs`).

- **Not yet:** 3: containment is read as a commit list or a
  comparison, not a `Range`: the change step's up-to-date and catch-up
  ranges (`Read::Commits`, `temper-engine-domain-forge/src/domain.rs`,
  `ancestry_status`), a landing member's main (`landing.rs`) and a lost
  run's observed head (`domain.rs`, `lost_read`) (skein's `forge/vocabulary.md`,
  1.2).
