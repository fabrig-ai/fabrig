# Local after-tier repair confirmation, 8 December 2026

All 16 unfiltered local fallback pairs completed on the repaired goal revision: **5,762 selected, 5,762 executed and passed, zero failed or unrun.** All 25 exact failures from the [baseline inventory](after-tier-2026-12-08.md) passed in their whole pairs. No enforced budget was exceeded. The advisory Skein real-loop CPU warning remains. **This is not a hosted `after` verdict.**

## 1. Revision and run conditions

The checkout was clean at `7e28014540d4fa1f193f4b94d7b9e776271eddd5` (the goal tip after the ninth repair merged), tree `314f990dcc66d4f82ca6b347ff46352d432505b1`, throughout the measurements. The comparison is to the baseline on `e82626c4a3528f6eba59409c9a325e5b96bde384`, not to an early merge. The nine landed repair reports were read before running. In particular, the settled-image repair accounted for four intentionally stale members (three logs and the snapshot) before regeneration. The recorded instruction, usage and spend deltas reflect the standing-role file hand-off and removed settings tools; independent observations agreed byte for byte. The confirmation ran the comparison with `TEMPER_TEST_UPGRADE_IMAGE` unset, without writing the fixture.

The 16 pairs ran in the order below from `14:08:53` to `14:33:13` UTC. For each pair, with `TEMPER_BUNDLE=none TEMPER_INTERNAL_BUNDLE=none`:

```sh
tools/tiers/run --cpu DIR TREE TIER
tools/tiers/cpu-summary DIR --budgets tools/tiers/budgets.toml --pair PAIR
```

Each `DIR` was fresh and `PAIR` is `TIER-TREE`. The repository profiles, package map and runner set the selection and built the prerequisites; no caller filters, seed, thread or limit overrides were supplied. The worker was Linux x86_64 with eight CPUs visible and allowed (`0-7`), 15 GiB RAM, no swap and 30 GiB free disk at context capture. It used the worker's normal Cargo on `PATH`, Rust nightly 1.101.0, nextest 0.9.148, native and `wasm32-unknown-unknown` targets, Chromium 147.0.7727.101, DejaVu and Liberation fonts, GCC 14.2.0, and the installed pinned Forgejo and runner for owned scratch fixtures.

## 2. Whole-pair results

Selected and skipped are nextest's counts; skipped means outside the selection, not unrun. Executed counts distinct cases with a CPU record. The JUnit identities and CPU records matched one to one: every selected case completed successfully on its first attempt. No setup failures, runner refusals, starved runs or attempts, unobserved, leaked or incomplete attempts were recorded. Test wall spans accounted execution; pair wall is elapsed whole seconds including prerequisite and test builds but excluding the separate summary. CPU is user plus system for the test and its waited and reaped descendants, within the collector's stated scope.

| Pair | Selected / executed | Passed / failed | Skipped | Unstarted | Run / summary exit | Test / pair wall s | Suite / peak CPU s | Pair budget |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `browser-temper` | 15 / 15 | 15 / 0 | 0 | 0 | 0 / 0 | 61.56 / 268 | 189.02 / 42.53 | Within budget |
| `real-skein` | 328 / 328 | 328 / 0 | 47 | 0 | 0 / 0 | 4.02 / 12 | 4.83 / 0.23 | No budget set |
| `real-smith` | 66 / 66 | 66 / 0 | 0 | 0 | 0 / 0 | 7.36 / 28 | 12.00 / 6.07 | No budget set |
| `real-jig` | 7 / 7 | 7 / 0 | 0 | 0 | 0 / 0 | 0.60 / 14 | 1.09 / 0.58 | No budget set |
| `real-temper` | 236 / 236 | 236 / 0 | 18 | 0 | 0 / 0 | 75.32 / 153 | 201.18 / 18.18 | No budget set |
| `real-hearth` | 15 / 15 | 15 / 0 | 1 | 0 | 0 / 0 | 0.32 / 11 | 0.58 / 0.07 | No budget set |
| `browser-jig` | 6 / 6 | 6 / 0 | 0 | 0 | 0 / 0 | 2.82 / 21 | 9.96 / 2.02 | Within budget |
| `browser-skein` | 76 / 76 | 76 / 0 | 0 | 0 | 0 / 0 | 43.30 / 57 | 88.63 / 4.44 | Within budget |
| `process-temper` | 52 / 52 | 52 / 0 | 12 | 0 | 0 / 0 | 238.97 / 257 | 381.20 / 52.93 | Within budget |
| `fuzzy-skein` | 206 / 206 | 206 / 0 | 2,275 | 0 | 0 / 0 | 34.77 / 49 | 133.93 / 25.68 | No budget set |
| `fuzzy-smith` | 63 / 63 | 63 / 0 | 1,643 | 0 | 0 / 0 | 9.55 / 27 | 34.73 / 5.22 | No budget set |
| `fuzzy-jig` | 189 / 189 | 189 / 0 | 3,964 | 0 | 0 / 0 | 39.56 / 86 | 153.21 / 11.61 | No budget set |
| `fuzzy-temper` | 195 / 195 | 195 / 0 | 8,381 | 0 | 0 / 0 | 88.45 / 171 | 327.00 / 16.76 | No budget set |
| `fuzzy-hearth` | 71 / 71 | 71 / 0 | 433 | 0 | 0 / 0 | 24.61 / 32 | 80.36 / 12.93 | No budget set |
| `worlds-jig` | 1,333 / 1,333 | 1,333 / 0 | 54 | 0 | 0 / 0 | 25.71 / 30 | 98.18 / 1.22 | No budget set |
| `worlds-temper` | 2,904 / 2,904 | 2,904 / 0 | 85 | 0 | 0 / 0 | 233.75 / 239 | 820.85 / 27.18 | No budget set |
| **Total** | **5,762 / 5,762** | **5,762 / 0** | **16,913** | **0** | | | | |

