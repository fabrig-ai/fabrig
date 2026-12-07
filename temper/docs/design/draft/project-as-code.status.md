# project-as-code: status

2026-12-07. Where the design lags or departs from [project-as-code.md](project-as-code.md).

- **Design lags:**
  - 2 and 4.3: `../protocol/configuration/settings-kinds.md`, 1 declares kinds 2, 4, 5 and 6 live, each a project's stored setting.
  - 3: `../domain/forge/change/questions.md`, 1 and `../domain/forge/change/README.md`, 1 keep the routes `none` and `up`; `../domain/agent/tools-change.md`, 1 and `../domain/agent/tools-start.md`, 2 take `questions`; `../protocol/way-file.md`, 4.1, 6 and 7.2 and `../domain/ways/README.md`, 3 hold `questions` as a member and its layers; no design says that a change a person requested relays nothing, nor that it asks that person.
  - 4.1: `../domain/landing-settings.md`, 1.1 holds a project's landing as kind 4; `../domain/forge/change/gates.md`, 2 and 3 read a project's rules from kind 2; `../protocol/hooks.md`, 2.3, `../domain/worker/jobs.md` and `../domain/copies/README.md`, 5 read the hooks' ceiling and `live_copies_per_person` from a project's kind 4, and `../protocol/configuration/limit-settings.md`, 2.3 names neither.
  - 4.2: `../domain/landing-settings.md`, 1.4 and `../protocol/ci-file.md` keep kind 5 for a repository with no `ci.toml`.
  - 6: `../domain/forge/temper-dir.md`, 3 has no revision in force before the first good one, and a start naming a way waits.
  - 7: `../domain/landing-settings.md`, 1.1 and 1.4 and its section 2 take kinds 4 and 5 and `ci.toml` at the next start alone, and no page outside How work runs says that a restart waits.
  - 8: `../domain/agent/ask-temper.md`, 1 and 2 read and propose kinds 2, 4, 5 and 6; `../client/pages/settings-workflow.md`, 1 sets kind 6 and links "+ A rule" to Ask temper; `../client/pages/settings.md`, 1 and `../client/pages/settings-proposals.md`, 1 draw the kinds as stored; `../client/ctl/tools-reads.md`, 1 and `../client/ctl/tools-acts.md`, 1 read and set them.
  - 4.1: `../protocol/configuration/stock-settings.md`, 1 gives the stock's rule 1 as a stored kind 2 entry.
- **Design departs:** 5: with the sign-off off, a change of `.temper/ci.toml` still waits for an owner on every forge (`../domain/forge/temper-dir.md`, 5), where the draft says the rules in force alone guard `.temper/`. The draft names what it replaces in that section and not this guard, which keeps any landing by an agent alone from removing or loosening a gate or a tier (the goal's designer, under its requester's standing choices, 2026-12-07).
