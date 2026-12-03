# client-bounds: status

2026-12-03. Where the design lags or departs from [client-bounds.md](client-bounds.md).

- **Design lags:**
  - 4: `jig/docs/design/protocol/client/versions.md`, 1, and `jig/docs/design/client/domain/client/watches.md`, 2, drop the stream for any record refused for a bound.
- **Design departs:**
  - 3: a narrowing may also say it bounds what the client alone sends, a member only the client's own requests carry in a record the engine never sends (jig's `client/domain/client/README.md`, 11), beside the draft's two: an engine bound it covers, or a window's rows. The rule is about what a client receives, and jig's link keeps one set of wire bounds for what it sends and what it reads; an engine figure says nothing of what a client chooses to send. The goal's designer, 2026-12-03.
