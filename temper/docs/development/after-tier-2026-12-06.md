# The after-landing tier baseline, 6 December 2026

All sixteen configured non-live pairs ran at `23cc885ea6b136d7b09fef8fcab5c9bb8c8eb12a`. Of 5,576 selected tests, 5,542 passed and 34 failed; none was unobserved. Thirty failures reproduced alone and four passed alone. No pair was blocked or starved and no enforced CPU budget was exceeded. The `real-skein` layer comparison warned. This record leaves the failures in place for the repair changes.

## 1. The run

`git rev-parse HEAD` just before the first pair gave `23cc885ea6b136d7b09fef8fcab5c9bb8c8eb12a`, the requested base. The unfiltered run started at `2026-12-06T21:24:53Z` and ended at `2026-12-06T22:03:27Z` (`date -u`). The pairs ran sequentially in the order below. Each start saw 8 online cores; load is the 1-, 5-, and 15-minute average. No live pairs or campaigns ran.

Both `TEMPER_BUNDLE` and `TEMPER_INTERNAL_BUNDLE` were set to `none`. `DIR` stands for a fresh CPU directory for that pair under the checkout's ignored `target/`. Each directory was read with `tools/tiers/cpu-summary DIR --budgets tools/tiers/budgets.toml --pair PAIR`. The inventory comes from the after-landing log supplied with the brief, not from inspecting its host-side command.

| Pair | Start (UTC) | Load (1 / 5 / 15 min) | Command |
|---|---|---|---|
| `browser-temper` | 21:24:53Z | 7.14 / 8.89 / 10.57 | `tools/tiers/run --cpu DIR temper browser` |
| `real-skein` | 21:32:41Z | 17.75 / 14.80 / 12.56 | `tools/tiers/run --cpu DIR skein real` |
| `real-smith` | 21:33:23Z | 13.87 / 14.24 / 12.48 | `tools/tiers/run --cpu DIR smith real` |
| `real-jig` | 21:34:41Z | 14.41 / 14.07 / 12.54 | `tools/tiers/run --cpu DIR jig real` |
| `real-temper` | 21:35:13Z | 11.77 / 13.47 / 12.40 | `tools/tiers/run --cpu DIR temper real` |
| `real-hearth` | 21:40:06Z | 10.88 / 13.79 / 13.02 | `tools/tiers/run --cpu DIR hearth real` |
| `browser-jig` | 21:40:14Z | 10.28 / 13.57 / 12.95 | `tools/tiers/run --cpu DIR jig browser` |
| `browser-skein` | 21:40:35Z | 11.38 / 13.60 / 12.98 | `tools/tiers/run --cpu DIR skein browser` |
| `process-temper` | 21:41:57Z | 10.82 / 13.28 / 12.94 | `tools/tiers/run --cpu DIR temper process` |
| `fuzzy-skein` | 21:47:40Z | 8.16 / 10.24 / 11.82 | `tools/tiers/run --cpu DIR skein fuzzy` |
| `fuzzy-smith` | 21:49:01Z | 15.30 / 12.15 / 12.36 | `tools/tiers/run --cpu DIR smith fuzzy` |
| `fuzzy-jig` | 21:50:04Z | 20.02 / 14.03 / 13.00 | `tools/tiers/run --cpu DIR jig fuzzy` |
| `fuzzy-temper` | 21:53:33Z | 14.48 / 14.48 / 13.43 | `tools/tiers/run --cpu DIR temper fuzzy` |
| `fuzzy-hearth` | 21:57:52Z | 7.56 / 12.59 / 13.10 | `tools/tiers/run --cpu DIR hearth fuzzy` |
| `worlds-jig` | 21:58:20Z | 7.46 / 12.06 / 12.90 | `tools/tiers/run --cpu DIR jig worlds` |
| `worlds-temper` | 21:58:49Z | 6.22 / 11.34 / 12.64 | `tools/tiers/run --cpu DIR temper worlds` |

## 2. The pairs

Selected and skipped are nextest's counts. Skipped tests were outside the selection; “not run” counts selected tests without an outcome. Each selected test had one accounted attempt. There were no starved, unobserved, leaked, or incomplete attempts. Test wall time and CPU are the collector's measurements; pair wall time also includes builds and prerequisites. Exit is the tier runner's status: every CPU summary exited 0, including for the five pairs that exited 100 for test failures.

| Pair | Exit | Selected | Passed | Failed | Skipped | Not run | Test wall s | Pair wall s | CPU s | CPU verdict |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `browser-temper` | 100 | 15 | 8 | 7 | 0 | 0 | 70.37 | 465.24 | 78.53 | Within budget |
| `real-skein` | 0 | 328 | 328 | 0 | 46 | 0 | 6.84 | 41.39 | 3.91 | No pair budget; real-loop warning |
| `real-smith` | 0 | 66 | 66 | 0 | 0 | 0 | 11.60 | 77.89 | 10.93 | No budget set |
| `real-jig` | 0 | 7 | 7 | 0 | 0 | 0 | 1.30 | 31.19 | 0.93 | No budget set |
| `real-temper` | 100 | 234 | 232 | 2 | 18 | 0 | 115.31 | 293.56 | 189.14 | No budget set |
| `real-hearth` | 0 | 15 | 15 | 0 | 1 | 0 | 0.40 | 5.26 | 0.43 | No budget set |
| `browser-jig` | 0 | 6 | 6 | 0 | 0 | 0 | 3.94 | 21.21 | 8.65 | Within budget |
| `browser-skein` | 0 | 74 | 74 | 0 | 0 | 0 | 70.40 | 81.89 | 82.24 | Within budget |
| `process-temper` | 100 | 50 | 48 | 2 | 12 | 0 | 280.44 | 340.62 | 366.62 | Within budget |
| `fuzzy-skein` | 0 | 203 | 203 | 0 | 2275 | 0 | 62.84 | 81.35 | 138.08 | No budget set |
| `fuzzy-smith` | 0 | 63 | 63 | 0 | 1641 | 0 | 25.33 | 62.78 | 37.63 | No budget set |
| `fuzzy-jig` | 0 | 189 | 189 | 0 | 3900 | 0 | 89.84 | 208.62 | 166.91 | No budget set |
| `fuzzy-temper` | 0 | 193 | 193 | 0 | 8139 | 0 | 89.39 | 258.34 | 315.24 | No budget set |
| `fuzzy-hearth` | 0 | 71 | 71 | 0 | 433 | 0 | 25.18 | 28.55 | 80.98 | No budget set |
| `worlds-jig` | 100 | 1292 | 1280 | 12 | 54 | 0 | 24.90 | 27.72 | 95.15 | No budget set |
| `worlds-temper` | 100 | 2770 | 2759 | 11 | 85 | 0 | 273.66 | 277.99 | 778.23 | No budget set |

