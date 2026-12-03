# file-formats: status

2026-12-03. Where temper's code lags or departs from [file-formats.md](file-formats.md).


- **Not yet:** 4: the engine host's read of a settings file returns no
  notices: a successful read carries its typed call alone
  (`temper-engine-smith`'s settings read). Format 1 has no moves, so no
  notices arise.
- **Departs:** 7: the check lets two named sets of edits through, each
  matched in full on its own. `tests/boundary/src/formats.rs` names
  each edit by its path under temper-client-tools' `formats/settings/`
  and the SHA-256 of its bytes at the base and in the tree, or gone.
  The first is section 9's fold: each file of `settings/1/` it rewrites,
  and each file of `settings/2/`, gone. Goal 29195's designer decided
  this on 2026-12-01: a marker or a pinned commit would let any edit
  through while it held. The second rewrites item 20 of
  `settings/1/sets.json`, replacing `producer` with `"way": "change"`.
  The owner decided this on 2026-12-03: no release has shipped
  format 1 (3), and `producer` is refused as an unknown member.
  Once main holds a set's edits, later bases no longer hold its before
  bytes and it matches nothing. An edit that no matching set names is
  refused.
