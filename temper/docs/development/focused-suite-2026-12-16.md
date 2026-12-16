# temper's focused suite, measured 2026-12-16

The figures behind `temper/docs/design/draft/fast-focused.md`: where temper's share of the gate's focused suite
spends, its costliest tests, and the causes profiled. Task 41439, on main `0cd7316b0d`.

## 1. How it was measured

- **The suite as the gate runs it:** `tools/tiers/one-process default` with `-p` for each of temper's 152
  packages, `CARGO_INCREMENTAL=0`, `TEMPER_INTERNAL_BUNDLE=none`, and a walls file of one hour so that nothing
  starved. 18,945 tests in 1,040 processes, the real loop and end to end left out as the gate leaves them.
- **Instructions, not seconds:** the runs shared an 8-CPU worker at load 30 to 40. Their CPU and wall seconds are
  inflated, and their instruction counts are not (`temper/docs/design/draft/test-budgets.md`, 2). Two runs on two
  workers counted 3,266.1 G and 3,268.9 G. Seconds below are instructions at main's 4.38 G per CPU second on the
  gate's builder (`tools/tiers/budgets.toml`), estimates, never walls.
- **Per test:** the 21 largest binaries, 7,445 tests and about 90% of the instructions, counted one process per
  test through `tools/tiers/count-runner.c`. Each count includes its process's start. The other binaries were not
  counted per test.
- **Profiles:** `valgrind --tool=callgrind` on single tests, each in its package's directory with its environment
  from the run's `plan.json`; it counts instructions as the gate does. A long test was profiled for its first
  minutes only.

## 2. By layer and binary

| Layer | Tests | Instructions | ≈ CPU s |
|---|---|---|---|
| step | 16,920 | 2,119.8 G | 484 |
| domain | 1,542 | 545.9 G | 125 |
| simulated | 122 | 385.7 G | 88 |
| system | 139 | 99.5 G | 23 |
| protocol | 44 | 76.3 G | 17 |
| machine | 178 | 41.8 G | 10 |
| all | 18,945 | 3,268.9 G | 746 |

The eleven largest binaries, 75% of the whole:

| Binary | Layer | Tests | Instructions | Per test | Median test | Top tenth's share |
|---|---|---|---|---|---|---|
| temper-codecs-world::suite | step | 59 | 331.0 G | 5.6 G | 15 M | 87% |
| temper-engine-domain-world::suite | domain | 203 | 321.5 G | 1.6 G | 807 M | 53% |
| temper-engine-service-component | step | 741 | 251.3 G | 339 M | 278 M | 41% |
| temper-client-shell-tui | step | 488 | 192.9 G | 395 M | 235 M | 42% |
| temper-client-view | step | 1,322 | 188.6 G | 143 M | 221 M | 29% |
| temper-client-tui | step | 446 | 173.2 G | 388 M | 206 M | 52% |
| temper-playground-world::suite | simulated | 25 | 166.7 G | 6.7 G | 2.6 G | 41% |
| temper-client-walk-tool::suite | simulated | 22 | 147.7 G | 6.7 G | 3.9 G | 46% |
| temper-box-shell | step | 287 | 112.0 G | 390 M | 66 M | 64% |
| temper-system-world::suite | system | 85 | 86.4 G | 1.0 G | 267 M | 59% |
| temper-engine-forge-world::suite | domain | 473 | 84.5 G | 178 M | 46 M | 66% |

The 45 costliest tests, 0.24% of the suite's, carry about 29% of its instructions.

## 3. The costliest tests

| ≈ CPU s | Instructions | Binary | Test |
|---|---|---|---|
| 34.2 | 149.6 G | codecs world | `largest_memory::largest_roots_stay_within_decoded_bounds` |
| 11.9 | 52.0 G | codecs world | `stored_layouts::deployed_layouts_allow_only_the_named_openings_version_move` |
| 11.3 | 49.6 G | walk tool | `a_delegated_question_walks_its_choices_and_prints_repeatably` |
| 8.6 | 37.5 G | playground world | `walk::whiteboard_walks_from_the_welcome_to_arrival` |
| 8.4 | 36.6 G | codecs world | `stored_layouts::running_build_layouts_open` |
| 7.5 | 32.9 G | engine domain world | `playground::tours::laid_work::milestone_goals_and_laid_changes_land_when_the_first_goal_moves_main` |
| 7.4 | 32.2 G | engine domain world | `playground::tours::laid_work::milestone_work_lands_four_goals_from_laid_whiteboard` |
| 7.2 | 31.6 G | playground world | `walk::story_a_walks_from_the_welcome_to_the_csv_change_landed` |
| 6.0 | 26.1 G | codecs world | `stored_layouts::earlier_build_layouts_open` |
| 5.9 | 26.0 G | system world | `composed::a_long_chat_recovers_from_unusable_resume_history` |
| 5.9 | 25.9 G | codecs world | `stored_layouts::floor_bridge_layouts_open` |
| 5.5 | 24.0 G | client walk world | `walk::tests::chat_files_uploads_reads_and_saves_the_older_file_without_moving_the_diff` |
| 4.9 | 21.5 G | client TUI | `tests::foot::the_foot_says_each_state` |
| 4.6 | 20.0 G | playground world | `walk::whiteboard::the_first_laid_chat_turn_clones_from_the_forge_and_answers` |
| 4.4 | 19.4 G | walk tool | `scripts_along_a_chain_answer_both_questions_with_repeatable_pages` |
| 4.0 | 17.4 G | worker service | `tests::figures::the_names_tables_and_the_workers_takes_agree` |
| 3.7 | 16.0 G | playground world | `tui::stopped_terminal_keeps_its_credential_for_the_next_start` |

