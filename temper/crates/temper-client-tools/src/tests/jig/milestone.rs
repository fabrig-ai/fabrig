//! Milestone tools through the root's fake documents and requests (client/ctl/milestones.md).
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "ordinary fixtures and UTF-8 output assertions in step tests"
)]
use crate::{jig::rows, tests::fixtures as f};
use jig_client::{contract as c, shapes};
use skein_lib::{List, Wall};
use temper_client_protocol_wire::{self as wire, v1 as w};

const WHOLE: &[&str] = &["milestone", "whole", "812", "--key", "whole"];
pub(super) const KEYED: &[&[&str]] = &[WHOLE];
fn me() -> c::Me {
    let mut me = super::goal_template::goal_me();
    let project = me.projects.get_mut(0).unwrap();
    let mut template = project.templates.get(0).unwrap().clone();
    template.number = 8;
    template.shown = f::document_text(b"milestone");
    template.deadline = c::TemplateDeadline::None;
    template.tracked = Some(1);
    template.flags.ended_by = c::EndedBy::Requester;
    template.shallower = 1;
    template.label = 4;
    project.templates = List::from_boxed(Box::new([template]));
    let creating = project.creating.as_mut().unwrap();
    creating.within.budget = 400;
    creating.within.procedures =
        List::from_boxed(Box::new([c::CreateProcedure { connector: shapes::RECURRING, code: shapes::GATHERING }]));
    me
}
fn milestone() -> c::Task {
    let mut task = f::goal(812, c::WaitsOn::Delegates);
    task.chip.executor = c::ChipExecutor::Procedure { connector: shapes::RECURRING, kind: shapes::GATHERING };
    task.chip.details.details.executor =
        c::Executor::Procedure { connector: shapes::RECURRING, code: shapes::GATHERING };
    task.chip.title = f::document_text(b"Store shape");
    task.spec.specification.words = f::document_text(b"Store shape\n\nThe store's new shape");
    task.requester = c::Requester::Person(1);
    task.concluded = Some(c::Concluded { by: 1, at: Wall::from_nanos(60_000_000_000) });
    task.budget.numbers.budget = 400;
    task
}
#[test]
fn milestone_whole_sends_conclude_under_the_same_key_on_replay() {
    let mut root = f::choice_root(me());
    for json in [false, true] {
        let call = root.submit_prepared(f::call(WHOLE), json, None);
        assert_eq!(root.reads.get(&call).unwrap().1, c::Read::Task { task: 812 });
        root.serve(call, f::task_result(milestone()));
        assert_eq!(f::act_ask(&root, call), &c::Ask::Conclude { project: 1, task: 812 });
        assert_eq!(root.sent_name(call), Some(f::named("whole")));
        root.done(call, c::Outcome::Document(c::DocumentOutcome::Concluded { task: 812 }));
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 0);
        if !json {
            assert_eq!(answer.stdout.as_ref(), b"done: task 812, whole\n");
        }
    }
    assert_eq!(rows::MILESTONE_WHOLE.result, b"milestone_whole");
}
#[test]
fn milestone_whole_prints_jigs_refusals_as_cancel_does() {
    for ended in [false, true] {
        let mut root = f::choice_root(me());
        let call = root.submit(WHOLE);
        let mut task = if ended { milestone() } else { f::goal(812, c::WaitsOn::Nothing) };
        if ended {
            task.chip.phase = c::Phase::Cancelled;
        }
        root.serve(call, if ended { f::ended_task_result(task, c::Ending::Done) } else { f::task_result(task) });
        root.answered(
            call,
            c::Answer::Refused {
                refusal: if ended {
                    c::Refusal::Unknown
                } else {
                    c::Refusal::Malformed { at: 0, why: c::Malformed::EndedBy }
                },
                at: None,
            },
        );
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 2);
        if ended {
            assert_eq!(answer.stderr.as_ref(), b"task 812 has ended: cancelled\n");
        } else {
            assert!(answer.stderr.starts_with(b"milestone whole: "));
        }
    }
}
fn row(number: u64, name: &[u8], phase: c::Phase) -> c::TaskLine {
    let mut row = f::task_line();
    row.chip.task = number;
    row.chip.title = f::document_text(name);
    row.chip.phase = phase;
    row.delegates_done = 7;
    row.delegates_total = 8;
    row
}
fn tasks(live: Vec<c::TaskLine>, ended: Vec<c::TaskLine>, more: bool) -> c::ReadResult {
    c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
        ended_mark: 0,
        live: List::from_boxed(live.into_boxed_slice()),
        live_after: if more { Some(f::cursor()) } else { None },
        ended: c::EndedGroup::Rows {
            rows: List::from_boxed(ended.into_boxed_slice()),
            after: if more { Some(f::cursor()) } else { None },
            cut: false,
        },
    })))
}
#[test]
fn milestone_list_reads_the_offered_label_and_one_group_with_a_cursor() {
    for ended in [false, true] {
        for json in [false, true] {
            let mut offered = me();
            offered.projects.get_mut(0).unwrap().templates.get_mut(0).unwrap().label = 40;
            let mut root = f::choice_root(offered);
            let mut argv = f::extended(&["milestone", "list", "--project", "1", "--after", "1122"], &[]);
            if ended {
                argv.push("--ended").unwrap();
            }
            let call = root.submit_prepared(f::call(argv.as_slice()), json, None);
            let c::Read::Tasks { query, live, ended: after } = &root.reads.get(&call).unwrap().1 else {
                panic!("query")
            };
            assert_eq!(
                (query.label, query.tracked, query.phase),
                (Some(40), Some(true), if ended { Some(c::PhaseClass::Ended) } else { None })
            );
            assert_eq!((live.is_some(), after.is_some()), (!ended, ended));
            let mut complete = row(790, b"Search", c::Phase::Ended);
            complete.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Report(f::document_text(
                b"Concluded: 5 done, 0 failed, 1 cancelled.",
            ))));
            let mut failed = row(791, b"Moves", c::Phase::Done);
            failed.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Report(f::document_text(
                b"Concluded: 4 done, 2 failed, 0 cancelled.",
            ))));
            root.serve(
                call,
                tasks(
                    vec![row(812, b"Store shape", c::Phase::Held)],
                    vec![complete, failed, row(792, b"Closed", c::Phase::Cancelled)],
                    true,
                ),
            );
            let answer = root.answer(call).unwrap();
            assert_eq!(answer.status, 0);
            let text = String::from_utf8(answer.stdout.to_vec()).unwrap();
            if json {
                assert!(
                    text.contains(if ended {
                        "\"state\":\"ended\""
                    } else {
                        "\"name\":\"Store shape\",\"state\":\"live\""
                    }),
                    "{text}"
                );
                assert!(text.contains("\"delegates_done\":7,\"delegates_total\":8"));
            } else if ended {
                assert!(text.starts_with("790  Search  7 / 8 done  complete\n791  Moves  7 / 8 done  ended\n792  Closed  7 / 8 done  closed\n"), "{text}");
            } else {
                assert!(text.starts_with("812  Store shape  7 / 8 done  live\n"), "{text}");
            }
            assert!(text.contains("milestone list --project 1"));
            assert!(text.contains("--after 1122"));
        }
    }
    assert_eq!(rows::MILESTONE_LIST.result, b"milestone_list");
}
fn totals(ended: bool) -> w::MilestoneResult {
    w::MilestoneResult::Totals(w::MilestoneTotals {
        task: 812,
        done: 7,
        failed: 0,
        closed: 1,
        live: u32::from(!ended),
        ended: if ended { Some(120_000_000_000) } else { None },
        last_landing: Some(w::MilestoneLanding { at: 90_000_000_000, goal: 820, change: 821 }),
        spent: 212,
        reds: 0,
    })
}
fn answer(result: w::MilestoneResult) -> jig_client::Readout {
    let answer = w::MilestoneAnswer { result };
    jig_client::Readout::Family { family: wire::FORGE, record: Some(wire::milestone_answer(&answer)) }
}
fn show(json: bool, task: c::Task, result: w::MilestoneResult) -> crate::jig::Printed {
    show_with_style(json, task, result, crate::root::CallStyle::Shell)
}
fn show_with_style(
    json: bool,
    task: c::Task,
    result: w::MilestoneResult,
    style: crate::root::CallStyle,
) -> crate::jig::Printed {
    show_goals(
        f::choice_root_with_style(me(), style),
        json,
        task,
        result,
        vec![row(820, b"S7 history in task logs", c::Phase::Running)],
        vec![row(813, b"S1 Draft the layout", c::Phase::Done), row(820, b"old duplicate", c::Phase::Done)],
        true,
    )
}
fn show_goals(
    mut root: f::Harness,
    json: bool,
    task: c::Task,
    result: w::MilestoneResult,
    live: Vec<c::TaskLine>,
    ended: Vec<c::TaskLine>,
    more: bool,
) -> crate::jig::Printed {
    let call = root.submit_prepared(f::call(&["milestone", "show", "812"]), json, None);
    root.serve(call, f::task_result(task));
    let c::Read::Tasks { query, .. } = &root.reads.get(&call).unwrap().1 else { panic!("goals query") };
    assert_eq!((query.parent, query.order), (Some(812), c::QueryOrder::Number));
    root.serve(call, tasks(live, ended.clone(), more));
    let c::Read::Tasks { query, .. } = &root.reads.get(&call).unwrap().1 else { panic!("ended goals query") };
    assert_eq!((query.parent, query.phase), (Some(812), Some(c::PhaseClass::Ended)));
    root.serve(call, tasks(vec![], ended, more));
    let read = &root.family_reads.get(&call).unwrap().1;
    let expected = temper_client_domain_forge::forge::milestones::read(1, 812, &root.limits.domain.forge).unwrap();
    assert_eq!(*read, expected);
    root.serve_readout(call, answer(result));
    assert_eq!(root.reads.get(&call).unwrap().1, c::Read::Project { project: 1 });
    root.serve(call, c::ReadResult::Value(c::ReadValue::Project(Box::new(super::projects::project()))));
    root.answer(call).expect("all milestone reads answered")
}
#[test]
fn milestone_show_joins_facts_totals_and_goals_in_task_order() {
    let printed = show(false, milestone(), totals(false));
    assert_eq!(printed.status, 0);
    assert_eq!(printed.stdout.as_ref(), b"milestone 812 \xc2\xb7 Store shape \xc2\xb7 whole since 1970-01-01T00:01Z\nThe store's new shape\nmade by person 1, Alice \xc2\xb7 1970-01-01T00:00Z\ngoals: 7 / 8 done \xc2\xb7 0 failed \xc2\xb7 1 closed \xc2\xb7 1 live \xc2\xb7 0 reds owed\nspent: 2.12 of 4.00\nlast landing: 1970-01-01T00:01Z, S7 history in task logs (task 820)\ngoals:\n  813  S1 Draft the layout  done\n  820  S7 history in task logs  live\nread on with: task list --project 1 --after 1122 --parent 812\nread on with: task list --project 1 --ended --after 1122 --parent 812\n");
    let printed = show(true, milestone(), totals(false));
    assert_eq!(printed.status, 0);
    let text = String::from_utf8(printed.stdout.into_vec()).unwrap();
    assert!(text.starts_with("{\"facts\":{\"name\":\"Store shape\",\"words\":\"The store's new shape\""), "{text}");
    assert!(text.contains("\"totals\":{\"task\":812,\"done\":7,\"failed\":0,\"closed\":1,\"live\":1"));
    assert_eq!(text.matches("\"title\":{\"bytes\":\"S7 history in task logs\"").count(), 1);
    assert!(!text.contains("old duplicate"));
    assert!(text.contains("\"read_on\":[\"task list --project 1 --after 1122 --parent 812\""));
    for (reds, words) in [(0, "0 reds owed"), (1, "1 red owed"), (2, "2 reds owed")] {
        let w::MilestoneResult::Totals(totals) = totals(false) else { panic!("totals") };
        let mut parts = totals;
        parts.reds = reds;
        let result = w::MilestoneResult::Totals(parts);
        let printed = show(false, milestone(), result.clone());
        assert!(has(&printed.stdout, format!(" · {words}\nspent:").as_bytes()));
        let printed = show(true, milestone(), result);
        f::unique_keys(&printed.stdout).unwrap();
        assert!(has(&printed.stdout, format!("\"reds\":{reds}").as_bytes()));
    }
    assert_eq!(rows::MILESTONE_SHOW.result, b"milestone_show");
}
#[test]
fn milestone_delegate_pages_offer_mcp_reads_for_live_and_ended_goals() {
    const CALLS: &[&str] = &[
        r#"read {"tool":"task list","arguments":{"project":1,"after":"1122","parent":812}}"#,
        r#"read {"tool":"task list","arguments":{"project":1,"ended":true,"after":"1122","parent":812}}"#,
    ];
    for json in [false, true] {
        let printed = show_with_style(json, milestone(), totals(false), crate::root::CallStyle::Mcp);
        if json {
            let record: serde_json::Value = serde_json::from_slice(&printed.stdout).expect("milestone JSON");
            assert_eq!(record["read_on"], serde_json::to_value(CALLS).expect("both calls"));
        } else {
            let text = str::from_utf8(&printed.stdout).expect("milestone text");
            assert_eq!(text.lines().filter_map(|line| line.strip_prefix("read on with: ")).collect::<Vec<_>>(), CALLS);
        }
        super::mcp_calls::assert_printed_calls(&printed.stdout, CALLS.len());
    }
}

