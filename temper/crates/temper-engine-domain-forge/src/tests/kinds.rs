//! The forge's held kinds.
use super::fixtures::{CHANGE, opening_row};
use super::*;
use crate::settings::{
    Asked, Bounds, DefaultState, Edit, Held, Judged, LandingRule, Refusal, SettingKey, SettingRow, SettingSlot,
    SizedValue, Stock, TemplateGoal, Value,
};
use core::slice::from_ref;
use jig_domain_contract as contract;
use jig_domain_core_vocabulary::settings::application::{Restored, RestoredEdit};
use skein_lib::List;
use temper_client_protocol_wire::v1::Record;

const GOAL: TemplateGoal = TemplateGoal { design: true, close_out: false };

const BOUNDS: Bounds = Bounds {
    role_budget: 10_000,
    landing_members: 4,
    rerun_processes: 4,
    repositories: 2,
    landing_gates: 2,
    tiers: 2,
    ignored_paths: 4,
    landing_rules: 4,
    gates: 2,
    roles: 2,
    segments: 8,
    segment_bytes: 32,
    follows: 2,
    dependencies: 4,
    follow_paths: 2,
    name_bytes: 32,
};

fn rule(ci: bool) -> SizedValue {
    SizedValue {
        value: Value::Rule(LandingRule {
            sets: Box::new([]),
            pattern: GatePattern {
                segments: Box::new([Box::from(b"forge".as_slice())]),
                last: GateLast::Open(Box::new([])),
            },
            enforce: true,
            ci,
            up_to_date: true,
            pull_request: true,
            gates: Box::new([]),
            approvals: Box::new([]),
        }),
        size: 32,
    }
}

fn charter(number: u32) -> SizedValue {
    SizedValue { value: Value::Charter(number), size: 4 }
}

fn stock() -> Box<[Stock]> {
    Box::new([
        Stock { kind: 1, scope: 0, number: 1, value: rule(true) },
        Stock { kind: 3, scope: 0, number: 1, value: charter(2) },
        Stock { kind: 3, scope: 0, number: 2, value: charter(4) },
    ])
}

pub(super) fn stocked() -> Domain {
    let mut d = domain();
    d.give_settings_defaults(stock());
    d
}

fn item(kind: u32, scope: u32, number: u32, edit: Edit) -> Asked {
    Asked { kind, scope, number, edit }
}

fn key(item: &Asked, slot: SettingSlot) -> SettingKey {
    SettingKey { kind: item.kind, scope: item.scope, number: item.number, slot }
}

fn save(item: &Asked, slot: SettingSlot) -> Request {
    Request::Save {
        record: Stored::Setting(SettingRow { key: key(item, slot), edit: item.edit.clone() }),
        release: None,
        read_afresh: None,
    }
}

fn restore(d: &mut Domain, item: &Asked, slot: SettingSlot) {
    assert!(
        outputs(
            d,
            Event::Restore { record: Stored::Setting(SettingRow { key: key(item, slot), edit: item.edit.clone() }) }
        )
        .is_empty()
    );
}

fn landing_file(by: &str, wait: temper_engine_domain_forge_change::Wait) -> Box<[u8]> {
    let wait = if wait == temper_engine_domain_forge_change::Wait::Landed { "landed" } else { "cleared" };
    std::format!("[landing]\nby = '{by}'\nwait = '{wait}'\n").into_bytes().into_boxed_slice()
}

