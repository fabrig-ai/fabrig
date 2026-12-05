# ways-temper-dir: status

2026-12-05. Where the design lags or departs from [ways-temper-dir.md](ways-temper-dir.md).

- **Design lags:**
  - 4: the hooks' lags are [hooks.status.md](hooks.status.md)'s.
  - 7: How work runs offers the gallery and writes a batch as one change for review (`../client/pages/settings-workflow.md`, 1). The gallery at creation or adoption itself, preselection there and a pick from `temper ctl` remain later (W10).
- **Design departs:**
  - 6: a hook that is a symbolic link is judged where it runs, not before it lands: the forges' listings give no link's target (`../protocol/temper-dir.md`, 5). A link anywhere else temper reads is refused before it lands. Goal 21394's designer decided, 2026-11-28, keeping the rule where the forge can tell it.
  - 6: a fault the turn's candidate shows, where each covered member's own head passed, holds those members for a person rather than repairing them, since no one member's diff shows it (`../domain/forge/temper-dir.md`, 4). Goal 21394's designer decided, 2026-11-28.
  - 6: a change that only moves a file out of `.temper/` lands unchecked, since the forges' comparisons give a renamed file at its new path alone; the read after its landing judges the tree, and the last good revision holds (`../domain/forge/temper-dir.md`, 8). Goal 21394's designer decided, 2026-11-28.
  - 6: a change touching `.temper/` alone, its hooks for example, is checked only where the tree that lands or its base's tip holds temper's method; a project without the method runs as it does today, as goal 21394's request asks (`../domain/forge/temper-dir.md`, 4). A change touching the method is always checked. Goal 21394's designer decided, 2026-11-28.
