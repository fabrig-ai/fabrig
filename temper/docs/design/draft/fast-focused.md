# fast-focused: temper's focused suite at a fraction of its cost

Draft, 2026-12-16, from a chat with the user (task 41439). temper's share of the gate's focused suite retires
3,269 G instructions, about 746 CPU s on the gate's builder, against an ideal of 100 s
(`temper/docs/design/draft/test-budgets.md`, 9). Most of it is setup that tests repeat, tables rebuilt at
every start, corpus sweeps that rerun when nothing they read has changed, and long stories doing the job of
granular scenarios. This draft cuts it dramatically with little or no loss in confidence, by three rules of the
user's (section 3) carried out in eight parts (section 4). The figures are in
`temper/docs/development/focused-suite-2026-12-16.md`; the reasons in `fast-focused.notes.md`.

## 1. In one page

- **What it is for:** a focused suite that gives quick feedback again, by cutting temper's share
  dramatically, towards its 100 s ideal, with every check kept unless the user names a loss.
- **One set of techniques** (3.1): stories, scripted agents, walks and starting states as data where a
  scenario runs over a deterministic world, the same data the playground ships; fixed tables rendered at
  build time; step tests left as code.
- **A pyramid with a small top** (3.2): a few long tests that check the wiring and nothing a lower world
  shows; every behaviour a cheap scenario in the lowest world that shows it, with kits that build exactly what
  a test reads; the gate running those scenarios.
- **Fast at every layer** (3.3): setup built once and shared, or a constant; a check of constants run only
  when its inputs change; causes fixed, never hidden by a build setting.
- **The parts** (4): the counting allocator, fixed tables built once, the engine's step fixtures, the
  clients' step fixtures, held layouts judged in a batch, the codecs' sweeps keyed to their inputs, a laid
  Whiteboard as a stored state, and the pyramid rebalanced.
- **What does not change** (5): no check is dropped and no budget raised without the user; the product
  behaves as it does; the strategy keeps its rules.

## 2. Where it stands

- **The step layer is 65% of the suite** (2,120 G), and its largest binaries build far more than they
  check: each of the engine component's 741 tests starts a whole engine, whose start rebuilds its wire's
  fixed tables; the client view and TUI tests parse the English phrasebook for each view. Both break
  `temper/docs/design/testing/checks.md`, 1; the engine component's binary is at about 57 CPU s against its
  20 s.
- **Long stories sit in the behaviour tier.** The engine domain world's playground tours run 9 to 37 times
  the domain guide, each replaying Whiteboard's laying before dozens of assertions. Since 12-01 the gate keeps
  them while most of that world's granular scenarios run after landing (`tools/tiers/layers.md`, 9.4).
- **Corpus sweeps rerun on unrelated changes.** The codecs world's `largest_memory` and `stored_layouts`
  check constants, at 35 to 850 times the step guide, in a package most temper changes reach.
- **The top of the pyramid is right but heavy.** The playground world's walks and the walk tool's are the
  wiring checks they should be, 1.2 to 6 times their guides, partly from a second run for determinism.

## 3. The rules

### 3.1 One set of techniques

- **One source per story.** A test that needs Whiteboard, Story A or their agents reads the playground's own
  data through `temper_playground::stories` (`temper/docs/design/playground.md`, 5.1), never a copy built by
  hand. The playground is a test's world shipped: what one gains, the other does.
- **A shared starting state is data,** made from its story by a drift test of its own and read by every test
  that starts there, instead of each replaying the setup. A recorded input log stays what it is, a check of
  determinism: replaying it costs what the run cost.
- **Fixed tables rendered at build time.** A wire's or a store's schemas, layouts, bounds, fingerprints and
  plans are generated as constant tables, the one kind of static step code may hold
  (`skein/docs/foundation/programming-model.md`, 10.3), each with a drift test against its schema. The
  service, the tests and the playground's start all stop rebuilding them.
