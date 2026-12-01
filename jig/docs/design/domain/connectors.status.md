# connectors: status

2026-11-30. Where jig's code lags or departs from [connectors.md](connectors.md).

- **Not yet:** 3.3: holds and writer slots on a connector's resources told to it, and at its restoration those standing; holdings asks carrying the member's lineage; a writer slot's readiness judged at its taking. [in flight: change 27165]
- **Design departs:** 3.3: at a connector's restoration, a restored effect's writer slot is told by its entry alone, with no task, where the section has each standing slot told with its task. Why: the store's effect slot keeps its entry and not the writing task, and the connector owns the outbox row for that entry, keyed by jig's task numbers (`temper/docs/design/draft/jig-domain-api.md`, 6.7); storing the task in the slot is a later layout addition. Decided by goal 19176's requester, 2026-11-30.
- **Not yet:** 2: each settings revision told to every connector that declared it consumes revisions, whether or not its application declares settings kinds. [in flight: change 28256]
- **Not yet:**
  11: `ops`'s connectors' settlements and news apart, each connector
  keeping the observation its news is judged against.
  [in flight: change 25890]
  11: the test connector's fact and its drift apart, the connector
  keeping the observation its drift is judged against.
  [in flight: change 25892]
