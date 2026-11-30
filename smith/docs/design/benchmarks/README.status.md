# benchmarks: status

2026-11-30. Where smith's code lags or departs from [README.md](README.md).

- **Not yet:**
  - 5.1: the library builds the design root and the smith tree from its
    own manifest directory, and its tests read smith's design.
    [in flight: change 25185]
  - 13: the offline tier resolves guards in smith's design, not in its
    reference design or one made from an authored task's guards.
    [in flight: change 25185]
  - 13: no repository check holds that authored guards name existing
    sections. [in flight: change 25176]
  - 3.1, 5.2: calibrations remain `catalogue.status.md`, 5.
  -  the missing probes remain `catalogue.status.md`, 1.
  -  the missing experiments remain `catalogue.status.md`, 3.
  -  the bundle validation remains `catalogue.status.md`, 4.
  -  the change-only projection remains `codex-parity.status.md`, 6.
  - 13: receipts from supplied completions, the scratch root over the
    test tree and smith's check from a supplied receipt. [in flight:
    change 14074]
- **Departs:**
  - 5.3: the harness names the OpenAI tier table `codex`
    (`benchmarks/src/agent/mod.rs`, `Provider::Codex`, and every suite's
    `provider = "codex"`), where the design names smith's preset,
    `openai`; the code keeps the earlier name.
  -  the uncatalogued suites remain `catalogue.status.md`, 5.
