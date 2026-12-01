//! Batch preparation, proof, turn and recovery (domain/landing.md, 16).
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_forge::api;
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as landing;
use temper_engine_forge_world::{
    World, changes,
    landings::{self, LANDING, Trains},
    translate,
};

pub(crate) fn batch(count: u64) -> World {
    batch_root(count).0
}
pub(super) fn batch_root(count: u64) -> (World, Trains) {
    let mut world = landings::turn_in(World::batch_turn(11, None));
    world.batch(u16::try_from(count).expect("small batch"));
    for index in 0..count {
        let branch = format!("temper/c{}", 51 + index);
        world.produce_file(branch.as_bytes(), format!("file{index}").as_bytes(), b"member");
        landings::ready_change(&mut world, 51 + index, branch.as_bytes());
    }
    let mut trains = Trains::default();
    trains.judge(&mut world);
    assert_eq!(world.landing(LANDING).landing.members.len(), usize::try_from(count).expect("count"));
    (world, trains)
}
pub(crate) fn heard(preparation: landing::Preparation, failure: &[u8]) -> top::LandingHeard {
    top::LandingHeard {
        job: None,
        outcomes: Box::new([]),
        dependencies: Box::new([]),
        held: Box::new([]),
        ended: Box::new([]),
        failure: failure.into(),
        preparation: Some(preparation),
        released: false,
        cancelled: false,
        kept: Box::new([]),
    }
}
fn start_prepare(world: &mut World) {
    for entry in 100..120 {
        if matches!(landings::step_landing_raw(world, LANDING, entry), landing::Decision::Prepare { .. }) {
            return;
        }
    }
    panic!("prepare not delegated");
}
fn proving(world: &mut World) {
    for entry in 200..230 {
        landings::step_landing(world, LANDING, entry);
        if world.landing(LANDING).landing.phase == landing::Phase::Proving {
            return;
        }
    }
    panic!("not proving");
}
fn number(commit: api::Commit) -> u64 {
    fake::commit_count(&commit).expect("fake commit")
}
#[test]
fn three_prefixes_land_by_one_top_fast_forward() {
    let mut world = batch(3);
    landings::drive_landing(&mut world, LANDING);
    let row = world.landing(LANDING).clone();
    assert_eq!(row.landing.phase, landing::Phase::Landed);
    let top = row.landing.members[2].candidate.expect("top prefix");
    assert_eq!(translate::commit(world.branch(b"main")), top);
    let mut below = row.landing.members[0].base.expect("base");
    for member in &row.landing.members {
        let prefix = member.candidate.expect("prefix");
        assert_eq!(member.landed, Some(prefix));
        assert!(member.told);
        assert!(
            matches!(world.change(member.change).change.state, change::State::Landed { merge, .. } if merge == prefix)
        );
        let raw::Answer::Pull(pull) = world.inspect(&raw::Read::Pull { number: member.pull }) else {
            panic!("member pull")
        };
        assert_eq!(pull.merged.map(translate::commit), Some(prefix));
        let raw::Answer::Commits { commits } =
            world.inspect(&raw::Read::Commits { before: number(below), after: number(prefix) })
        else {
            panic!("prefix parents")
        };
        let commit = commits.iter().find(|commit| translate::commit(commit.id) == prefix).expect("prefix commit");
        assert_eq!(commit.parents[0], number(below));
        below = prefix;
    }
    let calls = world.take_calls();
    let dispatches: Vec<_> = calls
        .iter()
        .filter_map(|op| match op {
            api::Op::Write(api::Write::Dispatch { branch, inputs, .. }) => Some((branch, inputs)),
            _ => None,
        })
        .collect();
    assert_eq!(dispatches.len(), 1);
    assert_eq!(dispatches[0].0, &row.landing.members[2].branch);
    assert!(
        dispatches[0]
            .1
            .iter()
            .any(|input| input.name.as_ref() == b"temper_commit" && input.value == top::commit_text(&top))
    );
    let merges: Vec<_> = calls
        .iter()
        .filter_map(|op| match op {
            api::Op::Write(api::Write::Merge { number, head, how }) => Some((*number, *head, *how)),
            _ => None,
        })
        .collect();
    assert_eq!(merges, vec![(row.landing.round.pull.expect("round pull"), top, api::MergeHow::FastForwardOnly)]);
    let raw::Answer::Pull(pull) =
        world.inspect(&raw::Read::Pull { number: row.landing.round.pull.expect("round pull") })
    else {
        panic!("round pull")
    };
    assert_eq!(pull.head, row.landing.members[2].branch);
    let (title, body) = calls
        .iter()
        .find_map(|op| match op {
            api::Op::Write(api::Write::OpenPull { title, body, .. }) => Some((title, body)),
            _ => None,
        })
        .expect("round opening");
    assert_eq!(title.as_ref(), b"Land 3 changes: #1, #2, #3");
    for member in &row.landing.members {
        assert!(
            String::from_utf8_lossy(body).contains(&format!("Change {}, pull request #{}", member.change, member.pull))
        );
    }
    landings::close_landing(&mut world, LANDING);
    for member in &row.landing.members {
        assert!(!world.has_branch(&member.branch));
    }
}
#[test]
fn squashes_record_each_members_prefix_in_stack_order() {
    let mut world = batch(3);
    start_prepare(&mut world);
    world.prepare_landing(LANDING, true);
    landings::drive_landing(&mut world, LANDING);
    let row = world.landing(LANDING).clone();
    let expected: Vec<_> = row
        .landing
        .members
        .iter()
        .map(|member| {
            assert_eq!(member.combined, Some(landing::Combine::Squash));
            assert!(member.recorded && member.told);
            let prefix = member.landed.expect("landed squash");
            let raw::Answer::Pull(pull) = world.inspect(&raw::Read::Pull { number: member.pull }) else {
                panic!("member pull")
            };
            assert_eq!(pull.merged.map(translate::commit), Some(prefix));
            (member.pull, prefix)
        })
        .collect();
    let recorded: Vec<_> = world
        .take_calls()
        .into_iter()
        .filter_map(|op| match op {
            api::Op::Write(api::Write::Merge { number, how: api::MergeHow::Recorded { commit }, .. }) => {
                Some((number, commit))
            }
            _ => None,
        })
        .collect();
    assert_eq!(recorded, expected);
}
#[test]
fn a_partial_failed_prepare_takes_two_prefixes_and_stacks_only_the_suffix() {
    let mut world = batch(3);
    start_prepare(&mut world);
    let p2 = translate::commit(world.prepare_subset(LANDING, false, &[0, 1]));
    world.restart();
    let decision = landings::step_landing_heard(
        &mut world,
        LANDING,
        200,
        heard(landing::Preparation::Failed, b"third push refused"),
    );
    assert!(matches!(decision, landing::Decision::Prepare { member: 2, main, .. } if main == p2), "{decision:?}");
    assert_eq!(world.landing(LANDING).landing.members[1].candidate, Some(p2));
    assert!(world.landing(LANDING).landing.members[2].candidate.is_none());
    world.prepare_landing(LANDING, false);
    landings::drive_landing(&mut world, LANDING);
    assert!(world.landing(LANDING).landing.members.iter().all(|member| member.landed.is_some()));
}
#[test]
fn a_middle_head_move_keeps_the_lower_prefix_and_rebuilds_only_above_it() {
    let mut world = batch(3);
    proving(&mut world);
    let first = world.landing(LANDING).landing.members[0].candidate.expect("kept prefix");
    let branches: Vec<_> = world.landing(LANDING).landing.members.iter().map(|m| m.branch.clone()).collect();
    let pull = world.landing(LANDING).landing.round.pull.expect("round pull");
    world.push_file(b"temper/c52", b"moved", b"new head");
    let moved = translate::commit(world.branch(b"temper/c52"));
    world.take_calls();
    let mut prepared = false;
    for entry in 300..340 {
        if let landing::Decision::Prepare { member, main, .. } = landings::step_landing_raw(&mut world, LANDING, entry)
        {
            assert_eq!((member, main), (2, first));
            prepared = true;
            break;
        }
    }
    assert!(prepared);
    assert_eq!(world.landing(LANDING).landing.members[1].left, Some(landing::Leave::HeadMoved { head: moved }));
    let deletes: Vec<_> = world
        .take_calls()
        .into_iter()
        .filter_map(|op| match op {
            api::Op::Write(api::Write::DeleteBranch { branch }) => Some(branch),
            _ => None,
        })
        .collect();
    assert_eq!(deletes, branches[1..]);
    assert!(world.has_branch(&branches[0]));
    assert!(!world.has_branch(&branches[1]) && !world.has_branch(&branches[2]));
    let raw::Answer::Pull(old) = world.inspect(&raw::Read::Pull { number: pull }) else { panic!("old pull") };
    assert_eq!((old.state, old.merged), (raw::State::Closed, None));
    world.prepare_landing(LANDING, false);
    landings::drive_landing(&mut world, LANDING);
    assert_eq!(world.landing(LANDING).landing.members[0].landed, Some(first));
    assert!(world.landing(LANDING).landing.members[2].landed.is_some());
    assert!(world.landing(LANDING).landing.members[1].landed.is_none());
}
#[test]
fn a_prepare_conflict_names_its_member_and_tells_branch_from_member() {
    for (with, why) in [("branch", landing::Leave::Conflict), ("member", landing::Leave::EarlierConflict)] {
        let (mut world, mut trains) = batch_root(3);
        start_prepare(&mut world);
        world.prepare_subset(LANDING, false, &[0, 2]);
        let result = format!(
            r#"{{"combined":[{{"member":1,"by":"merge"}},{{"member":3,"by":"merge"}}],"conflicts":[{{"member":2,"with":"{with}","files":["conflicted"],"cut":false}}]}}"#
        );
        let mut news = heard(landing::Preparation::Idle, result.as_bytes());
        news.outcomes = top::preparation::outcomes(result.as_bytes(), 3).expect("worker result");
        assert_eq!(
            landings::step_landing_heard(&mut world, LANDING, 200, news),
            landing::Decision::Leave { member: 1, why }
        );
        assert_eq!(world.landing_of(52), None);
        assert_eq!(!world.change(52).asks.is_empty(), with == "branch");
        landings::drive_landing(&mut world, LANDING);
        let row = world.landing(LANDING);
        assert!(row.landing.members[0].landed.is_some() && row.landing.members[2].landed.is_some());
        assert_eq!(row.landing.members[1].left, Some(why));
        assert!(
            String::from_utf8_lossy(&world.landing_member_leave_words(LANDING, 1).expect("cause"))
                .contains("conflicted")
        );
        if with == "member" {
            assert!(matches!(world.change(52).change.state, change::State::Ready { .. }));
            assert!(world.landing_of(52).is_none());
            trains.judge(&mut world);
            let task = world.landing_of(52).expect("next landing");
            landings::drive_landing(&mut world, task);
            assert!(world.landing(task).landing.members[0].landed.is_some());
        }
    }
}

