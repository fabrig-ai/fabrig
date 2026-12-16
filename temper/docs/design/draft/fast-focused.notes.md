# fast-focused: the reasons behind it

The reasons behind `fast-focused.md`, from a chat with the user, 2026-12-16 (task 41439).

- **The ask:** an assessment of temper's focused suite at the gate, whether it has "low-hanging fruits that
  could make it faster (perhaps there are a few bottlenecks that we pay for in many tests or similar
  things)". The measurements and profiles are `temper/docs/development/focused-suite-2026-12-16.md`.
- **The costliest tests, theirs to question:** "what do they really buy us?", "do we need them?", "can we get
  most of their benefits with dramatically lower cost?". The reading: none is clearly unneeded; each guards
  something real (codec memory bounds, deployed stores' upgrades, the playground's stories, an incident, the
  published limits, the forges' rate limits), and most can keep their checks for much less.
- **The shape, theirs:** "many of these tests are kind 'integration tests' disguised as unit tests [...] It's
  okay to have a few 'integration test'-ish tests at the top of the pyramid, but we should be able to
  granularly and efficiently test specific behavior without having to run heavy tests." Measured against the
  strategy's and temper's guides, the step tests that start whole services or clients, the engine domain
  world's tours and the codecs' sweeps miss them by 1.6 to 850 times; the gate's 12-01 filter keeps the tours
  while the granular scenarios run after landing.
- **Data, theirs:** "can we 'unify' / 'consolidate' this approach with the one that the playground uses?
  essentially we would move tests from code to data". The reading the draft takes: data unifies the
  techniques and makes scenarios readable, and pays where it replaces repeated setup (a stored starting state,
  generated tables); it saves nothing alone, since a replayed log re-runs its world, and step tests stay code
  as the strategy shapes them.
- **The direction, theirs:** "1) consolidation and convergence of testing techniques, with data-driven
  approaches where applicable, that also get reused by the playground (which is basically just a glorified
  test) 2) rebalance the pyramid, expensive long tests should be few and just exercise the wiring, everything
  else is cheap fast and has testing tooling to get you test exactly what you need 3) at all layers things
  should be as fast as they can, setup re-used and shared, possibly 'rendered' statically when it makes sense.
  The goal is to **dramatically** reduce test times, with little or no loss in confidence". These are 3.1 to
  3.3; the gate rebalanced and the codecs' sweeps keyed to their inputs were "fine" with them.
- **The override:** `skein/docs/foundation/testing-strategy.md`, 8 makes a per-crate build override the
  user's to sign, and `skein/docs/development/world-costs.md` left `skein-heap`'s for them with its numbers.
  The measurement here is temper's (−180 G); the sign-off is still asked (7).
- **Instructions, not seconds:** the measurements shared a busy worker, whose seconds moved and whose counts
  did not; the draft's figures are counts, and seconds are counts at main's rate on the gate's builder.
- **Left out:** moving step tests into data tables under one runner, which costs a rewrite and saves nothing
  unless the runner also shares the setup that 4.3 and 4.4 make cheap; building whole suites optimized, which
  the strategy rules out.