#[test]
fn committed_landing_settings_reach_new_changes_but_keep_registered_choices() {
    use temper_engine_domain_forge_change::{Wait, Way};
    const PROJECT: u32 = 5;
    const NEXT: u64 = CHANGE + 1;
    for (initial, changed) in [(Wait::Cleared, Wait::Landed), (Wait::Landed, Wait::Cleared)] {
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let initial_file = landing_file("queue", initial);
        outputs(&mut d, Event::Restore { record: ci_start::project_file::home_file(&initial_file) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);
        fixtures::connect(&mut d);
        assert_eq!(d.after_landing(PROJECT).unwrap().wait, initial);
        let saved = register_with_choices(&mut d, CHANGE, Way::Queue, initial);
        let file = landing_file("turn", changed);
        check_temper_dir::take_landing_file(&mut d, [20; 32], &file);
        assert_eq!(d.after_landing(PROJECT).unwrap().wait, changed, "the running forge takes the new wait");
        check_choices(&d, CHANGE, Way::Queue, initial);
        let next = register_with_choices(&mut d, NEXT, Way::Turn, changed);
        let mut restarted = domain();
        outputs(&mut restarted, Event::Restore { record: Stored::Repository(adopted()) });
        for record in saved.into_iter().chain(next) {
            outputs(&mut restarted, Event::Restore { record });
        }
        outputs(&mut restarted, Event::Restore { record: ci_start::project_file::home_file(&file) });
        outputs(&mut restarted, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        assert_eq!(restarted.after_landing(PROJECT).unwrap().wait, changed);
        check_choices(&restarted, CHANGE, Way::Queue, initial);
        check_choices(&restarted, NEXT, Way::Turn, changed);
    }
}

fn register_with_choices(
    d: &mut Domain,
    task: u64,
    way: temper_engine_domain_forge_change::Way,
    wait: temper_engine_domain_forge_change::Wait,
) -> [Stored; 2] {
    let mut row = opening_row();
    row.task = task;
    row.change.task = task;
    row.branch = std::format!("temper/{task}").into_bytes().into();
    row.pending = None;
    row.effect = temper_engine_domain_forge_change::EffectResult::None;
    let out = outputs(d, Event::Change { row });
    check_choices(d, task, way, wait);
    let mut cold = None;
    let mut hot = None;
    for request in out {
        if let Request::Save { record, .. } = request {
            if let Stored::ChangeCold(_) = &record {
                cold = Some(record);
            } else if let Stored::ChangeHot(_) = &record {
                hot = Some(record);
            }
        }
    }
    [cold.expect("registration saved the cold part"), hot.expect("registration saved the hot part")]
}

fn check_choices(
    d: &Domain,
    task: u64,
    way: temper_engine_domain_forge_change::Way,
    wait: temper_engine_domain_forge_change::Wait,
) {
    let row = d.change(task).expect("registered change");
    assert_eq!(row.change.way, way);
    assert_eq!(d.change_verification_settings(row).1, wait);
}

#[test]
fn copy_idle_time_and_landing_follow_the_home_file() {
    use temper_engine_domain_forge_change::Wait;
    let mut d = domain();
    let project = 5;
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::connect(&mut d);
    assert_eq!(d.copy_idle_ask_seconds(project), 259_200);
    check_temper_dir::take_landing_file(
        &mut d,
        [20; 32],
        b"[landing]\ncopy_idle_ask_seconds = 3600\nwait = 'landed'\n",
    );
    assert_eq!(d.copy_idle_ask_seconds(project), 3_600);
    assert_eq!(d.copy_idle_ask_seconds(project + 1), 259_200);
    assert_eq!(d.after_landing(project).unwrap().wait, Wait::Landed);
}

/// Whether a home-file change tells jig exactly these idle bounds: (task, branch, span in seconds).
fn told_idle_bounds(requests: &[Request], expected: &[(u64, &[u8], u64)]) -> bool {
    use contract::resources::Up;
    let mut count = 0_usize;
    let mut found = 0_usize;
    for request in requests {
        if let Request::Up(contract::Up::Resources(Up::IdleBound { task, resource, bound: Some(bound) })) = request {
            count = count.checked_add(1).expect("few requests");
            let leaf = resource.path.last().expect("a branch leaf");
            let seconds = bound.span.as_nanos() / 1_000_000_000;
            if expected.contains(&(*task, leaf.as_ref(), seconds)) {
                found = found.checked_add(1).expect("few requests");
            }
        }
    }
    count == expected.len() && found == expected.len()
}

/// A case: what it shows, the landing file taken, and the idle bounds jig is told.
type Step<'a> = (&'a str, &'a [u8], &'a [(u64, &'a [u8], u64)]);

#[test]
fn a_shorter_home_file_idle_span_reaches_both_refs_of_each_copy_of_its_project_alone() {
    const COPY: u64 = 8;
    const OTHER_COPY: u64 = 9;
    const GOAL: u64 = 10;
    const SPAN: &[u8] = b"[landing]\ncopy_idle_ask_seconds = 3600\nwait = 'landed'\n";
    const LATER: &[u8] = b"[landing]\ncopy_idle_ask_seconds = 3600\nwait = 'cleared'\n";
    const DEFAULT: &[u8] = b"[landing]\nwait = 'landed'\n";
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::connect(&mut d);
    let resource = |leaf: &[u8]| contract::resources::Name {
        connector: 1,
        path: Box::new([REPO.forge.to_be_bytes().into(), REPO.repository.to_be_bytes().into(), leaf.into()]),
    };
    for (task, leaf) in [
        (COPY, &b"temper/7/p8"[..]),
        (COPY, b"temper/7/o8"),
        (OTHER_COPY, b"temper/9/p9"),
        (OTHER_COPY, b"temper/9/o9"),
        (GOAL, b"temper/10/g10"),
    ] {
        d.resource_taken(resource(leaf), fixtures::holder_context(task));
    }
    // Each ref of each copy is told the span; the goal's branch never is.
    let both = |span: u64| {
        [
            (COPY, b"temper/7/p8".as_slice(), span),
            (COPY, b"temper/7/o8".as_slice(), span),
            (OTHER_COPY, b"temper/9/p9".as_slice(), span),
            (OTHER_COPY, b"temper/9/o9".as_slice(), span),
        ]
    };
    let shortened = both(3_600);
    let default = both(259_200);
    // (what the case shows, the landing file taken, the bounds jig is told).
    let steps: [Step<'_>; 3] = [
        ("a shorter span reaches both refs of every copy and no goal branch", SPAN, &shortened),
        ("a file that leaves the span as it is tells jig nothing", LATER, &[]),
        ("dropping the span returns the three days", DEFAULT, &default),
    ];
    for (round, (case, file, expected)) in steps.into_iter().enumerate() {
        let commit = [20 + u8::try_from(round).expect("three rounds"); 32];
        let requests = check_temper_dir::take_landing_file(&mut d, commit, file);
        assert!(told_idle_bounds(&requests, expected), "{case}");
    }
}

#[test]
fn a_change_of_rules_is_judged_kept_and_held() {
    let mut d = stocked();
    let asked = item(1, 0, 2, Edit::Set(rule(false)));
    assert_eq!(d.judge_settings(&BOUNDS, from_ref(&asked)).as_ref(), &[Judged::Accept { size: 32, charter: None }]);
    let mut out = Queue::uncapped();
    d.keep_settings(&env(), 2, None, from_ref(&asked), &mut out);
    assert_eq!(out.pop(), Some(save(&asked, SettingSlot::Change)));
    assert!(out.is_empty());
    let Value::Rule(expected) = rule(false).value else { panic!("rule fixture") };
    let held = d.landing_rules(0);
    assert_eq!(held.len(), 2);
    assert_eq!(held.first().expect("deployment rule").scope, 0);
    assert_eq!(&held[1..], &[Held { scope: 0, number: 2, rule: expected }]);
    assert_eq!(d.charters(), ForgeCharters { change: 2, review: 4 });
    assert_eq!(d.setting(1, 0, 2), Some(&rule(false)));

    // Number order follows the keys even when the write order differs.
    d.keep_settings(
        &env(),
        2,
        None,
        &[item(1, 0, 4, Edit::Set(rule(true))), item(1, 0, 3, Edit::Set(rule(false)))],
        &mut out,
    );
    for (held, number) in d.landing_rules(0).iter().zip([1, 2, 3, 4]) {
        assert_eq!(held.number, number);
    }
}

fn project_rules(d: &Domain, project: u32) -> Box<[Held]> {
    let mut rules = List::uncapped();
    for held in d.landing_rules(project) {
        if held.scope != 0 {
            rules.push(held).expect("bounded project rules");
        }
    }
    rules.into_boxed()
}

#[test]
fn items_that_leave_a_setting_as_it_is_are_the_same() {
    let mut d = stocked();
    let set = item(1, 0, 2, Edit::Set(rule(false)));
    let removed = item(1, 0, 3, Edit::Remove);
    let mut out = Queue::uncapped();
    d.keep_settings(&env(), 2, None, &[set.clone(), removed.clone()], &mut out);
    let reset = item(1, 0, 1, Edit::Reset);
    assert_eq!(d.judge_settings(&BOUNDS, &[set, removed, reset]).as_ref(), &[const { Judged::Same }; 3]);
    let mut sized = rule(false);
    sized.size += 1;
    assert_eq!(
        d.judge_settings(&BOUNDS, &[item(1, 0, 2, Edit::Set(sized))]).as_ref(),
        &[Judged::Accept { size: 33, charter: None }]
    );
    assert_eq!(d.setting(1, 0, 3), None);
}

#[test]
fn a_reset_is_judged_as_its_default() {
    let mut d = stocked();
    let mut out = Queue::uncapped();
    d.keep_settings(
        &env(),
        2,
        None,
        &[item(3, 0, 1, Edit::Set(charter(6))), item(1, 0, 2, Edit::Set(rule(false)))],
        &mut out,
    );
    let items = [item(3, 0, 1, Edit::Reset), item(1, 0, 2, Edit::Reset)];
    assert_eq!(
        d.judge_settings(&BOUNDS, &items).as_ref(),
        &[Judged::Accept { size: 4, charter: Some(2) }, Judged::Accept { size: 0, charter: None }]
    );
    let mut erased = Queue::uncapped();
    d.keep_settings(&env(), 3, None, &items, &mut erased);
    for (item, previous) in items.iter().zip([charter(6), rule(false)]) {
        assert_eq!(
            erased.pop(),
            Some(save(&Asked { edit: Edit::Set(previous), ..item.clone() }, SettingSlot::Replaced(3)))
        );
        assert_eq!(erased.pop(), Some(Request::Erase { key: Key::Setting(key(item, SettingSlot::Change)) }));
    }
    assert!(erased.is_empty());
    assert_eq!(d.charters().change, 2);
    assert_eq!(d.setting(1, 0, 2), None);
}

#[test]
fn a_refused_item_names_what_fails() {
    let d = stocked();
    assert_eq!(
        d.judge_settings(&BOUNDS, &[item(3, 0, 1, Edit::Set(charter(65))), item(3, 0, 2, Edit::Remove)]).as_ref(),
        &[const { Judged::Refuse(Refusal::Charter) }; 2]
    );
}

#[test]
fn an_accepted_proposal_keeps_its_kept_values() {
    let mut d = stocked();
    let items = [item(1, 0, 2, Edit::Set(rule(false))), item(1, 0, 1, Edit::Remove), item(3, 0, 1, Edit::Reset)];
    let mut out = Queue::uncapped();
    d.keep_proposal_settings(7, &items, &mut out);
    for item in &items {
        assert_eq!(out.pop(), Some(save(item, SettingSlot::Proposal(7))));
    }
    assert!(out.is_empty());
    assert_eq!(d.proposal_settings(7).len(), 3);
    assert_eq!(d.setting(1, 0, 2), None, "a proposal does not change current values");
    let supplied = [
        item(1, 0, 2, Edit::Set(rule(true))),
        item(1, 0, 1, Edit::Set(rule(false))),
        item(3, 0, 1, Edit::Set(charter(6))),
        item(1, 0, 3, Edit::Set(rule(true))),
    ];
    d.keep_settings(&env(), 2, Some(7), &supplied, &mut out);
    assert_eq!(out.pop(), Some(save(&items[0], SettingSlot::Change)));
    assert_eq!(out.pop(), Some(save(&item(1, 0, 1, Edit::Set(rule(true))), SettingSlot::Replaced(2))));
    assert_eq!(out.pop(), Some(save(&items[1], SettingSlot::Change)));
    assert_eq!(out.pop(), Some(save(&item(3, 0, 1, Edit::Set(charter(2))), SettingSlot::Replaced(2))));
    assert_eq!(out.pop(), Some(save(&supplied[3], SettingSlot::Change)), "missing proposal item uses supplied edit");
    for (key, _) in [
        (key(&items[1], SettingSlot::Proposal(7)), Edit::Remove),
        (key(&items[0], SettingSlot::Proposal(7)), items[0].edit.clone()),
        (key(&items[2], SettingSlot::Proposal(7)), Edit::Reset),
    ] {
        assert_eq!(out.pop(), Some(Request::Erase { key: Key::Setting(key) }));
    }
    assert!(out.is_empty());
    assert!(d.proposal_settings(7).is_empty());
    assert_eq!(d.setting(1, 0, 2), Some(&rule(false)));
    assert_eq!(d.setting(1, 0, 1), None);
    assert_eq!(d.charters().change, 2);
}

#[test]
fn a_dropped_proposal_erases_its_items() {
    let mut d = stocked();
    let asked = item(1, 0, 2, Edit::Reset);
    let mut out = Queue::uncapped();
    d.keep_proposal_settings(7, from_ref(&asked), &mut out);
    d.keep_proposal_settings(8, from_ref(&asked), &mut out);
    assert_eq!(out.pop(), Some(save(&asked, SettingSlot::Proposal(7))));
    assert_eq!(out.pop(), Some(save(&asked, SettingSlot::Proposal(8))));
    assert_eq!(d.proposal_settings(7).as_ref(), &[(key(&asked, SettingSlot::Proposal(7)), Edit::Reset)]);
    d.drop_proposal_settings(7, &mut out);
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Setting(key(&asked, SettingSlot::Proposal(7))) }));
    assert!(out.is_empty());
    assert!(d.proposal_settings(7).is_empty());
    assert_eq!(d.proposal_settings(8).len(), 1);
}

#[test]
fn defaults_say_which_differ_and_are_saved() {
    let mut d = domain();
    let same = item(1, 0, 1, Edit::Set(rule(true)));
    let different = item(3, 0, 1, Edit::Set(charter(6)));
    let obsolete = item(1, 0, 2, Edit::Set(rule(false)));
    for item in [&same, &different, &obsolete] {
        restore(&mut d, item, SettingSlot::Default);
    }
    assert_eq!(d.setting(3, 0, 1), Some(&charter(6)), "stored default before stock");
    assert_eq!(
        d.give_settings_defaults(stock()).as_ref(),
        &[
            DefaultState { kind: 1, scope: 0, number: 1, size: 32, charter: None, differs: false },
            DefaultState { kind: 3, scope: 0, number: 1, size: 4, charter: Some(2), differs: true },
            DefaultState { kind: 3, scope: 0, number: 2, size: 4, charter: Some(4), differs: true },
        ]
    );
    assert_eq!(d.setting(1, 0, 2), None, "old defaults do not survive current stock");
    let mut out = Queue::uncapped();
    d.save_settings_defaults(&mut out);
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Setting(key(&obsolete, SettingSlot::Default)) }));
    assert_eq!(out.pop(), Some(save(&item(3, 0, 1, Edit::Set(charter(2))), SettingSlot::Default)));
    assert_eq!(out.pop(), Some(save(&item(3, 0, 2, Edit::Set(charter(4))), SettingSlot::Default)));
    assert!(out.is_empty());
    d.save_settings_defaults(&mut out);
    assert!(out.is_empty(), "saved defaults match");
    let mut replacement = stock();
    replacement[0].value.size += 1;
    assert!(d.give_settings_defaults(replacement)[0].differs, "size is part of a default");
    assert!(d.give_settings_defaults(Box::new([])).is_empty());
    assert_eq!(d.setting(1, 0, 1), None);
    assert_eq!(d.charters(), ForgeCharters { change: 0, review: 0 });
    d.save_settings_defaults(&mut out);
    assert_eq!(out.len(), 3, "empty stock erases every saved default");
}

