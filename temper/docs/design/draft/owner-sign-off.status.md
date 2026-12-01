# owner-sign-off: status

2026-12-01. Where the design lags or departs from [owner-sign-off.md](owner-sign-off.md).

- **Design lags:**
  - 3: [../domain/forge/temper-dir.md](../domain/forge/temper-dir.md), section 4 reads coverage from the capped comparison, a comparison that isn't whole being covered; [../domain/forge/change/gates.md](../domain/forge/change/gates.md), section 2 reads `Touched` from it, a comparison that isn't whole touching every set.
  - 3.4: GitHub's client serves no `Tree` read, which `skein/docs/design/forge/github-operations.md`, section 1 designs; Forgejo's client ends a listing on a truncated page where its design reads on.
  - 4.1 to 4.3: [../domain/forge/temper-dir.md](../domain/forge/temper-dir.md), section 5 counts only an approval on the forge.
  - 4.4: the same section, [../protocol/temper-dir.md](../protocol/temper-dir.md), 8.2 and [../protocol/ci-file.md](../protocol/ci-file.md), section 5 refuse `ci.toml` where no owner has a forge account the root knows.
  - 4.5: [../domain/forge/waits.md](../domain/forge/waits.md), section 2 names the `sign-off` wait, but a turn's member waiting for an owner reports a step's wait.
- **Open:** none.
