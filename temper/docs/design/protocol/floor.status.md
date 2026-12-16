# floor: status

2026-12-16. Where temper's code lags or departs from [floor.md](floor.md).

- **Not yet:** 6: the deployed layouts' guard and the builds' texts still sit in `temper-codecs-world`, under `temper/tests/codecs/deployed/`. [in flight: change 41647]
- **Not yet:** 6: the guard doesn't hold the client's kept records: it reads the families of the production owner sets alone, so the deployed client-view text it keeps is pinned by digest but never compared with the client's current codec.