Suite CPU against its ceiling was 78.53/140 s for `browser-temper`, 8.65/25 s for `browser-jig`, 82.24/217.5 s for `browser-skein`, and 366.62/540 s for `process-temper`. Their highest per-test CPU figures were 12.66, 1.71, 3.15, and 51.35 s respectively, all below 60 s. Real pairs compare layer totals against focused and fuzzy ceilings as warnings only (`tools/tiers/budgets.md`, 4.2). Fuzzy and worlds pairs reported no pair CPU budgets. No earlier CPU measurements are supplied for judging a swing against a pair's usual CPU. No whole pair was rerun.

## 3. The failures

After reading its suite diagnostic, each failing test was run once with `tools/tiers/run TREE TIER -- -E 'binary_id(=BIN) & test(=NAME)'`. In each case nextest selected exactly one test. “Fails again” means the first useful symptom reproduced. “Passes (flake)” keeps the original suite failure in the baseline. The groups suggest where to start repairs, not established root causes.

### 3.1 Browser and process stories

| Pair | Binary id | Test | First useful diagnostic | Alone | Group |
|---|---|---|---|---|---|
| `browser-temper` | `temper-client-browser-world::browser_all` | `browser_pages::enter_starts_one_chat_and_the_composer_keeps_the_focus` | `temper/tests/client-browser/tests/browser_all/browser_pages.rs:52`: person 0, step 3: `temper-box: Exited deadline passed` (10 s). | Fails again | Box command exit |
| `browser-temper` | `temper-client-browser-world::browser_all` | `browser_pages::history_keeps_the_chat_focus_and_filter_across_reload_and_back` | `temper/tests/client-browser/tests/browser_all/browser_pages.rs:152`: person 0, step 7: `temper-box: Exited deadline passed` (10 s). | Fails again | Box command exit |
| `browser-temper` | `temper-client-browser-world::browser_all` | `browser_pages::work::home_opens_work_and_its_part` | `temper/tests/client-browser/tests/browser_all/browser_pages/work.rs:44`: person 0, step 3: `temper-box: Exited deadline passed` (10 s). | Fails again | Box command exit |
| `browser-temper` | `temper-client-browser-world::browser_all` | `browser_public::public_board_and_task_lines_are_readable_at_desktop_and_phone_widths` | `temper/tests/client-browser/tests/browser_all/browser_public.rs:173`: expected `Done`; person 0, step 7: `temper-box: Exited deadline passed` (10 s). | Fails again | Box command exit |
| `browser-temper` | `temper-client-browser-world::browser_all` | `browser_pages::a_chat_opens_at_its_end_and_reads_back_keeping_its_place` | `temper/tests/client-browser/tests/browser_all/browser_pages.rs:397`: person 1, step 4: missing dialog “This is the playground”. | Passes (flake) | Playground arrival |
| `browser-temper` | `temper-client-browser-world::browser_all` | `browser_pages::tasks::tasks_transcript_scrolls_in_its_own_box` | `temper/tests/client-browser/tests/browser_all/browser_pages/tasks.rs:35`: person 1, step 4: missing dialog “This is the playground”. | Fails again | Playground arrival |
| `browser-temper` | `temper-client-browser-world::browser_all` | `browser_playground::whiteboard_walks_the_pair_tour_in_the_built_playground` | `temper/tests/client-browser/tests/browser_all/browser_playground.rs:412`: expected `Done`; step 45 missed “The change is in main. Look around or run a milestone next.” in the pair-tour dialog. | Passes (flake) | Pair-tour completion |
| `process-temper` | `temper-box::process` | `a_first_run_lays_whiteboard_starts_over_and_leaves` | `temper/testing/temper-box-kit/src/playground/first_run.rs:153`: “Add Japanese translations is in flight”; found 2 matching rows, expected 1. | Fails again | Playground seed rows |
| `process-temper` | `temper-box::process` | `tui_box::temper_box_signs_in_on_its_pty_and_quitting_stops_its_box_and_steps` | `skein/testing/skein-world/src/lib.rs:95`: `TUI's box did not settle in Offer` (60 s). | Fails again | TUI offer |

The four **box command exit** failures point first to the ctl command-and-response path, before the named browser behaviour is asserted. For example, `temper/tests/client-browser/tests/browser_all/browser_pages/work.rs:49` begins by seeding the playground through ctl. The expected exit also failed alone with very little runnable wait in the waiting thread. For **playground arrival**, `temper/tests/client-browser/src/lib.rs:207` waits for the guide after pressing the playground button. Section 3.4 shows the same missing guide without Chromium. Check readiness and the guide's client state; the built pair tour is a separate wait for its landed paragraph (`temper/tests/client-browser/tests/browser_all/browser_playground.rs:296`).