#[test]
fn milestone_show_names_the_chat_and_its_person() {
    let mut task = milestone();
    task.requester = c::Requester::Task(801);
    task.budget.funder = c::Funder::Pool { project: 1, person: 4, period: 1 };
    assert_eq!(temper_client_domain_forge::milestones::facts(&task).maker, c::Requester::Task(801));
    let answer = show(false, task, totals(false));
    assert_eq!(answer.status, 0);
    assert!(has(&answer.stdout, b"\nmade by task 801 for person 4 "));
}

#[test]
fn milestone_show_prints_absent_totals_open_facts_and_an_ended_outcome() {
    let mut task = milestone();
    task.concluded = None;
    task.spec.specification.words = f::document_text(b"Store shape");
    let printed = show(false, task.clone(), w::MilestoneResult::NotMilestone);
    let text = String::from_utf8(printed.stdout.into_vec()).unwrap();
    assert!(text.starts_with("milestone 812 · Store shape · open\nmade by "), "{text}");
    assert!(text.contains("\ntotals: none\ngoals:\n"));
    let printed = show(true, task.clone(), w::MilestoneResult::NotMilestone);
    assert!(has(&printed.stdout, b"\"totals\":null"));
    task.chip.phase = c::Phase::Done;
    task.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Report(f::document_text(
        b"Concluded: 7 done, 1 failed, 0 cancelled.",
    ))));
    let printed = show(false, task, totals(true));
    assert!(has(&printed.stdout, b"ended: 1970-01-01T00:02Z, ended\n"));
    assert!(!has(&printed.stdout, b"last landing:"));
}

