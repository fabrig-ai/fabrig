# client-bounds: status

2026-12-02. Where the design lags or departs from [client-bounds.md](client-bounds.md).

- **Design lags:**
  - 2: `jig/crates/jig-client-protocol-wire/schema/client-v45.schema`'s header says `Charter.alternatives` is narrowed by `rows`, "capped at 16"; `jig/crates/jig-client-protocol-link/src/limits.rs` narrows it and `Overlay.alternatives` so.
  - 3: no design says which receiving bounds a client may narrow below what the engine admits, and nothing checks it.
  - 4: `jig/docs/design/protocol/client/versions.md`, 1, and `jig/docs/design/client/domain/client/watches.md`, 2, drop the stream for any record refused for a bound.
