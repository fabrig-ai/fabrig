//! The home's rules and landing are taken together.
use super::*;
use crate::settings::{
    Asked, Flakes, Held, LandingRule, LandingWait, LandingWay, ProjectLanding, RuleGate, stock_project_rule,
};
use temper_protocol_temper_dir::LANDING_TOML;

// A rule with a different CI requirement from stock, and a landing at LIMITS.landing_members.
const HOME_FILE: &[u8] = b"format = 1\n[[rules]]\npattern = { segments = ['branch'], last = 'open', value = '' }\n\
    enforce = true\nci = false\nup_to_date = true\n\
    gates = [{ number = 1, blocking = true, freshness = 'clean' }]\n\
    [landing]\nbatch = 2\nsign_off = false\nflakes = 'none'\ngate_timeout_ms = 60000\n\
    tier_retries = 4\nwait = 'landed'\ncopy_idle_ask_seconds = 7200\n";
const TURN_FILE: &[u8] = b"[landing]\nby = 'turn'\nsign_off = false\n";
const NO_RULES: &[u8] = b"format = 1\n";
const ONE_MEMBER: Limits = Limits { landing_members: 1, ..LIMITS };
const FILE_BATCH: u16 = 2;
const FILE_TIMEOUT: Duration = Duration::from_secs(60);
const FILE_TIER_RETRIES: u8 = 4;
const FILE_IDLE: u32 = 7200;
const SOURCE: (u64, api::Commit) = (STAMP, TIP);
const TURN_REFUSAL: &[u8] = b"by: turn needs prepare job kind 1";

pub(crate) fn home_file(body: &[u8]) -> Stored {
    Stored::DotTemperRevision(DotTemperRevision {
        project: PROJECT,
        number: STAMP,
        home: REPO,
        commit: Some(TIP),
        method: true,
        delivery_hook: false,
        files: Box::new([DotTemperFile { path: LANDING_TOML.into(), bytes: body.into() }]),
        roles: Box::default(),
        observed: STAMP,
        refused: None,
    })
}

fn restored(limits: &Limits, file: Option<&[u8]>, ci: Option<&[u8]>) -> Domain {
    restored_with_home(limits, file.map(home_file), ci)
}

fn restored_with_home(limits: &Limits, home: Option<Stored>, ci: Option<&[u8]>) -> Domain {
    let mut d = stored_config(limits, adopted(), home);
    let clock = env().with(*limits);
    if let Some(ci) = ci {
        step(&mut d, &clock, Event::Restore { record: revision(Some(ci)) }, &mut Queue::uncapped());
    }
    d
}

fn held_rule(ci: bool) -> Held {
    let [main, _goal] = stock_project_rule();
    Held {
        scope: PROJECT,
        number: 1,
        rule: LandingRule {
            ci,
            gates: Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Clean }]),
            pattern: GatePattern { last: GateLast::Open(Box::default()), ..main.pattern },
            ..main
        },
    }
}

#[test]
fn start_takes_the_file_with_stock_for_omitted_fields() {
    let mut d = restored(&LIMITS, Some(HOME_FILE), None);
    start(&mut d, &env());
    let taken = ProjectLanding {
        batch: FILE_BATCH,
        temper_dir_sign_off: false,
        flakes: Some(Flakes::Never),
        gate_timeout_ms: FILE_TIMEOUT.as_millis(),
        tier_retries: FILE_TIER_RETRIES,
        wait: LandingWait::Landed,
        copy_idle_ask_seconds: FILE_IDLE,
        ..ProjectLanding::default()
    };
    assert_eq!(d.landing_settings(PROJECT), Some(&taken));
    assert_eq!(d.train_batch(REPO, MAIN), FILE_BATCH);
    assert_eq!(d.landing_way(PROJECT), LandingWay::Queue);
    assert_eq!(d.landing_rules(PROJECT).as_ref(), [held_rule(false)]);
    assert!(!d.temper_dir_sign_off_in_force(PROJECT));
    assert_eq!(d.landing_file_in_force(PROJECT), Some(SOURCE));
}

#[test]
fn a_file_past_a_lowered_batch_warns_and_falls_back() {
    let mut d = restored(&ONE_MEMBER, Some(HOME_FILE), None);
    let out = start(&mut d, &env().with(ONE_MEMBER));
    assert_eq!(d.landing_file_in_force(PROJECT), None);
    assert_eq!(d.file_landing_rules(PROJECT), None);
    assert_eq!(d.landing_settings(PROJECT), Some(&ProjectLanding::default()));
    assert_eq!(d.landing_rules(PROJECT).as_ref(), Held::stock_project(PROJECT));
    let fault = b".temper/landing.toml:9: `batch`: 2 is past this deployment's forge.landing_members, 1";
    let InForce::Stock(cause) = d.temper_in_force(PROJECT) else { panic!("the home tree did not read") };
    assert_eq!((cause.commit, cause.words.as_ref()), (TIP, fault.as_slice()));
    let expected =
        [b"org/repo: .temper/landing.toml at abababababab is not taken at this start: ".as_slice(), fault].concat();
    assert_eq!(warnings(&out), [expected.as_slice()]);
}

