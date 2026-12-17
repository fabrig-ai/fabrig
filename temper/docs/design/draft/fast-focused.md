# fast-focused: temper's focused suite at a fraction of its cost

Draft, 2026-12-16, from a chat with the user (task 41439). temper's share of the gate's focused suite retires
3,269 G instructions, about 746 CPU s on the gate's builder, against an ideal of 100 s
(`temper/docs/design/draft/test-budgets.md`, 9). Most of it is setup that tests repeat, constant schemas parsed
at every start, corpus sweeps that rerun when nothing they read has changed, and long stories doing the job of
granular scenarios. This draft cuts it dramatically with little or no loss in confidence, by three rules of the
user's (section 3) carried out in nine parts (section 4). The figures are in
`temper/docs/development/focused-suite-2026-12-16.md`; the reasons in `fast-focused.notes.md`.

## 1. In one page

- **What it is for:** a focused suite that gives quick feedback again: temper's share at the gate at most half
  of today's in this work, towards the 100 s ideal after it, with every check kept unless the user names a loss.
- **One set of techniques** (3.1): stories, scripted agents, walks and starting states as data where a
  scenario runs over a deterministic world, the same data the playground ships; constant schemas parsed once
  per process; step tests left as code.
- **A pyramid with a small top** (3.2): a few long tests that check the wiring and nothing a lower world
  shows; every behaviour a cheap scenario in the lowest world that shows it, with kits that build exactly what
  a test reads; the gate running those scenarios.
- **Fast at every layer** (3.3): setup built once and shared, or a constant; a check of constants run only
  when its inputs change; causes fixed, never hidden by a build setting.
- **The parts** (4): the counting allocator; constant schemas prepared once; the engine's step fixtures; the
  clients' step fixtures; held layouts judged in a batch; the codecs' sweeps keyed to their inputs; a laid
  Whiteboard as a stored state; the pyramid rebalanced; every binary within its guide.
- **What does not change** (5): no check is dropped and no budget raised without the user; the product
  behaves as it does; the strategy keeps its rules.

## 2. Where it stands

