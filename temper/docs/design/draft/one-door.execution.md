# one-door: execution

2026-11-29. How [one-door.md](one-door.md) gets built. It designs nothing: each goal writes its own design from the draft as it runs, and lands whole, with its own tests. Plans use the focused and fuzzy suites alone, world tests among them; a story of a slow tier that a goal changes is written and compiled, not run; walks come after landing, on the user's word. Main stays redeployable to dev.fabrig.ai at every landing.

## 1. The goals

| Goal | Draft parts | Needs | State |
|---|---|---|---|
| C1, the chat in its own copy: Pair's mechanism ([pair.md](pair.md), 3.1 to 3.8) built as the chat; `[chat]` in `ways.toml` and the stock's; `chat start` with no way; the `chat` charter, the drafter's words folded in; the stock way `land`; `takes`; `deliver` with a way, an offer per way, `task accept`; the chat's agent without `goal` and `change`, and the tiers' chat stories accepting an offer instead | 3.1, 4.1, 4.2, 4.3's `land`, 5's first item, 7, 10 | W4 ([ways.execution.md](ways.execution.md)) | not started; in P1's place ([pair.execution.md](pair.execution.md)) |
| C2, a work's documents: a ref of its own under `refs/temper/`, held as files at a path its brief names, saved by the host at each turn's end, shown in the pane, kept with its record; an offer's documents; a goal's plan as its documents, in `.goal/`'s place | 3.3, 4.1 | C1 | not started; A2's `.goal/` ([any-project.execution.md](any-project.execution.md)) becomes it |
| C3, exits that start work: Hand it over and Milestone from an offer, as the chat's delegates, taking its words and documents; a gathering requested by a task; the person's authority and funds at the accept | 4.2, 4.3, 5 | C2 | not started |
| C4, following: its work's events in its timeline, its decisions where its work's way says `decide`, its suggestion on what reaches its person, its attended state, closing | 6 | C3 | not started |
| C5, the terminal: the launchpad's prompt and rows, a chat's prompts, commands and pane; `/draft` and `/change` go | 3.2, 4.4, 8.1 | C1; the terminal's frames | not started |
| C6, the web: New, the chat's page, Work's rows, Needs you's suggestion | 8.2 | C1; the web's frames | not started |
| C7, Ask temper and the chat handing over to each other | 3.4 | C1 | not started |

## 2. Order

- **Each on the user's approval.**
- **C1 takes P1's place:** P1 hasn't started, and it is the same mechanism with the chat's recipe, charter and exits. Pair's draft folds in this one's sections 3 to 5 and 7 when it next changes.
- **Other plans:** W9's gallery entry for Pair becomes `land`, and W14's New offering the project's ways becomes C6 ([ways.execution.md](ways.execution.md)); A2's `.goal/` becomes C2's documents, and A4's snapshot with no path becomes C3's `documents` ([any-project.execution.md](any-project.execution.md)).
- **C5 and C6 follow their frames** ([one-door.md](one-door.md), section 13), drawn before they start.
