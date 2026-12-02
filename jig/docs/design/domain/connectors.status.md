# connectors: status

2026-12-01. Where jig's code lags or departs from [connectors.md](connectors.md).

- **Design departs:** 3.3: at a connector's restoration, a restored effect's writer slot is told by its entry alone, with no task, where the section has each standing slot told with its task. Why: the store's effect slot keeps its entry and not the writing task, and the connector owns the outbox row for that entry, keyed by jig's task numbers (`temper/docs/design/draft/jig-domain-api.md`, 6.7); storing the task in the slot is a later layout addition. Decided by goal 19176's requester, 2026-11-30.
- **Not yet:**
  2: `Class` in the contract, and `ops`'s connectors with outputs of the
  engine's marks, `Up`, `Write`, `Held` and `Now`, classing their own
  events and giving their own declarations. [in flight: change 30060]
  2: the engine asserting a public document's ask answered within its
  decision, as for every judgement: `jig-domain-core`'s
  `judgements.rs` leaves `parts::Ask::Public` out of the asks it waits
  for.
- **Departs:** 2: `RepairSeed`'s helpers, `goal`, `person`,
  `person_member` and `delegate`, decide in the contract
  (`jig-domain-contract`, `procedures.rs`): they refuse a seed by tree,
  depth, funding or project, lower the delegation's depth and cap its
  spend. Why: temper's procedures make a repair's or a follow's
  delegate from the seed's facts in their own step, which reads nothing
  of the core's, since temper's reads of jig's state went (row J18 of
  `temper/docs/design/draft/jig-domain-api.execution.md`, 1); no
  design records the move.
