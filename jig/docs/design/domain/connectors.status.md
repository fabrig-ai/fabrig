# connectors: status

2026-11-28. Where jig's code lags or departs from [connectors.md](connectors.md).

- **Not yet:** 2 and 10: a run's workspace items are answered to `Now::WorkspaceRequest` by the roots, not planned with its brief; the declaration says `sections`, not `plans`. [in flight: change 22617]
- **Not yet:** 2 and 10: no claim judgement or claimed notification of the `parts` capability: the roots take a workspace's holds at `Now::RunPrepared` and refuse with `Event::ClaimRefused`, and tell the connector of a claim through `Ask::ClaimDone` and `Ask::JobClaimed`. [in flight: change 22623]


Section 11's procedure beside its requester's own writing run is present
in temper's forge connector. Its held-branch step tests and engine domain
stories cover that exception; another run, a lost writer and an effect
entry still stop the procedure. The exception grants no second writer.

Section 17 has no known gap in naming, at each start, the defaults a
connector stored that the application no longer gives:
`jig-test-connector` (`src/settings.rs`, `defaults`) and temper's forge
(`temper-engine-domain-forge/src/kinds.rs`, `dropped_settings_defaults`)
name them in `settings::Up::Defaults`' `dropped`;
the test connector no longer reports one as a default of size 0
(`engine/README.status.md`, its 17.5).