#[test]
fn a_change_of_rules_wakes_the_live_changes_it_covers() {
    let mut d = stocked();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(opening_row())) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    d.offered_change(CHANGE);
    assert_eq!(d.next_wall_deadline(), None);
    let mut out = Queue::uncapped();
    for edit in [Edit::Set(rule(false)), Edit::Reset, Edit::Set(rule(false)), Edit::Remove] {
        d.keep_settings(&env(), 2, None, &[item(1, 0, 1, edit.clone())], &mut out);
        assert_eq!(d.next_wall_deadline(), Some(env().wall), "deployment rule changes wake the project");
        d.offered_change(CHANGE);
        d.keep_settings(&env(), 3, None, &[item(1, 0, 1, edit)], &mut out);
        assert_eq!(d.next_wall_deadline(), None, "unchanged rules do not wake");
    }
}

#[test]
fn only_a_change_of_home_guards_wakes_the_projects_live_changes() {
    use super::check_temper_dir::{SIGN_OFF_OFF, SIGN_OFF_ON, take_landing_file};
    use super::temper_revision::{PROJECT, SECOND};
    use temper_engine_domain_forge_change::State;

    const OTHER_LIVE: u64 = CHANGE + 1;
    const ENDED: u64 = CHANGE + 2;
    const OTHER_PROJECT: u64 = CHANGE + 3;
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let another = Repository { provider: SECOND, project: PROJECT + 1, home: false, ..adopted() };
    outputs(&mut d, Event::Restore { record: Stored::Repository(another) });
    for (task, repo, ended) in
        [(CHANGE, REPO, false), (OTHER_LIVE, REPO, false), (ENDED, REPO, true), (OTHER_PROJECT, SECOND, false)]
    {
        let mut row = opening_row();
        row.task = task;
        row.change.task = task;
        row.repository = repo;
        if ended {
            row.change.state = State::Ended;
        }
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::connect(&mut d);
    take_landing_file(&mut d, [19; 32], SIGN_OFF_ON);
    let rules = d.landing_rules(PROJECT);
    let mark = Request::Marked { tasks: Box::new([changes_subject(PROJECT), APPROVALS_SUBJECT]) };
    for (tip, landing, changed) in [
        ([20; 32], SIGN_OFF_OFF, true),
        ([21; 32], b"[landing]\nsign_off = false\nwait = 'landed'\n".as_slice(), false),
    ] {
        for task in [CHANGE, OTHER_LIVE, ENDED, OTHER_PROJECT] {
            d.offered_change(task);
        }
        let requests = take_landing_file(&mut d, tip, landing);
        assert_eq!(d.landing_rules(PROJECT), rules);
        assert_eq!(requests.contains(&mark), changed, "mark the changes and approvals together");
        for (task, live_in_project) in [(CHANGE, true), (OTHER_LIVE, true), (ENDED, false), (OTHER_PROJECT, false)] {
            assert_eq!(d.inspection_change_due(task), (changed && live_in_project).then_some(env().wall), "T{task}");
        }
    }
}

#[test]
fn taking_and_removing_a_home_review_rule_reselects_live_reviews() {
    use super::{
        check_temper_dir::take_landing_document,
        standing::way::{EVERY_LANDING_REVIEW, gate_ids, recorded_capped_way},
    };
    use crate::change_way::{delegate_recipe, way_gate_number};
    use temper_engine_domain_forge_change::Delegate;

    const CHILD: u64 = 52;
    const FLOOR: u64 = 1;
    const NO_RULES: &[u8] = b"[landing]\nwait = 'landed'\n";
    let repo = adopted();
    let named = way_gate_number(0);
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(repo.clone()) });
    let mut row = opening_row();
    row.way_policy = Some(Box::new(recorded_capped_way(row.review_charter)));
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::connect(&mut d);
    let kind = Delegate::Gate { number: named, head: fixtures::HEAD };
    let row = d.change(CHANGE).unwrap();
    let recipe = delegate_recipe(row, &kind, Touched::UNKNOWN);
    outputs(&mut d, Event::Delegated { task: CHANGE, child: CHILD, kind: kind.clone(), close_at: None, recipe });
    for (tip, file, expected, wakes) in [
        ([20; 32], NO_RULES, &[named][..], false),
        ([21; 32], EVERY_LANDING_REVIEW, &[FLOOR, named][..], true),
        ([22; 32], NO_RULES, &[named][..], true),
    ] {
        d.offered_change(CHANGE);
        take_landing_document(&mut d, tip, file);
        assert_eq!(d.inspection_change_due(CHANGE), wakes.then_some(env().wall));
        let row = d.change(CHANGE).unwrap();
        let selected = d.step_gates(&LIMITS, row, &repo, Touched::UNKNOWN).unwrap();
        assert_eq!(gate_ids(&selected).as_ref(), expected);
        assert_eq!(row.delegate, Some((CHILD, kind.clone())));
        assert_eq!(row.child_recipe(CHILD), Some(b"review".as_slice()));
    }
}

