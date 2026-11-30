# testing: status

2026-11-23. Where the tree's code lags or departs from [testing.md](testing.md).

- **Not yet:** 1: drift of the worker wire's records and of each translation in the crate holding it; `jig-worker-wire-world` checks them. [in flight: change 25209]
- **Not yet:** 1: the engine's fifty-loss row loses its worker by
  silence, stall, a send held below, the stream failing and ending, not
  admitted, replaced and framing, but not by a full cap or the worker's
  refusal, which end through the same close (the engine's
  `component.rs`, `loss`) and are named once each
  (`each_connections_end_says_why_once`).
- **Departs:** 1: the `jig-world-cost` request says no story loses what it
  checks. Root checks at every step cover the six drawn fuzzy stories and
  the replaced-key and application-generation stories, but not the other
  stories, including `Facts` and the refusals. Those keep arrival, next-step,
  pre-replacement and surviving-host end checks, which can miss a transient
  value or one held by a killed host. The plan chooses this limit because
  those grants arrive through the same `Assignment` and `Granted` frames as
  the covered stories; extending coverage remains `README.md`, section 13's question.
