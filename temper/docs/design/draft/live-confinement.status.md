# Live confinement: status

2026-12-08. Where the design lags or departs from [live-confinement.md](live-confinement.md).

- **Design lags:** 1: `../protocol/configuration/settings-kinds.md`, section 1,
  has no policy by project; `../client/ctl/tools-reads.md`, section 1, and
  `../client/ctl/tools-acts.md`, section 1, have no form for it.
  2: `../protocol/wires.md`, sections 5–6, carry no mode, and
  `../protocol/channel.md`, sections 4 and 7, omit items without a workspace.
  The reach itself stays with the worker, as in
  [confinement.md](confinement.md), section 6.7.
  3: `../protocol/configuration/reach.md`, sections 1–3, and
  `../protocol/configuration/file.md`, sections 3.1–3.2, still give the
  file confinement options. `../protocol/setup/box.md`, section 1, still
  gives the box an opt-in flag. `../domain/worker/reach.md`, sections 1,
  3–10, still describe worker-wide policy, custom grants and scratch,
  and limited startup refusals when the fence is unavailable.
