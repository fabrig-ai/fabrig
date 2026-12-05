# chat-files: status

2026-12-05. Where the design lags or departs from [chat-files.md](chat-files.md).

- **Design lags:**
  - 2: a chat's workspace holds its repositories and its documents alone (`../domain/documents/README.md`, 3); the brief names no other directory.
  - 3: a run's end saves the copy and the documents alone (`../domain/worker/hosted-runs.md`, 1.2); nothing takes a file to the engine or keeps it there.
  - 4: nothing sends a file to a chat; a copy's holdings are a repair, unsaved documents and a work line (`../domain/copies/holdings.md`, 2); a run's assignment carries no waiting files (`../domain/worker/hosted-runs.md`, 1.1).
  - 5: no read serves a file's bytes from the engine, and `temper ctl` has no `task file`.
  - 6: none of these bounds is a limit of temper's stock.
  - 7: the terminal's and the web's chat pages draw no files (`../client/tui/pages/copy.md`): its pane, opened by Ctrl-o alone, holds the copy's changes, and a turn's row in the conversation names the copy's changed files alone (10; 12, *Files between a chat and its person*); skein's file picker part waits for its first application (skein's `ui/web/README.md`, 12).
- **Open:** 12.1 to 12.3.
