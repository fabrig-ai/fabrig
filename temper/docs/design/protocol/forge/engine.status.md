# engine: status

2026-12-15. Where the tree's code lags or departs from [engine.md](engine.md).




- **Not yet:** 4: the delivery log's facts are not logged: `Fact::Gap` is dropped, and `Fact::Delivering` and `Fact::LogFailed` are not said (`temper-engine-service-component/src/engine.rs`) [in flight: change 40919].
- **Not yet:**  a forge with a secret and no listener is handed none and polls, but nothing names it in the log, where the section has it named once: `temper-protocol-records/src/forge.rs`, `access`, leaves the secret out, and `temper-service/src/lib.rs`'s `Note` has no entry for it. 1: a GitHub `Connect` on a clients' listener at port 0 is not refused (`temper-engine-domain-forge/src/connect.rs`, `make`); rows of a forge with no record are not named in the log (`temper-service/src/forge/records.rs`). 3: a removed forge's git identity keeps its grant in jig's accounts: `temper-service/src/forge/gone.rs` takes its values out of temper's identities' table alone, so a Forgejo identity's unbounded grant holds its room in jig's table until a restart.  the idle cost check, an idle span's calls held to a bound computed from the keep's `poll`, backoff and `slow`; the worlds compare history sizes alone.
