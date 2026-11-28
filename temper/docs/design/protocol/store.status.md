# store: status

2026-11-28. Where temper's code lags or departs from [store.md](store.md).

- **Not yet:** 2: tag 15's rows are never erased early to make room for
  a newer request, and only one expired row goes per request [in flight:
  change 9150].

- **Not yet:** 2: family 41, `LandedDraft`, neither kept nor read
  [in flight: change 663].
- **Not yet:** 2: family 42, `Follow`, a follow's record [in flight: change 105].

- **Not yet:** 2: the `Change` row's `follows` [in flight: change 99].




- **Not yet:** 2: family 22 `Delivery` (no `Key` or `Stored` variant); family 30 `LandingLog`'s trailers and tier verdicts, until `../domain/after-landing.md`, sections 6, 8 and 9 need them; the families of findings, `Finding`, `Mark` and `QaPass`.
- **Design departs:** 2, from the request `ui-away` of 2026-11-05, decided by its plan's cut: `Away` keeps `off` where the request has `on`, and `Decided` keeps `party`, a field it doesn't name (`../domain/forge/attention.status.md`, 4 and 5).
- **Not yet:** 2: family 3's `Hold` has no `dot_goal` [in flight: change 22942].
- **Not yet:** 2: the change's row has no `source`, `source_head` or `prepared_base` [in flight: change 22946].
- **Not yet:** 2: the change's row has no `goal_base_released`, and its holds no `GoalBase` [in flight: change 22950].
- **Not yet:** 2: family 54, `GoalPlan`, a goal's plan [in flight: change 22951].
