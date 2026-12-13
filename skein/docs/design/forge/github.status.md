# forge-github: status

2026-12-13. Where skein's code lags or departs from [github.md](github.md).


- **Not yet:** 3: `Items`, an item's comments, `Reviews` and `Remarks`
  sized for their largest row, an item's comments one a page, and a page
  past `answer_bytes` refused, not cut.
- **Not yet:** 13: no live result establishes `app-owner-id-login-type` on
  `GET /app`. The case is present in
  `skein/tests/forge/github/src/cases.rs`; its live observation follows
  landing, as the request limits this plan to focused and fuzzy runs.
  The by-slug read is not evidence for this route.
- **Not yet:** 3: `skip` on `Reviews`, `Remarks` and `PullFiles`.
- **Not yet:** 3: `PullFiles` sized for its largest row, a file
  past what is left refused, not cut; and `sides`, every page reading
  both sides.
- **Not yet:** 13: `base-sha-stays-until-head-push` is no case of the
  conformance yet (`skein/tests/forge/github/src/cases.rs`)
  [in flight: change 40545].
