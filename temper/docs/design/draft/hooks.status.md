# hooks: status

2026-12-01. Where the design lags or departs from [hooks.md](hooks.md).

- **Design departs:**
  - 3.3: temper's conventions name the hooks directory, `.temper/hooks`, whose `deliver` and `finish` smith takes as the check for each moment, rather than a path for each (smith's `protocol/charter.md`, section 2; `../protocol/hooks.md`, 4.1). A moment's hook is named for smith's own tool, so the directory says both, and the rule by repository needs the directory anyway. Decided by goal 20277's designer, 2026-11-27, keeping the draft's intent where its letter names two paths.
  - 3.4: `.temper/hooks/config.toml` is read as a subset of TOML, headers and `timeout_seconds = N` lines with comments, and any other form, valid TOML or not (a dotted key, an inline table, `1_800`), is the hook's failure as a file that doesn't parse, named with its line (`../protocol/hooks.md`, 2.3 and 6). The worker reads it in its own steps, with no TOML library there, and a form it refuses is never misread. Decided by goal 20452's designer, 2026-11-27, keeping the draft's file, tables and key.
- **Open:**
  - `JobSpec`'s `find` stays, the one part of the hooks' build kept so that it meets the build dev.fabrig.ai runs: that build's worker finds a merge or close job's hook only where the spec sets it (`../protocol/wires.md`, 8; `../protocol/hooks.md`, 5 and 7). It goes in a later pass, on the user's word, once dev.fabrig.ai runs a build whose worker finds those hooks by the job's kind.
  - `ways-temper-dir.md`, 4, and `ways.md`, 10 and 11, point to this draft for hooks instead of the first pass's three hooks, `close` run from the landing branch's tip where its refusal holds a landing, fallback by moment, and hooks after `.temper/`'s guarded read. On the user's word (2026-11-27), the remaining ways follow-up waits for its next pass: the goal's charter still calls a catch-up without a merge job refused at the call (`../protocol/hooks.md`, 7).
