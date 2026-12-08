# chat-files: status

2026-12-07. Where the design lags or departs from [chat-files.md](chat-files.md).

- **Design lags:**
  - 7, *The terminal*: the host reads `/send PATH` and can answer a save (`../client/tui/host.md`, 1, *A chat's files*). The command menu, guided path box, attachment feedback, separate `/files` pane, reply hints and startup download directory are not designed there yet. The future pane in `../client/tui/pages/copy.md`, 12, still puts handed files beside the diff; 7 keeps them separate.
  - 3, 4, 5 and 7: the common page's mechanics (`../client/pages/chat/files.md`, 2 and 3) and browser picking and saving (its 4.1) are designed, not the browser's drawing. The pages still lack the conversation's sent and handed lines and the words for files that never reached a closed chat (`../domain/copies/files.md`, 3.6 and 4.2).
  - 10, *Later, the clients' drawing*: the terminal's and the browser's stories of a file sent and downloaded wait for those pages.
- **Design departs:**
  - 4, *Into the workspace*, and 6, *The worker's link*: the assignment names the waiting files, never their bytes, and prepare fetches their pieces from the engine on the worker's link, then tells it the workspace has them (`../domain/copies/files.md`, 3.4). Carried whole, 4 MiB more in each slot's assignment would grow each slot's share of the link's u32 cap, which sizes the stock's `fleet.slots`, 40 and nearly full (jig's `protocol/limits.md`, 3); pieces fit the frames the link has. The worker's tell is the one sure word that a workspace has them, since no record of a run's start reaches temper's engine; it names the files, so the engine keeps no record of them by attempt. The goal's designer, 2026-12-05.
  - 6, *a waiting file's pieces*: read as 4 has it, a file not whole an hour after its start is dropped, and a whole one waits until a workspace has it or its chat closes (`../domain/copies/files.md`, 3.1), since 4 keeps a waiting file until a run's workspace has it. The goal's designer, 2026-12-05.
