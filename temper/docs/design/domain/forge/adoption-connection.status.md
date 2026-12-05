# adoption-connection: status

2026-12-05. Where the tree's code lags or departs from [adoption-connection.md](adoption-connection.md).

- **Not yet:** 1: the forge removal without a box must not wait for a group removal. [in flight: change 35061]

- **Not yet:** 1, "What waits on it": a change's step on a forge not connected reads all the same, and a read of its step answered `NotConnected` holds the change `ResourceRefused` (`temper-engine-domain-forge/src/domain/admission.rs`, `read_failed`), never stepped again on `Connected`.