#[test]
fn a_conflict_left_by_the_hooks_keeps_its_leave_and_words() {
    let mut world = batch(2);
    start_prepare(&mut world);
    world.prepare_subset(LANDING, false, &[0]);
    let report = br#"{"combined":[{"member":1,"by":"merge"}],"conflicts":[{"member":2,"with":"branch","files":["OTHER"],"cut":false,"left":"left"}]}"#;
    assert_eq!(
        landings::step_landing_report(&mut world, LANDING, 200, report),
        landing::Decision::Leave { member: 1, why: landing::Leave::Conflict }
    );
    assert_eq!(world.landing_of(52), None);
    assert!(matches!(world.change(52).asks[0].ask, change::Ask::Resolve { .. }));
    let words = world.landing_member_leave_words(LANDING, 1).expect("leave words");
    assert_eq!(words.as_ref(), b"conflict with the branch: OTHER");
}

#[test]
fn drill_9_an_earlier_conflict_keeps_first_place_then_resolves_only_against_the_branch() {
    let mut world = landings::turn_in(World::batch_turn(9, None));
    world.batch(3);
    for (task, path, content) in
        [(51, b"shared".as_slice(), b"first".as_slice()), (52, b"shared", b"second"), (53, b"safe", b"third")]
    {
        let branch = format!("temper/c{task}");
        world.produce_file(branch.as_bytes(), path, content);
        landings::ready_change(&mut world, task, branch.as_bytes());
    }
    let since = world.change(52).change.ready_since;
    let mut trains = Trains::default();
    trains.judge(&mut world);
    start_prepare(&mut world);
    world.prepare_subset(LANDING, false, &[0, 2]);
    let report = br#"{"conflicts":[{"member":2,"with":"member","files":["shared"],"cut":false}]}"#;
    let mut news = heard(landing::Preparation::Idle, report);
    news.outcomes = top::preparation::outcomes(report, 3).expect("earlier conflict");
    assert_eq!(
        landings::step_landing_heard(&mut world, LANDING, 200, news),
        landing::Decision::Leave { member: 1, why: landing::Leave::EarlierConflict }
    );
    let change = world.landing(LANDING).landing.members[1].change;
    assert!(world.change(change).asks.is_empty(), "no resolution against another member");
    landings::drive_landing(&mut world, LANDING);
    assert_eq!(world.change(52).change.resolutions, 0);
    assert_eq!(world.change(52).change.ready_since, since);
    assert!(matches!(world.change(52).change.state, change::State::Ready { .. }));
    assert!(world.landing(LANDING).landing.members[0].landed.is_some());
    world.batch(1);
    // A later change has a smaller task number; the kept ready time wins.
    landings::ready_on(&mut world, 50, b"temper/later", b"main");
    assert!(world.change(50).change.ready_since > since);
    trains.judge(&mut world);
    let next = world.landing_of(52).expect("first in the next landing");
    assert_eq!(world.landing_of(50), None);
    assert_eq!(world.landing(next).landing.members[0].change, 52);
    let mut preparing = false;
    for entry in 300..320 {
        if matches!(landings::step_landing_raw(&mut world, next, entry), landing::Decision::Prepare { .. }) {
            preparing = true;
            break;
        }
    }
    assert!(preparing);
    let main = translate::commit(world.branch(b"main"));
    let report = br#"{"conflicts":[{"member":1,"with":"branch","files":["shared"],"cut":false}]}"#;
    let mut news = heard(landing::Preparation::Idle, report);
    news.outcomes = top::preparation::outcomes(report, 1).expect("branch conflict");
    assert_eq!(
        landings::step_landing_heard(&mut world, next, 400, news),
        landing::Decision::Leave { member: 0, why: landing::Leave::Conflict }
    );
    landings::drive_landing(&mut world, next);
    assert_eq!(world.change(52).change.resolutions, 1);
    assert!(matches!(world.change(52).change.state, change::State::Resolving { base, .. } if base == main));
    assert_eq!(world.change(52).change.ready_since, since);
}
#[test]
fn a_top_head_move_opens_from_the_kept_top_without_another_job() {
    let mut world = batch(3);
    proving(&mut world);
    let kept = world.landing(LANDING).landing.members[1].clone();
    world.push_file(b"temper/c53", b"moved", b"new head");
    world.take_calls();
    let mut opened = false;
    for entry in 300..340 {
        let decision = landings::step_landing_raw(&mut world, LANDING, entry);
        assert!(!matches!(decision, landing::Decision::Prepare { .. }));
        if decision == landing::Decision::Open {
            opened = true;
            break;
        }
    }
    assert!(opened);
    let calls = world.take_calls();
    assert!(
        calls.iter().any(|op| matches!(op, api::Op::Write(api::Write::OpenPull { head, .. }) if *head == kept.branch)),
        "opens from member two"
    );
    let deletes: Vec<_> = calls
        .into_iter()
        .filter_map(|op| match op {
            api::Op::Write(api::Write::DeleteBranch { branch }) => Some(branch),
            _ => None,
        })
        .collect();
    assert_eq!(deletes, vec![world.landing(LANDING).landing.members[2].branch.clone()]);
    landings::drive_landing(&mut world, LANDING);
    assert_eq!(translate::commit(world.branch(b"main")), kept.candidate.expect("kept top"));
}
fn reviewed_members() -> World {
    let mut world = landings::turn_in(World::batch_turn(11, None));
    world.batch(3);
    for task in 51_u64..54 {
        let branch = format!("temper/c{task}");
        world.produce_file(branch.as_bytes(), format!("file{task}").as_bytes(), b"member");
        let head = translate::commit(world.branch(branch.as_bytes()));
        let mut row = changes::change_row();
        row.task = task;
        row.change.task = task;
        row.branch = branch.into_bytes().into();
        row.pull = Some(world.open_pull(&row.branch, b"main"));
        row.change.state = change::State::Ready { head, ready_since: world.wall() };
        row.change.last_head = Some(head);
        row.change.ready_since = Some(world.wall());
        row.change.gates = Box::new([change::Gate {
            number: 9,
            kind: change::GateKind::Agent,
            blocking: true,
            freshness: change::Freshness::Exact,
            eager: true,
        }]);
        row.verdicts = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
        world.event(top::Event::Change { row });
    }
    Trains::default().judge(&mut world);
    world
}
#[test]
fn every_exact_judgement_uses_its_members_prefix_branch_and_survives_restart() {
    let mut world = reviewed_members();
    let mut asked = Vec::new();
    for entry in 100..160 {
        if let landing::Decision::Judge { member } = landings::step_landing(&mut world, LANDING, entry) {
            let saved = world.landing(LANDING).landing.members[usize::from(member)].clone();
            let prefix = saved.candidate.expect("prefix");
            assert_eq!(
                changes::change_step_task(
                    &mut world,
                    saved.change,
                    entry + 1000,
                    change::Status::Passed,
                    Box::new([]),
                    false,
                    false
                ),
                change::Decision::Delegate(change::Delegate::Gate { number: 9, head: prefix })
            );
            let change::State::Judging { target, .. } = &world.change(saved.change).change.state else {
                panic!("judging member")
            };
            assert_eq!(target.branch, saved.branch);
            assert_eq!(target.prefix, prefix);
            world.event(top::Event::Delegated {
                task: saved.change,
                child: 71 + u64::from(member),
                kind: change::Delegate::Gate { number: 9, head: prefix },
                close_at: None,
            });
            asked.push(member);
        }
        if asked.len() == 3 {
            break;
        }
    }
    assert_eq!(asked, [0, 1, 2]);
    world.restart();
    for entry in 200..220 {
        assert!(!matches!(
            landings::step_landing(&mut world, LANDING, entry),
            landing::Decision::Merge { .. } | landing::Decision::Finish
        ));
    }
    for member in 0..3 {
        let task = 51 + member;
        world.event(top::Event::DelegateResult {
            ended_at: None,
            task,
            child: 71 + member,
            status: change::Status::Passed,
            failed: false,
            lost: false,
            cancelled: false,
            no_change: false,
            flake: false,
            no_test: false,
            words: b"prefix reviewed".as_slice().into(),
        });
        changes::change_step_task(&mut world, task, 2000 + member, change::Status::Passed, Box::new([]), false, false);
    }
    landings::drive_landing(&mut world, LANDING);
    assert!(world.landing(LANDING).landing.members.iter().all(|m| m.landed.is_some()));
}
pub(crate) fn workflow(red: bool) -> raw::Workflow {
    raw::Workflow {
        requirements: Box::new([]),
        file: b"gate.yml".as_slice().into(),
        jobs: Box::new([b"test".as_slice().into()]),
        fails: Box::new([]),
        flaky: Box::new([]),
        report: None,
        select: None,
        latency_min: skein_lib::Duration::from_secs(2),
        latency_max: skein_lib::Duration::from_secs(2),
        silent: 0,
        passes: 1000,
        cue: red.then(|| raw::Cue::File { path: b"file".as_slice().into(), green: b"fixed".as_slice().into() }),
    }
}
pub(crate) fn red_batch(breaking: u64) -> World {
    red_batch_workflow(breaking, workflow(true))
}
fn red_batch_workflow(breaking: u64, workflow: raw::Workflow) -> World {
    let mut world = landings::turn_in(World::batch_turn(31, Some(workflow)));
    world.batch(3);
    world.push_file(b"main", b"file", b"fixed");
    for task in 51..=53 {
        let branch = format!("temper/c{task}");
        world.external(
            raw::Op::Git(raw::Git::Create { branch: branch.as_bytes().into(), commit: world.branch(b"main") }),
            2,
        );
        if task == breaking {
            world.push_file(branch.as_bytes(), b"file", b"broken");
        } else {
            world.push_file(branch.as_bytes(), format!("safe{task}").as_bytes(), b"safe");
        }
        landings::ready_change(&mut world, task, branch.as_bytes());
    }
    Trains::default().judge(&mut world);
    world
}

