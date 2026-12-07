# project-as-code: status

2026-12-07. Where the design lags or departs from [project-as-code.md](project-as-code.md).

- **Design lags:**
  - 2 and 4.3: `../protocol/configuration/settings-kinds.md`, 1 declares kinds 2, 4, 5 and 6 live, each a project's stored setting.
  - 3: `../domain/forge/change/questions.md`, 1 and `../domain/forge/change/README.md`, 1 keep the routes `none` and `up`; `../domain/agent/tools-change.md`, 1 and `../domain/agent/tools-start.md`, 2 take `questions`; `../protocol/way-file.md`, 4.1, 6 and 7.2 and `../domain/ways/README.md`, 3 hold `questions` as a member and its layers.
  - 4.1: `../domain/landing-settings.md`, 1.1 holds a project's landing as kind 4; `../domain/forge/change/gates.md`, 2 and 3 read a project's rules from kind 2.
  - 4.2: `../domain/landing-settings.md`, 1.4 and `../protocol/ci-file.md` keep kind 5 for a repository with no `ci.toml`.
  - 5: `../domain/forge/temper-dir.md`, 5 keeps the sign-off in kind 4, named by no file of `.temper/`.
  - 7: `../domain/landing-settings.md`, 1.1 and 1.4 and its section 2 take kinds 4 and 5 and `ci.toml` at the next start alone.
  - 8: `../domain/agent/ask-temper.md`, 1 and 2 read and propose kinds 2, 4, 5 and 6; `../client/pages/settings-workflow.md`, 1 sets kind 6 and links "+ A rule" to Ask temper; `../client/pages/settings.md`, 1 and `../client/pages/settings-proposals.md`, 1 draw the kinds as stored; `../client/ctl/tools-reads.md`, 1 and `../client/ctl/tools-acts.md`, 1 read and set them.
  - 4.1: `../protocol/configuration/stock-settings.md`, 1 gives the stock's rule 1 as a stored kind 2 entry.
- **Design departs:**
  - 4.1 and 10, part 3: no start writes a stored cap as an override. dev.fabrig.ai's operators carry it to `forge.hook_timeout_max_ms` and `forge.live_copies_per_person` by hand at its redeploy, the largest where projects differ, with a reason naming them (`../protocol/configuration/limit-settings.md`, 2.3, *A stored departure is carried by hand*). The store opens with the departure kept and unread. Decided by the owner, 2026-12-07: dev.fabrig.ai is the one deployment to move, and its redeploy is theirs.
  - 6: `../domain/forge/temper-dir-stock.md`, 2 runs the stock only where a judgement of the home's tree says why; before any read answers, or while the forge fails each, the home is unread and a start waits, since a forge's failure says nothing of the tree (`ways-temper-dir.md`, 5, *Stock only on a verified absence*; the goal's designer, 2026-12-07). Under the stock, the landing is what a home holding no `.temper/` takes, kinds 2 and 4 while they stand (4.3).
  - 6: under the stock jig's core keeps the project's charter set it holds, the last good revision's, rather than none (`../domain/forge/temper-dir-stock.md`, 3): jig takes a set only above its newest revision and a way's tasks bind at the revision's `number`, so emptying it would need jig to suspend a set; the held words read (the goal's coordinator, 2026-12-07). A jig limit lowered under a set jig holds refuses the start, as jig refuses all data held past a lowered limit, rather than running the stock (`../domain/forge/temper-dir-stock.md`, 2; the goal's coordinator, 2026-12-07).