#[test]
fn a_gate_delegate_records_exactly_one_review_recipe_for_its_reviewer() {
    use super::standing::way::recorded_capped_way;
    use crate::change_way::{delegate_recipe, way_gate_number};
    use temper_engine_domain_forge_change::Delegate;

    const CHILD: u64 = 52;
    let repo = adopted();
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(repo) });
    let mut row = opening_row();
    row.way_policy = Some(Box::new(recorded_capped_way(row.review_charter)));
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::connect(&mut d);
    assert!(d.change(CHANGE).unwrap().child_recipes.is_empty(), "no recipe before a reviewer is delegated");
    let kind = Delegate::Gate { number: way_gate_number(0), head: fixtures::HEAD };
    let recipe = delegate_recipe(d.change(CHANGE).unwrap(), &kind, Touched::UNKNOWN);
    outputs(&mut d, Event::Delegated { task: CHANGE, child: CHILD, kind: kind.clone(), close_at: None, recipe });
    let row = d.change(CHANGE).unwrap();
    let mut reviews = 0_u32;
    for child in &row.child_recipes {
        if child.name.as_ref() == b"review" {
            assert_eq!(child.task, CHILD, "the reviewer's task");
            reviews += 1_u32;
        }
    }
    assert_eq!(reviews, 1_u32, "the change records one review recipe");
    assert_eq!(row.child_recipes.len(), 1);
}

#[test]
fn a_released_project_erases_its_rules() {
    let mut d = stocked();
    let project = item(2, 1, 1, Edit::Set(rule(false)));
    for slot in [SettingSlot::Default, SettingSlot::Change, SettingSlot::Proposal(7)] {
        restore(&mut d, &project, slot);
    }
    let deployment = item(1, 0, 2, Edit::Set(rule(false)));
    restore(&mut d, &deployment, SettingSlot::Change);
    let other = item(2, 2, 1, Edit::Set(rule(true)));
    restore(&mut d, &other, SettingSlot::Change);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    assert_eq!(project_rules(&d, 1).as_ref(), Held::stock_project(1));
    let sent =
        outputs(&mut d, Event::Ask(contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project: 1 })));
    assert_eq!(
        sent.as_ref(),
        &[
            Request::Erase { key: Key::Setting(key(&project, SettingSlot::Default)) },
            Request::Erase { key: Key::Setting(key(&project, SettingSlot::Change)) },
            Request::Erase { key: Key::Setting(key(&project, SettingSlot::Proposal(7))) },
            project_released(1),
        ]
    );
    assert_eq!(project_rules(&d, 1).as_ref(), Held::stock_project(1));
    assert!(d.proposal_settings(7).is_empty());
    assert_eq!(d.setting(1, 0, 2), Some(&rule(false)));
    assert_eq!(project_rules(&d, 2).as_ref(), Held::stock_project(2));
    assert_eq!(d.charters(), ForgeCharters { change: 2, review: 4 });
}

#[test]
fn restored_rows_are_held_at_the_end_of_the_restore() {
    let mut d = domain();
    restore(&mut d, &item(1, 0, 1, Edit::Set(rule(true))), SettingSlot::Default);
    restore(&mut d, &item(1, 0, 1, Edit::Remove), SettingSlot::Change);
    restore(&mut d, &item(2, 1, 2, Edit::Set(rule(false))), SettingSlot::Change);
    restore(&mut d, &item(3, 0, 1, Edit::Set(charter(2))), SettingSlot::Default);
    restore(&mut d, &item(3, 0, 1, Edit::Set(charter(6))), SettingSlot::Change);
    restore(&mut d, &item(3, 0, 2, Edit::Set(charter(4))), SettingSlot::Default);
    restore(&mut d, &item(3, 0, 2, Edit::Set(charter(8))), SettingSlot::Proposal(7));
    assert_eq!(project_rules(&d, 1).as_ref(), Held::stock_project(1));
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    for held in d.landing_rules(1) {
        assert_ne!(held.scope, 0);
    }
    assert_eq!(project_rules(&d, 1).as_ref(), Held::stock_project(1));
    assert_eq!(d.charters(), ForgeCharters { change: 6, review: 4 });
    d.give_settings_defaults(stock());
    assert_eq!(d.charters().change, 6, "stored changes override current stock");
}

#[test]
fn a_kept_change_keeps_the_rule_it_replaced_by_its_revision() {
    let mut d = stocked();
    let first = item(1, 0, 1, Edit::Set(rule(true)));
    let second = item(1, 0, 1, Edit::Set(rule(false)));
    let mut out = Queue::uncapped();
    d.keep_settings(&env(), 2, None, from_ref(&first), &mut out);
    assert_eq!(out.pop(), Some(save(&first, SettingSlot::Replaced(2))));
    assert_eq!(out.pop(), Some(save(&first, SettingSlot::Change)));
    assert!(out.is_empty());
    d.keep_settings(&env(), 3, None, from_ref(&second), &mut out);
    assert_eq!(out.pop(), Some(save(&first, SettingSlot::Replaced(3))));
    assert_eq!(out.pop(), Some(save(&second, SettingSlot::Change)));
    assert!(out.is_empty());
    assert_eq!(d.setting_rows.get(&key(&first, SettingSlot::Replaced(2))), Some(&first.edit));
    assert_eq!(d.setting_rows.get(&key(&first, SettingSlot::Replaced(3))), Some(&first.edit));
    assert_eq!(d.setting(1, 0, 1), Some(&rule(false)));
}

#[test]
fn a_change_over_the_stock_default_keeps_its_value_by_revision() {
    let mut d = stocked();
    let default = item(3, 0, 1, Edit::Set(charter(2)));
    let changed = item(3, 0, 1, Edit::Set(charter(6)));
    let reset = item(3, 0, 1, Edit::Reset);
    let mut out = Queue::uncapped();
    d.keep_settings(&env(), 2, None, from_ref(&changed), &mut out);
    assert_eq!(out.pop(), Some(save(&default, SettingSlot::Replaced(2))));
    assert_eq!(out.pop(), Some(save(&changed, SettingSlot::Change)));
    assert!(out.is_empty());
    d.keep_settings(&env(), 3, None, from_ref(&reset), &mut out);
    assert_eq!(out.pop(), Some(save(&changed, SettingSlot::Replaced(3))));
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Setting(key(&reset, SettingSlot::Change)) }));
    assert!(out.is_empty());
    d.keep_settings(&env(), 4, None, from_ref(&changed), &mut out);
    assert_eq!(out.pop(), Some(save(&default, SettingSlot::Replaced(4))));
    assert_eq!(out.pop(), Some(save(&changed, SettingSlot::Change)));
    assert!(out.is_empty());
    for revision in [2, 4] {
        assert_eq!(d.setting_rows.get(&key(&changed, SettingSlot::Replaced(revision))), Some(&default.edit));
    }
}

#[test]
fn a_change_over_a_removed_rule_keeps_nothing_replaced() {
    let mut d = stocked();
    let removed = item(1, 0, 1, Edit::Remove);
    let changed = item(1, 0, 1, Edit::Set(rule(false)));
    let mut out = Queue::uncapped();
    d.keep_settings(&env(), 2, None, from_ref(&removed), &mut out);
    assert_eq!(out.pop(), Some(save(&item(1, 0, 1, Edit::Set(rule(true))), SettingSlot::Replaced(2))));
    assert_eq!(out.pop(), Some(save(&removed, SettingSlot::Change)));
    assert!(out.is_empty());
    d.keep_settings(&env(), 3, None, from_ref(&changed), &mut out);
    assert_eq!(out.pop(), Some(save(&changed, SettingSlot::Change)));
    assert!(out.is_empty());
}

#[test]
fn an_accepted_proposal_keeps_the_current_value_it_replaced() {
    let mut d = stocked();
    let previous = item(1, 0, 1, Edit::Set(rule(true)));
    let proposed = item(1, 0, 1, Edit::Remove);
    restore(&mut d, &previous, SettingSlot::Change);
    restore(&mut d, &proposed, SettingSlot::Proposal(7));
    let mut out = Queue::uncapped();
    d.keep_settings(&env(), 3, Some(7), from_ref(&previous), &mut out);
    assert_eq!(out.pop(), Some(save(&previous, SettingSlot::Replaced(3))));
    assert_eq!(out.pop(), Some(save(&proposed, SettingSlot::Change)));
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Setting(key(&proposed, SettingSlot::Proposal(7))) }));
    assert!(out.is_empty());
    assert_eq!(d.setting(1, 0, 1), None);
}