For **seed rows**, trace the live tasks projection or seed creation before changing the count. The **TUI offer** referee (`temper/bin/temper-box/tests/suite/tui_box.rs:253`) has sent the request and waits for the offer text before it asks the box to stop. Its waiting thread's runnable wait fell from 10.76 s in the suite to 0.038 s alone; `Offer` still failed. That points to the offer transition or presentation, not shutdown or suite starvation.

### 3.2 Real-loop patience and CPU comparison

| Pair | Binary id | Test or comparison | First useful diagnostic | Alone | Group |
|---|---|---|---|---|---|
| `real-temper` | `temper-real-loop-world::suite` | `fuzzy::case_4_1_4_3::the_opener_and_the_two_hour_check_run_on_three_workers` | `temper/tests/real-loop/src/world/teardown.rs:33`: `temper judge overdue: stopping=false engine_stopping=false finished=false`; story step 15 and ctl call 10 still outstanding. | Passes (flake) | Worker-story progress |
| `real-temper` | `temper-real-loop-world::suite` | `fuzzy::case_5_4::a_pushed_change_is_cancelled_under_its_closed_pull_and_an_overlapping_landing_wakes_b_after_release` | `temper/tests/real-loop/src/world/teardown.rs:33`: `temper judge overdue: stopping=false engine_stopping=false finished=false`; story step 22 and ctl call 17 still outstanding. | Passes (flake) | Worker-story progress |
| `real-skein` | — | `real-loop` layer CPU | 3.89 CPU s against 3.70 s; warning only. | Not applicable | Layer accounting |

Both referees reported overdue work while the stories were still running, not a nextest timeout. Start with caller/worker progress in `temper/tests/real-loop/tests/suite/fuzzy/case_4_1_4_3.rs` and `temper/tests/real-loop/tests/suite/fuzzy/case_5_4.rs`. The suite ran under higher load than the isolated tests; that does not distinguish scheduling pressure from a race. The `real-skein` warning came at the load in section 1 and includes process-per-test overhead (`tools/tiers/budgets.md`, 4.2). Neither that warning nor the load establishes a CPU regression.

### 3.3 Jig restart and read paging

| Pair | Binary id | Test | First useful diagnostic | Alone | Group |
|---|---|---|---|---|---|
| `worlds-jig` | `jig-core-world::suite` | `forgetting::a_conversation_forgotten_once_read_leaves_no_row_once_read` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `forgetting::a_conversation_read_before_a_restart_is_forgotten_by_its_results_mark` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `forgetting::a_forgettable_conversation_read_in_the_other_order_is_forgotten` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `forgetting::a_results_mark_forgets_in_the_commit_that_moves_its_position` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `forgetting::a_results_mark_is_busy_while_a_conversation_loads` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `forgetting::a_seen_mark_and_its_waiter_wait_for_the_atomic_forgetting_commit` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `forgetting::seen_forgetting_restores_only_the_committed_position_and_absence_at_both_crash_cuts` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `oracle::a_forgotten_chats_remains_can_disappear_on_restart` | `jig/tests/core/tests/suite/oracle.rs:131`: expected `Ok(())`; got retained `Tasks(Timeline)` key with rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `reads::a_forgotten_chats_result_leaves_the_updates_index` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `row_parts::forgetting_and_retention_advance_the_ended_mark_when_the_index_rows_go` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `row_parts::project_work_marks_follow_unlisted_puts_and_erases` | `jig/testing/jig-core-kit/src/oracle.rs:100`: restart oracle retained `Tasks(Timeline)` key, rebuild `None`. | Fails again | Retained timeline / rebuild |
| `worlds-jig` | `jig-core-world::suite` | `read_filters::scoped_description_search_pages_durable_notes_after_restart` | `jig/tests/core/tests/support/reads.rs:270`: “the first examined page has no selected rows but continues”; found 0 empty pages, expected 1. | Fails again | Scoped read continuation |

The restart oracle snapshots retained rows and compares them after cold open (`jig/testing/jig-core-kit/src/oracle.rs:119`). Eleven reds converge on that comparison for a timeline row; trace the retained row, forgetting and rebuild together before changing the oracle. The paging case first checks that the note numbers survived and then fails on the empty continuing page (`jig/tests/core/tests/support/reads.rs:255–270`); check the page boundary separately from the restart data.

### 3.4 Temper client, engine and deployment worlds

