# Contracts of a run's workspace and claim

The shapes the changes of the goal that moves a run's workspace and claim
into the engine share, and no other area reads
(`temper/docs/design/draft/design-economy.md`, 4.3). The lasting design is
`preparation.md`; this document goes with the goal's last change.

## 1. A preparation's workspace, kept for its claim

- **Its attempt** is allocated, from the run family, where the preparation
  begins (`routing/run/preparation.rs`'s `prepare_agent`, `routing/run/jobs.rs`'s
  `activate`), kept with the task's preparation, and given in the
  preparation context (`preparation.md`, 3); nothing allocates another
  before the claim.
- **The joined workspace** of a task's plans, in connector order, is kept
  with its brief in `routing/run/briefs.rs` from the last plan until the
  run is prepared, as one value per task holding each `PartRef`, the writes,
  the holds and the credentials, beside the brief's sections once it is
  complete. The checks of `preparation.md`, 3 read it there, and the run's
  claim takes it from there.
- **Dropping** a preparation drops its workspaces through the same route
  that drops its sections (`routing/run/briefs.rs`'s `release`), with
  `parts::Ask::Drop { task, part }`.