#[test]
fn the_changes_document_shows_a_running_probe_and_its_prefix() {
    let mut world = red_batch(52);
    for entry in 1000..1100 {
        if !matches!(landings::step_landing(&mut world, LANDING, entry), landing::Decision::Dispatch { member: 0, .. })
        {
            continue;
        }
        let prefix = world.landing(LANDING).landing.members[0].candidate.unwrap();
        let Some(top::Document::Changes(view)) =
            world.document(landings::PROJECT, top::changes_subject(landings::PROJECT))
        else {
            panic!("changes document");
        };
        let flight = view.queues[0].in_flight.as_ref().expect("train's landing");
        assert_eq!((flight.task, flight.step, flight.probe), (LANDING, top::LandingStep::Probing, Some(prefix)));
        return;
    }
    panic!("middle red member never led to a probe");
}

#[test]
fn a_red_middle_unit_is_blamed_the_green_prefix_lands_and_the_suffix_stacks_again() {
    let mut world = red_batch(52);
    landings::drive_landing(&mut world, LANDING);
    let row = world.landing(LANDING).clone();
    let first = row.landing.members[0].landed.expect("green landed");
    let Some(landing::Leave::Blamed { gate, red, green, .. }) = row.landing.members[1].left else { panic!("blame") };
    assert_eq!((gate, green), (0, first));
    assert_eq!(world.change(52).change.repairs, 1);
    assert!(matches!(world.change(52).change.state, change::State::Repairing {
        why: change::Repair::LandingAt { candidate, .. }, ..
    } if candidate == red));
    assert_eq!(row.landing.preparation, 2);
    assert!(row.landing.members[2].landed.is_some());
    let calls = world.take_calls();
    let dispatches: Vec<_> = calls
        .iter()
        .filter_map(|op| {
            if let api::Op::Write(api::Write::Dispatch { branch, inputs, .. }) = op {
                Some((branch, inputs))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(dispatches.len(), 4);
    for (index, (_, inputs)) in dispatches.iter().enumerate() {
        let probes: Vec<_> = inputs.iter().filter(|input| input.name.as_ref() == b"temper_probe").collect();
        if index == 1 || index == 2 {
            assert_eq!(probes.len(), 1, "one probe input at boundary {index}");
            assert_eq!(probes[0].value.as_ref(), b"yes");
        } else {
            assert!(probes.is_empty(), "round tops carry no probe input");
        }
    }
    for (index, commit) in [(1, first), (2, red)] {
        assert!(
            dispatches[index]
                .1
                .iter()
                .any(|input| input.name.as_ref() == b"temper_commit" && input.value == top::commit_text(&commit))
        );
    }
    assert_eq!(dispatches[1].0, &row.landing.members[0].branch);
    assert_eq!(dispatches[2].0, &row.landing.members[1].branch);
    let opens: Vec<_> = calls
        .iter()
        .filter_map(|op| {
            if let api::Op::Write(api::Write::OpenPull { head, body, .. }) = op { Some((head, body)) } else { None }
        })
        .collect();
    assert_eq!(opens.len(), 3);
    assert_eq!(opens[1].0, &row.landing.members[0].branch);
    assert!(String::from_utf8_lossy(opens[1].1).contains(&format!(
        "Search: red at {}, change 52 blamed; green at {}.",
        String::from_utf8_lossy(&top::commit_text(&red)),
        String::from_utf8_lossy(&top::commit_text(&green))
    )));
    assert_eq!(calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::Close { .. }))).count(), 1);
    assert_eq!(calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::DeleteBranch { .. }))).count(), 2);
    let merges: Vec<_> = calls
        .iter()
        .filter_map(|op| {
            if let api::Op::Write(api::Write::Merge { number, head, how: api::MergeHow::FastForwardOnly }) = op {
                Some((*number, *head))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(merges.len(), 2);
    assert_eq!(merges[0].1, first);
    let raw::Answer::Pull(pull) = world.inspect(&raw::Read::Pull { number: merges[0].0 }) else { panic!("green pull") };
    assert_eq!(pull.head, row.landing.members[0].branch);
    assert_eq!(pull.merged.map(translate::commit), Some(first));
}

#[test]
fn a_blamed_repair_keeps_the_green_members_and_the_red_receipts_brief() {
    for breaking in [51, 52] {
        let mut world = red_batch(breaking);
        landings::drive_landing(&mut world, LANDING);
        let row = world.landing(LANDING);
        let member = &row.landing.members[usize::try_from(breaking - 51).unwrap()];
        let Some(landing::Leave::Blamed { gate, red, green, run }) = member.left else { panic!("blamed member") };
        let below = change::Below {
            by_test: false,
            top: false,
            green,
            changes: if breaking == 51 {
                [None; 4]
            } else {
                [Some(change::Landed { change: 51, pull: row.landing.members[0].pull }), None, None, None]
            },
        };
        assert_eq!(
            world.change(breaking).change.state,
            change::State::Repairing {
                requested: true,
                why: change::Repair::LandingAt {
                    gate,
                    candidate: red,
                    settled: Some(landings::unreported_settlement()),
                    below: Some(below)
                },
            }
        );
        // A restored change and receipt still brief the red, not its own branch head or the top.
        world.restart();
        let head = world.change(breaking).change.last_head.unwrap();
        assert_ne!(head, red);
        let brief = String::from_utf8(world.ci_brief(breaking, head).into_vec()).unwrap();
        for words in [
            format!("Candidate: {}", String::from_utf8_lossy(&top::commit_text(&red))),
            format!("Run: http://forge/org/repo/actions/runs/{run}"),
            "Base: ".to_owned(),
            "Failed job: test".to_owned(),
            "Failed step: ".to_owned(),
            "End of its log:".to_owned(),
        ] {
            assert!(brief.contains(&words), "missing {words}: {brief}");
        }
    }
}

#[test]
fn a_blamed_repair_keeps_its_settled_files_across_restart() {
    const BLAMED: u64 = 52;
    const SETTLED: &[u8] = br#"{"combined":[{"member":1,"by":"merge"},{"member":2,"by":"merge","settled":{"with":"member","count":3,"files":["a","b","c"],"cut":false}},{"member":3,"by":"merge"}]}"#;
    const SENTENCE: &[u8] =
        b" The stack settled this change's conflict at that prefix with the repository's hooks: 3 files: a, b, c.";
    let mut world = red_batch(BLAMED);
    start_prepare(&mut world);
    world.prepare_landing(LANDING, false);
    landings::step_landing_report(&mut world, LANDING, 200, SETTLED);
    landings::drive_landing(&mut world, LANDING);
    let row = world.landing(LANDING);
    let Some(landing::Leave::Blamed { gate, red, green, .. }) = row.landing.members[1].left else {
        panic!("the settled member is blamed at its prefix")
    };
    let why = change::Repair::LandingAt {
        gate,
        candidate: red,
        below: Some(change::Below {
            green,
            by_test: false,
            top: false,
            changes: [Some(change::Landed { change: 51, pull: row.landing.members[0].pull }), None, None, None],
        }),
        settled: Some(change::Settlement {
            earlier: true,
            count: 3,
            files: [b"a", b"b", b"c"].map(|path| Box::from(path.as_slice())).into(),
            cut: false,
        }),
    };
    let state = change::State::Repairing { requested: true, why: why.clone() };
    assert_eq!(world.change(BLAMED).change.state, state);
    let words = world.repair_words(BLAMED, &why);
    world.restart();
    let change::State::Repairing { why, .. } = &world.change(BLAMED).change.state else { panic!("restored repair") };
    let restored = world.repair_words(BLAMED, why);
    assert_eq!(world.change(BLAMED).change.state, state);
    assert_eq!(restored, words);
    assert!(skein_lib::bytes::find(&restored, SENTENCE).is_some());
}

#[test]
fn a_red_first_unit_has_no_turn_and_the_other_two_land_in_round_two() {
    let mut world = red_batch(51);
    landings::drive_landing(&mut world, LANDING);
    let row = world.landing(LANDING);
    assert!(matches!(row.landing.members[0].left, Some(landing::Leave::Blamed { .. })));
    assert_eq!(row.landing.preparation, 2);
    assert!(row.landing.members[1..].iter().all(|m| m.landed.is_some()));
    let calls = world.take_calls();
    assert_eq!(calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::Merge { .. }))).count(), 1);
    assert_eq!(calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::OpenPull { .. }))).count(), 2);
    assert_eq!(calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::Dispatch { .. }))).count(), 3);
    assert_eq!(calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::Close { .. }))).count(), 1);
    assert_eq!(calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::DeleteBranch { .. }))).count(), 3);
}
#[test]
fn an_outside_base_move_rebuilds_every_member_after_restart() {
    let mut world = batch(3);
    proving(&mut world);
    let before: Vec<_> = world
        .landing(LANDING)
        .landing
        .members
        .iter()
        .map(|m| (m.branch.clone(), m.candidate.expect("prefix")))
        .collect();
    world.push_file(b"main", b"outside", b"outside push");
    world.restart();
    world.take_calls();
    landings::drive_landing(&mut world, LANDING);
    assert_eq!(world.landing(LANDING).landing.stale_proofs, 1);
    for (member, (branch, old)) in world.landing(LANDING).landing.members.iter().zip(&before) {
        assert_ne!(member.candidate, Some(*old));
        assert!(member.landed.is_some());
        assert_eq!(&member.branch, branch);
    }
    let deletes: Vec<_> = world
        .take_calls()
        .into_iter()
        .filter_map(|op| match op {
            api::Op::Write(api::Write::DeleteBranch { branch }) => Some(branch),
            _ => None,
        })
        .collect();
    assert_eq!(deletes, before.iter().map(|(branch, _)| branch.clone()).collect::<Vec<_>>());
    landings::close_landing(&mut world, LANDING);
    for (branch, _) in before {
        assert!(!world.has_branch(&branch));
    }
}
#[test]
fn batches_restart_preparing_proving_turn_recording_and_ended_without_repeating_writes() {
    for checkpoint in ["preparing", "proving", "turn", "recording", "ended"] {
        let mut world = batch(3);
        start_prepare(&mut world);
        let squash = checkpoint == "recording";
        world.prepare_landing(LANDING, squash);
        if checkpoint == "ended" {
            landings::drive_landing(&mut world, LANDING);
        } else if checkpoint != "preparing" {
            let mut reached = false;
            for entry in 500..560 {
                let decision = landings::step_landing_raw(&mut world, LANDING, entry);
                reached = match checkpoint {
                    "proving" => matches!(decision, landing::Decision::Dispatch { .. }),
                    "turn" => matches!(decision, landing::Decision::Merge { .. }),
                    "recording" => matches!(decision, landing::Decision::Record { member: 0, .. }),
                    _ => unreachable!(),
                };
                if reached {
                    break;
                }
            }
            assert!(reached, "checkpoint {checkpoint}");
            if checkpoint == "recording" {
                let Some(top::Document::Landing(view)) = world.document(landings::PROJECT, LANDING) else {
                    panic!("recording view");
                };
                assert_eq!(view.step, top::LandingStep::Recording);
            }
        }
        world.restart();
        landings::drive_landing(&mut world, LANDING);
        let row = world.landing(LANDING).clone();
        assert!(row.landing.members.iter().all(|m| m.landed.is_some()), "{checkpoint}");
        let calls = world.take_calls();
        assert_eq!(
            calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::OpenPull { .. }))).count(),
            1,
            "{checkpoint}"
        );
        assert_eq!(
            calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::Dispatch { .. }))).count(),
            1,
            "{checkpoint}"
        );
        assert_eq!(
            calls
                .iter()
                .filter(|op| matches!(
                    op,
                    api::Op::Write(api::Write::Merge { how: api::MergeHow::FastForwardOnly, .. })
                ))
                .count(),
            1,
            "{checkpoint}"
        );
        assert_eq!(
            calls
                .iter()
                .filter(|op| matches!(
                    op,
                    api::Op::Write(api::Write::Merge { how: api::MergeHow::Recorded { .. }, .. })
                ))
                .count(),
            if squash { 3 } else { 0 },
            "{checkpoint}"
        );
        landings::close_landing(&mut world, LANDING);
        for member in &row.landing.members {
            assert!(!world.has_branch(&member.branch), "{checkpoint}");
        }
    }
}
#[test]
fn a_path_in_the_lower_member_governs_the_turn_for_every_members_evidence() {
    use top::settings;
    let mut world = landings::turn_in(World::batch_turn(11, None));
    world.batch(3);
    for task in 51_u64..54 {
        let branch = format!("temper/c{task}");
        let path = if task == 51 { "protocol".to_owned() } else { format!("other{task}") };
        world.produce_file(branch.as_bytes(), path.as_bytes(), &task.to_be_bytes());
        let head = translate::commit(world.branch(branch.as_bytes()));
        let mut row = changes::change_row();
        row.task = task;
        row.change.task = task;
        row.branch = branch.into_bytes().into();
        row.pull = Some(world.open_pull(&row.branch, b"main"));
        row.change.state = change::State::Ready { head, ready_since: world.wall() };
        row.change.last_head = Some(head);
        row.change.ready_since = Some(world.wall());
        if task == 53 {
            row.change.gates = Box::new([change::Gate {
                number: 9,
                kind: change::GateKind::Agent,
                blocking: true,
                freshness: change::Freshness::Clean,
                eager: true,
            }]);
            row.verdicts =
                Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
        }
        world.event(top::Event::Change { row });
    }
    Trains::default().judge(&mut world);
    world.keep_settings(
        1,
        &[
            settings::Asked {
                kind: 8,
                scope: 5,
                number: 1,
                edit: settings::Edit::Set(settings::SizedValue {
                    size: 128,
                    value: settings::Value::Classes(temper_protocol_reaches::Classes {
                        items: Box::new([]),
                        sets: Box::new([temper_protocol_reaches::PathSet {
                            number: 1,
                            name: b"protocol".as_slice().into(),
                            patterns: Box::new([b"protocol".as_slice().into()]),
                        }]),
                    }),
                }),
            },
            settings::Asked {
                kind: 2,
                scope: 5,
                number: 1,
                edit: settings::Edit::Set(settings::SizedValue {
                    size: 128,
                    value: settings::Value::Rule(settings::LandingRule {
                        sets: Box::new([1]),
                        pattern: top::GatePattern {
                            segments: Box::new([b"branch".as_slice().into()]),
                            last: top::GateLast::Exact(b"main".as_slice().into()),
                        },
                        enforce: true,
                        ci: true,
                        up_to_date: true,
                        gates: Box::new([settings::RuleGate {
                            number: 9,
                            blocking: true,
                            freshness: top::JudgeFreshness::Clean,
                        }]),
                        approvals: Box::new([]),
                    }),
                }),
            },
        ],
    );
    let before = world.branch(b"main");
    let mut report: &[u8] = b"";
    for entry in 100..160 {
        let heard = landings::prepare_heard(&world, LANDING, core::mem::take(&mut report));
        let step = landings::read_landing_step(&mut world, LANDING, entry, heard);
        if matches!(step.decision, landing::Decision::Prepare { .. }) {
            world.prepare_landing(LANDING, false);
            report = br#"{"combined":[{"member":1,"by":"merge"},{"member":2,"by":"merge"},{"member":3,"by":"merge"}]}"#;
        }
        if matches!(step.decision, landing::Decision::Merge { .. }) {
            let evidence = step.evidence.expect("admission evidence");
            assert_eq!(evidence.len(), 3);
            assert_eq!(evidence.iter().map(|facts| facts.change).collect::<Vec<_>>(), [51, 52, 53]);
            assert_ne!(world.judge_landing_evidence(LANDING, &evidence[0].facts), Some(top::JudgeVerdict::Met));
            assert_eq!(world.judge_landing_evidence(LANDING, &evidence[2].facts), Some(top::JudgeVerdict::Met));
            assert_eq!(world.branch(b"main"), before);
            return;
        }
        if let Some(entry) = step.entry {
            world.event(top::Event::Committed { entry });
            world.run_for(1);
        }
    }
    panic!("merge evidence not offered");
}