| Pair | Binary id | Test | First useful diagnostic | Alone | Group |
|---|---|---|---|---|---|
| `worlds-temper` | `temper-client-world::suite` | `call_line::a_terminal_shows_and_times_the_read_under_way` | `temper/tests/client/tests/suite/call_line.rs:173`: no line ends in `read_task…`; the captured screen says `Reading task 1…`. | Fails again | Terminal read label |
| `worlds-temper` | `temper-client-world::suite` | `chat_files::the_copy_chat_page_uploads_files_before_message_words` | `jig/testing/jig-client-kit/src/harness/world.rs:920`: seed 1101, at 60.006867527 s simulated time: “a card leaves for a reason”; waiting card disappeared. | Fails again | Copied-chat waiting card |
| `worlds-temper` | `temper-client-world::suite` | `chat_files::the_copy_chat_page_saves_bytes_handed_by_the_chat` | `jig/testing/jig-client-kit/src/harness/world.rs:920`: seed 1101, at 60.006867527 s simulated time: “a card leaves for a reason”; waiting card disappeared. | Fails again | Copied-chat waiting card |
| `worlds-temper` | `temper-engine-domain-world::suite` | `memory::real_root_state_and_complete_walking_handoffs_fit_the_declared_counted_bound` | `skein/testing/skein-heap/src/lib.rs:470`: 333,927 bytes held at a step's peak, above 330,000. | Fails again | Engine handoff footprint |
| `worlds-temper` | `temper-one-process-world::suite` | `golden::floor_making_story_stops_a_whole_deployment` | `temper/tests/one-process/src/world.rs:1154`: person step 3: missing dialog “This is the playground”. | Fails again | Playground arrival |
| `worlds-temper` | `temper-one-process-world::suite` | `upgrade::configured_accounts_rehearsal_starts_only_the_store_and_reaches_its_report` | `temper/tests/one-process/src/upgrade/rehearsal.rs:312`: jobs run includes `ended-tracked-by-project`, absent from the expected list. | Fails again | Upgrade job inventory |
| `worlds-temper` | `temper-one-process-world::suite` | `upgrade::deployment_rehearsal_with_remote_workers_and_forge_starts_only_the_store` | `temper/tests/one-process/src/upgrade/rehearsal.rs:312`: jobs run includes `ended-tracked-by-project`, absent from the expected list. | Fails again | Upgrade job inventory |
| `worlds-temper` | `temper-one-process-world::suite` | `upgrade::golden_rehearsal_decodes_every_record_and_restores_without_pending_work` | `temper/tests/one-process/src/upgrade/rehearsal.rs:312`: jobs run includes `ended-tracked-by-project`, absent from the expected list. | Fails again | Upgrade job inventory |
| `worlds-temper` | `temper-one-process-world::suite` | `upgrade::every_golden_key_has_exactly_one_owner_family_or_a_reserved_component_row` | `temper/tests/one-process/src/upgrade.rs:145`: `reserved log place [00, 0a, 00, 00, 00, 00, 00, 00, 00, 01] in ["jig-store-component"]`. | Fails again | Golden key ownership |
| `worlds-temper` | `temper-one-process-world::suite` | `upgrade::a_killed_services_in_flight_write_recovers_through_the_upgrade_once` | `temper/tests/one-process/src/upgrade/story/history.rs:199`: “the source does not keep” `Tasks(EndedWorkByProject { project: 1, …, task: 2 })`. | Fails again | Kept history |
| `worlds-temper` | `temper-one-process-world::suite` | `upgrade::the_settled_image_matches_the_story` | `temper/tests/one-process/src/upgrade/story/runner.rs:98`: `client/private/store: differs`. | Fails again | Settled image drift |

The terminal label failure happens before the elapsed-time assertion. The copied-chat cases hit the same invariant before either file-specific outcome: start with the waiting-card transition at the shared referee's simulated time. The memory red is a counted heap bound in the engine-domain world, not a suite CPU budget or evidence of machine pressure; trace allocations in `temper/tests/engine/domain/tests/suite/memory.rs:300`. Three upgrade reds first hit the same job list assertion; compare the job added to the report with the floor's required jobs before concluding the expectation is stale. The ownership, kept-history and image failures identify different checks and need separate evidence before attributing them to the same change. No golden or expected count was changed.

### 3.5 Flake evidence and load

These are the first failure status lines and the corresponding first isolated pass status lines, shortened to status, wall and position. Sections 3.1 and 3.2 give the full identities. Section 1 gives suite loads; the isolated starts were also on 8 online cores.

| Test | Suite log | Alone log | Alone start (UTC) | Alone load (1 / 5 / 15 min) |
|---|---|---|---|---|
| `a_chat_opens_at_its_end_and_reads_back_keeping_its_place` | `FAIL [21.272s] (7/15)` | `PASS [15.049s] (1/1)` | 22:03:32Z | 8.49 / 10.03 / 11.76 |
| `whiteboard_walks_the_pair_tour_in_the_built_playground` | `FAIL [25.500s] (15/15)` | `PASS [40.642s] (1/1)` | 22:09:45Z | 8.06 / 9.30 / 10.83 |
| `the_opener_and_the_two_hour_check_run_on_three_workers` | `FAIL [19.971s] (207/234)` | `PASS [14.145s] (1/1)` | 22:12:21Z | 6.09 / 8.26 / 10.21 |
| `a_pushed_change_is_cancelled_under_its_closed_pull_and_an_overlapping_landing_wakes_b_after_release` | `FAIL [19.844s] (217/234)` | `PASS [17.777s] (1/1)` | 22:13:16Z | 5.62 / 7.91 / 9.99 |

The browser suite started at a lower 1-minute load than either browser flake's rerun. The whiteboard rerun passed even with a longer total wall time. Neither fact rules out local contention at the failing step, but pair-start load and total duration do not explain those two failures. The 10 s browser waits, 60 s PTY patience and real-loop referee deadlines are test outcomes, not tier wall starvation.

## 4. Against the last verdicts

The supplied findings report 1 blamed and 28 inherited for after run 221 (`e572fd43f911`), and 7 blamed and 23 inherited for run 220 (`fcf378b17cae`). The historical JUnit artifacts are unavailable. This matches the findings from runs 209–221 by binary and test name; it does not reassign blame. In the unfiltered run 33 of the 42 named tests failed, 8 passed, and 1 was not run. The only failure not named in the findings is the three-worker opener/two-hour check, which passed alone. Both previously named pair budget reds are within budget here.