#[test]
fn stock_does_not_take_landing_from_a_refused_tree() {
    let Stored::DotTemperRevision(mut row) = home_file(HOME_FILE) else { unreachable!("home revision fixture") };
    row.files = Box::new([
        row.files[0].clone(),
        DotTemperFile {
            path: b".temper/ways.toml".as_slice().into(),
            bytes: b"offer = ['missing']\n".as_slice().into(),
        },
    ]);
    let mut d = restored_with_home(&LIMITS, Some(Stored::DotTemperRevision(row)), None);
    start(&mut d, &env());

    assert_eq!(d.landing_file_in_force(PROJECT), None);
    assert_eq!(d.landing_settings(PROJECT), Some(&ProjectLanding::default()));
    assert_eq!(d.landing_rules(PROJECT).as_ref(), Held::stock_project(PROJECT));
    assert!(d.temper_dir_sign_off_in_force(PROJECT));
}

#[test]
fn start_without_a_file_has_no_file_in_force() {
    let mut d = restored(&LIMITS, None, None);
    let out = start(&mut d, &env());
    assert_eq!(d.landing_settings(PROJECT), Some(&ProjectLanding::default()));
    assert_eq!(d.landing_file_in_force(PROJECT), None);
    let expected: [&[u8]; 0] = [];
    assert_eq!(warnings(&out), expected);
}

#[test]
fn start_refuses_turn_when_the_prepare_job_is_unavailable() {
    let mut d = restored(&LIMITS, Some(TURN_FILE), None);
    d.give_file_turn_refusal(Some(TURN_REFUSAL.into()));
    let out = start(&mut d, &env());
    assert_eq!(d.landing_way(PROJECT), LandingWay::Queue);
    assert_eq!(d.landing_file_in_force(PROJECT), None);
    let expected = b"org/repo: .temper/landing.toml at abababababab is not taken at this start: \
        by: turn needs prepare job kind 1";
    assert_eq!(warnings(&out), [expected.as_slice()]);
}

#[test]
fn a_home_revision_moves_the_rules_and_sizes_the_next_train() {
    const ONE: &[u8] = b"[landing]\nby = 'turn'\nbatch = 1\n";
    const TWO: &[u8] = b"[landing]\nby = 'turn'\nbatch = 2\n";
    let mut w = World::with_branch(19, vec![file(LANDING_TOML, ONE)], MAIN, env());
    w.restart_repository_rows(vec![Stored::Repository(adopted_row(REPO, true))]);
    w.settle();
    let units = [20, 21].map(|task| {
        let mut row = fixtures::opening_row();
        row.task = task;
        row.base = MAIN.into();
        row.change.way = LandingWay::Turn;
        w.event(Event::Restore { record: Stored::Change(Box::new(row)) });
        WaitingUnit { task, changes: Box::new([task]), refused: false }
    });
    assert_eq!(w.d.select_waiting(REPO, MAIN, &units).take.as_ref(), [0]);

    let tip = w.push(MAIN, LANDING_TOML, TWO);
    w.trigger_on(MAIN, Some(tip));
    w.settle();
    let saved = w.saved.last().expect("landing file saved");
    assert_eq!(w.d.landing_file_in_force(PROJECT), Some((saved.number, tip)));
    form_two(&mut w.d, &units);

    let tip = w.push(MAIN, LANDING_TOML, HOME_FILE);
    w.trigger_on(MAIN, Some(tip));
    w.settle();
    assert_eq!(w.d.file_landing_rules(PROJECT), Some(([held_rule(false)].as_slice(), tip)));
    assert_eq!(w.d.landing_settings(PROJECT).expect("landing in force").wait, LandingWait::Landed);
}

fn form_two(d: &mut Domain, units: &[WaitingUnit]) {
    let selection = d.select_waiting(REPO, MAIN, units);
    assert_eq!(selection.take.as_ref(), [0, 1]);
    let mut train = landing_routes::member_landing_row(61, Box::new([]));
    train.landing.members = selection
        .take
        .iter()
        .map(|&index| {
            d.forming_member(units[usize::try_from(index).expect("member index")].task, LIMITS.gates)
                .expect("registered member")
        })
        .collect();
    outputs(d, Event::Landing { row: train });
    assert_eq!(d.landing(61).expect("next train formed").landing.members.len(), 2);
}

