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
  With temper's measurement (−180 G), theirs, 12-16: "skein-heap override approved". It lands with the draft.
- **The open questions, theirs, 12-16:** "I'll take the goals recommendation by default, possibly handled by
  you on my behalf". The draft's recommendations became its text (`temper/docs/design/draft/fast-focused.md`,
  4.1, 4.4, 4.8 and 7), and the chat that wrote it answers the goals' calls on them for the user; what the
  figures may still raise stays open in the draft's last section.
- **Instructions, not seconds:** the measurements shared a busy worker, whose seconds moved and whose counts
  did not; the draft's figures are counts, and seconds are counts at main's rate on the gate's builder.
- **Prepared, not generated:** the user's "possibly 'rendered' statically when it makes sense". The draft
  first had the codec generator emit each wire's tables. Its second reader found that jig already takes schemas
  parsed once per process from its shell (`jig/docs/design/protocol/store/opening-owners.md`, 1), that the
  plans mix what the texts fix with checks of limits, roots and peer texts that must stay at run time, and
  that decoded sizes move with the compiler (`skein/docs/design/data/codec/golden.md`, 1). So 4.2 extends the
  existing seam, and rendering at build time is kept for facts no compiler moves.
- **The review,** 2026-12-16, by a second reader on another model: it asked for the aim's figures kept apart
  by selection, coverage listed before any story slims or moves, runtime checks kept out of what is prepared,
  the sweeps' package shown isolated, the laid state's boundary named, the fixtures' claims corrected (the view
  kit already loads its words once; not every engine component test starts an engine; words shared, roots
  not), the meter's overcount bound checked, and the status completed. Each is in the draft. Moving the long
  stories after landing became the user's call (3.2), since the gate runs the layers that replay.
- **Left out:** moving step tests into data tables under one runner, which costs a rewrite and saves nothing
  unless the runner also shares the setup that 4.3 and 4.4 make cheap; building whole suites optimized, which
  the strategy rules out.
