# one-door: execution

2026-11-29. How [one-door.md](one-door.md) gets built. It designs nothing: each goal writes its own design from the draft as it runs, and lands whole, with its own tests. Plans use the focused and fuzzy suites alone, world tests among them, with focused checks for each race and restart a goal's part names; a story of a slow tier that a goal changes is written and compiled, not run; walks come after landing, on the user's word. Main stays redeployable to dev.fabrig.ai at every landing, and no goal leaves a person without a way to start what the one before it offered.

## 1. The goals

| Goal | Draft parts | Needs | State |
|---|---|---|---|
| C1, the chat in its own copy: Pair's mechanism ([pair.md](pair.md), 3.1 to 3.8) built as the chat; `[chat]` in `ways.toml` and the stock's; `chat start` with no way; the `chat` charter, the drafter's words folded in; the stock way `land` and a landing exit by its recipe; `takes`; `deliver` with a way, an offer per way, pinned with its receipt, `task accept` keyed and fenced, refused at a changed recipe; the chat's agent keeps `goal` and `change` until C3 | 3.1, 4.1, 4.2, 4.3's landing exit, 5's first item, 7, 10 | W4 ([ways.execution.md](ways.execution.md)) | not started; in P1's place ([pair.execution.md](pair.execution.md)) |
| C2, a work's documents: a ref of its own under `refs/temper/`, held as bounded regular files at a path its brief names, written by the host alone under a lease at each turn's end, read by a goal's changes at the goal's commit, shown in the pane, kept with its record; an offer's documents' pin; on both forges, checked: fetching and writing such a ref, whether it fires push events or CI, and a file's link by commit | 3.3, 4.1 | C1 | not started; A2's `.goal/` ([any-project.execution.md](any-project.execution.md)) becomes it, and A3's words name the documents' path |
| C3, exits that start work: Hand it over and Milestone from an offer, as the chat's delegates, taking its words, documents and `branch`; the accept's edge, its live authority check and its reservation from the person's funds; a gathering requested by a task, its goals cut in the offer; a draft the guide keeps in the repository landed by the landing exit before the milestone that cites it; a close moving the live work's requester to the person; the chat's agent without `goal` and `change`, and the tiers' chat stories accepting an offer instead | 3.3's last items, 4.2, 4.3, 5, 6's close | C2 | not started |
| C4, following: its work's events in its timeline, its answers where the strictest class is `decide`, bound to the question, its suggestion on what reaches its person, once, its attended state | 6 | C3 | not started |
| C5, the terminal: the launchpad's prompt and rows, a chat's prompts, commands and pane; `/draft` and `/change` go | 3.2, 4.4, 8.1 | C3 for the exits, C2 and C4 for the documents, rows and suggestions; the terminal's frames | not started |
| C6, the web: New, the chat's page, Work's rows, Needs you's suggestion | 8.2 | as C5; the web's frames | not started |
| C7, Ask temper and the chat handing over to each other | 3.4 | C1 | not started |

## 2. Order

- **Each on the user's approval.**
- **C1 takes P1's place:** P1 hasn't started, and it is the same mechanism with the chat's recipe, charter and exits. Pair's draft folds in this one's sections 3 to 5 and 7 when it next changes.
- **Other plans:** W9's gallery entry for Pair becomes `land`, and W14's New offering the project's ways becomes C6 ([ways.execution.md](ways.execution.md)); A2's `.goal/` becomes C2's documents, A3's words name their path, and A4's chat snapshot becomes C3's `documents`, while A4's goal started from words on the web stays its own ([any-project.execution.md](any-project.execution.md)).
- **C5 and C6 follow their frames** ([one-door.md](one-door.md), section 13), drawn before they start.
