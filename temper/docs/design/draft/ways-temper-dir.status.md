# ways-temper-dir: status

2026-11-29. Where the design lags or departs from [ways-temper-dir.md](ways-temper-dir.md).

- **Design lags:**
  - 2: no page picks an entry of the gallery (W10, W14); `temper ctl way copy` copies the gallery's ways this build holds, and a default or the floor's settings is written or proposed by hand (`../client/ctl/ways.md`, 3; `../protocol/way-gallery.md`, 1).
  - 4: the hooks' lags are [hooks.status.md](hooks.status.md)'s.
  - 7: no page shows the gallery at a project's creation or adoption, preselects Hand it over or sends a pick, and `temper ctl` takes none (W10's pages, after the UX pass): `../domain/forge/adoption.md` writes nothing into a repository at creation or adoption; a pick a page sends is written as one change by `../domain/forge/change/written.md`.
- **Design departs:**
  - 6: a hook that is a symbolic link is judged where it runs, not before it lands: the forges' listings give no link's target (`../protocol/temper-dir.md`, 5). A link anywhere else temper reads is refused before it lands. Goal 21394's designer decided, 2026-11-28, keeping the rule where the forge can tell it.
  - 6: a fault the turn's candidate shows, where each covered member's own head passed, holds those members for a person rather than repairing them, since no one member's diff shows it (`../domain/forge/temper-dir.md`, 4). Goal 21394's designer decided, 2026-11-28.
  - 6: a change that only moves a file out of `.temper/` lands unchecked, since the forges' comparisons give a renamed file at its new path alone; the read after its landing judges the tree, and the last good revision holds (`../domain/forge/temper-dir.md`, 8). Goal 21394's designer decided, 2026-11-28.
  - 6: a change touching `.temper/` alone, its hooks for example, is checked only where the tree that lands or its base's tip holds temper's method; a project without the method runs as it does today, as goal 21394's request asks (`../domain/forge/temper-dir.md`, 4). A change touching the method is always checked. Goal 21394's designer decided, 2026-11-28.