#[test]
fn replaced_rows_are_restored_and_change_nothing_held() {
    let mut with = domain();
    let mut without = domain();
    let rows = [
        (item(1, 0, 1, Edit::Set(rule(true))), SettingSlot::Default),
        (item(1, 0, 1, Edit::Set(rule(false))), SettingSlot::Change),
        (item(2, 1, 1, Edit::Set(rule(false))), SettingSlot::Change),
        (item(3, 0, 1, Edit::Set(charter(6))), SettingSlot::Change),
        (item(3, 0, 2, Edit::Set(charter(4))), SettingSlot::Default),
    ];
    for (item, slot) in &rows {
        restore(&mut with, item, *slot);
        restore(&mut without, item, *slot);
    }
    let replaced = [
        item(1, 0, 1, Edit::Set(rule(true))),
        item(2, 1, 1, Edit::Set(rule(true))),
        item(2, 2, 2, Edit::Set(rule(true))),
        item(3, 0, 1, Edit::Set(charter(2))),
        item(3, 0, 2, Edit::Set(charter(8))),
    ];
    for item in &replaced {
        restore(&mut with, item, SettingSlot::Replaced(3));
        assert_eq!(with.setting_rows.get(&key(item, SettingSlot::Replaced(3))), Some(&item.edit));
    }
    for d in [&mut with, &mut without] {
        outputs(d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    }
    for project in [1, 2] {
        assert_eq!(with.landing_rules(project), without.landing_rules(project));
    }
    assert_eq!(with.charters(), without.charters());
    for item in &replaced {
        assert_eq!(
            with.setting(item.kind, item.scope, item.number),
            without.setting(item.kind, item.scope, item.number)
        );
    }
    assert!(with.proposal_settings(3).is_empty());
    for d in [&mut with, &mut without] {
        d.give_settings_defaults(stock());
        d.save_settings_defaults(&mut Queue::uncapped());
    }
    assert_eq!(with.charters(), without.charters());
    assert_eq!(with.landing_rules(1), without.landing_rules(1));
    for (key, _) in &without.setting_rows {
        match key.slot {
            SettingSlot::Default | SettingSlot::Change | SettingSlot::Proposal(_) => {}
            SettingSlot::Replaced(_) => panic!("saving defaults keeps nothing replaced"),
        }
    }
}

#[test]
fn a_restore_keeps_the_replaced_rule_as_the_proposals_item_and_answers_its_size() {
    let mut d = stocked();
    let previous = item(1, 0, 2, Edit::Set(rule(true)));
    let current = item(1, 0, 2, Edit::Set(rule(false)));
    d.keep_settings(&env(), 2, None, from_ref(&previous), &mut Queue::uncapped());
    d.keep_settings(&env(), 3, None, from_ref(&current), &mut Queue::uncapped());
    let mut out = Queue::uncapped();
    let restored = Restored { kind: 1, scope: 0, number: 2, edit: RestoredEdit::Set { revision: 3 } };
    assert_eq!(
        d.restore_settings(&BOUNDS, 7, from_ref(&restored), &mut out).as_ref(),
        &[Judged::Accept { size: 32, charter: None }]
    );
    assert_eq!(out.pop(), Some(save(&previous, SettingSlot::Proposal(7))));
    assert!(out.is_empty());
    assert_eq!(d.proposal_settings(7).as_ref(), &[(key(&previous, SettingSlot::Proposal(7)), previous.edit.clone())]);
    assert_eq!(d.setting(1, 0, 2), Some(&rule(false)));
    assert_eq!(d.setting_rows.get(&key(&previous, SettingSlot::Replaced(3))), Some(&previous.edit));
}

#[test]
fn a_restore_of_the_forges_charter_names_the_charter() {
    let mut d = stocked();
    let previous = item(3, 0, 1, Edit::Set(charter(64)));
    restore(&mut d, &previous, SettingSlot::Replaced(3));
    restore(&mut d, &previous, SettingSlot::Change);
    let mut out = Queue::uncapped();
    assert_eq!(
        d.restore_settings(
            &BOUNDS,
            7,
            &[Restored { kind: 3, scope: 0, number: 1, edit: RestoredEdit::Set { revision: 3 } }],
            &mut out,
        )
        .as_ref(),
        &[Judged::Accept { size: 4, charter: Some(64) }],
        "an equal current value is accepted rather than judged the same"
    );
    assert_eq!(out.pop(), Some(save(&previous, SettingSlot::Proposal(7))));
    assert!(out.is_empty());
    assert_eq!(d.proposal_settings(7).as_ref(), &[(key(&previous, SettingSlot::Proposal(7)), previous.edit)]);
}

#[test]
fn a_restore_item_with_no_replaced_row_is_refused() {
    let mut d = stocked();
    let previous = item(1, 0, 1, Edit::Set(rule(true)));
    for slot in [SettingSlot::Default, SettingSlot::Change, SettingSlot::Proposal(3), SettingSlot::Replaced(4)] {
        restore(&mut d, &previous, slot);
    }
    let mut out = Queue::uncapped();
    let items = [
        Restored { kind: 1, scope: 0, number: 1, edit: RestoredEdit::Set { revision: 3 } },
        Restored { kind: 1, scope: 1, number: 1, edit: RestoredEdit::Set { revision: 4 } },
        Restored { kind: 9, scope: 0, number: 1, edit: RestoredEdit::Set { revision: 4 } },
        Restored { kind: 1, scope: 0, number: 2, edit: RestoredEdit::Set { revision: 4 } },
    ];
    assert_eq!(
        d.restore_settings(&BOUNDS, 7, &items, &mut out).as_ref(),
        &[const { Judged::Refuse(Refusal::Replaced) }; 4]
    );
    assert_eq!(Refusal::Replaced.words().as_ref(), b"the replaced value is no longer kept");
    assert!(out.is_empty());
    assert!(d.proposal_settings(7).is_empty());
}

#[test]
fn a_restore_keeps_removals_and_resets_and_answers_the_defaults_sizes() {
    let mut d = stocked();
    let items = [
        Restored { kind: 2, scope: 1, number: 1, edit: RestoredEdit::Remove },
        Restored { kind: 1, scope: 0, number: 1, edit: RestoredEdit::Reset },
        Restored { kind: 3, scope: 0, number: 1, edit: RestoredEdit::Reset },
        Restored { kind: 2, scope: 1, number: 2, edit: RestoredEdit::Reset },
    ];
    let mut out = Queue::uncapped();
    assert_eq!(
        d.restore_settings(&BOUNDS, 7, &items, &mut out).as_ref(),
        &[
            Judged::Accept { size: 0, charter: None },
            Judged::Accept { size: 32, charter: None },
            Judged::Accept { size: 4, charter: Some(2) },
            Judged::Accept { size: 0, charter: None },
        ]
    );
    let asked = [
        item(2, 1, 1, Edit::Remove),
        item(1, 0, 1, Edit::Reset),
        item(3, 0, 1, Edit::Reset),
        item(2, 1, 2, Edit::Reset),
    ];
    for item in &asked {
        assert_eq!(out.pop(), Some(save(item, SettingSlot::Proposal(7))));
        assert_eq!(d.setting_rows.get(&key(item, SettingSlot::Proposal(7))), Some(&item.edit));
    }
    assert!(out.is_empty());
    assert_eq!(d.charters(), ForgeCharters { change: 2, review: 4 });
    assert_eq!(d.setting(1, 0, 1), Some(&rule(true)));
}

#[test]
fn a_restore_checks_the_kinds_bounds_and_keeps_only_accepted_items_in_order() {
    let mut d = stocked();
    let previous = item(1, 0, 2, Edit::Set(rule(false)));
    let invalid = item(3, 0, 1, Edit::Set(charter(65)));
    restore(&mut d, &previous, SettingSlot::Replaced(3));
    restore(&mut d, &invalid, SettingSlot::Replaced(3));
    let items = [
        Restored { kind: 3, scope: 0, number: 1, edit: RestoredEdit::Set { revision: 3 } },
        Restored { kind: 1, scope: 0, number: 2, edit: RestoredEdit::Set { revision: 3 } },
        Restored { kind: 3, scope: 0, number: 2, edit: RestoredEdit::Remove },
        Restored { kind: 1, scope: 0, number: BOUNDS.landing_rules + 1, edit: RestoredEdit::Reset },
    ];
    let mut out = Queue::uncapped();
    assert_eq!(
        d.restore_settings(&BOUNDS, 7, &items, &mut out).as_ref(),
        &[
            Judged::Refuse(Refusal::Charter),
            Judged::Accept { size: 32, charter: None },
            Judged::Refuse(Refusal::Charter),
            Judged::Refuse(Refusal::Number),
        ]
    );
    assert_eq!(out.pop(), Some(save(&previous, SettingSlot::Proposal(7))));
    assert!(out.is_empty());
    assert_eq!(d.proposal_settings(7).len(), 1);
    d.drop_proposal_settings(7, &mut out);
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Setting(key(&previous, SettingSlot::Proposal(7))) }));
    assert!(out.is_empty());
    assert!(d.proposal_settings(7).is_empty());
}