- **The step layer is 65% of the suite** (2,120 G), and its largest binaries build far more than they
  check. Most of the engine component's 741 tests start a whole engine, whose start parses the worker wire's
  constant schemas and computes their plans again (its `checkpoint` tests don't). The client view kit loads the
  English phrasebook once and deep-copies it for each view; the TUI's fixtures load it afresh at each call.
  The engine component's binary is at about 57 CPU s against the 20 s `temper/docs/design/testing/checks.md`, 1
  sets.
- **Long stories sit in the behaviour tier.** The engine domain world's playground tours run 9 to 37 times
  the domain guide, each laying Whiteboard afresh before dozens of assertions. Since 12-01 the gate keeps them
  while most of that world's granular scenarios run after landing (`tools/tiers/layers.md`, 9.4).
- **Corpus sweeps rerun on unrelated changes.** The codecs world's `largest_memory` and `stored_layouts`
  check constants, at 35 to 850 times the step guide, in a package most temper changes reach.
- **The top of the pyramid is right but heavy.** The playground world's walks and the walk tool's are the
  wiring checks they should be, 1.2 to 6 times their guides, partly from a second run for determinism.

## 3. The rules

### 3.1 One set of techniques

- **One source per story.** A test that needs Whiteboard, Story A or their agents reads the playground's own
  data through `temper_playground::stories` (`temper/docs/design/playground.md`, 5.1), never a copy built by
  hand. The playground is a test's world shipped: what one gains, the other does.
- **A shared starting state is data,** made from its story by a drift test of its own and read by the tests
  that start there, instead of each replaying the setup. A recorded input log stays what it is, a check of
  determinism: replaying it costs what the run cost.
- **Constant schemas prepared once.** A binary's constant schema texts are parsed once per process and
  supplied to what reads them, as jig's store already takes prepared schemas from its shell
  (`jig/docs/design/protocol/store/opening-owners.md`, 1): matched by whole text, every check run over them as
  over a parse of its own. Only what the texts alone fix is prepared; what depends on configured limits, peer
  texts or written entries stays decided at run time. Rendering a fact at build time is for one that no
  compiler or target moves, unlike a decoded size (`skein/docs/design/data/codec/golden.md`, 1).
- **Data where it fits.** A scenario over a deterministic world may be data: a walk, a script, a story. A
  step test stays code: one step function, its events by hand, a literal expectation
  (`skein/docs/foundation/testing-strategy.md`, 2.1 and 10). Data alone saves nothing; what a test builds is
  its cost.

### 3.2 A pyramid with a small top

- **The top checks the wiring.** The simulated worlds, the walks and the real tiers keep a few tests per path
  through the composition, and assert what their tier alone shows (`temper/docs/design/testing/checks.md`, 1).
  A behaviour one of them asserts that a lower world shows is the lower world's scenario first; the story drops
  it only once that scenario exists.
- **Every behaviour is a cheap scenario** in the lowest world that shows it
  (`skein/docs/foundation/testing-strategy.md`, 9), within its guide.
- **Kits build exactly what a test reads:** a prepared engine on schemas parsed once; a client's words loaded
  once per process and each test's root its own; a laid Whiteboard read from its stored state; limits tiny, as
  worlds run them (`skein/docs/foundation/testing-strategy.md`, 1), where no assertion needs a size.
- **The gate runs the scenarios and slim stories.** The merge gate runs the layers that replay
  (`skein/docs/foundation/testing-strategy.md`, 8): the granular scenarios come back to it within their layers'
  budgets, and each long story stays, made cheap. A replaying story run after landing instead departs from that
  rule, as the 12-01 filter does, and is the user's to decide.

### 3.3 Fast at every layer

- **Built once, shared, or a constant:** "a fixture many tests share is cheap to build, or a constant"
  (`skein/docs/foundation/testing-strategy.md`, 8). A test kit or a shell may hold what it prepares once per
  process; step code holds no static but generated codec tables
  (`skein/docs/foundation/programming-model.md`, 10.3).
- **A check of constants runs when they change.** Its package depends on its inputs alone, so the gate, which
  runs the packages a change reaches (`.config/gate/README.md`), selects it only then.
- **A cause is fixed where it is.** A build setting never stands in for a fix; a per-crate override for one
  hot leaf crate is the user's to sign (`skein/docs/foundation/testing-strategy.md`, 8).
- **Same checks, shown.** Each part reports, per binary, instructions before and after on today's selection,
  and its check counts, which never fall (`tools/tiers/budgets.md`, 13). No test is removed or merged unless
  the user names it.

## 4. The parts

### 4.1 The counting allocator

- **The override,** `[profile.dev.package.skein-heap] opt-level = 3`, signed off by the user on 12-16 and
  landed with this draft, its comment citing the measurement and the sign-off. Measured on today's selection:
  −180 G (−5.5%), the codecs world −25.7%, the engine domain world −7.6%.
- **The highs' merge:** `skein_heap::Highs` merges a full table of 256 on nearly every allocation while a
  large value decodes, still 62% of `largest_memory`'s first 29.5 G with the override. A pass frees a quarter
  of the table, smallest spans first, which makes a push amortized; it widens the overcount that `Highs`' doc in
  `skein/testing/skein-heap/src/lib.rs` bounds, so the bound is restated there and in skein's testing design
  (`skein/docs/design/testing/README.md`, 9) before it is built.
- **Checked by:** `largest_memory` from 149.6 G to under 30 G; a meter's peak exact as today, and its own
  bytes held within the documented overcount against an exact oracle over drawn allocation sequences.

### 4.2 Constant schemas prepared once

- **What:** the worker wire's plans (`Plans::with_written`), its spoken versions (`spoken::spoken`) and each
  wire's `layout` take schemas prepared once per process, as the store's open does through
  `Store::prepared_schemas`; the engine's shell and the test kits supply them, and temper's tests that open
  stores pass the store theirs. The checks over application roots, written entries, configured limits and peer
  texts run as today. Spans jig's worker wire and engine workers, temper's and smith's wires, and temper's kits.
- **Checked by:** an engine start in the component's tests from about 89 M to under 35 M; the same verdicts on
  a malformed text, an unknown root and a limit that refuses; the playground world's start.

### 4.3 The engine's step fixtures

- **What:** the engine component's, the service's and the worker service's tests build the services they
  check and no other, on a prepared engine from 4.2 (`temper/docs/design/testing/checks.md`, 1); the HTTP
  fixture reads a reply's head once rather than rescanning its body each turn.
- **HTTP where HTTP is checked:** the user's rule of 12-17. Of the component's 689 tests, 147 drive HTTP. The
  server's own wiring and the browser's pages and sign-in flows keep it. A test of another child takes its
  decoded request at the child's seam. A setup test answers the setup plan's host at its seam rather than
  scripting a forge's REST bytes: `skein/crates/skein-forge-setup` holds the plans' decisions. Five tests that
  others hold in full go, named by the user on 12-17: `server.rs`' two printed-link GETs (held by `bundle.rs`'
  page tests), and its 415, 403 and 421 refusals (held by `jig-protocol-engine-clients-http`'s guard tests and
  by `clients.rs`' host test).
- **Checked by:** `temper/docs/design/testing/checks.md`, 1's figures: each component test within 40 ms and
  its binary within 20 CPU s; 4.2 alone brings it about 44 G of the 147 G it needs after 4.1.

### 4.4 The clients' step fixtures

- **What:** the TUI and shell TUI fixtures load the English words once per process, as the view kit does;
  `the_foot_says_each_state` and the other tables build each row's root, not its words; the shell's
  `temper_client_shell_terminal::limits::view_for` uses the words its host loaded. A view owns its phrasebook
  (`temper/docs/design/client/view.md`, 1), so each still gets a copy, made cheaper first: a phrasebook laid out
  in few blocks. Views share immutable words only if the copy stays past the guide, a change to the view's design
  its owner decides.
- **Checked by:** the three binaries' medians under 40 ms and their sum, 555 G today, at least halved.

### 4.5 Held layouts judged in a batch

- **What:** jig's store judges the held layouts of one owner set against one parsed set of its texts; each
  judgment returns what it does today. The codecs world's `stored_layouts` and `temper-protocol-store`'s
  `dev_layouts` use it.
- **Checked by:** `stored_layouts::*` from 181 G to under 25 G; per row the same verdicts as
  `judge_held_layout`'s (`jig/crates/jig-protocol-store/src/registry/check/held.rs`), malformed texts and
  log-held refusals among them.

### 4.6 The codecs' sweeps keyed to their inputs

- **What:** `largest_memory` and `stored_layouts` move to a package whose dependencies are their inputs: the
  codec generator and runtime, the families' schemas, the deployed fixtures, jig's registry, the counting
  allocator and the production exports they read, `OWNER_SETS` from `temper-engine-service-vocabulary` among
  them. Their checks are unchanged (`skein/docs/design/data/codec/golden.md`, 1, *memory*).
- **Checked by:** the package's transitive dependencies and fixture readers listed; the gate's selection shown
  for a schema edit, a fixture edit and an unrelated forge edit. Where an export's crate brings a wide closure,
  the part says what it saves before moving.

### 4.7 A laid Whiteboard as a stored state

- **What:** `temper-playground` owns a stored state of the laid Whiteboard: the store's rows, the fake forge's
  repository, the laying's numbers, at a fixed clock and configuration, outside the worker's module and apart
  from the arrival log. A drift test lays it afresh and compares
  (`temper/docs/design/protocol/setup/playground-laying.md`, 6). The engine domain world's tours that only start
  from it load it; `lay_whiteboard_with_merge` and `lay_whiteboard_after_start` and the tests of the laying and
  its restart still lay for real.
- **Checked by:** the drift test red on any change to the laying; the tours' cost less the laying's.

### 4.8 The pyramid rebalanced

- **Measured first:** each scenario the gate's filter leaves out of the engine domain, client and one-process
  worlds, against its guide; each long story's assertions listed beside the lower scenario that holds each, or
  marked held nowhere.
- **Then:** a behaviour held nowhere below gets its scenario; the granular scenarios return to the gate within
  the layers' budgets; each long story keeps its wiring path and the assertions only it shows, starting from
  4.7's state, and stays at the gate. The native arrival walk stays at the gate
  (`temper/docs/design/playground.md`, 9). No story moves after landing unless the figures leave no other way,
  and then the figures go to the user.
- **Fewer repeats,** the user's defaults of 12-16: the walk tool's five prints twice kept at one per client,
  the journeys' design said again to match (`temper/docs/design/client/journey-walks.md`, 7); the second
  milestone tour stopped past its own branch; the long chat kept at scale, its witness of the observed 1 MiB
  size, with its prefix shared between modes 1 and 2.
- **Checked by:** the inventory; the gate's figures by layer, with the cost of whatever runs after landing
  reported beside them.

### 4.9 Every binary within its guide

- **What:** after 4.1 to 4.5, each binary of the report still past its guide, the step layer's first, is
  profiled and its repeated setup fixed as above, in the order of what it would save.
- **Checked by:** a list of binaries with their figure before, after and the guide.

## 5. What does not change

- **No check is dropped** and no test removed or merged without the user's word (`CODING.md`, 3); no budget,
  ceiling or wall is raised.
- **The product behaves as it does.** Its start reads schemas parsed once, and the shell TUI's limits read
  loaded words.
- **The strategy's rules stand.** This draft carries them out; what changes is the code, the kits, and, where
  the user signs it, the gate's selection.

## 6. Checking it

- **Three figures, kept apart:** today's selection, the 18,945 tests, before and after; the gate's selection
  after 4.8; and the cost of what runs after landing instead.
- **Estimates on today's selection,** without overlap: 4.1 −180 G measured and up to −43 G more for the merge;
  4.2 −45 to −80 G; 4.3 about −100 G beyond 4.2; 4.4 −150 to −275 G; 4.5 about −155 G; 4.7 unmeasured; 4.8's
  calls −55 G. About a quarter of today's, the rest of the half from 4.8 and 4.9.
- **Each landing** compares with main's published counts (`CODING.md`, 3); this draft's figures are a
  profiling machine's, the report's section 1 says how.

## 7. Open questions

- **The aim,** the user's default of 12-16: temper's share at the gate at most 1.6 T instructions by the end of
  this work, with the 100 s ideal as the direction after. Open: what follows if the measured route falls short.
  Recommendation: the figures go to the user, part by part, with what each further cut would check less.
- **A story that can't be made cheap at the gate (4.8).** Recommendation: the user decides whether it runs
  after landing, from its figures and the scenarios that hold its behaviours.
