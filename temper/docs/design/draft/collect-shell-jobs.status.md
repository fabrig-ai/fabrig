# collect-shell-jobs: status

2026-12-04. Where the design lags or departs from [collect-shell-jobs.md](collect-shell-jobs.md).

- **Design lags:**
  - 2: `smith/docs/design/domain/run-messages.md` and `smith/docs/design/domain/session.md` allow ordinary message waits before the session's job ends have been collected.
  - 3: `smith/docs/design/protocol/llm.md` does not distinguish `wait` from `job` in its model-facing help. The stock implementer's test guidance does not say to collect a yielded check's exit with `job`.
  - 4: `smith/docs/design/parks.md` exercises a running job at a park, but there is no refusal-and-recovery story before an ordinary wait.
- **Open:**
  - Whether to take the guard and wording together (recommended) or ship wording alone first.
