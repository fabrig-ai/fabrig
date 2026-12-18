# engine: status

2026-12-18. Where the tree's code lags or departs from [engine.md](engine.md).




- **Not yet:**  a forge with a secret and no listener is handed none and polls, but nothing names it in the log, where the section has it named once: `temper-protocol-records/src/forge.rs`, `access`, leaves the secret out, and `temper-service/src/lib.rs`'s `Note` has no entry for it. 1: a GitHub `Connect` on a clients' listener at port 0 is not refused (`temper-engine-domain-forge/src/connect.rs`, `make`); rows of a forge with no record are not named in the log (`temper-service/src/forge/records.rs`). 3: a removed forge's git identity keeps its grant in jig's accounts: `temper-service/src/forge/gone.rs` takes its values out of temper's identities' table alone, so a Forgejo identity's unbounded grant holds its room in jig's table until a restart.  the idle cost check, an idle span's calls held to a bound computed from the keep's `poll`, backoff and `slow`; the worlds compare history sizes alone.
- **Not yet:** 4: a deleted or suspended installation marks no adoption, nor does a listing that finds a repository left its installation: the root keeps each installation's `suspended` flag (`temper-engine-domain-forge/src/domain.rs`, `Event::Installation`), but no mark on an adoption (`../../domain/forge/adoption.md`, 7).
