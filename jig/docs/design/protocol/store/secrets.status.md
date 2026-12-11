# secrets: status

2026-11-29. Where the tree's code lags or departs from [secrets.md](secrets.md).

- **Not yet:** 3, *Kept again at a renewal*: a sign-in's digest is kept once, at its making [in flight: change 39881].

- **Not yet:** 3: When the private map's pending-write table is full at `secrets.queued`, the store stops without naming the bound or failing the refused write and pending writes.
- **Not yet:** 3: Past `secrets.budget`, the private map's refusal stops the store without reporting the bound or answering the refused write's owner.