| Binary id or budget | Test | Outcome at this commit |
|---|---|---|
| `temper-client-browser-world::browser_all` | `browser_pages::work::home_opens_work_and_its_part` | Fails; named as a flake in run 212, failed alone here |
| `temper-client-browser-world::browser_all` | `browser_playground::whiteboard_walks_the_pair_tour_in_the_built_playground` | Fails; passes alone |
| `temper-client-browser-world::browser_all` | `browser_pages::a_chat_opens_at_its_end_and_reads_back_keeping_its_place` | Fails; passes alone |
| `temper-client-browser-world::browser_all` | `browser_pages::tasks::tasks_transcript_scrolls_in_its_own_box` | Fails; named as a flake in run 216, failed alone here |
| `temper-client-browser-world::browser_all` | `browser_pages::enter_starts_one_chat_and_the_composer_keeps_the_focus` | Fails |
| `temper-client-browser-world::browser_all` | `browser_pages::history_keeps_the_chat_focus_and_filter_across_reload_and_back` | Fails |
| `temper-client-browser-world::browser_all` | `browser_public::public_board_and_task_lines_are_readable_at_desktop_and_phone_widths` | Fails |
| `browser-temper.budget` | — | Passes; 78.53/140 CPU s |
| `process-temper.budget` | — | Passes; 366.62/540 CPU s |
| `temper-box::process` | `a_first_run_lays_whiteboard_starts_over_and_leaves` | Fails |
| `temper-box::process` | `tui_box::temper_box_signs_in_on_its_pty_and_quitting_stops_its_box_and_steps` | Fails |
| `jig-core-world::suite` | `forgetting::a_conversation_forgotten_once_read_leaves_no_row_once_read` | Fails |
| `jig-core-world::suite` | `forgetting::a_conversation_read_before_a_restart_is_forgotten_by_its_results_mark` | Fails |
| `jig-core-world::suite` | `forgetting::a_forgettable_conversation_read_in_the_other_order_is_forgotten` | Fails |
| `jig-core-world::suite` | `forgetting::a_results_mark_forgets_in_the_commit_that_moves_its_position` | Fails |
| `jig-core-world::suite` | `forgetting::a_results_mark_is_busy_while_a_conversation_loads` | Fails |
| `jig-core-world::suite` | `forgetting::a_seen_mark_and_its_waiter_wait_for_the_atomic_forgetting_commit` | Fails |
| `jig-core-world::suite` | `forgetting::seen_forgetting_restores_only_the_committed_position_and_absence_at_both_crash_cuts` | Fails |
| `jig-core-world::suite` | `oracle::a_forgotten_chats_remains_can_disappear_on_restart` | Fails |
| `jig-core-world::suite` | `reads::a_forgotten_chats_result_leaves_the_updates_index` | Fails |
| `jig-core-world::suite` | `retention::reading_a_forgettable_result_erases_its_work_key_even_if_absent` | Not run; that name was absent from both the captured selection and the Jig Rust sources at the measured commit |
| `jig-core-world::suite` | `row_parts::forgetting_and_retention_advance_the_ended_mark_when_the_index_rows_go` | Fails |
| `jig-core-world::suite` | `row_parts::project_work_marks_follow_unlisted_puts_and_erases` | Fails |
| `jig-core-world::suite` | `read_filters::scoped_description_search_pages_durable_notes_after_restart` | Fails |
| `temper-engine-domain-world::suite` | `root_routes::a_missing_current_proof_refuses_before_any_restored_closing_effect_or_result` | Passes |
| `temper-engine-domain-world::suite` | `root_routes::release_rejudges_a_still_expired_deadline_and_escalates_the_new_hold` | Passes |
| `temper-engine-domain-world::suite` | `root_routes::restored_rejection_reaches_jigs_link_pass_after_temper_loads_it` | Passes |
| `temper-engine-domain-world::suite` | `root_routes::restored_waiting_keeps_its_committed_holder_despite_current_membership` | Passes |
| `temper-engine-domain-world::suite` | `root_routes::root_restore_loads_linked_task_shapes_and_refuses_a_missing_charter` | Passes |
| `temper-engine-domain-world::suite` | `memory::real_root_state_and_complete_walking_handoffs_fit_the_declared_counted_bound` | Fails |
| `temper-one-process-world::suite` | `golden::dev_image_opens_and_serves_on_this_build` | Passes |
| `temper-one-process-world::suite` | `golden::floor_golden_store_opens_and_serves_the_kept_person` | Passes |
| `temper-one-process-world::suite` | `golden::floor_making_story_stops_a_whole_deployment` | Fails |
| `temper-one-process-world::suite` | `upgrade::configured_accounts_rehearsal_starts_only_the_store_and_reaches_its_report` | Fails |
| `temper-one-process-world::suite` | `upgrade::deployment_rehearsal_with_remote_workers_and_forge_starts_only_the_store` | Fails |
| `temper-one-process-world::suite` | `upgrade::every_golden_key_has_exactly_one_owner_family_or_a_reserved_component_row` | Fails |
| `temper-one-process-world::suite` | `upgrade::golden_rehearsal_decodes_every_record_and_restores_without_pending_work` | Fails |
| `temper-one-process-world::suite` | `upgrade::the_settled_image_matches_the_story` | Fails |
| `temper-one-process-world::suite` | `upgrade::a_killed_services_in_flight_write_recovers_through_the_upgrade_once` | Fails |
| `temper-client-world::suite` | `asking_chat::the_page_starts_the_asking_chat` | Passes |
| `temper-client-world::suite` | `call_line::a_terminal_shows_and_times_the_read_under_way` | Fails |
| `temper-client-world::suite` | `chat_files::the_copy_chat_page_uploads_files_before_message_words` | Fails |
| `temper-client-world::suite` | `chat_files::the_copy_chat_page_saves_bytes_handed_by_the_chat` | Fails |
| `temper-real-loop-world::suite` | `fuzzy::case_5_4::a_pushed_change_is_cancelled_under_its_closed_pull_and_an_overlapping_landing_wakes_b_after_release` | Fails; named as a flake in run 220 and passes alone here |

## 5. The candidate's run

The clean checkout measured was `8dac5eab0a267fac85942fe6b15ec4071f8dad1c` (`git rev-parse HEAD`). Its tree (`git rev-parse HEAD^{tree}`), `469d6685ae1ac84ee30a84955a539a85227a9863`, equals the tree of the goal branch tip `c01af9e74a66af39962d88a13de84507ca665e9c`. Before running, `git merge-base --is-ancestor` confirmed that the baseline base, the baseline record landing (37507, `1308efa0f932`), and all seven repair landings listed in section 6 are ancestors of the measured commit.

