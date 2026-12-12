# credentials-git-identities: status

2026-12-12. Where the tree's code lags or departs from [credentials-git-identities.md](credentials-git-identities.md).

- **Not yet:** 1: git's token on GitHub is minted for contents alone,
  never with workflows where the installation holds it
  [in flight: change 40358].

- **Not yet:** 1: a removed forge's grant is not withdrawn from jig's accounts: `temper-service/src/forge/gone.rs` takes its values out of temper's identities' table alone, so a Forgejo identity's unbounded grant holds its room in jig's table until a restart, and a forge made later may find none.
- **Not yet:** 1: when the worker's git identity table reaches `peer.forges` distinct numbers, the worker drops a grant for a new number and increments its undecodable-value count without answering or faulting the link. Later git operations that need the missing value fail `Broken`.