#[test]
fn a_prefix_with_a_long_member_history_is_validated_past_the_first_page() {
    let mut world = landings::turn_in(World::batch_turn(11, Some(workflow(false))));
    world.produce_file(b"temper/c51", b"history", b"first");
    for byte in 0..10 {
        world.push_file(b"temper/c51", b"history", &[byte]);
    }
    landings::ready_change(&mut world, 51, b"temper/c51");
    Trains::default().judge(&mut world);
    start_prepare(&mut world);
    let prefix = translate::commit(world.prepare_landing(LANDING, false));
    assert_eq!(landings::step_landing_raw(&mut world, LANDING, 200), landing::Decision::Open);
    assert_eq!(world.landing(LANDING).landing.members[0].candidate, Some(prefix));
    assert!(
        world
            .take_calls()
            .iter()
            .any(|op| matches!(op, api::Op::Read(api::Read::Commits { after, page: 2, .. }) if *after == prefix))
    );
}

#[test]
fn searching_restarts_after_probes_leaves_cut_open_and_merge_without_repeating_writes() {
    for checkpoint in ["probing", "leaves", "cut", "open", "merge"] {
        let mut world = red_batch(52);
        let mut reached = false;
        for entry in 1000..1100 {
            let decision = landings::step_landing(&mut world, LANDING, entry);
            let row = world.landing(LANDING);
            reached = match checkpoint {
                "probing" => matches!(decision, landing::Decision::Dispatch { member: 0, .. }),
                "leaves" => matches!(decision, landing::Decision::Leave { member: 1, .. }),
                "cut" => {
                    row.landing.round.search.is_some()
                        && row.landing.round.ending.is_none()
                        && row.landing.members[1].candidate.is_none()
                }
                "open" => decision == landing::Decision::Open && row.landing.round.search.is_some(),
                "merge" => matches!(decision, landing::Decision::Merge { member: 0, .. }),
                _ => unreachable!(),
            };
            if reached {
                break;
            }
        }
        assert!(reached, "{checkpoint}");
        world.restart();
        landings::drive_landing(&mut world, LANDING);
        let row = world.landing(LANDING);
        assert!(row.landing.members[0].landed.is_some() && row.landing.members[2].landed.is_some(), "{checkpoint}");
        let calls = world.take_calls();
        for (name, expected, count) in [
            (
                "dispatch",
                4,
                calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::Dispatch { .. }))).count(),
            ),
            ("open", 3, calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::OpenPull { .. }))).count()),
            ("close", 1, calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::Close { .. }))).count()),
            (
                "delete",
                2,
                calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::DeleteBranch { .. }))).count(),
            ),
            ("merge", 2, calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::Merge { .. }))).count()),
        ] {
            assert_eq!(count, expected, "{checkpoint}: {name}");
        }
    }
}