#[test]
fn forgetting_erases_replaced_rows_of_older_revisions_only() {
    let mut d = stocked();
    let items = [
        item(1, 0, 1, Edit::Set(rule(false))),
        item(1, 0, 2, Edit::Set(rule(true))),
        item(3, 0, 1, Edit::Set(charter(6))),
    ];
    let slots = [
        SettingSlot::Default,
        SettingSlot::Change,
        SettingSlot::Proposal(2),
        SettingSlot::Replaced(2),
        SettingSlot::Replaced(3),
        SettingSlot::Replaced(4),
    ];
    for item in &items {
        for slot in slots {
            restore(&mut d, item, slot);
        }
    }
    let mut out = Queue::uncapped();
    d.forget_replaced(0, &mut out);
    assert!(out.is_empty());
    d.forget_replaced(3, &mut out);
    for item in &items {
        assert_eq!(out.pop(), Some(Request::Erase { key: Key::Setting(key(item, SettingSlot::Replaced(2))) }));
        for slot in slots {
            let expected = if slot == SettingSlot::Replaced(2) { None } else { Some(&item.edit) };
            assert_eq!(d.setting_rows.get(&key(item, slot)), expected);
        }
    }
    assert!(out.is_empty());
    d.forget_replaced(3, &mut out);
    assert!(out.is_empty(), "forgetting twice emits no duplicate erases");
    assert_eq!(d.setting(1, 0, 1), Some(&rule(false)));
    assert_eq!(d.setting(1, 0, 2), Some(&rule(true)));
    assert_eq!(d.proposal_settings(2).len(), 3);
}

fn retired_values() -> [(u32, SizedValue); 7] {
    let classes = temper_protocol_reaches::Classes::default();
    let size = temper_protocol_reaches::classes_record(&classes)
        .unwrap()
        .measure(&temper_client_protocol_wire::v1::CEILINGS)
        .expect("within ceilings");
    [
        (2, rule(true)),
        (4, SizedValue { value: Value::Landing, size: 32 }),
        (5, SizedValue { value: Value::Gates, size: 4 }),
        (6, SizedValue { value: Value::Questions, size: 1 }),
        (7, SizedValue { value: Value::Ways, size: 7 }),
        (8, SizedValue { value: Value::Classes(classes), size }),
        (10, SizedValue { value: Value::ProjectWords, size: 20 }),
    ]
}

fn project_values() -> [(u32, SizedValue); 2] {
    [
        (14, SizedValue { value: Value::ProjectAreas(crate::settings::ProjectAreas { areas: Box::new([]) }), size: 4 }),
        (
            15,
            SizedValue {
                value: Value::ProjectTriager(crate::settings::ProjectTriager {
                    owner: crate::settings::AreaOwner::Charter(14),
                }),
                size: 5,
            },
        ),
    ]
}

#[test]
fn a_deleted_project_loses_current_and_retired_settings() {
    let mut d = stocked();
    let line = b"charter line".as_slice();
    let charter = item(9, 0, 1, Edit::Set(SizedValue { value: Value::CharterWords(Box::from(line)), size: 20 }));
    restore(&mut d, &charter, SettingSlot::Change);
    let goal = item(11, 0, 1, Edit::Set(SizedValue { value: Value::Goal(GOAL), size: 2 }));
    for slot in [SettingSlot::Default, SettingSlot::Change, SettingSlot::Proposal(7), SettingSlot::Replaced(3)] {
        restore(&mut d, &goal, slot);
    }
    for (kind, value) in project_values().into_iter().chain(retired_values()) {
        let project = item(kind, 1, 1, Edit::Set(value.clone()));
        for slot in [SettingSlot::Default, SettingSlot::Change, SettingSlot::Proposal(7), SettingSlot::Replaced(3)] {
            restore(&mut d, &project, slot);
        }
        restore(&mut d, &item(kind, 2, 1, Edit::Set(value)), SettingSlot::Change);
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let sent =
        outputs(&mut d, Event::Ask(contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project: 1 })));
    for (kind, value) in project_values().into_iter().chain(retired_values()) {
        for slot in [SettingSlot::Default, SettingSlot::Change, SettingSlot::Proposal(7), SettingSlot::Replaced(3)] {
            let key = SettingKey { kind, scope: 1, number: 1, slot };
            assert!(!d.setting_rows.contains_key(&key), "deleted {key:?}");
            assert!(sent.contains(&Request::Erase { key: Key::Setting(key) }), "erase {key:?}");
        }
        assert_eq!(d.setting(kind, 1, 1), None);
        assert_eq!(
            d.setting_rows.get(&SettingKey { kind, scope: 2, number: 1, slot: SettingSlot::Change }),
            Some(&Edit::Set(value))
        );
    }
    // Four slots of each project kind, then the release acknowledgement.
    assert_eq!(sent.len(), 4 * (project_values().len() + retired_values().len()) + 1);
    assert_eq!(d.charter_words(1), Some(line));
    assert_eq!(d.template_goal(1), Some(GOAL));
    for slot in [SettingSlot::Default, SettingSlot::Change, SettingSlot::Proposal(7), SettingSlot::Replaced(3)] {
        assert_eq!(d.setting_rows.get(&key(&goal, slot)), Some(&goal.edit));
    }
    assert_eq!(d.charters(), ForgeCharters { change: 2, review: 4 });
}

#[test]
fn companion_settings_read_kept_and_default_values() {
    let mut d = stocked();
    let mut out = Queue::uncapped();
    assert_eq!(d.charter_words(1), None);
    let line = b"charter line".as_slice();
    let charter = item(9, 0, 1, Edit::Set(SizedValue { value: Value::CharterWords(Box::from(line)), size: 20 }));
    assert_eq!(d.judge_settings(&BOUNDS, from_ref(&charter)).as_ref(), &[Judged::Accept { size: 20, charter: None }]);
    d.keep_settings(&env(), 4, None, from_ref(&charter), &mut out);
    assert_eq!(d.charter_words(1), Some(line));
    // A default answers through the same accessor, and a removal hides it.
    let mut defaults = List::uncapped();
    for default in stock() {
        defaults.push(default).unwrap();
    }
    defaults
        .push(Stock {
            kind: 9,
            scope: 0,
            number: 1,
            value: SizedValue { value: Value::CharterWords(Box::from(line)), size: 20 },
        })
        .unwrap();
    d.give_settings_defaults(defaults.into_boxed());
    for (edit, charter_size, charter_line) in [(Edit::Remove, 0, None), (Edit::Reset, 20, Some(line))] {
        let asked = item(9, 0, 1, edit);
        assert_eq!(
            d.judge_settings(&BOUNDS, from_ref(&asked)).as_ref(),
            &[Judged::Accept { size: charter_size, charter: None }]
        );
        d.keep_settings(&env(), 5, None, from_ref(&asked), &mut out);
        assert_eq!(d.charter_words(1), charter_line);
    }
    assert_eq!(d.template_goal(1), None);
    let value = SizedValue { value: Value::Goal(GOAL), size: 2 };
    let asked = item(11, 0, 1, Edit::Set(value.clone()));
    d.keep_settings(&env(), 4, None, from_ref(&asked), &mut out);
    assert_eq!(d.template_goal(1), Some(GOAL));
    assert_eq!(d.template_goal(2), None);
    assert_eq!(
        d.judge_settings(&BOUNDS, &[item(11, 0, 1, Edit::Remove)]).as_ref(),
        &[Judged::Accept { size: 0, charter: None }]
    );
    d.keep_settings(&env(), 5, None, &[item(11, 0, 1, Edit::Remove)], &mut out);
    assert_eq!(d.template_goal(1), None);
    d.give_settings_defaults(Box::new([Stock { kind: 11, scope: 0, number: 1, value }]));
    assert_eq!(d.template_goal(1), None, "removal hides the stock default");
    assert_eq!(
        d.judge_settings(&BOUNDS, &[item(11, 0, 1, Edit::Reset)]).as_ref(),
        &[Judged::Accept { size: 2, charter: None }]
    );
    d.keep_settings(&env(), 6, None, &[item(11, 0, 1, Edit::Reset)], &mut out);
    assert_eq!(d.template_goal(1), Some(GOAL), "reset reveals the stock default");
}