fn show_waits(json: bool) -> crate::jig::Printed {
    use c::{AtBound, EscalationHolder, WaitKind, WaitObject, waits::Bound};
    const DEPENDENCY: u64 = 812;
    const OWN: u64 = 819;
    const GOAL: u64 = 820;
    const SUBTASK: u64 = 833;
    const ENDED: u64 = 813;
    const QUESTION: u64 = 3;
    // 2026-11-16 10:02, 11:02 and 18:02 UTC.
    const SINCE: Wall = Wall::from_nanos(1_794_823_320_000_000_000);
    const NEAREST: Wall = Wall::from_nanos(1_794_826_920_000_000_000);
    const PASS_UP: Wall = Wall::from_nanos(1_794_852_120_000_000_000);
    let mut own = row(OWN, b"S6 Wire the layout", c::Phase::Waiting);
    own.wait = Some(c::Wait {
        task: OWN,
        kind: WaitKind::Dependency,
        object: WaitObject::Task(DEPENDENCY),
        since: SINCE,
        bound: Bound::None(c::Unbounded::NoDeadline),
        hears: None,
        deferral: None,
    });
    let reader = EscalationHolder::Person(f::PARTY);
    let mut descendant = row(GOAL, b"S7 history in task logs", c::Phase::Running);
    descendant.wait = Some(c::Wait {
        task: SUBTASK,
        kind: WaitKind::Party,
        object: WaitObject::Entry { kind: c::WaitedFor::Question, number: QUESTION, at: reader },
        since: SINCE,
        bound: Bound::At { at: PASS_UP, then: AtBound::PassUp },
        hears: Some(reader),
        deferral: None,
    });
    descendant.nearest = Some(c::Nearest { kind: WaitKind::News, at: NEAREST, then: AtBound::Hold });
    let mut result = totals(false);
    if let w::MilestoneResult::Totals(totals) = &mut result {
        totals.live = 2;
    }
    show_goals(
        f::choice_root(me()),
        json,
        milestone(),
        result,
        vec![own, descendant],
        vec![row(ENDED, b"S1 Draft the layout", c::Phase::Done)],
        false,
    )
}