#[test]
fn each_probe_tells_every_prefixed_member_once_and_blame_tells_its_red_and_green() {
    let mut world = red_batch(52);
    let mut lines = Vec::new();
    let mut prefixes = None;
    for entry in 1000..1100 {
        let result = landings::read_landing_step(&mut world, LANDING, entry, heard(landing::Preparation::Idle, b""));
        lines.extend(result.news);
        if let Some(entry) = result.entry {
            world.event(top::Event::Committed { entry });
            world.run_for(1);
        }
        if matches!(result.decision, landing::Decision::Prepare { .. }) {
            world.prepare_landing(LANDING, false);
        }
        if prefixes.is_none() && world.landing(LANDING).landing.phase == landing::Phase::Proving {
            prefixes =
                Some(world.landing(LANDING).landing.members.iter().map(|m| m.candidate.unwrap()).collect::<Vec<_>>());
        }
        if matches!(result.decision, landing::Decision::Leave { member: 1, .. }) {
            break;
        }
    }
    let prefixes = prefixes.unwrap();
    let text = |commit| String::from_utf8(top::commit_text(&commit).into_vec()).unwrap();
    let base = world.landing(LANDING).landing.members[0].base.unwrap();
    for change in 51..=53 {
        for probe in &prefixes[..2] {
            let line = format!(
                "landing {LANDING}: change {change} probing at {}, red at {}, on {}",
                text(*probe),
                text(prefixes[2]),
                text(base)
            );
            assert_eq!(
                lines.iter().filter(|(task, words)| *task == change && words.as_ref() == line.as_bytes()).count(),
                1,
                "{line}"
            );
        }
    }
    let words = String::from_utf8(world.landing_member_leave_words(LANDING, 1).unwrap().into_vec()).unwrap();
    assert!(words.starts_with("gate gate failed in "));
    assert!(words.ends_with(&format!(" at {}, above {}", text(prefixes[1]), text(prefixes[0]))));
    assert!(
        lines
            .iter()
            .any(|(task, line)| *task == 52 && String::from_utf8_lossy(line).ends_with(&format!("left: {words}")))
    );
}

