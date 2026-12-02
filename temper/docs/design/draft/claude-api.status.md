# claude-api: status

2026-12-02. Where the design lags or departs from [claude-api.md](claude-api.md).

Step 1, sections 2 to 7, is designed: jig's `protocol/configuration-engine.md`, section 1 (a provider's `direct` endpoint) and `jig/docs/design/domain/accounts-sources.md`, 1, and `jig/docs/design/domain/accounts-lists.md`, 1, and `jig/docs/design/domain/accounts-uses.md`, 1.3 (the route by source), `../protocol/setup/init.md`, section 6, `../protocol/configuration/stock.md` (Claude's cache prices, its output at the models' 128,000), `../client/pages/accounts-words.md`, section 1 and skein's `llm/wire.md`, 1.7. Its walk on a real key, after landing (`claude-api.md`, section 9), is `claude-api.execution.md`'s.

- **Design lags:** none for step 1.
- **Design departs:** 5, "The output": the stock's models declare 128,000, not 8,192 (`../protocol/configuration/stock.md`, 6), by the user's rule of 2026-12-02: each declares the largest reply its model allows, unless temper needs less, and then the largest temper allows, and the user lifted temper's own limit to the models' 128,000 the same day. It still bounds thinking and the answer together on the direct route.
- **Open:** 8.2: which of step 2's parts are in v0.1.0, the user's once step 1 has landed.
