# project-as-code: status

2026-12-07. Where the design lags or departs from [project-as-code.md](project-as-code.md).

- **Design lags:**
  - 2 and 4.3: `../protocol/configuration/settings-kinds.md`, 1 declares kinds 2, 4, 5 and 6 live, each a project's stored setting.
  - 3: `../domain/forge/change/questions.md`, 1 and `../domain/forge/change/README.md`, 1 keep the routes `none` and `up`; `../domain/agent/tools-change.md`, 1 and `../domain/agent/tools-start.md`, 2 take `questions`; `../protocol/way-file.md`, 4.1, 6 and 7.2 and `../domain/ways/README.md`, 3 hold `questions` as a member and its layers; no design says that a change a person requested relays nothing, nor that it asks that person.
  - 4.1: `../domain/landing-settings.md`, 1.1 holds a project's landing as kind 4; `../domain/forge/change/gates.md`, 2 and 3 read a project's rules from kind 2; `../protocol/hooks.md`, 2.3, `../domain/worker/jobs.md` and `../domain/copies/README.md`, 5 read the hooks' ceiling and `live_copies_per_person` from a project's kind 4, and `../protocol/configuration/limit-settings.md`, 2.3 names neither.
  - 4.2: `../domain/landing-settings.md`, 1.4 and `../protocol/ci-file.md` keep kind 5 for a repository with no `ci.toml`.
  - 5: `../domain/forge/temper-dir.md`, 5 keeps the sign-off in kind 4, named by no file of `.temper/`.
  - 6: `../domain/forge/temper-dir.md`, 3 has no revision in force before the first good one, and a start naming a way waits.
  - 7: no page outside How work runs says that a restart waits.
  - 8: `../domain/agent/ask-temper.md`, 1 and 2 read and propose kinds 2, 4, 5 and 6; `../client/pages/settings-workflow.md`, 1 sets kind 6 and links "+ A rule" to Ask temper; `../client/pages/settings.md`, 1 and `../client/pages/settings-proposals.md`, 1 draw the kinds as stored; `../client/ctl/tools-reads.md`, 1 and `../client/ctl/tools-acts.md`, 1 read and set them.
  - 4.1: `../protocol/configuration/stock-settings.md`, 1 gives the stock's rule 1 as a stored kind 2 entry.
- **Design departs:** 7: `by` is read as a change is registered and kept to its end, and a repository's tiers are taken at once, neither at the next train (`../domain/landing-settings.md`, 1.1). A change's way decides its steps from its registration, as running work keeps its way, and tiers go by name after a landing, never by position in a train, so neither needs a train's boundary; the next train still forms by the new `by` for every change registered since. The design of goal next-train, 2026-12-07.