Selected counts match the baseline in all 16 pairs. `fuzzy-temper` reported one more skipped case (8,381 vs 8,380). The five `real-*` pairs passed **652** cases. Mapping the executed binary IDs through `tools/tiers/layers.toml` gives real-loop / end-to-end respectively: Skein 325 / 3, Smith 15 / 51, Jig 4 / 3, Temper 100 / 136, and Hearth 10 / 5. The three browser pairs added 97 Chromium cases, including the built Pair tour. `process-temper` passed 49 in `temper-box::process` and one each in `temper::process`, `temper-box::proof_live` (offline twin), and `temper-box::live_github_managed` (fake `managed_ready_client`). This includes the confined subscription walk through Ready, not a real sign-in. `worlds-temper` passed all 523 client, 2,280 engine-domain and 101 one-process cases, including the terminal/browser tour and byte-exact settled-story check.

### Budget receipts

The four pairs with enforced budgets were all within the suite and per-test CPU ceilings and both wall limits. Only `real-skein` emitted a layer advisory: **4.79 CPU s against 3.70 s** for its real-loop layer. That repeats the baseline warning; it is not an enforced pair-budget failure. The browser-temper suite used 189.02 of its 205 CPU seconds; its peak test was the now-complete Pair tour (42.53 of 60 CPU seconds).

| Budgeted pair | User + system CPU s | Suite / test CPU ceiling s | Hard / nextest global wall s | Peak CPU test (exact binary / name) |
|---|---:|---:|---:|---|
| `browser-temper` | 148.592354 + 40.427885 | 205 / 60 | 300 / 120 | `temper-client-browser-world::browser_all` / `browser_playground::whiteboard_walks_the_pair_tour_in_the_built_playground` |
| `browser-jig` | 5.971214 + 3.987321 | 25 / 60 | 300 / 120 | `jig-client-browser-world::browser_attacks` / `a_page_of_another_site_cannot_make_a_request_as_the_person` |
| `browser-skein` | 51.840845 + 36.787026 | 217.5 / 60 | 435 / 240 | `skein-ui-web-tests::browser_stories` / `live_tree::the_live_tree_applies_each_patch_in_place` |
| `process-temper` | 290.885590 + 90.316353 | 540 / 60 | 1,080 / 1,500 | `temper-box::process` / `a_csv_change_passes_ci_and_a_blocking_agent_review_on_the_owned_forge_then_lands_and_survives_restart` |

### Run receipts

Start times are UTC on 8 December; load is the preceding 1, 5 and 15 minutes. Attempt timestamps and durations show a maximum overlap of four in every pair, including browsers and process. The overlay retained their configured thread figures (one and three respectively); the source of the effective concurrency was not verified. These measurements do not reconstruct hosted scheduling.