The run started at `2026-12-06T22:47:54Z` and ended at `2026-12-06T23:11:25Z` (`date -u`). The sixteen pairs ran sequentially, unfiltered, in section 1 order, using the same two commands and bundle settings as the baseline. Each pair used a fresh CPU directory. No live pairs or campaigns ran.

**All 16 pairs passed: 5,576 selected, 5,576 passed, zero failed, zero not run.** Nextest reported 16,604 skipped outside the selection. Every selected test had one accounted attempt; none was starved, unobserved, leaked, or incomplete. Exit is the tier runner’s status; every `cpu-summary` exited 0. Load is the 1-, 5-, and 15-minute average at pair start. Test wall time is the collector’s measurement; pair wall time also includes builds and prerequisites.

| Pair | Start (UTC) | Cores | Load (1 / 5 / 15 min) | Exit | Selected | Passed | Failed | Skipped | Not run | Test wall s | Pair wall s | CPU s | CPU verdict |
|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `browser-temper` | 22:47:54Z | 8 | 6.24 / 7.75 / 8.81 | 0 | 15 | 15 | 0 | 0 | 0 | 62.22 | 271.29 | 189.90 | Within budget |
| `real-skein` | 22:52:25Z | 8 | 4.57 / 5.94 / 7.75 | 0 | 328 | 328 | 0 | 46 | 0 | 4.01 | 11.70 | 4.75 | No pair budget; real-loop warning |
| `real-smith` | 22:52:37Z | 8 | 4.61 / 5.87 / 7.70 | 0 | 66 | 66 | 0 | 0 | 0 | 6.37 | 24.66 | 10.68 | No budget set |
| `real-jig` | 22:53:02Z | 8 | 4.80 / 5.82 / 7.63 | 0 | 7 | 7 | 0 | 0 | 0 | 0.45 | 11.06 | 0.84 | No budget set |
| `real-temper` | 22:53:13Z | 8 | 6.01 / 6.04 / 7.68 | 0 | 234 | 234 | 0 | 18 | 0 | 77.32 | 136.44 | 204.72 | No budget set |
| `real-hearth` | 22:55:30Z | 8 | 4.91 / 6.21 / 7.56 | 0 | 15 | 15 | 0 | 1 | 0 | 0.36 | 6.83 | 0.56 | No budget set |
| `browser-jig` | 22:55:37Z | 8 | 4.85 / 6.15 / 7.53 | 0 | 6 | 6 | 0 | 0 | 0 | 2.51 | 17.34 | 9.79 | Within budget |
| `browser-skein` | 22:55:54Z | 8 | 5.52 / 6.24 / 7.54 | 0 | 74 | 74 | 0 | 0 | 0 | 44.64 | 52.48 | 80.71 | Within budget |
| `process-temper` | 22:56:47Z | 8 | 8.46 / 7.01 / 7.73 | 0 | 50 | 50 | 0 | 12 | 0 | 245.03 | 253.84 | 361.01 | Within budget |
| `fuzzy-skein` | 23:01:00Z | 8 | 7.62 / 7.53 / 7.82 | 0 | 203 | 203 | 0 | 2275 | 0 | 39.06 | 52.19 | 137.01 | No budget set |
| `fuzzy-smith` | 23:01:53Z | 8 | 9.97 / 8.32 / 8.08 | 0 | 63 | 63 | 0 | 1641 | 0 | 9.67 | 25.40 | 34.55 | No budget set |
| `fuzzy-jig` | 23:02:18Z | 8 | 9.53 / 8.36 / 8.10 | 0 | 189 | 189 | 0 | 3900 | 0 | 41.92 | 84.67 | 155.65 | No budget set |
| `fuzzy-temper` | 23:03:43Z | 8 | 8.25 / 8.33 / 8.12 | 0 | 193 | 193 | 0 | 8139 | 0 | 91.08 | 170.97 | 321.04 | No budget set |
| `fuzzy-hearth` | 23:06:34Z | 8 | 10.08 / 9.16 / 8.48 | 0 | 71 | 71 | 0 | 433 | 0 | 26.01 | 30.44 | 82.26 | No budget set |
| `worlds-jig` | 23:07:05Z | 8 | 10.41 / 9.31 / 8.55 | 0 | 1292 | 1292 | 0 | 54 | 0 | 26.19 | 30.36 | 91.86 | No budget set |
| `worlds-temper` | 23:07:35Z | 8 | 11.36 / 9.64 / 8.68 | 0 | 2770 | 2770 | 0 | 85 | 0 | 224.00 | 229.30 | 760.91 | No budget set |

All four configured pair budgets passed. The `browser-temper` suite used the authorized 205 CPU s ceiling in `tools/tiers/budgets.toml`; its per-test and wall ceilings were unchanged.

The 205 figure does not land with this repair. The landing gate refused it on 2026-12-06 (gate run 3443, `gate.figures`), because `tools/tiers/budgets.md`, 10.1 accepts a raised figure only from a change of that file alone. The goal's branch returns `tools/tiers/budgets.toml` to main's 140. The user's 205 lands into main as its own change of that file: on 2026-12-07 it was offered as `583e1ac3c67586679194f5437fb21fc55b315462`, a change of `tools/tiers/budgets.toml` alone, awaiting the user's acceptance and not yet on main.

Three results are kept apart:

- **This candidate proof.** The run above, on `8dac5eab0a26`, with the 205 s ceiling in its tree: all 16 pairs passed. The repair as it lands differs from this tree only in `tools/tiers/budgets.toml`, which reads 140 again; no test or code differs.
- **The 140 s interval.** While main holds this repair without the 205 change, an after verdict on main judges `browser-temper` against 140 CPU s. This run measured 189.90 s, so that pair is expected to be red on its suite budget there even with every test passing. If the 205 change lands first, the interval is instead one in which main carries 205 without this repair, and the baseline's failures in section 3 still stand. Neither interval's verdict is evidence for or against this repair's tests.
- **The authoritative verdict.** Main's own after tier on the first main commit holding both this repair and the 205 change. It has not run; it is judged on its own commit, and any red it shows is reported against that commit, not against this candidate.

