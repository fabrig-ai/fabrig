# external-agents: status

2026-12-06. Where the design lags or departs from [external-agents.md](external-agents.md).

- **Design lags:**
  - 3: `temper/docs/design/client/ctl/command-line.md`, 1.1 has no `skill`; `temper/docs/design/protocol/documentation.md`, 6 does not test the skill.
  - 4: skein's design has no MCP layer; smith's `smith/crates/smith-protocol-program/src/mcp/json.rs` holds one of its own, legacy alone, with no lifecycle and no cancel.
  - 5: `smith/docs/design/protocol/programs-claude-code.md`, 1.3 names no MCP version and no cancel.
  - 6.2: `temper/docs/design/client/ctl/tools.md`, 1 gives a row no reach; ctl's class of a call takes an unkeyed tool for a read.
  - 6, 7: `temper/docs/design/client/ctl/command-line.md`, 1.1 has no `mcp`; `temper/docs/design/client/ctl/README.md`, section 11 names only the engine's endpoint, with sessions.
- **Design departs:** none.
- **Open:** 10: each program's skills folder and form, for `--for`; when the engine's `/mcp` comes; authorization flows for an agent with no shell.
