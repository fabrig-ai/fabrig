# mockup-preview: status

2026-12-08. Where the design lags or departs from [mockup-preview.md](mockup-preview.md).

- **Design lags:** 1: the workspace has directories for received and handed files, not a local published directory or its link prefix (`../domain/copies/files.md`, 2). Neither `../client/pages/chat/files.md`, 3, nor `../client/tui/pages/copy.md`, 10.1, gives the person an act on a workspace-file link.
- **Design lags:** 2: `../domain/copies/files.md`, 5.1, reads a kept file from the engine store. There is no separate scoped read from a connected worker's current or warm workspace (`../domain/worker/checkouts.md`, 1).
- **Design lags:** 2 and 3 and 4: `../client/web/addresses.md`, 1, has no published-file reader. Its rendering and response policies, recording exclusion and checks are not yet designed in `../client/web/serving.md`, 1, `../client/web/journeys-recordings.md`, 1.1, and `../client/pages/chat/files.md`, 4 and 6.
