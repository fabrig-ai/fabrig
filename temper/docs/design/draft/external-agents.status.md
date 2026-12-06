# external-agents: status

2026-12-06. Where the design lags or departs from [external-agents.md](external-agents.md).

- **Design lags:**
  - 3: `temper/docs/design/client/ctl/command-line.md`, 1.1 has no `skill`; `temper/docs/design/protocol/documentation.md`, 6 does not test the skill.
  - 4: skein has no MCP layer; smith's `smith/crates/smith-protocol-program/src/mcp/json.rs` holds one of its own, legacy alone.
  - 5: `smith/docs/design/protocol/programs-claude-code.md`, 1.3 names no MCP version, and smith serves legacy alone.
  - 6, 7: `temper/docs/design/client/ctl/README.md`, section 11 names only the engine's endpoint; `temper/docs/design/client/ctl/command-line.md`, 1.1 has no `mcp`.
- **Design departs:** none.
- **Open:** 10: which tools the MCP server lists; where the skill goes and Codex's form; when the engine's `/mcp` comes.
