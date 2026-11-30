# temper-dir-settings: status

2026-11-30. Where the design lags or departs from [temper-dir-settings.md](temper-dir-settings.md).

- **Design lags:**
  - 3.1, 6: [../protocol/temper-dir.md](../protocol/temper-dir.md), sections 1, 2 and 8: temper reads and judges `ways.toml`, `ways/`, `charters/` and `hooks/` alone; section 6: every file it reads sits in the project's home. [../domain/forge/temper-dir.md](../domain/forge/temper-dir.md), section 3: a revision is the home's alone, one per project.
  - 3.2, 3.3, 4.1: [../domain/landing-settings.md](../domain/landing-settings.md), 1.1, [../protocol/configuration/engine.md](../protocol/configuration/engine.md), section 2, and [../domain/after-landing-runs.md](../domain/after-landing-runs.md), section 1: gates and tiers are kind 5's alone, built at each start, and their retries and times kind 4's alone.
  - 3.4: [../domain/forge/temper-dir.md](../domain/forge/temper-dir.md), section 5: an owner's approval of a change touching `.temper/` is asked only where `temper_dir_sign_off` is on.
  - 4.2: [../domain/areas.md](../domain/areas.md), section 2: an area's name and words are kind 14's alone, and a standing role proposes its area's words as settings.
  - 4.3: [ways.md](ways.md), 5.2: the project's `combine` is kind 4's.
  - 4.4: [ways.md](ways.md), 7.2: no standing role's words are read from `.temper/charters/`.
- **Design departs:** none.
- **Open:** none.
