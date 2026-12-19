Contract: the fuzzy sweeps' seeds, modes, variables and the lines they write to stderr; pinned seeds in every tree's worlds, `tools/tiers/campaign`, `tools/tiers/one-process`, `tools/shapes/shapes.py` and a person replaying a case depend on it.

# Sweeps: the seed's streams, the modes and the lines

A sweep stays a test of the fuzzy suite looping over its cases, as the strategy has it (../../foundation/testing-strategy.md, 3 and 8). Its modules are `skein_world::streams` and `skein_world::sweep`, in the world harness, so that every tree's worlds share one form. The variables are declared in `skein_world::test_env::TESTS`, whose document is `skein/testing/skein-world/reference/test-env.md`.

## 1. The seed's streams

The workload, the faults, the parties' actions and the scheduling each draw from their own stream of the seed, and each part of a stream (an injector, a party) from its own part, so that a change to one leaves the others' draws as they were.

- **The derivation,** fixed, so that a pinned seed replays the same draws in every release:
  - `mix(x)` is `Rng::new(x).next_u64()`, SplitMix64's step and finalizer;
  - a stream's tag is its name's eight ASCII bytes, read little-endian: `workload`, `faults\0\0`, `parties\0`, `schedule`;
  - a part's hash is FNV-1a 64 over its UTF-8 bytes (basis `0xcbf29ce484222325`, prime `0x100000001b3`); the empty part is the stream's own;
  - `seed_of(stream, part)` is `mix(mix(seed ^ tag(stream)) ^ fnv(part))`.

  Adding the golden ratio to a seed only shifts a SplitMix64 sequence by one draw, so a stream is never seeded by an offset of another's seed: every derived seed passes through `mix`.
- **Independent by construction:** a stream's draws depend on the seed, the stream and the part alone, never on another stream's draws, so a run with restarts and one without draw the same goals, faults and parties' actions.

## 2. A case's identity

A case is one seed of one test. Its test's identity is `package::module::name`, then `/part` where one test, or one helper serving several, runs several sweeps; its module is `module_path!()`'s, so its first segment is the test's crate (`suite::fuzzy::walking` in a `suite` binary). A helper serving several tests takes its caller's identity, never its own. Its lines name a case by that identity, TEST, and its seed.

## 3. The modes

- **The gate's,** with neither variable set: the seeds as given, in order. It is the same work as a loop over them.
- **A campaign's,** `SKEIN_TEST_FUZZY_CAMPAIGN=SEED`: as many fresh seeds as the seeds given. Case k's, k counting from 0, is `mix(mix(SEED ^ fnv(TEST)) ^ k)`, with `mix` and `fnv` as section 1 fixes them and TEST the identity's text. A case depends on the campaign's seed, its test and its number alone: never on another test, on the order tests run, or on the seeds given beyond their count.
- **A replay's,** `SKEIN_TEST_FUZZY_CASE=SEED`: that one seed, once, in each sweep of the test its run selects, whatever the seeds given. A replay is of a campaign's case, so it runs the campaign's configuration: `gate()` is false under it.
- **SEED** is sixteen hex digits, either case, with no prefix: the form a campaign prints and every line of section 4 writes, in lower case.
- **The variables** are read once in a process, through the test table, the first time `cases` or `gate()` asks, so every sweep of a process runs in one mode. Empty is unset. A value that isn't sixteen hex digits, or both set at once, is a setup error: `cases` and `gate()` panic before any case, naming the variable, or both, and the value.
- **Out of the gate's way:** `tools/tiers/one-process` removes both from the environment of the processes it runs, so the gate, the delivery check and anyone's run of the focused and fuzzy suites take the gate's mode, whatever the caller's shell holds. Only a campaign sets them, for its pair's runs.

## 4. The lines

- **A finding a check returns** ends the sweep: `cases` writes `fuzzy case: TEST seed SEED: FINDING` to stderr, the finding as its `Display` writes it, and returns the case, whose `Display` is the same line.
- **A check that panics:** the seam installs a panic hook once in a process, as its first case starts, keeping the hook it replaced. While a case's check runs, the thread running it holds the case's test and seed, for that case alone, and lets go of them as the check returns or unwinds. The hook writes `fuzzy case: TEST seed SEED` for the case its thread holds, then calls the hook it replaced. Nothing catches the panic (../../foundation/programming-model.md, 10.4). A panic outside a case, an assertion after the loop or a setup error, writes no case line, so a campaign reads it as a failure outside a case.
- **One line a failing case:** the seam writes exactly one `fuzzy case:` line for it, whichever way it failed, and a reader names a case by its TEST and SEED.
- **Outside the gate's mode,** `cases` writes `fuzzy cases: TEST N` to stderr as it returns, N the cases it ran, a failing one included, so that a campaign tells a sweep that ran from a test that took no case. A case that panics leaves the hook's line in its place.
- **At the gate too,** a failing case names its seed, as no loop of its own does unless its test prints it.
- **A case's input, under a replay:** `input(digest)` writes `fuzzy input: TEST seed SEED DIGEST` to stderr, DIGEST the 32 bytes as 64 lower-case hex digits, for the case the calling thread holds (as the hook reads it). It writes it under a replay alone, and nothing at the gate, in a campaign, or outside a case's check, so that a round's thousands of cases write none. A world calls it once its case's draws are made, with a digest of what it drew, so that one case replayed at two commits can be told to have drawn the same input or not. A world that doesn't call it leaves its input uncompared.
- **A sweep's reach:** outside the gate's mode, `check_fell` returns `Ok` and writes `fuzzy reach: SWEEP FAMILY/KIND N` to stderr for each configured kind, in `Kind`'s order, SWEEP the sweep's name and N the cases it fell in, nought included. After them it writes `fuzzy reach: SWEEP ineligible/FAMILY/KIND N` for each configured kind ineligible in at least one case, in `Kind`'s order, N those cases: a reach line, which a campaign sums as any, and never at nought, so that no kind's ineligibility reads as a kind that fell in no case. At the gate it writes none.
- **The shapes a sweep reached:** a sweep that plays a fake model counts, by case, the shapes its cases reached, each a text its world writes from its tree's vocabulary, 1 to 1024 bytes of printable ASCII with no line feed, at most 4096 distinct shapes kept, the first reached, and a case holding one past them counted once in `beyond`. Its lines, written in every mode after the sweep's last case: `fuzzy shapes: SWEEP VOCABULARY cases N distinct D beyond B`, then one `fuzzy shape: SWEEP VOCABULARY N SHAPE` for each kept shape, N the cases that reached it, by N from the most, then by SHAPE's bytes.
- **These lines are the contract** a campaign and the shapes reader read; the replay command is the campaign's to write, since the campaign knows the binary and the full test name.
