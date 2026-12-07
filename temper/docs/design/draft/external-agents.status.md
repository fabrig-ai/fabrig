# external-agents: status

2026-12-07. Where the design lags or departs from [external-agents.md](external-agents.md).

- **Design lags:**
  - 3: `temper/docs/design/client/ctl/command-line.md`, 1.1 has no `skill`; `temper/docs/design/protocol/documentation.md`, 6 does not test the skill.
  - 4: skein's design has no MCP layer; smith's `smith/crates/smith-protocol-program/src/mcp/json.rs` holds one of its own, legacy alone, with no lifecycle and no cancel.
  - 5: `smith/docs/design/protocol/programs-claude-code.md`, 1.3 names no MCP version and no cancel.
  - 6, 7: `temper/docs/design/client/ctl/command-line.md`, 1.1 has no `mcp`; `temper/docs/design/client/ctl/README.md`, section 11 names only the engine's endpoint, with sessions.
- **Design departs:**
  - 6.2: `chat attend`, `worker pause`, `worker drain` and `worker resume` send a request that changes things with no key, so they are neither a read nor a keyed act; `temper/docs/design/client/ctl/tools.md`, 1 makes them the shell's, which the draft's list does not name, and `temper/docs/design/client/ctl/command-line.md`, 1.3 keeps them without the lock, since their rows promise one request with no retry. MCP serves none of them, as it serves no row it cannot retry under a key. Decided by the goal's designer, 2026-12-07.
- **Open:** 11: when the engine's `/mcp` comes; authorization flows for an agent with no shell.