#[test]
fn project_values_keep_replace_restore_and_propose_as_rules_do() {
    let mut d = stocked();
    let mut out = Queue::uncapped();
    for (kind, value) in [(11, SizedValue { value: Value::Goal(GOAL), size: 2 })].into_iter().chain(project_values()) {
        let stock = temper_protocol_reaches::Classes::stock();
        assert_eq!(d.project_classes(1), stock);
        let scope = u32::from(kind != 11);
        let asked = item(kind, scope, 1, Edit::Set(value.clone()));
        d.keep_settings(&env(), 2, None, from_ref(&asked), &mut out);
        assert_eq!(d.project_classes(1), stock, "a stored setting does not shape judgement");
        assert_eq!(d.judge_settings(&BOUNDS, from_ref(&asked)).as_ref(), &[Judged::Same]);
        d.keep_settings(&env(), 3, None, &[item(kind, scope, 1, Edit::Remove)], &mut out);
        assert_eq!(d.project_classes(1), stock);
        assert_eq!(d.setting_rows.get(&key(&asked, SettingSlot::Replaced(3))), Some(&asked.edit));
        assert_eq!(
            d.restore_settings(
                &BOUNDS,
                7,
                &[Restored { kind, scope, number: 1, edit: RestoredEdit::Set { revision: 3 } }],
                &mut out
            )
            .as_ref(),
            &[Judged::Accept { size: value.size, charter: None }]
        );
        d.keep_settings(&env(), 4, Some(7), from_ref(&asked), &mut out);
        assert_eq!(d.setting(kind, scope, 1), Some(&value));
        assert!(d.proposal_settings(7).is_empty());
    }
}

#[test]
fn dropped_defaults_name_the_stored_ones_the_stock_no_longer_gives() {
    let mut d = domain();
    for (stored, slot) in [
        (item(1, 0, 2, Edit::Set(rule(false))), SettingSlot::Default),
        (item(1, 0, 1, Edit::Set(rule(true))), SettingSlot::Default),
        (item(2, 0, 2, Edit::Set(rule(false))), SettingSlot::Default),
        (item(1, 0, 3, Edit::Set(rule(false))), SettingSlot::Change),
    ] {
        restore(&mut d, &stored, slot);
    }
    d.give_settings_defaults(stock());
    assert_eq!(d.dropped_settings_defaults().as_ref(), &[(1, 0, 2)]);
}

#[test]
fn follows_keep_only_accepted_values_in_number_order_and_restore_remove_and_reset() {
    let mut d = domain();
    let value = SizedValue { value: Value::Follow(settings::follow()), size: 128 };
    let first = item(12, 1, 1, Edit::Set(value.clone()));
    let second = item(12, 1, 2, Edit::Set(value));
    assert!(d.follow(1, 1).is_none());
    assert!(d.follows(1).is_empty());
    let mut out = Queue::uncapped();
    d.keep_proposal_settings(7, from_ref(&first), &mut out);
    assert!(d.follow(1, 1).is_none(), "a proposal is not the current change");
    assert_eq!(d.judge_settings(&BOUNDS, from_ref(&first)).as_ref(), &[Judged::Accept { size: 128, charter: None }]);
    out.clear();
    d.keep_settings(&env(), 2, Some(7), from_ref(&first), &mut out);
    assert_eq!(out.pop(), Some(save(&first, SettingSlot::Change)));
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Setting(key(&first, SettingSlot::Proposal(7))) }));
    let row = d.follow_row(1, 1).expect("accepted follow record");
    assert_eq!(
        out.pop(),
        Some(Request::Save { read_afresh: None, release: None, record: Stored::Follow(row.clone()) })
    );
    assert!(row.heard.is_none() && row.queue.is_empty(), "acceptance has no historical landings");
    assert_eq!(out.pop(), Some(Request::Marked { tasks: Box::new([follows_subject(1)]) }));
    assert_eq!(out.pop(), Some(Request::FollowRun { project: 1, follow: 1 }));
    assert!(out.is_empty(), "acceptance starts the standing task, not a change");
    d.keep_settings(&env(), 3, None, from_ref(&second), &mut out);
    assert_eq!(d.follow(1, 1), Some(&settings::follow()));
    assert_eq!(d.follows(1).as_ref(), &[(1, &settings::follow()), (2, &settings::follow())]);
    assert!(d.follows(2).is_empty());
    let mut restarted = domain();
    restore(&mut restarted, &second, SettingSlot::Change);
    restore(&mut restarted, &first, SettingSlot::Change);
    assert_eq!(restarted.follows(1), d.follows(1));
    for edit in [Edit::Remove, Edit::Reset] {
        let asked = Asked { edit, ..first.clone() };
        assert_eq!(
            restarted.judge_settings(&BOUNDS, from_ref(&asked)).as_ref(),
            &[Judged::Accept { size: 0, charter: None }]
        );
        restarted.keep_settings(&env(), 4, None, from_ref(&asked), &mut out);
        assert!(restarted.follow(1, 1).is_none());
        assert_eq!(restarted.follows(1).len(), 1);
        restarted.keep_settings(&env(), 5, None, from_ref(&first), &mut out);
    }
    restarted.erase_project_settings(1, &mut out);
    assert!(restarted.follows(1).is_empty());
}

#[test]
fn dependencies_ride_with_or_without_follows_and_erase_only_with_their_own_project() {
    let mut d = domain();
    let first = item(
        13,
        1,
        1,
        Edit::Set(SizedValue { value: Value::Dependency(crate::settings::Dependency { project: 2 }), size: 4 }),
    );
    let second = Asked { number: 2, ..first.clone() };
    let mut out = Queue::uncapped();
    d.keep_proposal_settings(7, from_ref(&first), &mut out);
    assert!(d.dependencies(1).is_empty());
    d.keep_settings(&env(), 2, None, from_ref(&second), &mut out);
    d.keep_settings(&env(), 3, Some(7), from_ref(&first), &mut out);
    let watched = crate::tiers::watched(&d);
    assert!(watched.is_empty(), "dependencies watch no branch");
    let Document::Follows(view) = d
        .document(follows_subject(1), jig_domain_people::ApplicationScope::Project(1), 1, env().wall, &LIMITS)
        .unwrap()
    else {
        panic!("follows document")
    };
    assert!(view.follows.is_empty());
    assert_eq!(
        view.dependencies.as_ref(),
        &[DependencyView { number: 1, project: 2 }, DependencyView { number: 2, project: 2 }]
    );
    let other = item(
        13,
        2,
        1,
        Edit::Set(SizedValue { value: Value::Dependency(crate::settings::Dependency { project: 1 }), size: 4 }),
    );
    d.keep_settings(&env(), 4, None, from_ref(&other), &mut out);
    d.erase_project_settings(2, &mut out);
    assert!(d.dependencies(2).is_empty());
    assert_eq!(d.dependencies(1).len(), 2, "removing the target leaves dependencies");
    for edit in [Edit::Remove, Edit::Reset] {
        let asked = Asked { edit, ..first.clone() };
        assert_eq!(d.judge_settings(&BOUNDS, from_ref(&asked)).as_ref(), &[Judged::Accept { size: 0, charter: None }]);
        d.keep_settings(&env(), 4, None, from_ref(&asked), &mut out);
        assert_eq!(d.dependencies(1).len(), 1);
        d.keep_settings(&env(), 5, None, from_ref(&first), &mut out);
    }
    // A follow whose repository facts are unavailable must not hide the dependencies.
    restore(
        &mut d,
        &item(12, 1, 1, Edit::Set(SizedValue { value: Value::Follow(settings::follow()), size: 128 })),
        SettingSlot::Change,
    );
    let Document::Follows(view) = d
        .document(follows_subject(1), jig_domain_people::ApplicationScope::Project(1), 1, env().wall, &LIMITS)
        .unwrap()
    else {
        panic!("dependencies despite missing repository facts")
    };
    assert!(view.follows.is_empty());
    assert_eq!(view.dependencies.len(), 2);
    d.keep_proposal_settings(8, from_ref(&second), &mut out);
    d.erase_project_settings(1, &mut out);
    assert!(d.dependencies(1).is_empty());
    for (key, _) in &d.setting_rows {
        assert_ne!(key.kind, 13, "all slots erased: proposal, current and history");
    }
}

