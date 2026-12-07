# external-agents: status

2026-12-07. Where the design lags or departs from [external-agents.md](external-agents.md).

- **Design lags:**
  - 3: `temper/docs/design/client/ctl/command-line.md`, 1.1 has no `skill`; `temper/docs/design/protocol/documentation.md`, 6 does not test the skill.
  - 4: skein's design has no MCP layer; smith's `smith/crates/smith-protocol-program/src/mcp/json.rs` holds one of its own, legacy alone, with no lifecycle and no cancel.
  - 5: `smith/docs/design/protocol/programs-claude-code.md`, 1.3 names no MCP version and no cancel.
  - 6.2: `temper/docs/design/client/ctl/tools.md`, 1 gives a row no reach; ctl's class of a call takes an unkeyed tool for a read.
- **Design departs:**
  - 6.5: `temper/docs/design/client/ctl/mcp.md`, 6 answers ctl's text, or, when a call sets `json: true`, ctl's JSON in its place, as `--json` does, never both: Codex 0.174.0 gives its model the serialized `structuredContent` in place of the text whenever both come, so its model would never read ctl's text or its next steps as calls; and both from one run would thread a third form through every tool's rendering, for no program that reads both. Taken by ctl-mcp's designer, 2026-12-07, within the goal's standing choices.
  - 6.3: `help` takes at most one of `tool`, `page` and `search` (`temper/docs/design/client/ctl/mcp.md`, 4), since the draft's row serves none of them too.
  - 6.8: no answer is cut: the answer bound is set from ctl's worst rendering, so no answer passes it (`temper/docs/design/client/ctl/mcp.md`, 9).
- **Open:** 11: when the engine's `/mcp` comes; authorization flows for an agent with no shell.