- **Data where it fits.** A scenario over a deterministic world may be data: a walk, a script, a story. A
  step test stays code: one step function, its events by hand, a literal expectation
  (`skein/docs/foundation/testing-strategy.md`, 2.1 and 10). Data alone saves nothing; what a test builds is
  its cost.

### 3.2 A pyramid with a small top

- **The top checks the wiring.** The simulated worlds, the walks and the real tiers keep a few tests per path
  through the composition, and assert only what their tier alone shows (`temper/docs/design/testing/checks.md`,
  1). A behaviour one of them asserts that a lower world shows is the lower world's scenario, and the story
  drops it.
- **Every behaviour is a cheap scenario** in the lowest world that shows it
  (`skein/docs/foundation/testing-strategy.md`, 9), within its guide.
- **Kits build exactly what a test reads:** a prepared engine whose fixed tables are built once; a client root
  and its words once per process; a laid Whiteboard read from its stored state; limits tiny, as worlds run
  them (`skein/docs/foundation/testing-strategy.md`, 1).
- **The gate runs the scenarios.** The granular scenarios run at the gate within their layers' budgets; a long
  story whose behaviours are all held below runs after landing, as a wiring check.

### 3.3 Fast at every layer

- **Built once, shared, or a constant:** "a fixture many tests share is cheap to build, or a constant"
  (`skein/docs/foundation/testing-strategy.md`, 8). A test kit may hold what it builds once per process; step
  code holds nothing but generated tables.
- **A check of constants runs when they change.** Its package depends on its inputs alone, so the gate, which
  runs the packages a change reaches (`.config/gate/README.md`), selects it only then.
- **A cause is fixed where it is.** A build setting never stands in for a fix; a per-crate override for one
  hot leaf crate is the user's to sign (`skein/docs/foundation/testing-strategy.md`, 8).
- **Same checks, shown.** Each part reports each binary's instructions before and after, from
  `tools/tiers/one-process`, and its check counts never fall (`tools/tiers/budgets.md`, 13). No test is
  removed or merged unless the user names it.

## 4. The parts

### 4.1 The counting allocator

- **The override,** with the user's sign-off cited beside it: `[profile.dev.package.skein-heap] opt-level = 3`.
  Measured: the suite −180 G (−5.5%), the codecs world −25.7%, the engine domain world −7.6%.
- **The highs' merge:** `skein_heap::Highs` merges a full table of 256 on nearly every allocation while a
  large value decodes, still 62% of `largest_memory`'s first 29.5 G with the override. A pass that frees a
  fixed share of the table, smallest spans first, makes a push amortized. It widens the error that `Highs`'
  doc in `skein/testing/skein-heap/src/lib.rs` states, so its policy is skein's design.
- **Checked by:** `largest_memory` from 149.6 G to under 30 G; every heap check unchanged.

### 4.2 Fixed tables built once

- **What:** the codec generator emits each wire's layouts, bounds, fingerprints, spoken versions and plans as
  constant tables; `Plans::with_written`, `spoken::spoken` and each crate's `wire::layout` read them, and the
  store's open reads its families' parsed texts and layouts the same way. A drift test per table compares it
  with what the schema computes. Spans `skein-codegen`, jig's worker wire and store, temper's and smith's
  wires.
- **Checked by:** an engine start in the component's tests from about 89 M to under 30 M; the playground
  world's start; every drift test red on a schema edit until written again.

### 4.3 The engine's step fixtures

- **What:** the engine component's, the service's and the worker service's tests build the services they
  check and no other (`temper/docs/design/testing/checks.md`, 1), on a prepared engine from 4.2; the HTTP
  fixture reads a reply's head once rather than rescanning its body each turn.
- **Checked by:** the engine component's binary within its 20 CPU s and each test within 40 ms, as checks.md
  sets; the worker service's figures table within its rows' guide.

### 4.4 The clients' step fixtures

- **What:** the client view, TUI and shell TUI kits load the English words once per process and hand each
  view words without a deep copy; a fixture's client root is built once per test, not per table row;
  `temper_client_shell_terminal::limits::view_for` uses the words its host loaded. The view taking words
  without a copy is a product change, designed with its parts.
