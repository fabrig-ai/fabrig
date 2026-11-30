# file-formats: status

2026-11-27. Where temper's code lags or departs from [file-formats.md](file-formats.md).

- **Not yet:** 4: the engine host's read of a settings file returns no
  notices: a successful read carries its typed call alone
  (`temper-engine-smith`'s settings read). Format 1 has no moves, so no
  notices arise.
- **Not yet:** 7: the frozen fixtures still lie under
  `temper/crates/{temper-client-tools,temper-config-shell,temper-protocol-temper-dir}/formats/`, which the history check names,
  and their readers reach them by path. [in flight: change 25201]
