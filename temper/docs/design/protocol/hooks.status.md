# hooks: status

2026-12-16. Where temper's code lags or departs from [hooks.md](hooks.md).

- **Not yet:** 2.1, 2.4 and 4.4: no worker finds or runs `warm`, since the base it warms and the job that updates it (`../draft/warm-bases.md`, sections 3 and 5) are not built; nor do 2.3's `warm` bound, its cut's log line and its time's end apply.
- **Not yet:** 2.3: `temper-protocol-hooks` reads no `[warm]` table, so a `config.toml` naming one is a fault [in flight: change 41437].
