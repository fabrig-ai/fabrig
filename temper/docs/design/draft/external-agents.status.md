# external-agents: status

2026-12-07. Where the design lags or departs from [external-agents.md](external-agents.md).

- **Design lags:**
  - 5: `smith/docs/design/protocol/programs-claude-code.md`, 1.3 names no MCP version and no cancel.
- **Design departs:**
  - 4.4: `structuredContent` at 2025-06-18 and 2025-11-25 is written only where the answer's is an object, as those revisions' schemas type it; 2026-07-28 takes any value (`skein/docs/design/net/mcp.md`, 6.2). The goal's designer, 2026-12-07.
  - 4.5: a blank line is no message and is answered nothing, not `-32700`, so that a host framing lines at CR as well as LF meets no refusal at a CRLF line end, as smith's server skips one today (`skein/docs/design/net/mcp.md`, 2). The goal's designer, 2026-12-07.
  - 6.2: `chat attend`, `worker pause`, `worker drain` and `worker resume` send a request that changes things with no key, so they are neither a read nor a keyed act; `temper/docs/design/client/ctl/tools.md`, 1 makes them the shell's, which the draft's list does not name, and `temper/docs/design/client/ctl/command-line.md`, 1.3 keeps them without the lock, since their rows promise one request with no retry. MCP serves none of them, as it serves no row it cannot retry under a key. Decided by the goal's designer, 2026-12-07.
  - 6.5: `temper/docs/design/client/ctl/mcp.md`, 6 answers ctl's text, or, when a call sets `json: true`, ctl's JSON in its place, as `--json` does, never both: Codex 0.174.0 gives its model the serialized `structuredContent` in place of the text whenever both come, so its model would never read ctl's text or its next steps as calls; and both from one run would thread a third form through every tool's rendering, for no program that reads both. Taken by ctl-mcp's designer, 2026-12-07, within the goal's standing choices.
  - 6.3: `help` takes at most one of `tool`, `page` and `search` (`temper/docs/design/client/ctl/mcp.md`, 4), since the draft's row serves none of them too.
  - 6.8: no answer is cut: the answer bound is set from ctl's worst rendering, so no answer passes it (`temper/docs/design/client/ctl/mcp.md`, 9).
- **Open:** 11: when the engine's `/mcp` comes; authorization flows for an agent with no shell.
