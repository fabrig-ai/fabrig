# Live confinement: status

2026-12-08. Where the design lags or departs from [live-confinement.md](live-confinement.md).

- **Design lags:** 1: `../protocol/configuration/settings-kinds.md`, section 1,
  has no policy by project; `../client/ctl/tools-reads.md`, section 1, and
  `../client/ctl/tools-acts.md`, section 1, have no form for it.
  2: `../protocol/wires.md`, sections 5–6, carry no mode. The reach itself
  stays with the worker, as in [confinement.md](confinement.md), section 6.7.
  3: `../protocol/configuration/reach.md`, section 3, and
  `../domain/worker/reach.md`, sections 1 and 8–10, put the choice at worker
  startup; the latter's section 6 has no cache preparation on reuse for
  a newly confined attempt.
