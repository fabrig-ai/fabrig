# box-ripgrep: status

2026-12-02. Where the design lags or departs from [box-ripgrep.md](box-ripgrep.md).

- **Design lags:**
  - 3, 4 and 5: [../release.md](../release.md), sections 1 and 4, still ask a box's machine for `/usr/bin/rg` and check it at the start, and section 5 lists no ripgrep among fabrig.ai's files; [../protocol/setup/owned.md](../protocol/setup/owned.md), section 6, [../protocol/setup/box.md](../protocol/setup/box.md), section 1, [../protocol/configuration/figures.md](../protocol/configuration/figures.md), section 6, and [../protocol/setup/crate-layout.md](../protocol/setup/crate-layout.md), section 1, say nothing of ripgrep's fetch, its pin or the agents' `PATH` it adds to.
  - 6: smith's `smith/docs/design/protocol/agent.md`, section 2, falls back to `/usr/bin/rg` whether or not it is there and refuses no start for want of `rg`.
- **Open:** none.
