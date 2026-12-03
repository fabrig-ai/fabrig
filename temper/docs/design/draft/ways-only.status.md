# ways-only: status

2026-12-03. Where the design lags or departs from [ways-only.md](ways-only.md).

- **Design lags:**
  - 3.3: `../domain/ways/README.md`, 2 and 10: a start of a template, or a role's call in a project whose home holds no `ways.toml`, runs with no way.
  - 5.2, 5.3: `../domain/ways/README.md`, 10 and `../domain/agent/tools-goal.md`, 1 and `../domain/agent/tools-change.md`, 1: a standing role and running work start with `goal` and `change`, and a role with no grant in a project with no `ways.toml` runs as before ways.
  - 6.3: `../client/ctl/ways.md`, 4: the clients' wire carries a work's way in `task show` alone.
  - 7, 2.4: `../protocol/configuration/settings.md`, 8: the three stock presets; `../protocol/configuration/settings-kinds.md`, 1: kind 7's `way`, `drafts`, `goals` and `changes`, and kind 10; `../client/pages/goal.md`, 3: the start sheet, its ways templates.
  - 2.5, 7: `../domain/forge/drafts.md`, `../client/ctl/areas.md`, 7 and `../client/pages/work.md`, 1: landed drafts and Work's Drafts; `../client/pages/chat/document.md`, 1, `../client/pages/chat/README.md` and `../client/tui/pages/design-session.md`, 1: the design session and its stored draft.
  - 7: `../domain/agent/agents.md`, its opening table: the chats of the old kinds and their `goal` and `change`; `../protocol/setup/playground.md`, 5: the playground's chat delegates its change with `delegate`; `../testing/live-tier.md` and `../testing/process-tier.md`: chat stories started with `chat start --template chat`.
- **Design departs:**
  - 5.1, 6.3 and 9: a chat starts by its own request on the clients' wire, `StartChat`, not through `StartWork` (`../domain/copies/README.md`, 6; `../client/ctl/ways.md`, 4), since a `StartWork` with no `command` can't say it starts a chat, and 3.1 and 8 keep the chat's own door; and a client of the build before is refused at its hello, as at every change of the clients' wire's layout (`../protocol/wires.md`, 9), so no engine reads its `command` to ignore it. The goal's designer, 2026-12-03.
  - 9: fabrig's own `ways.toml` drops `[default]` and lists `goal` first in `offer`, its default its first offered way under both builds, rather than naming `default`: the build dev.fabrig.ai runs refuses a `default` that isn't a table, at its check before landing too (`../protocol/temper-dir.md`, 10). `default = "goal"` is written once dev.fabrig.ai runs a build that reads it. Task 31919, the goal's requester, 2026-12-03.
  - 5.5: a repair refuses a way whose start is a gathering or a person (`../domain/red-repairs.md`, 4.2 and 4.3), where the draft starts the way named: jig admits a gathering only as a party's root, while a repair's work is the triager's delegate, and a person is asked by an escalation (`../domain/escalations.md`), so routing findings to either would judge nothing a repair landed. The goal's designer, 2026-12-03.
  - 9: kind 4's `repairs.goal` leaves the store's and the client wire's texts with no tombstone (`../domain/red-repairs.md`, 8), where the draft keeps one: a record takes none (`skein/docs/design/data/codec/README.md`, 3), and no layout dev.fabrig.ai runs holds kind 4's `repairs` (`temper/tests/codecs/deployed/`), so no plan toward one needs it. Kind 12's `producer` keeps its tombstone. The goal's designer, 2026-12-03.
- **Open:** none.
