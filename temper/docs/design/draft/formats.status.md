# formats: status

2026-12-01. Where the design lags or departs from [formats.md](formats.md).

- **Design lags:** none.
- **Design departs:**
  - 8: a settings file's items are converted by the settings file's own moves, recorded by `FIELDS`' shape and member (`../client/ctl/tools-acts.md`, 1; `../protocol/configuration/file-formats.md`, 3), not as the store converts a value from the layouts a release keeps: a settings file is ctl's own JSON, not the store's encoding, and a release keeps no layout older than dev.fabrig.ai runs ([archive/layouts-both-ways.md](archive/layouts-both-ways.md), 7.4), which would end a file's reading at the deployment's floor against sections 1 and 5. A settings file kept in a repository still applies after a release that reshapes a kind. The goal's designer decided, 2026-11-27, keeping sections 1 and 5.
  - 4: a key records its moves alone, and its format is the format of the move that made it, or 1 (`../protocol/configuration/file-formats.md`, 3), rather than each key recording the format it came in: an addition moves no format, so the number it would record says nothing a move doesn't. The goal's designer decided, 2026-11-27.
  - 5: `temper.toml`'s moved names, `temper.json`'s members (`../protocol/configuration/file.md`, 3.3), stay refused with their words rather than read: none was a key of any format of `temper.toml`, so none is an older file's key, and section 5 refuses an unknown key at every format. The goal's designer decided, 2026-11-27.
  - 4 and 5: until temper's first release no file's format moves, and a key whose feature goes is unknown at format 1, refused as any unknown key is, rather than ignored with a line naming the release that took it away: a format is shipped once a release reads it, and none has been released (`../protocol/configuration/file-formats.md`, 3 and 9). So a settings file's format 2, which took away kind 4's `merge_job`, `close_job` and `check_timeout_ms`, is format 1 again, and its frozen fixtures are format 1's. The user decided, 2026-12-01: format 1 had no reader but us.
- **Open:** 11: smith's `config.toml`; how long a format keeps reading once temper is released.