#[test]
fn the_home_file_supplies_the_next_use_of_landing_policy() {
    use crate::settings::RepairSettings;
    let mut d = restored(&LIMITS, None, None);
    start(&mut d, &env());
    outputs(&mut d, Event::CatchUp);
    fixtures::connect(&mut d);
    assert!(d.project_checks_can_flake(PROJECT));
    assert!(d.temper_dir_sign_off_in_force(PROJECT));
    assert_eq!(d.project_repairs(PROJECT).unwrap_err().as_ref(), b"repairs are off in project 5");
    let before = fixtures::opening_row();
    let first = before.task;
    outputs(&mut d, Event::Change { row: before });
    assert!(!d.change_waits_landed(first));
    let repairs = RepairSettings { goals: 2, attempts: 2, deadline_ms: 86_400_000 };
    check_temper_dir::take_landing_file(&mut d, [20; 32], b"[landing]\nby = 'turn'\nbatch = 2\nlanding_attempts = 1\nsign_off = false\nflakes = 'none'\nwait = 'landed'\nrepairs = { repair_goals = 2, repair_attempts = 2, repair_deadline_ms = 86400000 }\n");
    assert!(!d.project_checks_can_flake(PROJECT));
    assert_eq!(d.landing_settings(PROJECT).expect("landing attempts in force").landing_attempts, 1);
    assert!(!d.temper_dir_sign_off_in_force(PROJECT));
    assert_eq!(d.project_repairs(PROJECT).expect("repairs in force").goals, repairs.goals);
    let mut after = fixtures::opening_row();
    after.task += 1;
    after.change.task = after.task;
    let second = after.task;
    outputs(&mut d, Event::Change { row: after });
    assert!(!d.change_waits_landed(first), "the first change keeps waiting for clearance");
    assert!(d.change_waits_landed(second), "a new change waits only for landing");
    let mut third = fixtures::opening_row();
    third.task = second + 1;
    third.change.task = third.task;
    outputs(&mut d, Event::Change { row: third });
    let units = [second, second + 1].map(|task| WaitingUnit { task, changes: Box::new([task]), refused: false });
    form_two(&mut d, &units);
}

#[test]
fn a_ci_gate_inherits_the_home_files_try() {
    let mut d = restored(&LIMITS, Some(HOME_FILE), Some(GATE_A.as_bytes()));
    start(&mut d, &env());
    assert_eq!(gates(&d), [ALPHA]);
    assert_eq!(d.in_force_gate_tries(PROJECT, REPO, 0).1, FILE_TIMEOUT);
    assert_eq!(
        d.after_landing(PROJECT).expect("landing settings in force").verdict.retries,
        u32::from(FILE_TIER_RETRIES)
    );
}

#[test]
fn resetting_kind_four_keeps_the_files_copy_idle_time() {
    let mut d = restored(&LIMITS, Some(HOME_FILE), None);
    start(&mut d, &env());
    d.keep_settings(
        &env(),
        1,
        None,
        &[Asked { kind: 4, scope: PROJECT, number: 1, edit: Edit::Reset }],
        &mut Queue::uncapped(),
    );
    assert_eq!(d.copy_idle_ask_seconds(PROJECT), FILE_IDLE);
}

#[test]
fn retired_landing_rows_leave_the_stock_policy_in_force_at_start() {
    let mut d = restored(&LIMITS, None, None);
    let [main, goal] = stock_project_rule();
    let retired = [
        setting(2, Value::Rule(LandingRule { ci: false, up_to_date: false, pull_request: false, ..main.clone() })),
        setting(4, Value::Landing),
        setting(5, Value::Gates),
    ];
    for record in retired {
        step(&mut d, &env(), Event::Restore { record }, &mut Queue::uncapped());
    }
    start(&mut d, &env());
    assert_eq!(d.landing_way(PROJECT), LandingWay::Queue);
    assert_eq!(d.train_batch(REPO, MAIN), 1);
    assert!(d.temper_dir_sign_off_in_force(PROJECT));
    assert!(d.repository_gates(PROJECT, REPO).is_none());

    let repository = d.repository(REPO).expect("restored repository");
    for (branch, requires_pull) in [(MAIN, true), (b"temper/1/g1".as_slice(), false)] {
        let requires = d.held_requires(repository, branch, Touched::UNKNOWN);
        assert_eq!(
            (requires.pull_request, requires.ci, requires.up_to_date),
            (requires_pull, requires_pull, requires_pull)
        );
        assert!(d.held_gates(&LIMITS, repository, branch, Touched::UNKNOWN).expect("valid branch").is_empty());
    }
    let rules = d.landing_rules(PROJECT);
    assert_eq!(rules.len(), 2, "only the main and goal rules are in force");
    for (number, stock) in [(1, main), (2, goal)] {
        let held =
            rules.iter().find(|held| held.scope == PROJECT && held.number == number).expect("the stock rule survives");
        assert_eq!(held.rule.pattern, stock.pattern);
        assert!(held.rule.enforce && held.rule.approvals.is_empty() && held.rule.sets.is_empty());
    }
}

#[test]
fn an_omitted_rule_takes_stock_not_the_stored_override() {
    let mut d = restored(&LIMITS, Some(NO_RULES), None);
    outputs(&mut d, Event::Restore { record: setting(2, Value::Rule(held_rule(false).rule)) });
    start(&mut d, &env());
    assert_eq!(d.landing_rules(PROJECT).as_ref(), Held::stock_project(PROJECT));
}
