# Combined after-tier evidence, 7 December 2026

This record joins the repair evidence for task 39072. The route sweep is complete on the combined source tree. Historical after runs, producers’ diagnostic runs, combined verification and post-main results are different evidence. **Post-main: pending.**

## Source under test

Combined checkout `a6ef3dd4c3874243e11d9d0fabc1c9469f6980b9`, tree `4fff7205299dc659fb8a8a76183ce9db988042c7`, matches goal receipt `17920a02bd8aab93b0a40a47a660d8dc3b4bfb51` and the checked route candidate `e18ac36b340ac021addc85a8be8d5d146366668f` byte for byte. The verification checkout was clean before the runs. `git merge-base --is-ancestor` confirmed the historical latest head (#3521, `62165bcdf6ef81867faaef814832a0c2b109a048`) and every merge receipt below in the checkout. The checked candidates on older trees are evidence for their producers, not replacements for the combined run. Last observed forge `main`: `3d62035f9c914271088bebb964685591783f778a`.

| Receipt | Producer |
|---|---|
| `f1ddc7fd29fa` | 39052, Whiteboard tours and Needs you |
| `a7e0af5346646` | 39058, Jig wait bounds |
| `422d4693aa29` | 39060, revision size and settings files |
| `a6d41c36e5e3` | 39061, route and document worlds |
| `c258bd31` | 39062, first run and offline proof |
| `b76d3694` | 39063, client role and density |
| `b7638e134708` | 39064, settled image, golden and Story A |
| `1b7ae6920caa` | 39077, real-loop worlds |
| `1b80dd11c216` | 39094, older Jig, client and Skein Chromium |
| `b8efc3a3f9ea` | 39095, older engine worlds |
| `d51a666bbc92` | 39100, five Chromium browser-page rechecks |
| `79a6bc9a47c6` | 39102, stopped deployment |
| `cd4b33eb6b35` | 39111, finding deferrals |
| `e6304c767aac` | 39157, path sign-offs |
| `bbe386e4bfb2` | 39155, review holds and read reserve |
| `39b0767ca3d5` | 39156, finding worlds |
| `1611620805f8` | 39154, Turn worlds |
| `17920a02bd8a` | 39113, smaller route worlds on the join |

39070 is a verification result on `955506c9106c588d014c21b8bb024757badfb84f`, not a merge dependency. It observed the two document cases and scoped Jig paging pass and case 5.4 fail at its referee deadline.

## Whole browser and process tiers

The historical figures below are the after-evidence worker log figures (§2), including each worker's own budget label. They are not reevaluations under today's allowances. `CPU` is user plus system, including descendants. The current unmodified `tools/tiers/budgets.toml` allowances are **205 s suite / 60 s per test / 300 s hard wall** for `browser-temper` and **540 / 60 / 1080 s** for `process-temper`. The nextest global limits are independently **120 s** and **25 min**, respectively. A per-test SIGTERM at the 120 s browser profile limit is not an assertion failure, and a wall-limited partial suite is not passing evidence even if it used less CPU than its suite allowance. `tools/tiers/budgets.md`, §8 treats full binary counts separately from partial measurements; a named pass or a gate count is not a whole-tier CPU result.

| After run | Pair | Ran / selected | Pass / fail | CPU total (user / system), s | Wall, s | Starved runs / leaked / incomplete | Recorded budget |
|---|---|---:|---:|---:|---:|---:|---|
| #3524 | browser-temper | 12 / 15 | 11 / 1 | 175.710769 (124.817373 / 50.893396) | 120.152790 | 1 / 4 / 0 | over |
| #3524 | process-temper | 50 / 50 | 48 / 2 | 404.603438 (296.289782 / 108.313656) | 149.847970 | 0 / 0 / 0 | over |
| #3526 | browser-temper | 13 / 15 | 12 / 1 | 187.777802 (133.383300 / 54.394502) | 120.127071 | 1 / 3 / 0 | over |
| #3526 | process-temper | 50 / 50 | 48 / 2 | 384.373385 (282.099285 / 102.274100) | 133.150282 | 0 / 0 / 0 | within |
| #3531 | browser-temper | 13 / 15 | 7 / 6 | 105.067519 | 120.102196 | 1 / 0 / 0 | 120 s bound reached |
| #3531 | process-temper | 50 / 50 | 47 / 3 | 405.105083 | 174.774691 | 0 / 0 / 0 | over |

#3524 stopped Work 11.506 s into its attempt; #3526 stopped the built Pair tour 2.460 s into its attempt. #3531 also records a built Pair SIGTERM. Tests not started before those limits have no verdict. #3524 and #3526 each included the first run and offline twin failures. The historical budget rows in the ledger below retain the exact runs with failure rows; a worker stopping at a bound need not have emitted a separate budget failure row.

**No authorized worker run matches the combined commit or a known identical tree.** Free confirmed that Forgejo #3805 tested `main` at `3d62035f9c914271088bebb964685591783f778a` (tree `019d2bdbbcfa5cb084ba3d839117485b45eb5bdc`), not this work. The candidate's browser starts and completions, starvation, leaks, incomplete attempts, CPU and wall results are unobserved, not zero. The same applies to the combined process and Skein Chromium results. This is missing evidence, not a harness failure or a budget verdict.

**Handoff to the closer (task 39072, revision 7):** on the landed `main` SHA containing this work, obtain separate, unfiltered `browser-temper` and `process-temper` results and the exact `skein-ui-web-tests::browser_example.opening_by_key_focuses_the_dialog_before_its_controls` Chromium result. For the two full pairs, the after-worker convention is `TEMPER_BUNDLE=none TEMPER_INTERNAL_BUNDLE=none`, `tools/tiers/run --cpu DIR temper browser` and, with a different fresh `DIR`, `tools/tiers/run --cpu DIR temper process`. Summarize each with `tools/tiers/cpu-summary DIR --budgets tools/tiers/budgets.toml --pair PAIR`. Record landed tested SHA/tree, nextest IDs and logs, worker/core allocation and start load, selection and per-name terminal rows, browser starts and completions out of 15, suite and peak test CPU against the allowances, wall, cap hits, leaks, incomplete and starved attempts. Keep failures and leave missing or incomplete terminal rows open. Report those as independent post-landing results; never use them to backfill the candidate's 11 unobserved test names or two unobserved budget rows.

## Joined route sweep

39113's previously collected run `f67f2ffb-4b27-4c61-89cd-a7a897b5a7be` is from the identical source tree above. With `--ignore-default-filter` it selected all 1,404 `temper-engine-domain-world::suite` route worlds plus 128 non-route readers: **1,532 passed, 0 failed, 794 unselected**, in 92.680 s. Each of the 152 distinct historical route names in the ledger was selected once and passed. This run emitted no CPU budget verdict. The ignored, non-historical `forge_routes::goal_branch::room::a_goal_cancelled_while_its_branch_is_being_made_ends_cancelled` was not one of the 1,404; 39157 saw it fail in a supplemental baseline selection, and there is no combined verdict for it.

The earlier identical-tree control `ba1dc20686e723571168bce1ae3548749228b9a1` / `b8efc3a3f9ea729b91c200b3dc3460de74c61444`, tree `023d1d4fa61abcd3d67948eee28c0d0ce30ce869`, run `d637aa0c-c093-4e7d-a6ef-0d58a7932ffc`, selected all 152 names once; 123 still failed and 29 passed. 39061, 39111 and 39095 had restored 16, 10 and 3 of them respectively. The 123 are now all green: path sign-off (7), reviews (19), findings (23), Turn (47) and the smaller route modules (27). The parallel producer sweeps had other owners' still-red cases on their own baselines; their residual counts are not additive. The joined result checks the overlap and preserves all 29 earlier restorations.

## Combined focused and fuzzy evidence

All local runs used `tools/tiers/test`, `TEMPER_BUNDLE=none TEMPER_INTERNAL_BUNDLE=none`, `--no-fail-fast` and `--status-level pass`. `J`, `C` and `O` use `--ignore-default-filter -E 'not test(/^fuzzy::/)'` on their named `::suite` binaries. `E` uses `--ignore-default-filter` on `temper-engine-domain-world::suite` and the union of the 30 exact non-route names below and the two exact engine retirement successors. `D`, `L` and `F` use the exact names under their run keys in the ledger (`--profile fuzzy` for `D` and `F`, `--ignore-default-filter` for `D`). `P` and `M` use one exact `test(=NAME)` each with `--ignore-default-filter`. A passing historical row below means one completed attempt on the combined tree with that exact name. The two retired names did not run; their successors are reported separately. Skipped tests are outside the respective selection.

| Key | Profile and selection | Nextest ID | Selected / pass / fail / skipped | Test wall, s | Log stem |
|---|---|---|---:|---:|---|
| G | joined route and reader sweep, same tree | `f67f2ffb-4b27-4c61-89cd-a7a897b5a7be` | 1,532 / 1,532 / 0 / 794 | 92.680 | 39113's `route-recheck/` |
| J | default, `jig-core-world::suite` non-fuzzy | `e3183d08-aec1-4242-ac72-11b2f5193db7` | 1,321 / 1,321 / 0 / 54 | 23.697 | `jig-worlds` |
| C | default, `temper-client-world::suite` non-fuzzy | `881965ae-bf47-42d9-a269-df9434a1420a` | 522 / 522 / 0 / 31 | 21.153 | `temper-client-worlds` |
| E | default, `temper-engine-domain-world::suite` exact | `56604438-ac56-4a61-926b-fedab6d936d1` | 32 / 32 / 0 / 2,294 | 3.557 | `temper-engine-historical` |
| O | default, `temper-one-process-world::suite` non-fuzzy | `6af02674-ee6f-4909-90e1-0fe480ed6862` | 101 / 101 / 0 / 6 | 53.423 | `temper-one-process-worlds` |
| D | fuzzy, `temper-client-world::suite` density | `6458809c-4516-454f-8573-734b6cc9d59b` | 1 / 1 / 0 / 552 | 2.218 | `client-density` |
| L | default, `temper-real-loop-world::suite` lock and teardown | `4779df57-b569-454d-b855-c8f1f6d532ec` | 2 / 2 / 0 / 16 | 12.907 | `real-loop-focused` |
| F | fuzzy, `temper-real-loop-world::suite` 5.4 and 6.4 | `05af1946-fd14-4ee2-806a-6cf10ea04200` | 2 / 2 / 0 / 16 | 14.268 | `real-loop-fuzzy` |
| P | default, `temper-playground-world::suite` Pair then milestone | `b988e5bd-7400-4ee5-b992-1a496aef1d72` | 1 / 1 / 0 / 30 | 67.498 | `pair-then-milestone` |
| M | default, `temper-playground-world::suite` milestone then Pair | `7c341a60-e57e-4447-a7df-1331123674bb` | 1 / 1 / 0 / 30 | 73.899 | `milestone-then-pair` |
| S | default, five supplemental names, four binaries | `b309f80a-8d63-4def-8daf-8edb66ffeb48` | 5 / 5 / 0 / 2,104 | 6.178 | `supplemental` |

Local logs are under `target/combined-evidence/` on the worker: `<stem>.log` records the selector, SHA/tree, time and exit; `<stem>.nextest.log` contains the terminal rows. The runs spanned 20:32:06–20:38:20 UTC, including builds, on a Linux x86_64 worker with eight visible CPUs. All 1,988 local selections had terminal passes, no attempts were left without a verdict, and no budget comparison line was emitted. Focused and fuzzy wall notices are not terminations. These runs did not measure descendant CPU, leaks or runnable starvation as the slow-tier worker does. `S` initially rejected two guessed lib binary IDs before selecting anything (`supplemental-filter.log`); choosing those libraries with `package(=...) & kind(lib)` and exact names fixed the acquisition, not a test failure.

Supplemental exact selections, each one completed pass:

| Key | Binary | Test |
|---|---|---|
| P | `temper-playground-world::suite` | `walk::whiteboard_walks_the_pair_tour_then_the_milestone` |
| M | `temper-playground-world::suite` | `walk::whiteboard_walks_the_milestone_then_the_pair_tour` |
| S | `temper-playground-world::suite` | `walk::story_a_walks_from_the_welcome_to_the_csv_change_landed` |
| S | `temper-system-world` (lib) | `composed::documents::a_design_correction_reaches_the_running_change_and_the_goals_documents_are_kept` |
| S | `temper-worker-checkout-world::suite` | `real_delivery::documents_save_to_a_bare_remotes_full_ref_and_restore_an_ancestor` |
| S | `temper-engine-domain-forge` (lib) | `tests::findings::repairing::a_claimed_qa_refuses_an_enabled_repair_without_moving_the_claim` |
| S | `temper-engine-domain-forge` (lib) | `tests::temper_revision::home_reads_log_warnings_only_when_first_good_or_moved` |
| C | `temper-client-world::suite` | `settings_tools::settings_apply_refuses_new_project_questions` |
| E | `temper-engine-domain-world::suite` | `settings::kinds::a_project_owner_cannot_set_project_questions` |
| E | `temper-engine-domain-world::suite` | `forge_routes::stock_questions::a_stock_goal_starts_a_change_that_relays_and_answers` |

The `S` selection used `--lib --test suite --ignore-default-filter` on its four packages and a union of those exact name selectors, qualified by suite binary or by package and lib kind. The two native Whiteboard orders are not the built Chromium tour. The Widget walk in `S` is the Article walk, distinct from the one-process Story A replay in `O`. The joined route run also included `forge_routes::document_reads::{documents_read_pins_the_files_and_pages_the_head_history, documents_read_preserves_task_visibility_and_uses_only_a_matching_kept_copy, offered_documents_keep_the_pinned_history_before_and_after_the_first_save}`.

## Reconciliation notes

- **Retired, not renamed.** 39094 traced the removal of the project questions setting to `cde5841560` and `12b3b38ee1` (#14910). The old item identity remains readable for inventory and refusal, but it no longer accepts new values. The successor semantics are refusal plus stock task-originated changes relaying up (`temper/docs/design/protocol/configuration/settings-kinds.md`, §1; `temper/docs/design/protocol/temper-dir/README.md`, §§3, 4.3, 8). The two retired names did not run; both engine successors and the client file refusal actually passed in `E` and `C` as shown above.
- **Real-loop 5.4.** 39070's isolated deadline happened before the final oracle. On 39077's later baseline `814982573ce8`, cancellation and landing completed but the untracked owner missed the notification. 39077 reproduced and repaired that distinct failure and the independent lock, teardown and 6.4 failures. This tree's four exact names passed (`L`, `F`); one passing attempt is not evidence that the earlier deadline flake is gone.
- **Browser/Chromium evidence on other trees only.** #3518 selected the 34 #3515 failure names and the built Pair passed on the same historical head (38.925 s wall, 23.273627 s CPU, no starvation, leaks or incomplete attempts); the other 33 were red again. That pass is separate from the after-worker SIGTERM and from 39052's accessible-name failure and isolated repair (`e6b2ae67` → `c5fc9ef9`). 39100 reproduced Tasks `Covered` on phone and passed at the corrected gutter point (`728f9671` → `06dd5681`); the other four pages passed on that producer's baseline. 39094 fixed the Skein date-control focus setup and passed only the named Chromium story (`2ad0c062` → `d84c2f82`). None of these substitutes for combined Chromium evidence or a full budget result.
- **Process evidence on other trees only.** 39062 reproduced the offline twin's inbox routing failure and fixed it; its full candidate `b794c80d` selected 51 (50 pass, one stopped-deployment fixture failure), at 297.95 / 540 suite CPU s, 35.60 / 60 peak test CPU s, and 222.47 s wall. First run and PTY passed on its baseline. 39102 repaired the separate stale `files/landing.json` fixture. Its full candidate `275fda5a-04de-47d1-9e4d-eb3f86754b73` on tree `29f6834aa44dc874c07630c4075e3a83a9000f7f` passed all 51 at 325.76 / 540 suite CPU s, 39.80 / 60 peak test CPU s, 216.47 s wall; no starvation, unobserved, incomplete or leaked attempts. The 51 were 48 `temper-box::process`, one `temper-box::proof_live`, one `temper-box::live_github_managed` fake sitting and one `temper::process`. The historical measurements had 50; no combined count or CPU value follows from those producers.
- **Producer nonreproductions.** `N` in the ledger marks a current pass whose named producer also saw the story green on their baseline (39060 all-kind settings; 39063 density; 39064 the power-loss recovery; 39070 scoped paging; 39094 older Jig forgetting/reads and three client call/document cases; 39095 memory and the asking-chat forge read). These are not assertions about why the historical after runs were red. All-kind settings was one of three exact same-name successes in #3519 on `4ad059ab240d`, then all three failed in #3520 on `92a4cf84340a` (revision size 4148 vs 4147; JSON/depth bound). No #3519 failure row is inferred.

## Exact historical ledger

Read `binary.test` by joining the subsection heading and first column with a dot. `Pass` is historical red → pass on the combined source, with the run key above; `N` tags producer nonreproduction separately. `Worker evidence missing` is unobserved, not a pass, assertion failure, or evidence that the worker is broken. These rows come from `after-evidence.md` §§3–6 (inventory `4aaefea414ad`; §8 route receipt update `b355657ea336`). Reconciliation by failure row: #3515 34, #3518 33, #3519 0, #3520 3, #3521 202, #3522 41, #3524 15, #3526 12, #3531 40. There are **380 historical failure rows**, **237 distinct keys**: **222 exact test passes** on the combined source (152 routes), **two retired tests**, **11 unobserved slow-tier tests** and **two unobserved whole-tier budget rows**. No current assertion failure appeared in the completed selections. These counts do not classify any unnamed historical test by omission.

### `browser-temper`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `budget` | 3522,3524,3526 | Worker evidence missing |

### `jig-core-world::suite`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `forgetting::a_conversation_forgotten_once_read_leaves_no_row_once_read` | 3515,3518,3531 | Pass · J · N |
| `forgetting::a_conversation_read_before_a_restart_is_forgotten_by_its_results_mark` | 3515,3518,3531 | Pass · J · N |
| `forgetting::a_forgettable_conversation_read_in_the_other_order_is_forgotten` | 3515,3518,3531 | Pass · J · N |
| `forgetting::a_results_mark_forgets_in_the_commit_that_moves_its_position` | 3515,3518,3531 | Pass · J · N |
| `forgetting::a_results_mark_is_busy_while_a_conversation_loads` | 3515,3518,3531 | Pass · J · N |
| `forgetting::a_seen_mark_and_its_waiter_wait_for_the_atomic_forgetting_commit` | 3515,3518,3531 | Pass · J · N |
| `forgetting::seen_forgetting_restores_only_the_committed_position_and_absence_at_both_crash_cuts` | 3515,3518,3531 | Pass · J · N |
| `oracle::a_forgotten_chats_remains_can_disappear_on_restart` | 3515,3518,3531 | Pass · J · N |
| `read_filters::scoped_description_search_pages_durable_notes_after_restart` | 3515,3518,3531 | Pass · J · N |
| `reads::a_forgotten_chats_result_leaves_the_updates_index` | 3515,3518,3531 | Pass · J · N |
| `row_parts::forgetting_and_retention_advance_the_ended_mark_when_the_index_rows_go` | 3515,3518,3531 | Pass · J · N |
| `row_parts::project_work_marks_follow_unlisted_puts_and_erases` | 3515,3518,3531 | Pass · J · N |
| `settings::a_revision_item_past_the_single_read_budget_answers_its_encoded_size` | 3515,3518,3520,3521,3522,3524,3526,3531 | Pass · J |
| `wait_bounds::a_live_runs_untaken_met_entry_starts_its_next_run` | 3521,3522 | Pass · J |
| `wait_bounds::escalation_link::a_timed_redeferral_meets_at_the_suppressed_offer_bound` | 3521,3522 | Pass · J |
| `wait_bounds::the_question_bound_wins_over_a_meeting_at_equality` | 3521,3522 | Pass · J |

### `process-temper`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `budget` | 3522,3524,3531 | Worker evidence missing |

### `skein-ui-web-tests::browser_example`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `opening_by_key_focuses_the_dialog_before_its_controls` | 3521,3522 | Worker evidence missing |

### `temper-box::process`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `a_first_run_lays_whiteboard_starts_over_and_leaves` | 3515,3518,3522,3524,3526,3531 | Worker evidence missing |
| `fake_backends::deployment::a_stopped_deployment_restored_at_its_place_uses_new_files` | 3521 | Worker evidence missing |
| `tui_box::temper_box_signs_in_on_its_pty_and_quitting_stops_its_box_and_steps` | 3515,3518,3531 | Worker evidence missing |

### `temper-box::proof_live`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `rung_b0s_walk_passes_offline_on_its_twin` | 3521,3522,3524,3526,3531 | Worker evidence missing |

### `temper-client-browser-world::browser_all`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `browser_pages::a_chat_opens_at_its_end_and_reads_back_keeping_its_place` | 3515,3518,3531 | Worker evidence missing |
| `browser_pages::enter_starts_one_chat_and_the_composer_keeps_the_focus` | 3515,3518,3531 | Worker evidence missing |
| `browser_pages::history_keeps_the_chat_focus_and_filter_across_reload_and_back` | 3515,3518,3531 | Worker evidence missing |
| `browser_pages::tasks::tasks_transcript_scrolls_in_its_own_box` | 3515,3518,3521,3531 | Worker evidence missing |
| `browser_pages::work::home_opens_work_and_its_part` | 3515,3518,3522,3524,3531 | Worker evidence missing |
| `browser_playground::whiteboard_walks_the_pair_tour_in_the_built_playground` | 3515,3526,3531 | Worker evidence missing |

### `temper-client-world::suite`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `call_line::a_terminal_shows_and_times_the_read_under_way` | 3515,3518,3531 | Pass · C · N |
| `chat_accept::an_asking_chat_accepts_its_own_proposal` | 3521 | Pass · C |
| `chat_files::the_copy_chat_page_saves_bytes_handed_by_the_chat` | 3515,3518,3531 | Pass · C · N |
| `chat_files::the_copy_chat_page_uploads_files_before_message_words` | 3515,3518,3531 | Pass · C · N |
| `dial::a_goals_answer_and_home_decision_follow_the_engine_row` | 3521 | Pass · C |
| `fuzzy::density::random_facts_and_settings_keep_each_part_and_card` | 3524 | Pass · D · N |
| `person_task_tools::a_person_answers_a_delegated_choice_and_wakes_its_goal` | 3521,3522 | Pass · C |
| `settings::a_projects_questions_set_on_the_tab_reach_its_next_change` | 3522 | Retired, not selected |
| `settings_tools::a_settings_file_asking_an_effort_its_model_does_not_offer_is_refused_by_name` | 3515,3518,3520,3521,3522,3524,3526,3531 | Pass · C |
| `settings_tools::a_settings_file_changes_a_projects_questions_and_a_change_takes_them` | 3522 | Retired, not selected |
| `settings_tools::each_kind_through_ctl_proposed_shown_accepted_and_restored` | 3515,3518,3520,3522,3524,3526,3531 | Pass · C · N |
| `status::an_unpaid_status_run_leaves_home_saying_when_the_last_change_landed_and_why_no_brief` | 3521 | Pass · C |
| `tui::a_playground_the_browser_starts_shows_in_the_tuis_header_and_quiet_line` | 3521,3522 | Pass · C |
| `tui::reopening_an_idle_role_talk_does_not_repeat_seen_or_documents` | 3521,3522,3524 | Pass · C |

### `temper-engine-domain-world::suite`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `agent_reads::a_run_reads_a_landing_rule_and_the_forges_charter` | 3521 | Pass · E |
| `agent_reads::a_runs_held_revision_does_not_receive_the_newest_forge_value` | 3521 | Pass · E |
| `agent_reads::a_runs_unavailable_revision_read_stays_unknown` | 3521 | Pass · E |
| `change_panel::landing_rule_approval_wait_is_visible_to_requester` | 3521 | Pass · E |
| `checks::a_settled_gate_waiting_for_a_dependency_has_no_stall_bound` | 3521 | Pass · E |
| `checks::an_unfinished_gate_past_its_bound_is_found_despite_a_dependency` | 3521 | Pass · E |
| `configuring::a_box_person_known_by_the_forges_link_approves_with_nothing_added` | 3521 | Pass · E |
| `configuring::a_projects_changed_rule_and_charter_are_read_after_a_restart` | 3521 | Pass · E |
| `configuring::a_read_that_finds_nothing_says_it_was_not_read` | 3521 | Pass · E |
| `configuring::an_asking_chat_is_refused_an_unsatisfiable_approval_at_the_call` | 3521 | Pass · E |
| `configuring::an_asking_chat_reads_each_address` | 3521 | Pass · E |
| `configuring::asking_forge::an_asking_chat_reads_the_forge` | 3522 | Pass · E · N |
| `configuring::settings_and_named_documents_use_the_host_answer_allowance` | 3521 | Pass · E |
| `configuring::the_asking_chat_reads_each_kind` | 3521 | Pass · E |
| `configuring::the_stock_gives_each_project_rule_one_and_reset_restores_it` | 3521 | Pass · E |
| `findings::proof::a_claimed_finding_refuses_triage_that_would_move_it` | 3521,3522 | Pass · E |
| `forge_routes::asks_no_one::a_hold_notice_keeps_its_place_before_replies` | 3521 | Pass · G |
| `forge_routes::b2_tree::a_chats_forged_answer_is_refused_by_name` | 3521,3522,3524,3526,3531 | Pass · G |
| `forge_routes::b2_tree::an_agreed_goal_asks_in_its_reserve_turn` | 3521,3522,3524,3526,3531 | Pass · G |
| `forge_routes::b2_tree::the_persons_inbox_answer_reaches_the_goal_with_no_chat_call` | 3521,3522,3524,3526,3531 | Pass · G |
| `forge_routes::branch_reads::branch_reads_resolve_defaults_and_render_files_at_the_answered_head` | 3521 | Pass · G |
| `forge_routes::brief_deadline::a_resolution_with_slow_files_starts_with_deadline_notices` | 3521 | Pass · G |
| `forge_routes::completed_reads::a_branch_comparison_in_flight_at_landing_is_dropped` | 3521 | Pass · G |
| `forge_routes::completed_reads::a_landed_changes_branch_move_reads_no_comparison_or_file` | 3521 | Pass · G |
| `forge_routes::completed_reads::an_ended_changes_branch_move_reads_no_comparison_or_file` | 3521 | Pass · G |
| `forge_routes::early_start::a_coding_agent_reads_its_changes_after_dependency_but_cannot_message_it` | 3521,3522,3524,3526,3531 | Pass · G |
| `forge_routes::finding_deferrals::a_failed_goal_returns_its_finding_to_the_triager` | 3521 | Pass · G |
| `forge_routes::finding_deferrals::a_finding_deferred_by_message_keeps_its_reason_and_wakes_owed_when_met` | 3521 | Pass · G |
| `forge_routes::finding_deferrals::a_finding_deferred_by_message_returns_to_owed_when_its_watch_is_removed` | 3521 | Pass · G |
| `forge_routes::finding_deferrals::a_goal_cannot_defer_the_finding_routed_to_it` | 3521 | Pass · G |
| `forge_routes::finding_deferrals::a_goal_lands_after_a_person_releases_its_routed_finding_check` | 3521 | Pass · G |
| `forge_routes::finding_deferrals::a_route_wakes_the_goal_without_giving_it_a_holding` | 3521 | Pass · G |
| `forge_routes::finding_deferrals::a_triager_waits_for_a_delegates_result_before_the_finding_wakes_owed` | 3521 | Pass · G |
| `forge_routes::finding_deferrals::an_unclaimed_finding_goes_back_when_its_goal_finishes` | 3521 | Pass · G |
| `forge_routes::finding_deferrals::an_unmet_task_watch_returns_an_unheard_finding_to_the_reminder_pace` | 3521 | Pass · G |
| `forge_routes::finding_deferrals::finding_deferral_refusals_leave_both_halves_unchanged` | 3521,3522 | Pass · G |
| `forge_routes::follows::a_procedure_batchs_follow_change_dispatches_its_own_gate_before_queue_or_turn_landing` | 3521 | Pass · G |
| `forge_routes::goal_closer::questions::a_landings_resolution_asks_the_goal_through_its_closer_and_goes_on` | 3521 | Pass · G |
| `forge_routes::goal_closes::an_outdated_close_catches_up_from_main_and_closes_again` | 3521 | Pass · G |
| `forge_routes::hints::a_repository_hint_wakes_only_the_changes_it_concerns` | 3521 | Pass · G |
| `forge_routes::hints::two_change_hint_request_profile` | 3521 | Pass · G |
| `forge_routes::landing::an_undeclared_prepare_holds_the_landing_with_its_reason` | 3521 | Pass · G |
| `forge_routes::landing::copied::a_batch_of_four_narrows_its_breaking_member_with_deployment_limits` | 3521 | Pass · G |
| `forge_routes::landing::copied::a_copied_projects_red_member_repairs_and_lands_later` | 3521 | Pass · G |
| `forge_routes::landing::copied::a_deployment_sized_repository_root_lands_by_turn` | 3521 | Pass · G |
| `forge_routes::landing::ends::a_goal_in_another_repository_ends_untouched_by_a_permanent_refusal` | 3521 | Pass · G |
| `forge_routes::landing::goal_midproof::a_goal_delivering_mid_proof_leaves_and_lands_its_new_head` | 3521 | Pass · G |
| `forge_routes::landing::goal_midproof::a_goal_delivering_mid_proof_takes_a_departed_landings_shared_run` | 3521 | Pass · G |
| `forge_routes::landing::landing_failed::jigs_failed_landing_releases_its_branch_and_the_next_lands` | 3521 | Pass · G |
| `forge_routes::landing::merge_drill::drill_16_a_batch_four_conflict_is_settled_by_the_merge_job_without_an_agent` | 3521 | Pass · G |
| `forge_routes::landing::merge_readback::a_design_delivery_racing_a_turns_merge_ends_the_round_and_frees_the_goal_train` | 3521 | Pass · G |
| `forge_routes::landing::merge_readback::a_withdrawn_unsent_turn_merge_is_read_open_at_the_base_and_asked_again` | 3521 | Pass · G |
| `forge_routes::landing::merge_readback::an_exhausted_turn_holds_only_its_goal_train_with_its_fresh_reads_then_releases` | 3521 | Pass · G |
| `forge_routes::landing::merge_readback::two_withdrawn_merges_hold_the_turn_with_the_last_outcome_and_reads` | 3521 | Pass · G |
| `forge_routes::landing::messages::a_goal_branch_prepare_uses_the_producers_words_without_a_merge_goal_trailer` | 3521 | Pass · G |
| `forge_routes::landing::messages::a_goal_branch_squash_keeps_the_pushed_heads_trailers_when_the_words_have_none` | 3521 | Pass · G |
| `forge_routes::landing::messages::a_goal_branch_squash_requests_the_head_trailers_past_the_first_page` | 3521 | Pass · G |
| `forge_routes::landing::messages::a_main_merge_with_a_long_history_never_requests_head_trailers` | 3521 | Pass · G |
| `forge_routes::landing::messages::a_main_prepare_gives_only_combines_that_differ_and_flags_only_squashes` | 3521 | Pass · G |
| `forge_routes::landing::messages::a_main_prepare_keeps_the_members_goal_in_both_messages` | 3521 | Pass · G |
| `forge_routes::landing::messages::an_earlier_workers_squash_of_a_flagged_member_still_lands` | 3521 | Pass · G |
| `forge_routes::landing::news::a_batch_request_grants_every_prefix_and_each_goal_hears_its_own_prefix` | 3521 | Pass · G |
| `forge_routes::landing::news::a_blamed_top_by_test_briefs_both_sentences_before_and_after_restart` | 3521 | Pass · G |
| `forge_routes::landing::news::batch_goals_hear_member_leaves_and_each_members_landing_hold` | 3521 | Pass · G |
| `forge_routes::landing::news::every_batched_members_goal_hears_joined_with_its_ordered_peers` | 3521 | Pass · G |
| `forge_routes::landing::restarts::a_lost_prepare_worker_retries_the_same_child_across_restart` | 3521 | Pass · G |
| `forge_routes::landing::restarts::a_lost_prepare_worker_retries_the_same_child_after_its_writers_settle` | 3521 | Pass · G |
| `forge_routes::landing::restarts::a_prepare_answer_kept_before_restart_is_read_without_asking_again` | 3521 | Pass · G |
| `forge_routes::landing::restarts::a_quiet_proving_landing_lists_its_gate_wait_in_the_core_task_document` | 3521 | Pass · G |
| `forge_routes::landing::restarts::a_restart_after_prepare_admission_claims_that_child_once` | 3521 | Pass · G |
| `forge_routes::landing::restarts::a_restart_repeats_a_taskless_turns_unfinished_readback` | 3521 | Pass · G |
| `forge_routes::landing::restarts::a_taskless_turn_reading_its_base_ends_without_landing` | 3521 | Pass · G |
| `forge_routes::landing::restarts::a_taskless_turn_reads_the_candidate_and_hands_each_prefix` | 3521 | Pass · G |
| `forge_routes::landing::restarts::a_taskless_turn_waits_for_its_confirmed_merge_to_show_on_the_train` | 3521 | Pass · G |
| `forge_routes::landing::restarts::an_engine_restarts_in_each_turn_landing_phase` | 3521 | Pass · G |
| `forge_routes::landing::restarts::an_unmade_landings_members_form_again_and_land_after_restart` | 3521 | Pass · G |
| `forge_routes::landing::restarts::four_goals_land_together_after_loading_batch_four` | 3521 | Pass · G |
| `forge_routes::landing::restarts::releasing_a_stopped_landing_replaces_its_cancelled_prepare_once` | 3521 | Pass · G |
| `forge_routes::landing::trains::a_delivered_review_repair_is_reviewed_again_after_a_goal_train_advances_its_branch` | 3521 | Pass · G |
| `forge_routes::landing::trains::a_goal_train_moving_the_head_ends_an_unstarted_landing_repair_and_lands_afresh` | 3521 | Pass · G |
| `forge_routes::landing::trains::drill_12_three_squashes_into_a_goal_then_its_gated_merge_into_main` | 3521 | Pass · G |
| `forge_routes::landing::trains::drill_14_a_dependency_across_goal_and_main_trains_survives_restart` | 3521 | Pass · G |
| `forge_routes::landing::two_goals::two_goals_land_in_one_green_turn` | 3521 | Pass · G |
| `forge_routes::landing::two_goals::two_reviewed_changes_show_one_live_person_latch` | 3521 | Pass · G |
| `forge_routes::landing::wakes::a_failed_member_leaves_its_landing_as_cancelled` | 3521 | Pass · G |
| `forge_routes::landing::wakes::cancelling_a_member_wakes_its_landing_before_effects_settle` | 3521 | Pass · G |
| `forge_routes::landing::wakes::holding_a_prepare_job_wakes_and_holds_its_landing` | 3521 | Pass · G |
| `forge_routes::landing::wakes::holding_the_only_member_wakes_and_ends_its_landing` | 3521 | Pass · G |
| `forge_routes::landing::wakes::waking_a_held_landing_leaves_it_held` | 3521 | Pass · G |
| `forge_routes::milestones::a_milestones_goal_lands_its_changes_on_its_tree_branch_then_lands_it_whole` | 3521 | Pass · G |
| `forge_routes::narrowed_executors::a_goal_catches_up_and_closes_after_its_ceilings_narrow` | 3521 | Pass · G |
| `forge_routes::plain_change::a_plain_change_starts_in_its_way_without_a_goal` | 3521 | Pass · G |
| `forge_routes::plan_restart::a_landed_chats_reply_is_committed_once_and_nothing_reruns_after_a_restart` | 3521 | Pass · G |
| `forge_routes::questions::a_restart_keeps_an_answer_held_until_its_added_dependency_lands` | 3521 | Pass · G |
| `forge_routes::questions::a_restart_relays_a_held_answer_while_its_dependency_is_pending` | 3521 | Pass · G |
| `forge_routes::questions::an_answer_waits_for_an_existing_sibling_and_resumes_at_its_landed_tip` | 3521 | Pass · G |
| `forge_routes::questions::an_answer_with_a_new_dependency_waits_for_it_to_land` | 3521 | Pass · G |
| `forge_routes::questions::an_early_producers_answer_arrives_while_its_dependency_is_pending` | 3521 | Pass · G |
| `forge_routes::red_findings::filtered::a_custom_pieces_reds_move_to_exact_landing_members_and_clear_after_log_eviction` | 3521 | Pass · G |
| `forge_routes::red_findings::follows::a_follow_ended_at_landing_files_its_later_red_in_its_owners_area_from_the_log` | 3521 | Pass · G |
| `forge_routes::red_findings::follows::a_follow_red_is_the_standing_roles_first_area_and_news_without_a_run` | 3521 | Pass · G |
| `forge_routes::red_findings::follows::a_follow_red_with_an_ended_area_owner_falls_back_to_the_triager` | 3521 | Pass · G |
| `forge_routes::red_findings::follows::a_follow_red_without_an_owned_area_falls_back_to_the_triager` | 3521 | Pass · G |
| `forge_routes::red_findings::follows::a_forgotten_follow_change_leaves_its_red_with_the_triager` | 3521 | Pass · G |
| `forge_routes::red_findings::follows::a_persons_follow_red_lists_under_mine_with_their_area` | 3521 | Pass · G |
| `forge_routes::red_findings::judging::asked_repair_leaves_findings_goals_and_rows_untouched` | 3521 | Pass · G |
| `forge_routes::red_findings::judging::class_escalation_marks_an_asked_row_in_its_decision` | 3521 | Pass · G |
| `forge_routes::red_findings::judging::class_escalation_refuses_when_routine_repairs_can_decide` | 3521 | Pass · G |
| `forge_routes::red_findings::judging::class_escalation_still_asks_when_its_row_has_no_room` | 3521 | Pass · G |
| `forge_routes::red_findings::judging::finding_admission_precedes_an_asking_class` | 3521 | Pass · G |
| `forge_routes::red_findings::judging::repair_decisions_use_the_title_as_the_question` | 3521 | Pass · G |
| `forge_routes::red_findings::judging::routine_repairs_decide_using_stock_or_the_persons_away` | 3521 | Pass · G |
| `forge_routes::red_findings::outlook::a_party_holder_reads_its_outlook_through_the_forge` | 3521 | Pass · G |
| `forge_routes::red_findings::outlook::a_reds_outlook_names_its_attempts_cancellation_and_last_failure` | 3521 | Pass · G |
| `forge_routes::red_findings::outlook::a_reds_outlook_tracks_live_goals_funds_and_repairs_off` | 3521 | Pass · G |
| `forge_routes::red_findings::outlook::escalation_outlook_follows_the_answer_and_repair_needs_no_judgement` | 3521 | Pass · G |
| `forge_routes::red_findings::outlook::show_omits_the_outlook_for_other_tasks_and_kinds` | 3521 | Pass · G |
| `forge_routes::red_findings::owed::milestone_parts_keep_live_and_ended_goal_lines_from_the_party_read` | 3521 | Pass · G |
| `forge_routes::red_findings::repairs::a_landed_repair_still_red_returns_for_one_retry_then_asks_before_repairing_again` | 3521 | Pass · G |
| `forge_routes::red_findings::repairs::an_unchanged_repair_closes_without_a_close_job_or_landing` | 3521 | Pass · G |
| `forge_routes::red_findings::repairs::two_live_repair_goals_refuse_a_third_until_one_ends` | 3521 | Pass · G |
| `forge_routes::resource_admission::stock_resources_fit_three_chats_changes_and_a_pending_tier` | 3521 | Pass · G |
| `forge_routes::restored_caps::a_store_with_project_caps_opens_unchanged_and_takes_the_deployment_limits_live` | 3521 | Pass · G |
| `forge_routes::reviews::a_bare_release_of_a_change_past_its_tasks_holds_it_again` | 3521 | Pass · G |
| `forge_routes::reviews::a_cancelled_change_held_for_repairs_ends_its_panel` | 3521 | Pass · G |
| `forge_routes::reviews::a_cancelled_change_with_a_declined_approval_ends_its_panel` | 3521 | Pass · G |
| `forge_routes::reviews::a_cancelled_change_with_a_moved_branch_ends_its_panel` | 3521 | Pass · G |
| `forge_routes::reviews::a_cancelled_held_change_ends_its_panel` | 3521 | Pass · G |
| `forge_routes::reviews::a_change_below_a_runs_reserve_holds_naming_it` | 3521 | Pass · G |
| `forge_routes::reviews::a_change_past_its_depth_holds_naming_it` | 3521 | Pass · G |
| `forge_routes::reviews::a_change_past_its_tasks_holds_naming_them` | 3521 | Pass · G |
| `forge_routes::reviews::a_release_with_more_tasks_lets_it_go_on` | 3521 | Pass · G |
| `forge_routes::reviews::a_released_change_asks_its_review_afresh` | 3521 | Pass · G |
| `forge_routes::reviews::a_released_change_checks_its_moved_branch_afresh` | 3521 | Pass · G |
| `forge_routes::reviews::a_released_change_counts_its_repairs_anew` | 3521 | Pass · G |
| `forge_routes::reviews::a_released_change_counts_its_review_tries_anew` | 3521 | Pass · G |
| `forge_routes::reviews::a_released_change_with_a_declined_approval_is_held_again` | 3521 | Pass · G |
| `forge_routes::reviews::a_released_moved_change_is_not_held_again_while_its_fresh_read_is_slow` | 3521 | Pass · G |
| `forge_routes::reviews::releasing_due_gating_reaches_its_verdict_without_forge_news` | 3521 | Pass · G |
| `forge_routes::reviews::releasing_idle_gating_reaches_its_verdict_without_forge_news` | 3521 | Pass · G |
| `forge_routes::reviews::releasing_the_same_rejection_twice_keeps_its_account` | 3521 | Pass · G |
| `forge_routes::reviews::reviewer_reads_back_off_for_the_background_reserve` | 3521 | Pass · G |
| `forge_routes::rules_by_path::a_members_partial_signoff_names_the_signer_and_the_next_member` | 3521 | Pass · G |
| `forge_routes::rules_by_path::a_new_head_touching_the_header_waits_for_approval` | 3521 | Pass · G |
| `forge_routes::rules_by_path::a_protocol_signoff_waits_outside_the_queue_while_docs_land_without_approval` | 3521 | Pass · G |
| `forge_routes::rules_by_path::a_turn_keeps_sign_offs_on_the_member_changes_landed_row` | 3521 | Pass · G |
| `forge_routes::rules_by_path::landed_sign_offs_keep_the_counted_review_and_survive_restart` | 3521 | Pass · G |
| `forge_routes::rules_by_path::taking_mains_protocol_edit_in_an_update_touches_nothing` | 3521 | Pass · G |
| `forge_routes::rules_by_path::untouching_changes_land_with_no_comparisons_but_wait_with_no_trees` | 3521 | Pass · G |
| `forge_routes::squash_in::a_change_after_a_squashed_turn_starts_from_the_goal_tip_on_its_own_branch` | 3521 | Pass · G |
| `forge_routes::squash_in::a_clean_catch_up_lands_merged_on_the_goals_turn` | 3521 | Pass · G |
| `forge_routes::squash_in::a_conflicting_catch_up_resolves_then_lands_merged_on_the_goals_turn` | 3521 | Pass · G |
| `forge_routes::stock_questions::new_way_records_ignore_the_stored_questions_setting` | 3521 | Pass · G |
| `forge_routes::ways::a_home_lands_its_ways_and_runs_work_by_them` | 3521 | Pass · G |
| `forge_routes::ways::areas::a_landed_home_area_marks_findings_and_tells_their_new_task_holder` | 3521 | Pass · G |
| `forge_routes::ways::triager::the_start_backfill_moves_an_already_live_triager` | 3521 | Pass · G |
| `forge_routes::work::copies::a_copy_signal_is_merged_then_an_unheard_repair_is_raised_on_its_read` | 3521 | Pass · G |
| `forge_routes::work::copies::holdings::a_repair_is_owed_again_when_its_deferral_dies` | 3521,3522 | Pass · G |
| `forge_routes::work::copies::holdings::a_repair_wakes_owed_when_its_deferral_is_met` | 3521,3522 | Pass · G |
| `forge_routes::work::pushed_work_refuses_source_and_way_mismatches_before_admission` | 3521 | Pass · G |
| `forge_routes::work_documents::a_goal_designers_documents_settle_before_the_delivery_and_reach_its_next_runs` | 3521,3522 | Pass · G |
| `forge_routes::work_documents::an_unsaved_documents_holding_survives_failure_and_settles_on_a_noop_delivery` | 3521,3522 | Pass · G |
| `forge_routes::work_documents::holdings::stale_unsaved_documents_settle_at_the_first_receipt` | 3521,3522 | Pass · G |
| `forge_routes::work_documents::holdings::unsaved_documents_are_owed_again_when_their_deferral_dies` | 3521,3522 | Pass · G |
| `forge_routes::work_documents::holdings::unsaved_documents_are_reminded_at_the_owed_pace` | 3521,3522 | Pass · G |
| `forge_routes::work_documents::holdings::unsaved_documents_settle_when_a_run_end_save_lands_a_commit` | 3521,3522 | Pass · G |
| `forge_routes::work_documents::holdings::unsaved_documents_wake_owed_when_their_deferral_is_met` | 3521,3522 | Pass · G |
| `forge_routes::written::a_missing_home_and_an_unread_home_are_refused_whole` | 3521 | Pass · G |
| `host_calls::reference_goal_person_question_round_trip` | 3521,3522 | Pass · E |
| `memory::real_root_state_and_complete_walking_handoffs_fit_the_declared_counted_bound` | 3515,3518,3531 | Pass · E · N |
| `open::p58::a_flake_verdict_restarts_the_already_due_change` | 3521 | Pass · E |
| `open::p58::a_repair_whose_tests_pass_regates_by_itself` | 3521 | Pass · E |
| `open::p85::a_held_answer_is_listed_before_the_producers_delegate_wait` | 3521 | Pass · E |
| `open::p85::a_held_answer_tells_its_requester` | 3521 | Pass · E |
| `opened::a_covering_person_gate_and_configured_question_route_are_kept` | 3521,3522 | Pass · E |
| `reconcile::a_taskless_landing_reads_back_its_sent_merge_found_made` | 3521 | Pass · E |
| `reconcile::a_taskless_landing_restarts_while_its_sent_merge_is_still_unsettled` | 3521 | Pass · E |
| `root_routes::an_agent_changes_a_live_delegates_controls_and_replays_the_answer` | 3521,3522 | Pass · E |
| `ways::a_projects_own_path_follows_its_ci_and_tiers` | 3521 | Pass · E |
| `ways::a_ways_watch_draws_the_gallery_over_the_project` | 3521 | Pass · E |
| `ways::views_draw_stored_ways_paths_charters_and_waiting_proposals` | 3521 | Pass · E |
| `workload::a_deferred_change_keeps_its_ended_dependency` | 3521 | Pass · E |

### `temper-one-process-world::suite`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `golden::floor_making_story_stops_a_whole_deployment` | 3515,3518,3521,3531 | Pass · O |
| `story_a::story_a_is_walked_from_the_welcome_to_the_csv_change_landed` | 3521,3522 | Pass · O |
| `upgrade::a_killed_services_in_flight_write_recovers_through_the_upgrade_once` | 3515,3518,3531 | Pass · O · N |
| `upgrade::configured_accounts_rehearsal_starts_only_the_store_and_reaches_its_report` | 3515,3518,3531 | Pass · O |
| `upgrade::deployment_rehearsal_with_remote_workers_and_forge_starts_only_the_store` | 3515,3518,3531 | Pass · O |
| `upgrade::every_golden_key_has_exactly_one_owner_family_or_a_reserved_component_row` | 3515,3518,3531 | Pass · O |
| `upgrade::golden_rehearsal_decodes_every_record_and_restores_without_pending_work` | 3515,3518,3531 | Pass · O |
| `upgrade::the_settled_image_matches_the_story` | 3515,3518,3521,3522,3524,3526,3531 | Pass · O |

### `temper-real-loop-world::suite`

| Exact test or budget key | Historical red runs | Combined evidence |
|---|---|---|
| `fuzzy::case_5_4::a_pushed_change_is_cancelled_under_its_closed_pull_and_an_overlapping_landing_wakes_b_after_release` | 3521,3522 | Pass · F · historical flake |
| `fuzzy::case_6_4::a_red_tip_is_repaired_before_a_waiting_change_updates_and_lands` | 3521 | Pass · F |
| `lock::two_acts_on_one_directory_take_its_lock_in_turn` | 3521,3522 | Pass · L |
| `teardown::a_cancelled_stubborn_agent_names_its_killer_and_grace_with_recent_notes` | 3521,3522 | Pass · L |