| Pair | Start | Load | Nextest run ID | Max overlap | CPU attempts |
|---|---|---|---|---:|---:|
| `browser-temper` | 14:08:53 | 4.19 / 5.53 / 5.52 | `523b6456-7574-48ca-a5f9-310b3139012d` | 4 | 15 |
| `real-skein` | 14:13:21 | 5.95 / 5.91 / 5.62 | `db9af528-fb9c-4ed1-a149-1c6e905a1972` | 4 | 328 |
| `real-smith` | 14:13:33 | 5.41 / 5.80 / 5.59 | `f6120511-70e3-4b0d-9049-b05e3e61e65e` | 4 | 66 |
| `real-jig` | 14:14:02 | 5.17 / 5.72 / 5.57 | `b78420f4-81c8-478c-8e9e-655620727350` | 4 | 7 |
| `real-temper` | 14:14:17 | 4.93 / 5.63 / 5.54 | `78def27a-358e-4c82-9efb-2e416ffb78f3` | 4 | 236 |
| `real-hearth` | 14:16:50 | 4.03 / 5.49 / 5.53 | `fd358369-1d7b-4a76-bf65-9acb52210af8` | 4 | 15 |
| `browser-jig` | 14:17:02 | 4.03 / 5.44 / 5.52 | `4ca13fe6-c8c3-4209-8cf4-03ff919af5cf` | 4 | 6 |
| `browser-skein` | 14:17:23 | 5.81 / 5.72 / 5.61 | `cde6ebde-c048-4363-b06f-f6ddc50f249e` | 4 | 76 |
| `process-temper` | 14:18:20 | 7.17 / 6.26 / 5.81 | `36c101ac-0aad-40e6-943c-127d2756f628` | 4 | 52 |
| `fuzzy-skein` | 14:22:37 | 2.67 / 4.55 / 5.24 | `43ce123f-09b6-4b46-8458-e845d5d65aeb` | 4 | 206 |
| `fuzzy-smith` | 14:23:27 | 4.29 / 4.70 / 5.25 | `7a4e8d34-0148-4fd1-b5fb-6d07cc127525` | 4 | 63 |
| `fuzzy-jig` | 14:23:54 | 5.50 / 4.95 / 5.32 | `827fb934-f43d-49dd-a2fc-10847d58db71` | 4 | 189 |
| `fuzzy-temper` | 14:25:20 | 6.19 / 5.41 / 5.46 | `53762804-381c-4d1f-8d28-c4f88e30cbc3` | 4 | 195 |
| `fuzzy-hearth` | 14:28:11 | 5.90 / 5.96 / 5.69 | `1512ac53-ac65-4d0b-94c4-41d4642e0268` | 4 | 71 |
| `worlds-jig` | 14:28:43 | 5.12 / 5.77 / 5.63 | `2ac01603-6ccb-476a-b7b3-68fe28d2c2e6` | 4 | 1,333 |
| `worlds-temper` | 14:29:13 | 4.81 / 5.62 / 5.59 | `b0702e8b-4aa5-46cd-a9db-398e0b2c2667` | 4 | 2,904 |

The scratch evidence is under the worker's ignored `target/after-confirm-2026-12-08.PhM44W/`: `<pair>.log` and `<pair>.summary`, with `junit.xml`, `command-output.txt`, `run.json` and `records/` inside each `<pair>/`. These receipts are retained here; the scratch files are not uploaded or part of this change.

## 3. Exact formerly failing cases

Each outcome is a join on pair, exact JUnit binary ID and exact name against the baseline inventory's section 3. All 25 were found and passed in the full selection; none has been replaced by an isolated pass. Wall seconds below are from whole-pair JUnit.