| Pair | Suite CPU s / limit | Peak test CPU s / limit | Test wall s / hard limit |
|---|---:|---:|---:|
| `browser-temper` | 189.90 / 205 | 39.84 / 60 | 62.22 / 300 |
| `browser-jig` | 9.79 / 25 | 2.01 / 60 | 2.51 / 300 |
| `browser-skein` | 80.71 / 217.5 | 2.94 / 60 | 44.64 / 435 |
| `process-temper` | 361.01 / 540 | 53.04 / 60 | 245.03 / 1080 |

`real-skein` again reported an advisory real-loop layer warning, not a pair budget failure. All other real layer comparisons stayed within their advisory figures. Fuzzy and worlds pairs reported no pair budgets.

## 6. Reconciliation

The tables identify each test by pair, binary, and exact name. Candidate results are the success lines from the unfiltered run in section 5, checked against its JUnit reports. A single passing run does not by itself rule out future flakes. Where sections 3 and 4 name the same test, one row covers both; the four isolated passes in section 3.5 are marked below.

### `browser-temper` — `temper-client-browser-world::browser_all`

Owner: 37521. Fixing commit on the goal branch: `613e3b276f3d`. Selects the Widget seed for the native Widget executable, observes the project catalogue before submitting work, presents the typed unread refusal, and makes the stories drive or observe playground arrival and restart explicitly.

| Test id | Baseline result | Candidate result |
|---|---|---|
| `browser_pages::enter_starts_one_chat_and_the_composer_keeps_the_focus` | Failed; failed alone | `PASS [6.740s] (7/15)` |
| `browser_pages::history_keeps_the_chat_focus_and_filter_across_reload_and_back` | Failed; failed alone | `PASS [12.945s] (9/15)` |
| `browser_pages::work::home_opens_work_and_its_part` | Failed; failed alone; historical flake in run 212 | `PASS [5.367s] (10/15)` |
| `browser_public::public_board_and_task_lines_are_readable_at_desktop_and_phone_widths` | Failed; failed alone | `PASS [6.426s] (13/15)` |
| `browser_pages::a_chat_opens_at_its_end_and_reads_back_keeping_its_place` | Failed; passed alone (flake) | `PASS [25.832s] (12/15)` |
| `browser_pages::tasks::tasks_transcript_scrolls_in_its_own_box` | Failed; failed alone; historical flake in run 216 | `PASS [12.447s] (11/15)` |
| `browser_playground::whiteboard_walks_the_pair_tour_in_the_built_playground` | Failed; passed alone (flake) | `PASS [38.317s] (15/15)` |

### `process-temper` — `temper-box::process`

Owner: 37522. Fixing commit on the goal branch: `e65f14a09064`. Pages the Whiteboard reads without conflating work and conversations and reloads the same signed-in client after reset. The PTY story waits for stock ways, retains accepted work until quit, and uses the corrected native fake Git index check.

| Test id | Baseline result | Candidate result |
|---|---|---|
| `a_first_run_lays_whiteboard_starts_over_and_leaves` | Failed; failed alone | `PASS [4.060s] (4/50)` |
| `tui_box::temper_box_signs_in_on_its_pty_and_quitting_stops_its_box_and_steps` | Failed; failed alone | `PASS [14.311s] (49/50)` |

### `real-temper` — `temper-real-loop-world::suite`

Owner: 37614. Fixing commit on the goal branch: `c01af9e74a66`. Wakes the judge for placement only when a reply is held at `cluster-placed`, and for lock bookkeeping only on queued updates or a removal needing restoration.

| Test id | Baseline result | Candidate result |
|---|---|---|
| `fuzzy::case_4_1_4_3::the_opener_and_the_two_hour_check_run_on_three_workers` | Failed; passed alone (flake) | `PASS [13.446s] (208/234)` |
| `fuzzy::case_5_4::a_pushed_change_is_cancelled_under_its_closed_pull_and_an_overlapping_landing_wakes_b_after_release` | Failed; passed alone (flake); historical flake in run 220 | `PASS [18.330s] (224/234)` |

### `worlds-jig` — `jig-core-world::suite`

Owner: 37512. Fixing commit on the goal branch: `e841e2678603`. Allows a forgotten task’s own timeline to disappear during the remains walk and drives the scoped-note fixture to the examined-key bound.

| Test id | Baseline result | Candidate result |
|---|---|---|
| `forgetting::a_conversation_forgotten_once_read_leaves_no_row_once_read` | Failed; failed alone | `PASS [0.055s] (226/1292)` |
| `forgetting::a_conversation_read_before_a_restart_is_forgotten_by_its_results_mark` | Failed; failed alone | `PASS [0.127s] (229/1292)` |
| `forgetting::a_forgettable_conversation_read_in_the_other_order_is_forgotten` | Failed; failed alone | `PASS [0.093s] (228/1292)` |
| `forgetting::a_results_mark_forgets_in_the_commit_that_moves_its_position` | Failed; failed alone | `PASS [0.065s] (230/1292)` |
| `forgetting::a_results_mark_is_busy_while_a_conversation_loads` | Failed; failed alone | `PASS [0.067s] (231/1292)` |
| `forgetting::a_seen_mark_and_its_waiter_wait_for_the_atomic_forgetting_commit` | Failed; failed alone | `PASS [0.072s] (232/1292)` |
| `forgetting::seen_forgetting_restores_only_the_committed_position_and_absence_at_both_crash_cuts` | Failed; failed alone | `PASS [0.110s] (236/1292)` |
| `oracle::a_forgotten_chats_remains_can_disappear_on_restart` | Failed; failed alone | `PASS [0.058s] (445/1292)` |
| `reads::a_forgotten_chats_result_leaves_the_updates_index` | Failed; failed alone | `PASS [0.061s] (714/1292)` |
| `row_parts::forgetting_and_retention_advance_the_ended_mark_when_the_index_rows_go` | Failed; failed alone | `PASS [0.094s] (826/1292)` |
| `row_parts::project_work_marks_follow_unlisted_puts_and_erases` | Failed; failed alone | `PASS [0.147s] (840/1292)` |
| `read_filters::scoped_description_search_pages_durable_notes_after_restart` | Failed; failed alone | `PASS [0.119s] (701/1292)` |
| `retention::reading_a_forgettable_result_erases_its_work_key_even_if_absent` | Old name absent, not run; current name passed at base in 37512’s isolated checks (unchanged) | `retention::forgetting_erases_both_project_keys_even_if_absent`: `PASS [0.113s] (804/1292)` |

