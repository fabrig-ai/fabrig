# areas-forges: status

2026-11-30. Where the tree's code lags or departs from [areas-forges.md](areas-forges.md).

- **Not yet:** 1, `forge link-client` and `forge link`: no such tools
  [in flight: change 27120].
- **Not yet:** 1, `forge link-client` and `forge link`: refused not
  offered, they print `not offered` alone, not that the link isn't
  offered on that forge yet [in flight: change 27291].


- **Departs:** the whole document: the `ctl-words` request asks that the owned forge's
  protection warning either prove false and go, or temper do what it asks.
  The warning is true: the bot is a writer and cannot read protection.
  The plan suppresses it at `forge setup` instead, retaining JSON's unknown
  protection and `repository adopt`'s warning. Giving the bot admin would
  let its tokens change protection; reading through the site admin remains
  deferred in `README.md`, section 11.
