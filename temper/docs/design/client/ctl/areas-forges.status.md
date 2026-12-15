# areas-forges: status

2026-12-15. Where the tree's code lags or departs from [areas-forges.md](areas-forges.md).

- **Not yet:** the whole document, `playground start`: across the engine's restart it neither reconnects nor reads the playground, so a link lost or a key answered unknown ends it `[in flight: change 36819]`.
- **Departs:** the whole document: the `ctl-words` request asks that the owned forge's
  protection warning either prove false and go, or temper do what it asks.
  The warning is true: the bot is a writer and cannot read protection.
  The plan suppresses it at `forge setup` instead, retaining JSON's unknown
  protection and `repository adopt`'s warning. Giving the bot admin would
  let its tokens change protection; reading through the site admin remains
  deferred in `README.md`, section 11.
- **Not yet:** 1: `change show` of a change with no pull request, and every change's head's checks [in flight: change 41041].
