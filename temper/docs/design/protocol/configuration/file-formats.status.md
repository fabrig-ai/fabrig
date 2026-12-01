# file-formats: status

2026-12-01. Where temper's code lags or departs from [file-formats.md](file-formats.md).


- **Not yet:** 4: the engine host's read of a settings file returns no
  notices: a successful read carries its typed call alone
  (`temper-engine-smith`'s settings read). Format 1 has no moves, so no
  notices arise.
- **Not yet:** 1, 2 and 9: a settings file's newest format is still 2, its three gone moves read at format 1 with their notices, a settings file is rendered with `"format": 2`, `settings/2/` still holds format 2's fixtures beside format 1's, and the frozen-fixture check refuses the fold [in flight: change 29274].
- **Departs:** 7: the check lets section 9's fold through as one set of
  edits it names in `tests/boundary/src/formats.rs`, each a fixture's
  path under temper-client-tools' `formats/settings/` with the SHA-256
  of its bytes at the base and of its bytes in the tree, or gone: each
  file of `settings/1/` the fold rewrites, and each file of
  `settings/2/`, gone. It passes them only together, where the base
  holds every one's bytes before and the tree makes every one, and
  refuses any other change of a landed fixture as before. Once main
  holds the fold no base holds its bytes before, so the set matches
  nothing and every later edit is refused. Decided by goal 29195's
  designer, 2026-12-01, keeping the freeze for every other edit: a
  marker or a pinned commit would let any edit through while it held.
