# opening-owners: status

2026-12-16. Where the tree's code lags or departs from [opening-owners.md](opening-owners.md).

- **Not yet:** 1: `OwnerSets::prepare` parses through a loop of its own, not skein's `schema::prepare`, so its schemas keep no family fingerprint. [in flight: change 41572]