#[test]
fn milestone_show_prints_each_live_goals_first_wait() {
    let printed = show_waits(false);
    assert_eq!(printed.status, 0);
    f::check_golden("milestone_first_waits", &printed.stdout);
}

#[test]
fn milestone_show_json_keeps_first_wait_and_nearest_distinct() {
    let printed = show_waits(true);
    assert_eq!(printed.status, 0);
    f::unique_keys(&printed.stdout).expect("valid milestone JSON");
    let fields = br#""wait":{"task":833,"kind":"party","object":{"entry":{"kind":"question","number":3,"at":{"person":73}}},"since":1794823320000000000,"bound":{"at":1794852120000000000,"then":"pass_up"},"hears":{"person":73}},"nearest":{"at":1794826920000000000,"then":"hold","kind":"news"}"#;
    assert!(has(&printed.stdout, fields), "{printed:?}");
}

fn has(bytes: &[u8], text: &[u8]) -> bool {
    skein_lib::bytes::find(bytes, text).is_some()
}

#[test]
fn milestone_totals_print_the_budget_in_hundredths() {
    let mut task = milestone();
    task.budget.numbers.budget = 13000;
    let w::MilestoneResult::Totals(totals) = totals(false) else { panic!("totals") };
    let mut parts = totals;
    parts.spent = 0;
    let result = w::MilestoneResult::Totals(parts);
    let printed = show(false, task, result);
    assert!(skein_lib::bytes::find(&printed.stdout, b"spent: 0.00 of 130.00").is_some());
}