- **Checked by:** the three binaries' medians under 40 ms and their sum, 555 G today, at least halved.

### 4.5 Held layouts judged in a batch

- **What:** jig's store judges many held layouts against one parsed set of owner texts, each judgment as
  today; the codecs world's `stored_layouts` and `temper-protocol-store`'s `dev_layouts` use it.
- **Checked by:** `stored_layouts::*` from 181 G to under 25 G, every judgment and refusal unchanged.

### 4.6 The codecs' sweeps keyed to their inputs

- **What:** `largest_memory` and `stored_layouts` move to a package whose dependencies are their inputs
  alone: the codec generator and runtime, the families' schemas, the deployed fixtures, jig's registry and the
  counting allocator (`skein/docs/design/data/codec/golden.md`, 1, *memory*). Their checks are unchanged.
- **Checked by:** the package's dependency list; a change to a forge or engine crate selects it no more.

### 4.7 A laid Whiteboard as a stored state

- **What:** the state `whiteboard::lay_whiteboard()` builds (the store, the fake forge's repository and the
  numbers) is stored, made from the screenplay by a drift test that lays it afresh and compares
  (`temper/docs/design/protocol/setup/playground-laying.md`, 6). The engine domain world's tours start from
  it, and the playground world where a test begins after arrival.
- **Checked by:** the drift test red on any change to the laying; the tours' cost less the laying's.

### 4.8 The pyramid rebalanced

- **Measured first:** each scenario the gate's filter leaves out of the engine domain, client and one-process
  worlds, against its guide; each long story's assertions listed beside the lower scenario that holds each, or
  marked held nowhere.
- **Then:** a behaviour held nowhere below gets its scenario; the gate runs the granular scenarios within the
  layers' budgets; each long story keeps its wiring path and runs after landing where everything else it
  asserts is held below. The walk tool's prints twice keep one per client, and the second milestone tour
  stops past its own branch, where the user agrees (7). A top-tier test at production sizes, as the long chat
  at over 1 MiB, runs at tiny limits.
- **Checked by:** the inventory; the gate's figures by layer; no behaviour left without a scenario.

## 5. What does not change

- **No check is dropped** and no test removed or merged without the user's word (`CODING.md`, 3); no budget,
  ceiling or wall is raised.
- **The product behaves as it does.** Its start reads generated tables instead of computing them, and the
  shell TUI's limits read loaded words.
- **The strategy's rules stand.** This draft carries them out; what it changes is the code, the kits and the
  gate's selection.

## 6. Checking it

- **The baseline** is the report's, measured as its section 1 says, and the end of the work is measured the
  same way.
- **Each part** reports, per binary, instructions before and after on the same machine, its check counts, and
  the tests it touched.

## 7. Open questions

- **The override's sign-off (4.1).** Recommendation: sign it. `skein-heap` is a test-only leaf crate, the cost
  it removes is one no test can avoid, and the saving is measured; the highs' merge still follows.
- **The highs' merge policy (4.1).** Recommendation: a pass frees a quarter of the table, smallest spans
  first, the error bound restated in `Highs`' doc; skein's owner decides.
- **The laid state's form (4.7).** Recommendation: the store's rows and the fake forge's state, written by the
  drift test in write mode as other golden files are, read through `temper_playground::stories`.
- **The gate's selection (4.8).** Recommendation: once measured, the granular scenarios return within the
  layers' budgets and the long stories leave; the user signs the new filter, as they set the 12-01 one.
- **Prints twice and the second milestone tour (4.8).** Recommendation: one print-twice test per client, and
  the second tour stopped past its branch. Both check less; the user decides.
- **The first aim.** Recommendation: halve temper's share, to at most 1.6 T instructions on a full run, in this
  work, with the 100 s ideal as the direction after. The parts' estimates reach about a third before the
  pyramid's moves, so halving needs them.
