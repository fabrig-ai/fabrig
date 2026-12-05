# copy-current: status

2026-12-05. Where the design lags or departs from [copy-current.md](copy-current.md).

- **Design lags:**
  - 2: a copy is replayed only after its own change lands (`../domain/copies/offers.md`, 6); a landing line of its work is news alone (`../domain/copies/following.md`, 3).
  - 3: a prepare fetches its start's contents alone (`../domain/worker/checkouts-prepare.md`, 2 and 3); `../protocol/git-operations.md`, 1.15 runs for a merge job and a prepared head's tree, not a pin.
- **Open:** 6.1, whether a copy follows main at every turn.
