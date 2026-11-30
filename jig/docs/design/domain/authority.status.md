# authority: status

2026-11-30. Where jig's code lags or departs from [authority.md](authority.md).

Section 3 has no known gap in the asking family, bit 2,048, or
`ToolKind::Ask` admission. A call without that family is beyond authority.
Section 3's *Notes* has no known gap in a party's scope: no authority's
note scopes name it, and the asking family reaches it for the task's
requester alone (`engine/briefs.status.md`, 2.1).

Section 3's model bits retain the catalogue setting numbers.

Section 6.1: a person's task in project 0 draws on their pool, has no
tools or delegation, is watched by its payer and is absent from the
person's lists. Its restoration leaves cancellation to the application.
`PersonSeed::models()` exposes its allowed models, and `application::In::PersonTask`
passes its optional `llm` into the task's ordinary admission and run
checks. No choice keeps the default selection; a choice can hold it to
one account.

## Gaps and departures

- **Not yet:** 6, *Effective authority*, *a narrowing*: there is no `Core::handed_down`. temper composes a delegate from a live task's stored delegation, so an executor an owner narrowed out of the rules or the project's policy refuses the task's catch-up from main and its closer's steps at the ceiling check (`temper-engine-domain/src/route/work/members.rs`, `parent_authority`; `route/forge_route/closer_route.rs`, `delegate`) [in flight: change 27734]
- **Not yet:** 5, *Narrowing*: an application composing a delegate from its creator's own authority reads it as stored, not as the current ceilings hold it [in flight: change 27734]
- **Not yet:** 6, *Effective authority*, *a widening*: no start brings a release's executors to a live task, so a goal started before the release is refused the jobs its landing delegates [in flight: change 27630]
- **Not yet:** `ui-ask-m1`'s `proposal-read` part was never designed,
  according to the retirement brief. Its landed run proposal read needs
  design coverage reconciliation against `jig/docs/design/domain/engine/executors-tools.md`,
  1; this is a design gap, not an absent implementation.
- **Design departs:** 6.3, decided 2026-11-19 for red repairs: the tasks
  child doesn't check a seeded goal's `authority` within the task's, since
  it judges no root-authorized authority (`jig/crates/jig-domain-tasks/src/batch.rs`)
  and a delegate's inclusion, with its connectors', is the core's. The
  application narrows the task's own, as temper's `goal` tool does
  (`temper/crates/temper-engine-domain/src/route/goal.rs`); `RepairSeed::goal`
  checks its money, room and depth, and `Make` its closer's kind and `llm`.
