# one-bad-item: status

2026-12-03. Where the design lags or departs from [one-bad-item.md](one-bad-item.md).

- **Departures:**
  - 2: `jig/docs/design/protocol/store/loads.md`, 1 says a row that does not decode stops the engine. The code stops the store and leaves the process up: the reader is told busy (`jig/crates/jig-domain-core/src/reads.rs`) and the stopped guard drops every later request unanswered (`jig/crates/jig-protocol-store/src/lib.rs`).
  - 2: a read past its bound is answered with an empty page (`jig/crates/jig-protocol-store/src/view.rs`, its `fail`), which a task's erasure can take as its rows gone (`jig/crates/jig-domain-core/src/routing/task/erase.rs`).
- **Design lags:**
  - 2: `loads.md`, 1 stops the engine for a row that does not decode; nothing designs an *unreadable* answer to its reader.
  - 3: no design lists more than the first unreadable row at a start or a rehearsal.
  - 4: `jig/docs/design/protocol/channel/layouts.md`, 5.3 handles a body the engine can't read by closing the channel; the hub resends it after every hello.
  - 5: a resume's kept parts and an answer's parts are dropped as a set when one doesn't read.