#[test]
fn a_probe_ending_after_its_round_only_makes_a_receipt_and_a_later_probe_uses_it() {
    let mut workflow = workflow(true);
    workflow.latency_min = skein_lib::Duration::from_secs(300);
    workflow.latency_max = workflow.latency_min;
    let mut world = red_batch_workflow(52, workflow);
    let mut dispatched = false;
    for entry in 1000..1600 {
        if matches!(landings::step_landing(&mut world, LANDING, entry), landing::Decision::Dispatch { member: 0, .. }) {
            dispatched = true;
            break;
        }
    }
    assert!(dispatched);
    let prefix = world.landing(LANDING).landing.members[0].candidate.unwrap();
    assert!(!world.has_receipt_at(prefix));
    world.push_file(b"temper/c53", b"moved", b"new head");
    let mut ended = false;
    for entry in 2000..2040 {
        landings::step_landing(&mut world, LANDING, entry);
        if world.landing(LANDING).landing.preparation == 2 {
            ended = true;
            break;
        }
    }
    assert!(ended);
    assert!(!world.has_receipt_at(prefix), "probe still running after its round");
    assert!(world.landing(LANDING).landing.round.search.is_none());
    world.restart();
    // Drive the current round while the old probe runs to its receipt.
    for entry in 2100..2500 {
        let decision = landings::step_landing(&mut world, LANDING, entry);
        if world.has_receipt_at(prefix) {
            break;
        }
        landings::wait_for_run_poll(&mut world, decision);
    }
    if !world.has_receipt_at(prefix) {
        let calls: Vec<_> = world
            .take_calls()
            .into_iter()
            .filter(|op| matches!(op, api::Op::Read(api::Read::Runs { .. } | api::Read::Run { .. })))
            .collect();
        panic!("late receipt missing: {:?}; reads: {calls:?}", world.landing(LANDING));
    }
    assert!(world.landing(LANDING).landing.round.search.is_none(), "old verdict moves no new bound");
    landings::drive_landing(&mut world, LANDING);
    let row = world.landing(LANDING);
    assert_eq!(row.landing.members[0].landed, Some(prefix));
    assert!(matches!(row.landing.members[1].left, Some(landing::Leave::Blamed { .. })));
    assert!(matches!(row.landing.members[2].left, Some(landing::Leave::HeadMoved { .. })));
    assert_eq!(
        world.take_calls().iter().filter(|op| matches!(op, api::Op::Write(api::Write::Dispatch { .. }))).count(),
        3
    );
}