| Pair | Exact binary ID | Exact test | Outcome | Wall s |
|---|---|---|---|---:|
| `browser-temper` | `temper-client-browser-world::browser_all` | `browser_playground::whiteboard_walks_the_pair_tour_in_the_built_playground` | PASS | 38.979 |
| `browser-skein` | `skein-browser-world::browser_real` | `folds_away::a_disclosure_keeps_a_toggle_until_its_default_or_address_changes` | PASS | 1.047 |
| `process-temper` | `temper-box::process` | `fake_backends::walk::program_here::a_fresh_box_opted_into_confinement_answers_its_first_subscription_trial` | PASS | 1.643 |
| `worlds-jig` | `jig-core-world::suite` | `deployment_acts::a_close_refuses_what_is_no_persons_live_conversation` | PASS | 0.061 |
| `worlds-temper` | `temper-client-world::suite` | `dial::what_reaches_a_person_follows_the_classes_and_away` | PASS | 0.428 |
| `worlds-temper` | `temper-client-world::suite` | `playground::a_running_playground_read_does_not_start_it_again` | PASS | 0.088 |
| `worlds-temper` | `temper-client-world::suite` | `playground::running_playground_pages_list_the_scripted_facts_without_offering_to_add_anything` | PASS | 0.173 |
| `worlds-temper` | `temper-client-world::suite` | `playground::try_run_and_leave_the_playground_through_its_banner` | PASS | 0.159 |
| `worlds-temper` | `temper-client-world::suite` | `quiet_chat::a_quiet_tui_chat_streams_only_settings_while_other_work_runs` | PASS | 0.280 |
| `worlds-temper` | `temper-client-world::suite` | `tui::a_playground_the_browser_starts_shows_in_the_tuis_header_and_quiet_line` | PASS | 0.239 |
| `worlds-temper` | `temper-engine-domain-world::suite` | `checks::a_reserved_room_wait_keeps_its_due_procedure_wake` | PASS | 0.139 |
| `worlds-temper` | `temper-engine-domain-world::suite` | `checks::a_room_wait_keeps_its_in_flight_read_wake` | PASS | 0.134 |
| `worlds-temper` | `temper-engine-domain-world::suite` | `forge_routes::triager_prover::a_red_meets_the_triager_and_prover_then_clears` | PASS | 0.845 |
| `worlds-temper` | `temper-engine-domain-world::suite` | `forge_routes::ways::a_home_landing_redraws_the_watched_offer_in_order` | PASS | 0.312 |
| `worlds-temper` | `temper-one-process-world::suite` | `one_process::a_person_signs_in_by_the_printed_link_and_a_chat_is_answered` | PASS | 2.004 |
| `worlds-temper` | `temper-one-process-world::suite` | `one_process::a_restart_over_a_live_change_answers_a_person` | PASS | 4.894 |
| `worlds-temper` | `temper-one-process-world::suite` | `one_process::a_signal_mid_run_interrupts_a_chats_run_and_the_next_start_takes_it_again` | PASS | 2.978 |
| `worlds-temper` | `temper-one-process-world::suite` | `one_process::a_signal_mid_run_interrupts_a_coding_run_and_the_next_start_takes_it_again` | PASS | 5.406 |
| `worlds-temper` | `temper-one-process-world::suite` | `one_process::an_adopted_repository_gets_its_change_pushed_through_git` | PASS | 3.671 |
| `worlds-temper` | `temper-one-process-world::suite` | `restarts::a_unit_signal_interrupts_the_held_chat_and_reopens_the_same_disk` | PASS | 4.044 |
| `worlds-temper` | `temper-one-process-world::suite` | `story_a::a_landed_change_is_found_after_a_crash_of_every_process` | PASS | 4.909 |
| `worlds-temper` | `temper-one-process-world::suite` | `upgrade::an_opened_worker_may_stay_after_its_deployment_stops` | PASS | 2.436 |
| `worlds-temper` | `temper-one-process-world::suite` | `upgrade::rehearsal_preserves_the_deployment_then_start_and_back_obey_the_first_commit` | PASS | 3.195 |
| `worlds-temper` | `temper-one-process-world::suite` | `upgrade::the_settled_image_matches_the_story` | PASS | 4.117 |
| `worlds-temper` | `temper-one-process-world::suite` | `whiteboard_tours::whiteboard_tours_leave_the_terminal_on_the_project_and_start_over` | PASS | 27.509 |

There were no newly observed test failures, retry or flake outcomes, or setup/runner failures to classify or recheck. The baseline reproductions remain evidence on the baseline revision, not flakes inferred from passing on a changed tree.

## 4. Local docs check and uncovered scope

Separately from the suite, `python3 -I -B tools/citations/citations.py --all` ran on the same clean revision from `14:33:19` to `14:33:35` UTC. It exited 0 with `citations: 0 broken in HEAD` (`citations.log`). This checks repository citations locally; it does not fill the hosted docs slot.

The hosted manifest, exact docs command and worker-specific evidence are still unavailable. The [linked hosted status #3579](https://git.fabrig.ai/fabrig-ai/fabrig/actions/runs/3579) is on `d79adeb335949de757b5b1e264a1c12bcb3887b7`, not the measured revision. It is pending, held after three runner faults with `no step`, and no job attempt resolved. It supplies neither a test nor a docs verdict. No hosted inputs, separately scheduled live or campaign profiles, separate conformance pair, external service probes, or account keys were used. No tests, fixtures, selections, limits or runner settings changed in this verification.
