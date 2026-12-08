# mockup-preview: status

2026-12-08. Where the design lags or departs from [mockup-preview.md](mockup-preview.md).

- **Design lags:** 1: the agent's file notice (`../domain/copies/files.md`, 2) describes handing but not authoring a preview. The browser defers drawing the handed-file row (`../client/pages/chat/files.md`, 7), the terminal's file pane saves only (`../client/tui/pages/copy.md`, 10.1), and the browser has no address for a numbered file (`../client/web/addresses.md`, 1).
- **Design lags:** 2 and 3: the common read and download check already exist (`../client/forge/files.md`, 3). The separate reader, its isolation and recording policy, and the checks for viewing a file without downloading it are not yet designed in `../client/web/serving.md`, 1, `../client/web/journeys-recordings.md`, 1.1, and `../client/pages/chat/files.md`, 4 and 6.
