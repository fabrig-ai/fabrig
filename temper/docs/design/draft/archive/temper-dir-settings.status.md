# temper-dir-settings: status

2026-12-01. Where the design lags or departs from [temper-dir-settings.md](temper-dir-settings.md).

- **Design departs:**
  - 3.3: a proposal of kind 5's entry for a repository whose file holds its gates and tiers, or of kind 14's areas while the home's `.temper/areas.toml` holds them, is filed and refused at its acceptance, naming the file, not refused as it is filed ([../../domain/landing-settings.md](../../domain/landing-settings.md), 1.4; [../../domain/areas.md](../../domain/areas.md), section 2): filing makes only the shape checks every proposal gets, and the entry never applies. S1's goal decided it for kind 5, 2026-11-30, and S2's took the same for kind 14.
  - 3.4: no repository refuses `ci.toml` because no owner can sign there: an owner signs a change of it in temper, on any forge, the playground's included ([../../domain/forge/temper-dir.md](../../domain/forge/temper-dir.md), 5 and 5.1; [../../protocol/ci-file.md](../../protocol/ci-file.md), 5), as [owner-sign-off.md](owner-sign-off.md), 4.4 has it, which the user approved on 2026-12-01; a project with no person owning it holds the change instead.
  - 4.2: an owner set for a name `areas.toml` lacks is shown as such by `temper ctl settings show project-areas` and Ask temper's `settings project-areas` ([../../client/ctl/tools-reads.md](../../client/ctl/tools-reads.md), 1; [../../domain/agent/ask-temper.md](../../domain/agent/ask-temper.md)), not on the web's Settings page, which draws no areas: Team draws the project's areas, the file's among them, and says they come from the file ([../../client/pages/team.md](../../client/pages/team.md), 1). S2's goal decided it, 2026-11-30.
- **Open:** none.
