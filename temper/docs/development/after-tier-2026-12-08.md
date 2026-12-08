# Local after-tier inventory, 8 December 2026

On `e82626c4a3528f6eba59409c9a325e5b96bde384`, all 16 pairs in the last documented after inventory ran locally: **5,762 selected and executed, 5,737 passed, 25 failed, none unrun.** All 25 failures reproduced once by exact name on the same tree; none passed alone. No pair hit an enforced CPU or wall cap. `real-skein` exceeded its advisory real-loop CPU figure. **The current hosted inventory and docs result are unverified.**

## 1. Source and scope

The checkout was clean at `e82626c4a3528f6eba59409c9a325e5b96bde384`, tree `d6137f98642a98e7d9bed1732b20ead9c1abb5ae`. Forge `main` resolved to that SHA during the run. Its only visible check was the passing gate [#3582](https://git.fabrig.ai/fabrig-ai/fabrig/actions/runs/3582). The latest linked `after` status available to this investigation was [#3579](https://git.fabrig.ai/fabrig-ai/fabrig/actions/runs/3579) on `d79adeb335949de757b5b1e264a1c12bcb3887b7`: pending, held after three runner faults, last `no step`. No job attempt or JUnit was available. That status supplies no selected count, test, budget or docs verdict on either commit.

`.temper/ci.toml` describes the `after` tier and the docs check. `.forgejo/workflows/tier-main.yml` delegates to the hosted worker's external `$CI_TIER` and uploads its `junit` artifact; it does not enumerate the pairs or the docs command. The requester confirmed that the current manifest, command and worker-specific prerequisites were not available, and authorized the 16-pair fallback from [the 6 December report](after-tier-2026-12-06.md), §1. The profiles and package maps in this checkout determine the selection *within* those pairs, not the hosted schedule. No separate live or campaign profiles, conformance pair, external service probes or opaque host command ran. Process stories used the profile's existing fakes and scratch/owned fixtures, including its offline proof and fake managed sitting.

## 2. Unfiltered local results

Each row ran sequentially, with `TEMPER_BUNDLE=none TEMPER_INTERNAL_BUNDLE=none`, as `tools/tiers/run --cpu DIR TREE TIER`, followed by `tools/tiers/cpu-summary DIR --budgets tools/tiers/budgets.toml --pair PAIR`. `PAIR` is `TIER-TREE`; each `DIR` was fresh. No caller filters, seed, thread or limit overrides were supplied. Measured from `2026-12-08T12:46:30Z` through `13:14:56Z` on a Linux x86_64 worker: eight CPUs visible and allowed (`0-7`), 15 GiB RAM, no swap, 88 GiB free disk at context capture, Rust nightly 1.101.0, nextest 0.9.148, installed native and `wasm32-unknown-unknown` targets, Chromium 147.0.7727.101, DejaVu and Liberation fonts, GCC 14.2.0. Cargo used the worker's normal command on `PATH`. Timestamps and overlaps from CPU records show up to four concurrent attempts in **each** pair, including the browser profiles whose repository config says one and the process profile whose config says three. The generated CPU overlay kept the configured values; the source of the effective concurrency was not verified. These are measurements of this worker, not a reconstruction of hosted scheduling.

`Selected` and `Skipped` are nextest's test counts; skipped tests are outside the selection. `Ran` counts distinct tests with CPU records and terminal results. Every selected test had exactly one accounted attempt. Across the 16 runs there were **zero setup failures, starved runs or attempts, unobserved, leaked or incomplete attempts**. `Exit` is the pair runner's and the separate CPU summary's status. Test wall spans the accounted test execution; pair wall includes builds and prerequisites. CPU is user plus system, including waited/reaped descendants in the collector's scope. An in-budget row can still have failing tests.

| Pair | Selected / ran | Pass / fail | Skipped | Unrun | Exit run / summary | Test / pair wall s | Suite / peak test CPU s | Pair budget |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `browser-temper` | 15 / 15 | 14 / 1 | 0 | 0 | 100 / 0 | 36.66 / 449 | 156.03 / 29.78 | Within |
| `real-skein` | 328 / 328 | 328 / 0 | 47 | 0 | 0 / 0 | 3.96 / 27.42 | 4.55 / 0.22 | None; layer warning |
| `real-smith` | 66 / 66 | 66 / 0 | 0 | 0 | 0 / 0 | 7.25 / 40.52 | 10.04 / 5.89 | None |
| `real-jig` | 7 / 7 | 7 / 0 | 0 | 0 | 0 / 0 | 0.75 / 20.70 | 0.91 / 0.49 | None |
| `real-temper` | 236 / 236 | 236 / 0 | 18 | 0 | 0 / 0 | 79.67 / 171.37 | 191.10 / 18.55 | None |
| `real-hearth` | 15 / 15 | 15 / 0 | 1 | 0 | 0 / 0 | 0.33 / 17.36 | 0.62 / 0.07 | None |
| `browser-jig` | 6 / 6 | 6 / 0 | 0 | 0 | 0 / 0 | 3.22 / 25.16 | 9.18 / 1.81 | Within |
| `browser-skein` | 76 / 76 | 75 / 1 | 0 | 0 | 100 / 0 | 45.10 / 63.15 | 83.42 / 4.30 | Within |
| `process-temper` | 52 / 52 | 51 / 1 | 12 | 0 | 100 / 0 | 246.85 / 277.61 | 383.09 / 52.02 | Within |
| `fuzzy-skein` | 206 / 206 | 206 / 0 | 2,275 | 0 | 0 / 0 | 34.72 / 57.85 | 134.50 / 25.61 | None |
| `fuzzy-smith` | 63 / 63 | 63 / 0 | 1,643 | 0 | 0 / 0 | 9.44 / 28.70 | 33.69 / 5.29 | None |
| `fuzzy-jig` | 189 / 189 | 189 / 0 | 3,964 | 0 | 0 / 0 | 39.31 / 85.20 | 153.07 / 11.70 | None |
| `fuzzy-temper` | 195 / 195 | 195 / 0 | 8,380 | 0 | 0 / 0 | 89.81 / 167.88 | 328.93 / 16.91 | None |
| `fuzzy-hearth` | 71 / 71 | 71 / 0 | 433 | 0 | 0 / 0 | 24.91 / 34.04 | 80.23 / 13.22 | None |
| `worlds-jig` | 1,333 / 1,333 | 1,332 / 1 | 54 | 0 | 100 / 0 | 26.79 / 30.98 | 98.38 / 1.30 | None |
| `worlds-temper` | 2,904 / 2,904 | 2,883 / 21 | 85 | 0 | 100 / 0 | 198.88 / 203.35 | 775.27 / 11.88 | None |
| **Total** | **5,762 / 5,762** | **5,737 / 25** | **16,912** | **0** | | | | |

The five `real-*` pairs covered real-loop / end-to-end respectively: Skein 325 / 3, Smith 15 / 51, Jig 4 / 3, Temper 100 / 136, Hearth 10 / 5. These counts map the observed binary IDs through `tools/tiers/layers.toml`; all 652 passed. The browser and process pairs supply additional end-to-end coverage. `process-temper` ran 49 in `temper-box::process` and one each in `temper-box::proof_live`, `temper-box::live_github_managed` (the fake `managed_ready_client`) and `temper::process`. `worlds-temper` ran 523 client, 2,280 engine-domain and 101 one-process cases, with 6, 4 and 11 failures respectively.

| Budgeted pair | CPU user + system, s | Ceiling suite / test CPU s | Hard wall / nextest global wall s | Peak CPU test (binary and name) |
|---|---:|---:|---:|---|
| `browser-temper` | 113.991514 + 42.041234 | 205 / 60 | 300 / 120 | `temper-client-browser-world::browser_all` `browser_pages::a_chat_opens_at_its_end_and_reads_back_keeping_its_place` |
| `browser-jig` | 5.790176 + 3.387441 | 25 / 60 | 300 / 120 | `jig-client-browser-world::browser_attacks` `a_page_of_another_site_cannot_make_a_request_as_the_person` |
| `browser-skein` | 49.233081 + 34.191040 | 217.5 / 60 | 435 / 240 | `skein-ui-web-tests::browser_stories` `live_tree::the_live_tree_applies_each_patch_in_place` |
| `process-temper` | 290.696943 + 92.393174 | 540 / 60 | 1,080 / 1,500 | `temper-box::proof_live` `rung_b0s_walk_passes_offline_on_its_twin` |

No collector or nextest wall cap fired. The `real-skein` real-loop comparison was **4.52 CPU s vs 3.70 s**, advisory only; the 6 December report also recorded that warning. This is not a failed test or evidence of a CPU regression. The other real layers produced no over-ceiling warning.

### Run receipts

Times are UTC; load is the 1-, 5-, and 15-minute average at pair start. The nextest IDs below identify local runs, not Forgejo jobs.

| Pair | Start | Load | Nextest ID |
|---|---|---|---|
| `browser-temper` | 12:46:30 | 2.26 / 2.20 / 2.95 | `9ca8ebe2-4f52-44b3-9ee2-ae4b3ad29c22` |
| `real-skein` | 12:54:00 | 10.25 / 7.51 / 5.24 | `ba5f721d-581b-4d46-97c4-972039e9ed5f` |
| `real-smith` | 12:54:28 | 8.23 / 7.28 / 5.23 | `52fc71bf-ba47-4b5d-afcb-2913e62c066f` |
| `real-jig` | 12:55:08 | 6.68 / 7.00 / 5.22 | `169d07a6-4698-4590-9756-57b35bff5520` |
| `real-temper` | 12:55:29 | 7.87 / 7.27 / 5.35 | `5f93bd0d-a712-4cc3-ac0a-1fb756d7e89e` |
| `real-hearth` | 12:58:21 | 7.17 / 8.21 / 6.12 | `a3316483-3f81-4d5d-a494-4b53ffbf2a84` |
| `browser-jig` | 12:58:39 | 6.29 / 7.97 / 6.07 | `ca2caaf5-7142-4ec3-a72e-8713bb126c97` |
| `browser-skein` | 12:59:04 | 5.73 / 7.70 / 6.03 | `422a782d-7293-4edb-bdc5-70129ba52e6f` |
| `process-temper` | 13:00:08 | 7.98 / 8.07 / 6.28 | `15a2877e-786f-4ca4-8f8b-4882923c64b7` |
| `fuzzy-skein` | 13:04:46 | 2.72 / 5.94 / 5.96 | `1aeef587-eb28-4a05-99c7-4214ffa06d13` |
| `fuzzy-smith` | 13:05:44 | 5.22 / 6.16 / 6.04 | `c9d7d86a-53de-42b3-a4fb-e5d7dd19146e` |
| `fuzzy-jig` | 13:06:13 | 5.47 / 6.13 / 6.04 | `82bf1b0a-b142-4b1d-a349-a90320844ff4` |
| `fuzzy-temper` | 13:07:39 | 6.11 / 6.24 / 6.08 | `c779298c-6bea-4575-92a9-f65d300de889` |
| `fuzzy-hearth` | 13:10:27 | 5.71 / 6.16 / 6.09 | `3a44b3ea-63a3-49df-9078-49e4c0c31f29` |
| `worlds-jig` | 13:11:01 | 5.02 / 5.95 / 6.03 | `c5237226-fc5e-4b36-890c-d478d0c76e68` |
| `worlds-temper` | 13:11:33 | 6.12 / 6.11 / 6.07 | `7b44b8e5-4cb6-4a9e-b303-36eb6fa4767d` |

The source of the tables is the worker's ignored `target/after-2026-12-08.h698UL/`: `<pair>.log` and `<pair>.summary`, with nextest `command-output.txt`, `junit.xml`, `run.json` and `records/` inside `<pair>/`. Isolated runs use `alone-*` stems in the same directory. The report retains the essential evidence; those scratch files are not uploaded or part of the change.

## 3. Exact failures and isolated evidence

The suite log for each failure was read first. Each recheck used the same pair command and checkout with a new `DIR` and `-- -E 'binary_id(=BINARY) & test(=NAME)'`. From 13:15:12 to 13:19:30 UTC, each selected and executed exactly one test. Each returned 100 from the runner and 0 from CPU summary. None was starved, unobserved or incomplete. The isolated subscription test alone recorded one leaked descendant; the whole-pair attempt recorded none. The suite failures remain failures. No passing isolated run was observed, so this run supplies no suite-red/isolated-pass flake evidence. Groups are by first diagnostic, not established common causes.

| Pair and exact binary | Exact test | Suite status, wall and position | Alone status and wall | Alone nextest ID |
|---|---|---|---|---|
| `browser-temper` / `temper-client-browser-world::browser_all` | `browser_playground::whiteboard_walks_the_pair_tour_in_the_built_playground` | FAIL 3.499 s (10/15) | FAIL 4.108 s | `5b09f79b-20c5-4d43-8782-0d5c05e42635` |
| `browser-skein` / `skein-browser-world::browser_real` | `folds_away::a_disclosure_keeps_a_toggle_until_its_default_or_address_changes` | FAIL 1.097 s (28/76) | FAIL 1.239 s | `ea2d59e1-7570-4683-8406-2bbbcb789a7f` |
| `process-temper` / `temper-box::process` | `fake_backends::walk::program_here::a_fresh_box_opted_into_confinement_answers_its_first_subscription_trial` | FAIL 61.026 s (51/52) | FAIL 61.672 s | `9e621c4d-bd2f-4ae0-bfc6-6b0f309af76f` |
| `worlds-jig` / `jig-core-world::suite` | `deployment_acts::a_close_refuses_what_is_no_persons_live_conversation` | FAIL 0.050 s (177/1333) | FAIL 0.235 s | `51948555-7f9a-446a-9a88-13db81113d44` |

- **Temper Chromium:** `temper/tests/client-browser/tests/browser_all/browser_playground.rs:406`, person 0 step 31, `browser refused act: Covered`. This step presses **Close playground panel** after the arrival dialog goes away; the snapshot still shows the Playground dialog and the Pair tour at **Ask for it**, with **Send it in a new chat**. The first refusal repeated alone. It is not the historical step-45 landed-paragraph miss or the historic suite wall cancellation. Pair start load was 2.26 / 2.20 / 2.95; alone 4.46 / 5.40 / 5.81.
- **Skein Chromium:** `skein/tests/browser/tests/suite/folds_away.rs:102`, person 0 step 16, `unexpected Exception: Uncaught`. The snapshot returned to the **Opening notes** loading page after the query/address change; the script was waiting for focus. The same step and exception repeated alone. No exception cause was established. Pair start load 5.73 / 7.70 / 6.03; alone 4.29 / 5.24 / 5.73.
- **Confined subscription:** the fake-backend `--confine` walk failed the referee at `skein/testing/skein-world/src/lib.rs:95`: `The expected model check did not settle at Ready`. The suite snapshot still had **I’ve signed in** and **Model none yet**; the isolated snapshot showed the signed-in Claude Code source and **Continue**, but still did not reach Ready. The latter leaked one descendant. This is a story deadline, not nextest cancellation, a build refusal, or proof of a host confinement prerequisite failure. Pair start load 7.98 / 8.07 / 6.28; alone 4.03 / 5.17 / 5.70.
- **Jig close replay:** `jig/tests/core/tests/suite/deployment_acts.rs:131`, seed 1801. The same over-grace close refusal returns on replay, but the commit count grows from 15 to 16 where it should remain 15. Both attempts hit this check; neither was testing the later ended-conversation refusal yet.

The remaining failures are all in `worlds-temper`. The subsection gives the binary ID for every row; `ABRT` is nextest's `SIGABRT` (signal 6), rather than a timeout.

### `temper-client-world::suite`

| Exact test | Suite / alone wall s (both FAIL) | Alone nextest ID | First diagnostic in both |
|---|---:|---|---|
| `dial::what_reaches_a_person_follows_the_classes_and_away` | 0.251 / 0.620 | `9c45d2d2-b669-42cd-9528-83a1e5d29ebb` | `dial.rs:357`: missing `Asks you` column. |
| `playground::a_running_playground_read_does_not_start_it_again` | 0.085 / 0.072 | `ce093944-853f-4807-93c1-65a5fdd4a1c3` | `playground.rs:122`: no `Playground` region after two visits. |
| `playground::running_playground_pages_list_the_scripted_facts_without_offering_to_add_anything` | 0.126 / 0.176 | `d8a7d438-72d3-40cd-a528-df6264560864` | `playground.rs:133`: region absent where expected on Chats (`false` vs `true`). |
| `playground::try_run_and_leave_the_playground_through_its_banner` | 0.120 / 0.151 | `76426a44-1048-4de2-904c-e1bad86504c1` | `playground.rs:82`: region absent. |
| `quiet_chat::a_quiet_tui_chat_streams_only_settings_while_other_work_runs` | 0.187 / 0.211 | `a78cd28b-deff-4c37-be02-aac58db734ef` | `quiet_chat.rs:205`: status `● Live · project-1 · scripted` lacks `playground`, before the traffic check. |
| `tui::a_playground_the_browser_starts_shows_in_the_tuis_header_and_quiet_line` | 0.202 / 0.232 | `7190763f-76b9-48c1-bf9a-2891364625ea` | `tui.rs:818`: status does not end in `playground`. |

The last five rows are a place to start tracing the running playground's web region and TUI status. The missing dial column is a separate first diagnostic.

### `temper-engine-domain-world::suite`

| Exact test | Suite / alone status and wall s | Alone nextest ID | First diagnostic in both |
|---|---|---|---|
| `checks::a_reserved_room_wait_keeps_its_due_procedure_wake` | ABRT 0.050 / 0.372 | `a97aed2e-172e-4f42-a0f8-d62463ebbd52` | Test thread stack overflow. |
| `checks::a_room_wait_keeps_its_in_flight_read_wake` | ABRT 0.076 / 0.542 | `40dfa61f-a83e-4431-8e3e-b889c66a81df` | Test thread stack overflow. |
| `forge_routes::triager_prover::a_red_meets_the_triager_and_prover_then_clears` | FAIL 0.056 / 0.291 | `afba811f-1b29-42bd-9ccd-81c8654db180` | `temper/tests/engine/domain/src/direct.rs:703`: seed 71, at 0 ns, immediate work did not settle in 200 steps. |
| `forge_routes::ways::a_home_landing_redraws_the_watched_offer_in_order` | FAIL 0.224 / 0.402 | `8b4d57a1-a966-4cfd-9a69-940a425f6959` | `forge_routes/ways.rs:178`: card fact `Model: gpt-6.1-sol · high` instead of `Charter: goal, the project's`, before the landing action. |

### `temper-one-process-world::suite`

| Exact test | Suite / alone wall s (both FAIL) | Alone nextest ID | Diagnostic group |
|---|---:|---|---|
| `one_process::a_person_signs_in_by_the_printed_link_and_a_chat_is_answered` | 0.918 / 1.578 | `b79922bd-2fe5-4d80-a284-b4243ad1c724` | Adoption words |
| `one_process::a_restart_over_a_live_change_answers_a_person` | 0.939 / 0.893 | `c9477abc-0726-4b3a-9116-3576b6cb9ab9` | Repositories link |
| `one_process::a_signal_mid_run_interrupts_a_chats_run_and_the_next_start_takes_it_again` | 0.969 / 0.993 | `f549d89a-dad6-4c2a-ae86-8e99002f4185` | Adoption words |
| `one_process::a_signal_mid_run_interrupts_a_coding_run_and_the_next_start_takes_it_again` | 0.811 / 0.803 | `7470bbef-0286-40b5-b197-ef476f4cf66c` | Repositories link |
| `one_process::an_adopted_repository_gets_its_change_pushed_through_git` | 0.773 / 0.777 | `2b8fe608-c6bc-407d-b56a-bb8dabb9c236` | Repositories link |
| `restarts::a_unit_signal_interrupts_the_held_chat_and_reopens_the_same_disk` | 1.261 / 1.239 | `c7f66bf1-a090-491e-8d81-23d683303f5a` | Adoption words |
| `story_a::a_landed_change_is_found_after_a_crash_of_every_process` | 0.811 / 0.827 | `591a9a60-6931-4820-bdcb-f09c07d970b0` | Repositories link |
| `upgrade::an_opened_worker_may_stay_after_its_deployment_stops` | 0.916 / 0.908 | `b70cf225-2fa7-4f56-a6d8-8a6d32444d07` | Adoption words |
| `upgrade::rehearsal_preserves_the_deployment_then_start_and_back_obey_the_first_commit` | 0.889 / 0.920 | `a0800158-0bc2-41fb-9878-80a49e8ef23d` | Adoption words |
| `upgrade::the_settled_image_matches_the_story` | 3.929 / 4.782 | `bbd8beb9-b4dc-4c2d-b4d6-15d94ddfdd55` | Image drift |
| `whiteboard_tours::whiteboard_tours_leave_the_terminal_on_the_project_and_start_over` | 1.947 / 2.237 | `402ccb85-c955-4073-b560-7988dc76585d` | Tour chat |

- **Adoption words:** `temper/tests/one-process/src/world.rs:1514`, expected successful adoption but got `CoreRefused(Limit { which: Admission { which: Words } })`. The five named stories stop at this shared setup action, not at their later restart, signal or upgrade assertions.
- **Repositories link:** `temper/tests/one-process/src/world.rs:1154`, person step 3 missing exact link **Repositories**. No adoption key was sent, answered or made durable. The four named stories stop there, before their later checks. This is a different first refusal from the admission cases.
- **Image drift:** `temper/tests/one-process/src/upgrade/story/runner.rs:98`: `state/generations/1/store/logs/0000000000000000/0000000000000003: differs` in both runs. No regeneration was requested or performed.
- **Tour chat:** `temper/tests/one-process/tests/suite/whiteboard_tours.rs:196`: `the chat started from the browser` expectation fails. This is the one-process tour, not the built Chromium tour above.

## 4. Against the 7 December ledger

These are independent local results on the present main checkout, not backfilled verdicts on [the 7 December candidate](after-tier-2026-12-07.md). Joining that ledger's exact binary and test names against the whole-pair JUnit gives **229 passes, three failures and three names without a selection**, plus two budget keys. The three historical names still red here are the built Pair tour, the TUI playground header and quiet line, and the settled image. Two absent names are the already retired project-questions checks. The third, `temper-engine-domain-world::suite` `forge_routes::ways::triager::the_start_backfill_moves_an_already_live_triager`, is absent from both this selection and the checked-out test source; no successor verdict is inferred.

Of the 11 slow-tier names previously lacking worker evidence, ten passed and the built Pair tour failed. The exact Skein Chromium case `skein-ui-web-tests::browser_example` `opening_by_key_focuses_the_dialog_before_its_controls` passed in 1.044 s (51/76). In `temper-box::process`, `a_first_run_lays_whiteboard_starts_over_and_leaves`, `fake_backends::deployment::a_stopped_deployment_restored_at_its_place_uses_new_files`, and `tui_box::temper_box_signs_in_on_its_pty_and_quitting_stops_its_box_and_steps` passed in 3.949, 3.888 and 14.675 s. `temper-box::proof_live` `rung_b0s_walk_passes_offline_on_its_twin` passed in 154.742 s. The remaining five old browser-page failures all passed: enter/composer (7.173 s), history (13.616 s), chat read-back (27.689 s), Tasks transcript (14.283 s), and Work (7.425 s), all in `temper-client-browser-world::browser_all`. The two previously unobserved budget keys have local whole-pair results within budget, not hosted or candidate results. The historical real-loop 5.4 deadline did not recur here: its exact case passed in 18.600 s (226/236), with a slow notice but no timeout.

## 5. Docs and work left

The separate **local** repository citations command `python3 -I -B tools/citations/citations.py --all` ran on the same clean SHA and tree from 13:14:57 to 13:15:09 UTC. It exited 0 with `citations: 0 broken in HEAD` (`citations.log`). It does **not** fill the hosted docs slot. The hosted plan, exact docs command and the job/JUnit evidence for the held status need the authorized worker or its operator; the local results do not settle them. The 25 reproduced failures and the advisory CPU comparison are findings for follow-up, not repairs in this report. No fixtures, expectations, selection, seeds, budgets or limits changed.
