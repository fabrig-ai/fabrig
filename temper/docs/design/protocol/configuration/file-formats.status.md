# file-formats: status

2026-12-01. Where temper's code lags or departs from [file-formats.md](file-formats.md).

- **Not yet:** 9: a settings file's newest format is 1, with no gone moves for kind 4's `merge_job`, `close_job` and `check_timeout_ms` (`temper-settings-form/src/fields/formats.rs`) [in flight: change 28947].

- **Not yet:** 4: the engine host's read of a settings file returns no
  notices: a successful read carries its typed call alone
  (`temper-engine-smith`'s settings read). Format 1 has no moves, so no
  notices arise.
