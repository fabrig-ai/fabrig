# one-door: status

2026-11-29. Where the design lags or departs from [one-door.md](one-door.md).

- **Design lags:**
  - 2, 3.1: [../domain/agent/agents.md](../domain/agent/agents.md), its opening table: a chat holds no copy, its tools are "most", `goal` and `change` among them; section 3: a design session's draft is a document in the store; section 4: the drafter is a charter of its own. Pair's own gaps are [pair.status.md](pair.status.md)'s.
  - 3.2: [../client/tui/pages/launchpad.md](../client/tui/pages/launchpad.md), sections 1, 4 and 7: `/change` and `/draft` start chats of their kinds, and bare words go to Ask temper; [../client/tui/pages/design-session.md](../client/tui/pages/design-session.md), section 1: `/draft WORDS`; [../client/ctl/ways.md](../client/ctl/ways.md), section 1: `chat start` takes `--way`.
  - 3.3: [../client/pages/chat/document.md](../client/pages/chat/document.md), section 1: a design session's draft is a document in the store, and "Start goal…" copies its text into a goal's words; no work has documents in a ref of its own.
  - 4.1, 4.3: no offer names a way, and no `task accept` exists (Pair's `task land` isn't built either).
  - 4.2, 7: [../protocol/way-file.md](../protocol/way-file.md), sections 2 and 8: a way's file has no `takes`, and the stock ways have no `land`; [../protocol/temper-dir.md](../protocol/temper-dir.md), 3.1: `ways.toml` has no `[chat]`.
  - 4.4: a chat's agent delegates with `goal` and `change` ([../domain/agent/tools-goal.md](../domain/agent/tools-goal.md), section 1; [../domain/agent/tools-change.md](../domain/agent/tools-change.md), sections 1 and 2), and the tiers' chat stories call them ([../testing/live-tier.md](../testing/live-tier.md), [../testing/process-tier.md](../testing/process-tier.md)).
  - 5: [../domain/milestones.md](../domain/milestones.md), section 3: a milestone's maker is a party; no gathering is requested by a task.
  - 6: no line of a chat's timeline is its delegate's event, no decision at `decide` is a chat's, and no question carries a chat's suggestion ([../domain/forge/attention.md](../domain/forge/attention.md)); a chat has no attended state.
  - 8: the terminal's and the web's pages draw chats by kind ([../client/tui/pages/chat.md](../client/tui/pages/chat.md); [../client/pages/chat/README.md](../client/pages/chat/README.md), sections 1 and 2).
- **Design departs:** none.
- **Open:** none.
