# mcp: status

2026-12-07. Where skein's code lags or departs from [mcp.md](mcp.md).

- **Not yet:**
  - 2 to 6 and 8 to 11: there is no `skein-mcp`: no splitter, no server, no
    routing, answers, refusals, cancels or bounds; smith's
    `smith/crates/smith-protocol-program/src/mcp/json.rs` holds its own
    legacy replies. [in flight: change 37867]
  - 7: 2025-03-26's batches are refused whole. [in flight: change 37869]
  - 12: the decoder's fuzzy sweep, `skein-mcp-tests`. [in flight: change 37870]
