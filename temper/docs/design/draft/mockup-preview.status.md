# mockup-preview: status

2026-12-08. Where the design lags or departs from [mockup-preview.md](mockup-preview.md).

- **Design lags:** 1: `to-hand` already exists, but its brief, cleanup and transfer describe a handoff, not a live directory (`../domain/copies/files.md`, 2 and 4). The browser, `/files` and `temper ctl` need live lists, locators and actions rather than file numbers (`../client/pages/chat/files.md`, 3; `../client/tui/pages/copy.md`, 10.1; `../domain/copies/files.md`, 5.3 and 5.4).
- **Design lags:** 2: `../domain/copies/files.md`, 5.1, reads a kept file from the engine store. There is no replacement scoped read from a connected worker's current or warm workspace (`../domain/worker/checkouts.md`, 1), no negotiation for it (`../protocol/wires.md`, 3), and `../domain/worker/hosted-runs.md`, 1.1 and 1.2, still assigns files with a turn-end sweep.
- **Design lags:** 2 and 3 and 4: `../client/web/addresses.md`, 1, has no published-file reader. Its rendering and response policies, recording exclusion and checks are not yet designed in `../client/web/serving.md`, 1, `../client/web/journeys-recordings.md`, 1.1, and `../client/pages/chat/files.md`, 4 and 6. The switch away from turn-end handoff and read-only compatibility for already committed numbered downloads are not covered by `../domain/copies/files.md`, 8.
