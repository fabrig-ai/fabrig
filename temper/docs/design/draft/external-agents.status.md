# external-agents: status

2026-12-07. Where the design lags or departs from [external-agents.md](external-agents.md).

- **Design lags:**
  - 3: `temper/docs/design/client/ctl/command-line.md`, 1.1 has no `skill`; `temper/docs/design/protocol/documentation.md`, 6 does not test the skill.
  - 5: `smith/docs/design/protocol/programs-claude-code.md`, 1.3 names no MCP version and no cancel.
  - 6, 7: `temper/docs/design/client/ctl/command-line.md`, 1.1 has no `mcp`; `temper/docs/design/client/ctl/README.md`, section 11 names only the engine's endpoint, with sessions.
- **Design departs:**
  - 4.4: `structuredContent` at 2025-06-18 and 2025-11-25 is written only where the answer's is an object, as those revisions' schemas type it; 2026-07-28 takes any value (`skein/docs/design/net/mcp.md`, 6.2). The goal's designer, 2026-12-07.
  - 4.5: a blank line is no message and is answered nothing, not `-32700`, so that a host framing lines at CR as well as LF meets no refusal at a CRLF line end, as smith's server skips one today (`skein/docs/design/net/mcp.md`, 2). The goal's designer, 2026-12-07.
  - 6.2: `chat attend`, `worker pause`, `worker drain` and `worker resume` send a request that changes things with no key, so they are neither a read nor a keyed act; `temper/docs/design/client/ctl/tools.md`, 1 makes them the shell's, which the draft's list does not name, and `temper/docs/design/client/ctl/command-line.md`, 1.3 keeps them without the lock, since their rows promise one request with no retry. MCP serves none of them, as it serves no row it cannot retry under a key. Decided by the goal's designer, 2026-12-07.
- **Open:** 11: when the engine's `/mcp` comes; authorization flows for an agent with no shell.
