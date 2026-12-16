# kinds: status

2026-12-16. Where temper's code lags or departs from [kinds.md](kinds.md).

- **Not yet:** 7: `setup` names a setup under temper-qa-tool's directory compiled in from `CARGO_MANIFEST_DIR`, and takes no root. [in flight: change 41367]
- **Design departs:** 7: from QA pass 64's request 1
  (`../../../development/qa/requests/pass-64-1.md`), decided by its goal's cut:
  the request asks to move `so-asked` into the catalogue. Instead, the goal
  copied it byte for byte into `temper/crates/temper-qa-tool/setups/so-asked/`
  and kept the old copy in
  `temper/docs/development/qa/requests/pass-64-1/setups/so-asked/` because the
  delivery check refuses to remove files the base's last merge brought.
  QA restores only the catalogue's copy.