#[test]
fn a_prepare_finishing_after_a_partial_read_takes_the_reported_suffix_once() {
    let mut world = batch(3);
    start_prepare(&mut world);
    let prefix = world.prepare_subset(LANDING, false, &[0]);
    assert_eq!(
        landings::step_landing_heard(&mut world, LANDING, 200, heard(landing::Preparation::Running, b"")),
        landing::Decision::Wait { until: None, on: landing::Awaited::Prepare }
    );
    assert_eq!(world.landing(LANDING).landing.members[0].candidate, None, "a live job can still report the prefix");
    world.prepare_subset_from(LANDING, false, &[1, 2], prefix);
    world.script_ancestry(Some(Err(api::Error::TooLarge(api::Excess::unnamed()))));
    let report = br#"{"combined":[{"member":1,"by":"merge"},{"member":2,"by":"merge"},{"member":3,"by":"merge"}]}"#;
    let mut news = heard(landing::Preparation::Idle, report);
    news.outcomes = top::preparation::outcomes(report, 3).expect("success");
    assert_eq!(landings::step_landing_heard(&mut world, LANDING, 201, news), landing::Decision::Open);
    let landing = &world.landing(LANDING).landing;
    assert_eq!(landing.preparation, 1);
    assert!(landing.members.iter().all(|member| member.candidate.is_some()));
    assert_eq!(landing.members[0].candidate, Some(translate::commit(prefix)));
    assert_eq!(landing.members[0].settled, None, "the job reported a clean combination");
}