By group: the codecs world's 18 `stored_layouts::*` tests 181.1 G (≈41 s); its `largest_memory` 149.6 G (≈34 s);
the playground world's suite 170 G (≈39 s); the walk tool's suite 150 G (≈34 s); the engine domain world's nine
playground tours among the 45 costliest, at least 139 G (≈32 s).

## 4. Against their guides

The per-test guides are `skein/docs/foundation/testing-strategy.md`, 8 and `temper/docs/design/testing/checks.md`, 1.

| Tests | Layer | Guide | Measured | Over |
|---|---|---|---|---|
| engine component's lib tests | step | 40 ms each, the binary 20 CPU s | median ≈64 ms, p90 ≈177 ms, binary ≈57 s | binary 2.9× |
| client view, TUI and shell TUI | step | 40 ms | medians 47 to 54 ms, p90s to ≈194 ms | up to 5× |
| `the_foot_says_each_state` | step | 40 ms | 4.9 s | 120× |
| `the_names_tables_and_the_workers_takes_agree` | step | 40 ms | 4.0 s, about 300 rows | 100× |
| engine domain world's playground tours | domain | 0.2 s | 1.7 to 7.5 s | 9 to 37× |
| `largest_memory` | step | 40 ms | 34 s | 850× |
| `stored_layouts::*` | step | 40 ms | 1.5 to 12 s | 35 to 300× |
| `a_long_chat_recovers_from_unusable_resume_history` | system | 0.6 s | 5.9 s | 10× |
| playground world's walks | simulated | 3 s | 3.7 to 8.6 s | 1.2 to 2.9× |
| `a_delegated_question_walks_its_choices_and_prints_repeatably` | simulated | 2 to 3 s | 11.3 s | 4 to 6× |

## 5. Causes profiled

- **The counting allocator, unoptimized:** in three engine domain world tests, `skein_heap::Counting`'s `alloc`
  cost about 840 instructions a call against `System`'s 313, `dealloc` about 660 against 173. In
  `largest_memory`, 88% of its first 23.5 G was the meter's `Highs::push → Highs::merge`: a table of 256 highs,
  merged when full, on nearly every allocation while a 64 MiB value decodes. With `skein-heap` at `opt-level = 3`
  the whole suite measured 3,268.9 G → 3,089.0 G (−180.0 G, −5.5%): the codecs world 331.0 → 245.8 G, the engine
  domain world 321.5 → 297.0 G, the engine component 251.3 → 235.4 G, the forge world 84.5 → 77.5 G, and
  `largest_memory` alone 149.6 → 69.8 G, of which `Highs::merge` was still 62% of its first 29.5 G.
- **The same schema parsed per call:** in `stored_layouts::dev_tier_waiting_needs_its_default` (13.7 G), 75% is
  `skein_codec::schema::parse` and 20% sha256. `jig_protocol_store::judge_held_layout` builds a fresh `Layouts`
  and `texts::Binary`, parsing every family's current text, at each call, and the test's `registered` calls it 96
  times a guard with the same owner sets: 192 parses of the same texts, about 52 M each.
- **A wire's fixed tables at each start:** an engine start in the component's tests costs about 89 M, 66 M of it in
  `Workers::configured`: `jig_protocol_worker_wire::spoken::spoken` 22.5 M and `statement::plans` →
  `Plans::with_written` 30 M, which parses five `&'static str` schema texts, digests their fingerprints and walks
  their bounds; five crates' `wire::layout` each parse their schema again in the same start. In three typical
  component tests, `schema::parse` was 17%, `bounds::declaration` 19% and sha256 6%; in one playground world walk,
  9%, 5% and 8%, beside the store's `registry::open` at 12%.
- **The English phrasebook per view:** `temper-client-view-kit`'s `words()` keeps the loaded words in a `OnceLock`
  and deep-copies them for each view (35% of the profiled tests); `temper-client-tui`'s fixture `words` loads them
  afresh, twice a test (78%); in the shell TUI, the fixture `signed_host_pending` and the product's
  `temper_client_shell_terminal::limits::view_for` at each `Host::new` load them (43%).
- **A fixture rescanning its buffer:** the engine component's HTTP fixture's `streaming()` searches the whole
  received buffer for `text/event-stream` on each of up to 256 turns: 14% (84 M) in
  `tests::bundle::a_file_with_no_form_says_neither_field`.
- **A replayed prefix:** about ten of the engine domain world's gate tests open with `whiteboard::lay_whiteboard()`,
  laying Whiteboard afresh. Its share of each was not separated.
- **A second run for determinism:** five of the walk tool's tests print their walk twice and compare the bytes,
  about half of each, as `temper/docs/design/client/journey-walks.md`, 7 asks.
- **The same story twice:** the engine domain world's two `milestone_work` tests run one four-goal story, differing
  only in the laid translations' state when the first goal lands.
- **History at production scale:** the long-chat system test builds over 1 MiB of history three times, once per
  mode; modes 1 and 2 share their config.
- **The domain's deadlines:** `Domain::next_deadline` scanning every deadline at each iteration, 8% of one
  playground world walk: the domain's own work.

## 6. The gate's selection

Since 2026-12-01 `.config/nextest.toml`'s default filter leaves out temper's engine domain, one-process and
client worlds to cut the gate's wall, keeping from the engine domain world its `roots::*` and a list of named
tests, the playground tours among them; the rest runs after landing as `worlds-temper`
(`tools/tiers/layers.md`, 9.4). The gate runs only the packages a change reaches (`.config/gate/README.md`), so
the codecs world, whose dev-dependencies span the forge, store, engine vocabulary and wire crates, runs on most
temper landings.
