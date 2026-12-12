# after-landing: status

2026-12-12. Where temper's code lags or departs from [after-landing.md](after-landing.md).

- **Not yet:** 9, the red rows' link and *`read_ci` reads a judged
  landing's job attempts*; 12, *a red's job attempts*: a red row's link
  is empty and no row names a tier's job attempt [in flight: change 39936]
- **Not yet:** 9, *`read_ci what=tests` reads named outcomes*; 12,
  *named outcomes*, its outcomes: `read_ci` has no `what=tests` [in flight: change 39937]
- **Not yet:** 12, *named outcomes*, the triager's story with `read_ci`
  alone [in flight: change 39938]
- **Departs:** 9, *`read_ci` reads a judged landing's job attempts*:
  where the gate's and red rows leave no room for the row counting the
  attempts left out, the answer leaves the count out too, rather than
  displace a gate or red row or pass the answer's bound
  (`temper-engine-domain-forge-vocabulary/src/checks.rs`).

- **Not yet:** 5.2, 11: the suspects' rule and a
  red's pause, no member of `[landing]` yet (`landing-settings.md`, 1.1, and its status):
  every red range is probed (`temper-engine-domain/src/translate.rs`),
  and no red pauses its repository. 6: a cleared verdict is news to no
  goal, only a red one (`after-landing.md`, section 7); and a cleared verdict after the bound, or
  after a verifying change is cancelled, reaches no goal. 8: no trailers in landing news; no `landing list
  --newer-than`.
  12: the stories of a documentation landing cleared at once by its
  receipt and of the late red kept for findings; by turn, only a change
  waiting for main's tier and its cleared result naming its run, the
  rest running under queue alone
  (`tests/engine/domain/tests/suite/forge_routes/`).
