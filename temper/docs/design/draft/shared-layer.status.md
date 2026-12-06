# shared-layer: status

2026-12-06. Where the design lags or departs from [shared-layer.md](shared-layer.md).

- **Design lags:**
  - 4: `../client/pages/chat/files.md`, 2.1, *Not attached*, has no file whose name breaks the engine's rule, and 2.2, *Refused*, no unknown outcome apart from a lost request; `../domain/copies/files.md`, 5.2, refuses before anything is sent only a PATH that isn't a readable regular file, not a name breaking the engine's rule, and 5.3 says nothing of a busy read; neither names the shared module.
  - 5.1: no design names one Needs count for both views; 5.2: `../client/tui/pages/README.md`, *The link's state*, says no "Behind".