#[test]
fn landing_removals_and_resets_need_no_value_judgement() {
    for (kind, value) in [(4, Value::Landing), (5, Value::Gates)] {
        let mut d = domain();
        d.give_settings_defaults(Box::new([Stock {
            kind,
            scope: 1,
            number: 1,
            value: SizedValue { value: value.clone(), size: 32 },
        }]));
        let set = item(kind, 1, 1, Edit::Set(SizedValue { value, size: 32 }));
        let Judged::Refuse(_) = d.judge_settings(&BOUNDS, from_ref(&set))[0] else { panic!("retired set is refused") };
        for (edit, restored) in [(Edit::Remove, RestoredEdit::Remove), (Edit::Reset, RestoredEdit::Reset)] {
            let asked = item(kind, 1, 1, edit);
            let answers = [
                d.judge_settings(&BOUNDS, from_ref(&asked)),
                d.restore_settings(
                    &BOUNDS,
                    7,
                    &[Restored { kind, scope: 1, number: 1, edit: restored }],
                    &mut Queue::uncapped(),
                ),
            ];
            for judged in answers {
                match judged[0] {
                    Judged::Accept { .. } | Judged::Same => {}
                    Judged::Refuse(ref why) => panic!("clear is always good: {why:?}"),
                }
            }
        }
    }
}

#[test]
fn limits_are_judged_kept_restarted_and_reset_to_empty() {
    let default = SizedValue { value: Value::Limits(Box::new([])), size: 2 };
    let mut d = domain();
    d.give_settings_defaults(Box::new([Stock { kind: 22, scope: 0, number: 1, value: default.clone() }]));
    assert_eq!(d.setting(22, 0, 1), Some(&default));
    let value = SizedValue {
        value: Value::Limits(Box::new([jig_domain_core_vocabulary::settings::Override {
            name: b"forge.entries".as_slice().into(),
            value: 16,
            reason: b"dev's outbox".as_slice().into(),
        }])),
        size: 40,
    };
    let asked = item(22, 0, 1, Edit::Set(value.clone()));
    assert_eq!(d.judge_settings(&BOUNDS, from_ref(&asked)).as_ref(), &[Judged::Accept { size: 40, charter: None }]);
    let mut out = Queue::uncapped();
    d.keep_settings(&env(), 2, None, from_ref(&asked), &mut out);
    assert_eq!(out.pop(), Some(save(&item(22, 0, 1, Edit::Set(default.clone())), SettingSlot::Replaced(2))));
    assert_eq!(out.pop(), Some(save(&asked, SettingSlot::Change)));
    assert_eq!(d.setting(22, 0, 1), Some(&value));
    let mut restarted = domain();
    for (&key, edit) in &d.setting_rows {
        restore(&mut restarted, &item(key.kind, key.scope, key.number, edit.clone()), key.slot);
    }
    restarted.give_settings_defaults(Box::new([Stock { kind: 22, scope: 0, number: 1, value: default.clone() }]));
    outputs(&mut restarted, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    assert_eq!(restarted.setting(22, 0, 1), Some(&value));
    let reset = item(22, 0, 1, Edit::Reset);
    assert_eq!(
        restarted.judge_settings(&BOUNDS, from_ref(&reset)).as_ref(),
        &[Judged::Accept { size: 2, charter: None }]
    );
    restarted.keep_settings(&env(), 3, None, from_ref(&reset), &mut out);
    assert_eq!(restarted.setting(22, 0, 1), Some(&default));
}

#[test]
fn a_revision_read_takes_the_value_before_its_next_overwrite() {
    let project_triager = |owner| {
        let value = Value::ProjectTriager(crate::settings::ProjectTriager { owner });
        SizedValue { value, size: 1 }
    };
    let earlier = project_triager(crate::settings::AreaOwner::Role(0));
    let later = project_triager(crate::settings::AreaOwner::Charter(2));
    let mut d = stocked();
    for (revision, value) in [(2, &earlier), (3, &later)] {
        let asked = item(15, 1, 1, Edit::Set(value.clone()));
        d.keep_settings(&env(), revision, None, from_ref(&asked), &mut Queue::uncapped());
    }
    for (revision, expected) in [(2, &earlier), (3, &later), (4, &later)] {
        assert_eq!(d.revision_setting(15, 1, 1, revision), Some(expected), "revision {revision}");
    }
    // A reset leaves no current value, yet the revision that set one still reads it.
    d.keep_settings(&env(), 4, None, &[item(15, 1, 1, Edit::Reset)], &mut Queue::uncapped());
    assert_eq!(d.revision_setting(15, 1, 1, 3), Some(&later));
    assert_eq!(d.revision_setting(15, 1, 1, 4), None);
}

#[test]
fn a_run_confinement_list_is_kept_sorted_and_an_equal_list_in_another_order_is_the_same() {
    let list = |projects: &[u32]| SizedValue {
        value: Value::RunConfinement(projects.into()),
        size: 4 + 4 * u32::try_from(projects.len()).unwrap(),
    };
    let at = |edit| item(24, 0, 1, edit);
    let mut d = stocked();
    d.give_settings_defaults(Box::new([Stock { kind: 24, scope: 0, number: 1, value: list(&[]) }]));
    assert_eq!(d.run_confinement(), &[0_u32; 0]);
    let set = at(Edit::Set(list(&[2, 1])));
    assert_eq!(d.judge_settings(&BOUNDS, from_ref(&set)).as_ref(), &[Judged::Accept { size: 12, charter: None }]);
    d.keep_settings(&env(), 2, None, from_ref(&set), &mut Queue::uncapped());
    assert_eq!(d.run_confinement(), &[1, 2], "the kept list is in project order");
    for (projects, expected) in [
        (&[2, 1][..], Judged::Same),
        (&[1, 2][..], Judged::Same),
        (&[1][..], Judged::Accept { size: 8, charter: None }),
    ] {
        let again = at(Edit::Set(list(projects)));
        assert_eq!(d.judge_settings(&BOUNDS, from_ref(&again)).as_ref(), &[expected], "{projects:?}");
    }
    // A reset returns the default list, while the revision that set the list still reads it.
    d.keep_settings(&env(), 3, None, &[at(Edit::Reset)], &mut Queue::uncapped());
    assert_eq!(d.run_confinement(), &[0_u32; 0]);
    let Some(SizedValue { value: old, .. }) = d.revision_setting(24, 0, 1, 2) else {
        panic!("the revision that set the list")
    };
    assert_eq!(old, &Value::RunConfinement([1, 2].into()));
}

#[test]
fn erasing_a_project_erases_each_of_its_kinds_and_leaves_the_deployments_and_others() {
    use crate::settings::{AreaOwner, ProjectTriager, StatusAgent};
    const OTHER: u32 = 2;
    // Each kind a project holds, with a value of its shape; the retired ones are kept as restored rows.
    let triager = Value::ProjectTriager(ProjectTriager { owner: AreaOwner::Role(0) });
    let status = Value::StatusAgent(StatusAgent { on: true });
    let rows = [
        (2, rule(false).value),
        (4, Value::Landing),
        (5, Value::Gates),
        (6, Value::Questions),
        (7, Value::Ways),
        (15, triager),
        (23, status),
    ];
    let mut d = stocked();
    for (kind, value) in &rows {
        for scope in [1, OTHER] {
            let kept = item(*kind, scope, 1, Edit::Set(SizedValue { value: value.clone(), size: 1 }));
            restore(&mut d, &kept, SettingSlot::Change);
            restore(&mut d, &kept, SettingSlot::Replaced(2));
        }
    }
    let deployment = item(1, 0, 2, Edit::Set(rule(true)));
    restore(&mut d, &deployment, SettingSlot::Change);
    let mut out = Queue::uncapped();
    d.erase_project_settings(1, &mut out);
    for (key, _) in &d.setting_rows {
        assert_ne!(key.scope, 1, "{key:?} of the erased project remains");
    }
    for (kind, _) in &rows {
        for slot in [SettingSlot::Change, SettingSlot::Replaced(2)] {
            assert!(
                d.setting_rows.contains_key(&SettingKey { kind: *kind, scope: OTHER, number: 1, slot }),
                "kind {kind} of another project stays"
            );
        }
    }
    assert_eq!(d.setting_rows.get(&key(&deployment, SettingSlot::Change)), Some(&deployment.edit));
    assert_eq!(out.len(), u32::try_from(rows.len() * 2).unwrap(), "one erase for each row of the project");
}
