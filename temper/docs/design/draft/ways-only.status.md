# ways-only: status

2026-12-04. Where the design lags or departs from [ways-only.md](ways-only.md).

- **Design lags:**
  - 3.2: `../protocol/way-file.md`, 8 and `../protocol/way-gallery.md`: the stock ways are `land`, `hand-it-over` and `milestone`, with no `goal`.
  - 3.3, 4.1, 4.2: `../domain/ways/README.md`, 2: a way fits a start command by its `start` recipe; a start with `--template`, or of `goal start` or `milestone new` in a project with no `ways.toml`, runs with no way; `../protocol/temper-dir.md`, 3.1: `[default]` is a table keyed by `change`, `goal` and `milestone`.
  - 4.3, 4.4: `../client/ctl/ways.md`, 1 and 4: `goal start`, `change start` and `milestone new` take `--way`, `goal start --milestone` adds to a milestone, and `StartWork` carries `command`; `../client/ctl/areas-goals.md`, 1 and `../client/ctl/milestones.md`, 2: their template forms.
  - 5.2, 5.3: `../domain/ways/README.md`, 10 and `../domain/agent/tools-goal.md`, 1 and `../domain/agent/tools-change.md`, 1: a standing role and running work start with `goal` and `change`, and a role with no grant in a project with no `ways.toml` runs as before ways.
  - 5.5: `../domain/red-repairs.md`, 4.3 and 7: a repair goal takes kind 4's `repairs.goal` shape; `../domain/forge/follows.md`, 2: a follow's changes take kind 12's `producer`.
  - 6.3: `../client/ctl/ways.md`, 4: the clients' wire carries a work's way in `task show` alone.
  - 7, 2.4: `../protocol/configuration/settings.md`, 8: the three stock presets; `../protocol/configuration/settings-kinds.md`, 1: kind 7's `way`, `drafts`, `goals` and `changes`, and kind 10; `../client/pages/goal.md`, 3: the start sheet, its ways templates.
  - 2.5, 7: `../domain/forge/drafts.md`, `../client/ctl/areas.md`, 7 and `../client/pages/work.md`, 1: landed drafts and Work's Drafts; `../client/pages/chat/document.md`, 1, `../client/pages/chat/README.md` and `../client/tui/pages/design-session.md`, 1: the design session and its stored draft.
  - 7: `../domain/agent/agents.md`, its opening table: the chats of the old kinds and their `goal` and `change`; `../protocol/setup/playground.md`, 5: the playground's chat delegates its change with `delegate`; `../testing/live-tier.md` and `../testing/process-tier.md`: chat stories started with `chat start --template chat`.
  - 4.5: `../protocol/way-file.md`, 4.4 and 9: `takes` is what a way reads from a chat's offer alone; a project offers at most one landing exit, which no start command fits.
  - 4.5, 4.4: `../client/ctl/ways.md`, 1 and 2: `work start` takes no `--from`, and `way list` marks a landing exit; `../client/ctl/tools-acts.md` and `../client/ctl/areas-forges.md`: `change open`; `../domain/forge/change/opened.md`, 1 to 3: `OpenChange` makes the person's own change of no way.
  - 4.5: `../domain/forge/change/written.md`, 1 and 4: Save makes the person's own change of no way, and a project offering no landing exit gets one too.
  - 4.5, 5.4: `../domain/copies/offers.md`, 2 and 3: a `deliver` naming no way is offered for the landing exit; an offer whose way is gone is offered again in the landing exit; an offer of no way reads as the landing exit's.
- **Design departs:** none.
- **Open:** section 11's two questions: `change open`'s `--into BRANCH`, and the name of Save's pushed branch.
