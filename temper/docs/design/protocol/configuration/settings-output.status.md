# settings-output: status

2026-12-02. Where the tree's code lags or departs from [settings-output.md](settings-output.md).

- **Not yet:** 1: the stock agent's endpoints take an output of 48,000
  and a payload of 63,740, so its T is 18,431,842, its carriers follow
  those, and the brief's bound is 315,505 (`derived.md`, 3; `stock.md`,
  3) [in flight: change 30945]
- **Not yet:** 1: smith's host answer stops at 65,536 bytes
  (`smith-domain-run/src/host.rs`, `HostAnswer::CAPACITY`), below a
  payload past it (smith's `protocol/limits.status.md`, 2.4) [in flight:
  change 30943]
- **Not yet:** 1: a model whose output passes its endpoint's keeps its
  host out at the hello, where it should run at its endpoint's output
  (`../../domain/agent/charter.md`, 5) [in flight: change 30944]
- **Not yet:** 1: no outcome is supplied for the stock's largest-turn
  remeasurement in its process and live stories. Init's agent is the
  stock agent (`derived.md`, 3), and
  `temper/bin/temper-box/tests/domain/startup.rs`'s `turn_bounds` measures it. The process stories and walks
  were left for after landing by the user's focused-and-fuzzy-only rule;
  their results, and a fresh measurement log, are unknown here.

`settings-output.md`, section 1 and `reference.md` have no known implementation gap in the reference's
fallback room: payload 63,740, output 48,000 and T 18,431,842. Its files,
charter models and template 4's 63,738-byte report agree; the start names
both hubs' outcome shortfalls and the forge operation's result bound.
The startup table holds the derived carriers, including the forge answer's
255,570 bytes. The brief table holds a 63,740-byte section whole and marks
cuts past the receiving room. The larger pair and real-program observation
remain `README.md`, section 9's deferred work.

- **Not yet:** 1: the extra `forge.client.answer_bytes` carrier is
  held by the reference's relation test, but the start has no diagnostic
  naming that relation; the forge limits' validity check supplies only
  the enclosing limits refusal. The new named checks cover
  `hub.outcome_bytes` and `forge.client.op_bytes`.
- **Departs:** 1: the host-input bound departure remains `smith/docs/design/protocol/limits.status.md`, 2.4.

- **Design departs:** 1: the user's request of 2026-11-03 asks 128 kB of a spec and a message and 256 kB of a report, and a box from `temper-box init` takes less, its figures derived at its start (`derived.md`, 5.1): `tasks.message_bytes` and `tasks.result_bytes` 106,462, its agent's message, and templates 1 and 2's report take that bound, because smith's transcript bounds a call's payload at 106,464 at the stock's output of 128,000 (`derived.md`, 3), its stored `said_text` kept as it is by the user on 2026-12-02, and smith offers a message within the payload. The asked figures stand only in `standard`, 262,144, for a deployment whose agent admits more; `tasks.spec_bytes` 131,072 is reached only by a payload past 106,464, and a spec a person writes stops at `people.words`, 8,192. So a report of the largest size seen, 46 kB, fits a fresh box, and so does a spec of 19 kB that a run writes. The same request asks a run's brief of 1 MB, and `standard`'s `root.brief.brief_bytes` is about 235,505 (`temper-engine-service-vocabulary/src/limits.rs`), because smith's host part must also hold stock charter 5 beside two of the stock's 128,000-token outputs; the owner approved this allowance's rule on 2026-11-08. The larger requested sizes remain unanswered (`README.md`, section 9).
