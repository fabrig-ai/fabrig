# areas-forges: status

2026-12-01. Where the tree's code lags or departs from [areas-forges.md](areas-forges.md).

- **Not yet:** 1: `change show` prints no `wait:` line for the change task's own `sign-off` wait, and prints `queued: place N` for a change waiting out of its queue for a sign-off, which holds no place; its digest doesn't move as that wait comes [in flight: change 29289].
- **Not yet:** 1: `change show` prints no sign-offs, neither the `signed:` lines nor the JSON's `signed` list [in flight: change 29290].


- **Departs:** the whole document: the `ctl-words` request asks that the owned forge's
  protection warning either prove false and go, or temper do what it asks.
  The warning is true: the bot is a writer and cannot read protection.
  The plan suppresses it at `forge setup` instead, retaining JSON's unknown
  protection and `repository adopt`'s warning. Giving the bot admin would
  let its tokens change protection; reading through the site admin remains
  deferred in `README.md`, section 11.