### `worlds-temper` — `temper-client-world::suite`

Owner: 37515. Fixing commit on the goal branch: `36665a770b73`. Registers the forge family in the joined copy-chat fixture, asserts upload and saved bytes through the settled client flow, and matches the documented terminal reading label.

| Test id | Baseline result | Candidate result |
|---|---|---|
| `call_line::a_terminal_shows_and_times_the_read_under_way` | Failed; failed alone | `PASS [0.147s] (82/2770)` |
| `chat_files::the_copy_chat_page_uploads_files_before_message_words` | Failed; failed alone | `PASS [0.180s] (132/2770)` |
| `chat_files::the_copy_chat_page_saves_bytes_handed_by_the_chat` | Failed; failed alone | `PASS [0.156s] (131/2770)` |
| `asking_chat::the_page_starts_the_asking_chat` | Passed at base; no repair | `PASS [0.140s] (76/2770)` |

### `worlds-temper` — `temper-engine-domain-world::suite`

Owner: 37513. Fixing commit on the goal branch: `937bd2852879`. Stores replay lines at exact length without reducing what the counted heap test measures.

| Test id | Baseline result | Candidate result |
|---|---|---|
| `memory::real_root_state_and_complete_walking_handoffs_fit_the_declared_counted_bound` | Failed; failed alone | `PASS [0.104s] (2169/2770)` |
| `root_routes::a_missing_current_proof_refuses_before_any_restored_closing_effect_or_result` | Passed at base; no repair | `PASS [0.093s] (2363/2770)` |
| `root_routes::release_rejudges_a_still_expired_deadline_and_escalates_the_new_hold` | Passed at base; no repair | `PASS [0.098s] (2501/2770)` |
| `root_routes::restored_rejection_reaches_jigs_link_pass_after_temper_loads_it` | Passed at base; no repair | `PASS [0.071s] (2506/2770)` |
| `root_routes::restored_waiting_keeps_its_committed_holder_despite_current_membership` | Passed at base; no repair | `PASS [0.159s] (2512/2770)` |
| `root_routes::root_restore_loads_linked_task_shapes_and_refuses_a_missing_charter` | Passed at base; no repair | `PASS [0.136s] (2513/2770)` |

### `worlds-temper` — `temper-one-process-world::suite`

Owner: 37514. Fixing commit on the goal branch: `4a06a31b5b0a`. Follows the planned playground restart, aligns checks with store ownership and tracked-task backfill, and regenerates the current settled image.

| Test id | Baseline result | Candidate result |
|---|---|---|
| `golden::floor_making_story_stops_a_whole_deployment` | Failed; failed alone | `PASS [12.637s] (2704/2770)` |
| `upgrade::configured_accounts_rehearsal_starts_only_the_store_and_reaches_its_report` | Failed; failed alone | `PASS [0.484s] (2743/2770)` |
| `upgrade::deployment_rehearsal_with_remote_workers_and_forge_starts_only_the_store` | Failed; failed alone | `PASS [0.438s] (2744/2770)` |
| `upgrade::golden_rehearsal_decodes_every_record_and_restores_without_pending_work` | Failed; failed alone | `PASS [0.531s] (2750/2770)` |
| `upgrade::every_golden_key_has_exactly_one_owner_family_or_a_reserved_component_row` | Failed; failed alone | `PASS [0.059s] (2745/2770)` |
| `upgrade::a_killed_services_in_flight_write_recovers_through_the_upgrade_once` | Failed; failed alone | `PASS [5.375s] (2753/2770)` |
| `upgrade::the_settled_image_matches_the_story` | Failed; failed alone | `PASS [4.172s] (2767/2770)` |
| `golden::dev_image_opens_and_serves_on_this_build` | Passed at base; no repair | `PASS [2.235s] (2689/2770)` |
| `golden::floor_golden_store_opens_and_serves_the_kept_person` | Passed at base; no repair | `PASS [0.889s] (2685/2770)` |

### CPU findings

| Pair / comparison | Owner and fixing commit | Baseline | Candidate |
|---|---|---|---|
| `real-skein` / real-loop layer | 37507 (measurement); no repair, advisory only | 3.89 / 3.70 CPU s, warning | 4.71 / 3.70 CPU s, warning; 328 / 328 passed |
| `browser-temper` / pair budget | 37521, `613e3b276f3d` includes the authorized 205 s suite ceiling | Within budget at 78.53 / 140 CPU s; seven tests failed | Within budget at 189.90 / 205 CPU s; 15 / 15 passed |
| `process-temper` / pair budget | 37522; no budget change needed | Within budget at 366.62 / 540 CPU s; two tests failed | Within budget at 361.01 / 540 CPU s; 50 / 50 passed |
