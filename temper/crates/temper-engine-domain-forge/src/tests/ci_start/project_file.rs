//! The home's rules and landing are taken at different times (temper/docs/design/domain/landing-settings.md, 1.5).
use super::*;
use crate::settings::{Asked, Flakes, Held, LandingRule, LandingWait, LandingWay, stock_project_rule};
use temper_engine_domain_forge_landing::Combine;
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
const STORED_IDLE: u32 = 10_800;
const SOURCE: (u64, api::Commit) = (STAMP, TIP);
const TURN_REFUSAL: &[u8] = b"by: turn needs prepare job kind 1";

fn kind_four() -> ProjectLanding {
    ProjectLanding {
        combine_main: Combine::Squash,
        combine_other: Combine::Merge,
        copy_idle_ask_seconds: STORED_IDLE,
        ..ProjectLanding::default()
    }
}

fn kind_two() -> Stored {
    setting(2, Value::Rule(stock_project_rule()))
}

fn home_file(body: &[u8]) -> Stored {
    Stored::DotTemperRevision(DotTemperRevision {
        project: PROJECT,
        number: STAMP,
        home: REPO,
        commit: Some(TIP),
        method: true,
        delivery_hook: false,
        files: Box::new([DotTemperFile { path: LANDING_TOML.into(), bytes: body.into() }]),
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
    for record in
        [kind_two(), setting(4, Value::Landing(kind_four()))].into_iter().chain(ci.map(|ci| revision(Some(ci))))
    {
        step(&mut d, &clock, Event::Restore { record }, &mut Queue::uncapped());
    }
    d
}

fn held_rule(ci: bool) -> Held {
    Held { scope: PROJECT, number: 1, rule: LandingRule { ci, ..stock_project_rule() } }
}

#[test]
fn start_takes_the_file_with_kind_fours_carried_fields() {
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
        ..kind_four()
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
    assert_eq!(d.landing_settings(PROJECT), Some(&kind_four()));
    assert_eq!(d.landing_rules(PROJECT).as_ref(), [held_rule(true)]);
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
    assert_eq!(d.landing_settings(PROJECT), Some(&kind_four()));
    assert_eq!(d.landing_rules(PROJECT).as_ref(), [held_rule(true)]);
    assert!(d.temper_dir_sign_off_in_force(PROJECT));
}

#[test]
fn start_without_a_file_has_no_file_in_force() {
    let mut d = restored(&LIMITS, None, None);
    let out = start(&mut d, &env());
    assert_eq!(d.landing_settings(PROJECT), Some(&kind_four()));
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
fn a_read_moves_rules_before_its_landing_takes_effect() {
    let mut w = World::new(19, Vec::new());
    let mut stored = vec![kind_two(), setting(4, Value::Landing(kind_four()))];
    w.restart_rows(&stored);
    w.settle();
    let tip = w.advance(LANDING_TOML, HOME_FILE);
    w.trigger(Some(tip));
    w.settle();
    let saved = w.saved.last().expect("landing file saved").clone();
    let expected = (saved.number, tip);
    assert_eq!(w.d.landing_rules(PROJECT).as_ref(), [held_rule(false)]);
    assert_eq!(w.d.file_landing_rules(PROJECT), Some(([held_rule(false)].as_slice(), tip)));
    assert_eq!(w.d.landing_settings(PROJECT), Some(&kind_four()));
    assert_eq!(w.d.landing_file_in_force(PROJECT), None);

    stored.push(Stored::DotTemperRevision(saved));
    w.restart_rows(&stored);
    assert_eq!(w.d.landing_settings(PROJECT).expect("landing in force").batch, FILE_BATCH);
    assert_eq!(w.d.landing_file_in_force(PROJECT), Some(expected));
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
fn an_omitted_rule_takes_stock_not_the_stored_override() {
    let mut d = restored(&LIMITS, Some(NO_RULES), None);
    outputs(&mut d, Event::Restore { record: setting(2, Value::Rule(held_rule(false).rule)) });
    start(&mut d, &env());
    assert_eq!(d.landing_rules(PROJECT).as_ref(), [held_rule(true)]);
}
