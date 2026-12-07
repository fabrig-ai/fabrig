# project-as-code: status

2026-12-07. Where the design lags or departs from [project-as-code.md](project-as-code.md).

- **Design lags:**
  - 2 and 4.3: `../protocol/configuration/settings-kinds.md`, 1 declares kinds 2, 4, 5 and 6 live, each a project's stored setting.
  - 3: `../domain/forge/change/questions.md`, 1 and `../domain/forge/change/README.md`, 1 keep the routes `none` and `up`; `../domain/agent/tools-change.md`, 1 and `../domain/agent/tools-start.md`, 2 take `questions`; `../protocol/way-file.md`, 4.1, 6 and 7.2 and `../domain/ways/README.md`, 3 hold `questions` as a member and its layers; no design says that a change a person requested relays nothing, nor that it asks that person.
  - 4.1: `../domain/landing-settings.md`, 1.5 and `../domain/forge/change/gates.md`, 3 land a project whose home holds no `landing.toml` by kinds 2 and 4, not by the stock's, until they retire (4.3, step 3); `../protocol/hooks.md`, 2.3, `../domain/worker/jobs.md` and `../domain/copies/README.md`, 5 read the hooks' ceiling and `live_copies_per_person` from a project's kind 4, and `../protocol/configuration/limit-settings.md`, 2.3 names neither.
  - 4.2: `../domain/landing-settings.md`, 1.4 and `../protocol/ci-file.md` keep kind 5 for a repository with no `ci.toml`.
  - 5: `../domain/forge/temper-dir.md`, 5 keeps the sign-off in kind 4 where the home holds no `landing.toml`.
  - 6: `../domain/forge/temper-dir.md`, 3 has no revision in force before the first good one, and a start naming a way waits.
  - 7: `../domain/landing-settings.md`, 1.1, 1.4 and 1.5 and its section 2 take kinds 4 and 5, `ci.toml` and `landing.toml`'s `[landing]` at the next start alone, and no page outside How work runs says that a restart waits.
  - 8: `../domain/agent/ask-temper.md`, 1 and 2 read and propose kinds 2, 4, 5 and 6; `../client/pages/settings-workflow.md`, 1 sets kind 6 and links "+ A rule" to Ask temper; `../client/pages/settings.md`, 1 and `../client/pages/settings-proposals.md`, 1 draw the kinds as stored; `../client/ctl/tools-reads.md`, 1 and `../client/ctl/tools-acts.md`, 1 read and set them.
  - 4.1: `../protocol/configuration/stock-settings.md`, 1 gives the stock's rule 1 as a stored kind 2 entry.
- **Design departs:**
  - 4.3, step 1, and 10, part 2: nothing writes kinds 2 and 4 out as a `.temper/landing.toml`; `temper ctl settings show project-landing` has no `--as-file` and Ask temper's `see settings landing` shows the landing in force and the file it came from, never the stored kinds as a file to propose (`../domain/landing-settings.md`, 1.5; `../protocol/landing-file.md`, 6). Why: dev.fabrig.ai is the one deployment to move, and its owner and operators carry its `landing.toml` at the redeploy, so a write-out would serve no one after it (4.3, step 2). The owner decided, 2026-12-07.
