//! Journal barriers and cold starts (jig/docs/design/domain/engine/restart.md).
use super::{
    Domain, Env, Event, Limits, ObservabilityOutput, Output, Store, core, fixture, infrastructure, observability, step,
    take,
};
use crate::{Key, Range, Record, Write};
use core::engine::{Peer, Resume, application, store};
use core::start::Phase;
use jig_domain_core::test_access;
use skein_lib::{List, Map, Token};

pub(super) fn page(load: Token, items: Box<[store::Item]>, next: Option<store::Cursor>) -> Event {
    Event::Jig(core::Event::Store(store::In::Loaded {
        load,
        result: store::Answer::Rows(store::Rows::Start { items, next }),
    }))
}

pub(super) fn switched() -> Event {
    Event::Jig(core::Event::Store(store::In::Switched))
}

pub(super) fn load_range(output: &Output) -> Option<Range> {
    if let Output::Infrastructure(infrastructure::Held::LoadRestore) = output {
        return Some(Range::Infrastructure);
    }
    if let Output::Observability(ObservabilityOutput::Held(observability::Held::LoadRestore)) = output {
        return Some(Range::Observability);
    }
    None
}

pub(super) fn empty_connector(range: Range) -> Event {
    match range {
        Range::Infrastructure => Event::Infrastructure(infrastructure::Event::RestoreDone),
        Range::Observability => Event::Observability(observability::Event::RestoreDone),
    }
}

pub(super) fn load_core(domain: &mut Domain, env: &Env<Limits>) -> Token {
    step(domain, env, Event::Jig(core::Event::Store(store::In::Opened { pending: false })));
    let outputs = take(domain, env);
    let [
        Output::Jig(Peer::Application(application::Out::Start { phase: Some(Phase::LoadCore) })),
        Output::Jig(Peer::Store(store::Out::Load { load, range: store::Range::Start { ranges, after: None } })),
    ] = outputs.as_ref()
    else {
        panic!("the start asks for the core first: {outputs:?}")
    };
    assert_eq!(ranges.as_ref(), core::RestoreRange::LIVE);
    assert_eq!(domain.start_phase(), Some(Phase::LoadCore));
    *load
}

fn take_without_start(domain: &mut Domain, env: &Env<Limits>) -> Box<[Output]> {
    let outputs = take(domain, env);
    let mut kept = List::with_capacity(u32::try_from(outputs.len()).expect("bounded output count"));
    for output in outputs {
        if let Output::Jig(Peer::Application(application::Out::Start { .. })) = output {
            continue;
        }
        kept.push(output).expect("at most the original output count");
    }
    kept.into_boxed()
}

pub(super) fn settings_items(domain: &Domain) -> Box<[store::Item]> {
    let records =
        jig_test_profile::fixtures::initial_settings_current(test_access::core(&domain.engine).settings.current());
    let mut items = List::with_capacity(u32::try_from(records.len()).expect("fixture row count"));
    for row in records {
        items.push(store::Item::Record(row)).expect("one item per settings row");
    }
    items.into_boxed()
}

fn exact_charter_room() -> (Domain, Env<Limits>, u64) {
    let (config, mut limits) = super::fixture_configuration(1);
    let stock = Domain::new(config.clone(), &limits).unwrap();
    let charter = &config.core.defaults.charters[0];
    let models = core::settings::catalogue::entries(test_access::core(&stock.engine).settings.current());
    let bound = stock.charter_room.encoded_bound(charter, &models).unwrap();
    limits.charter_bytes = bound;
    (
        Domain::new(config, &limits).unwrap(),
        Env { limits, now: skein_lib::Time::ZERO, wall: skein_lib::Wall::EPOCH },
        bound,
    )
}

fn charter_overlay(short: bool) -> core::settings::Value {
    let mut overlay = core::settings::Overlay::empty();
    overlay.waiting = Some(skein_lib::Duration::from_secs(3));
    if !short {
        overlay.instructions = b"extra".as_slice().into();
    }
    core::settings::Value::Overlay(Box::new(overlay))
}

#[test]
fn a_charter_change_fits_before_it_can_apply() {
    use jig_domain_people as people;
    let (mut domain, env, room) = exact_charter_room();
    step(&mut domain, &env, Event::Jig(core::Event::Store(store::In::Opened { pending: false })));
    super::settle(&mut domain, &env);
    let identity = people::Identity {
        key: people::IdentityKey { provider: 0, subject: 7_u64.to_be_bytes().into() },
        login: b"person".as_slice().into(),
        name: b"Person".as_slice().into(),
    };
    step(
        &mut domain,
        &env,
        Event::Jig(core::Event::Party(core::engine::party::In::SignIn {
            reply_to: skein_lib::ReplyTo::new(Token::new(101)),
            identity,
            held: None,
            until: None,
        })),
    );
    let mut sign_in = None;
    for output in super::settle(&mut domain, &env) {
        if let Output::Jig(Peer::Party(core::engine::party::Out::Reply {
            reply: people::Reply::SignedIn { sign_in: session, .. },
            ..
        })) = output
        {
            sign_in = Some(session);
        }
    }
    let sign_in = sign_in.expect("owner sign-in");
    let setting = core::settings::Setting::Charter(1);
    for (key, short) in [(1_u8, true), (2, false)] {
        let against = test_access::core(&domain.engine).settings.current().newest();
        step(
            &mut domain,
            &env,
            Event::Jig(core::Event::Party({
                let change = Box::new(core::settings::Change {
                    against,
                    running: core::settings::Running::Stays,
                    items: Box::new([core::settings::Item {
                        setting,
                        edit: core::settings::Edit::Set(charter_overlay(short)),
                    }]),
                });
                core::engine::party::In::Act {
                    act: Box::new(jig_domain_contract::ops::Act::one(
                        jig_domain_contract::ops::Actor::Party {
                            reply: skein_lib::ReplyTo::new(Token::new(u64::from(key))),
                            sign_in,
                            key: [key; 16],
                        },
                        jig_domain_contract::requests::ApplicationScope::Deployment,
                        jig_domain_contract::ops::Op::ChangeSettings {
                            against: change.against,
                            digest: [key; 32],
                            projects: core::settings::application::projects(&change.items),
                        },
                    )),
                    carrying: Some(core::Carrying::Settings(change)),
                    models: Box::new([]),
                }
            })),
        );
        let outputs = super::settle(&mut domain, &env);
        if short {
            assert!(
                test_access::core(&domain.engine).settings.current().changed(setting),
                "fitting charter applied: {outputs:?}"
            );
            assert!(test_access::core(&domain.engine).settings.current().newest() > against);
        } else {
            let expected = jig_protocol_charter::Unfit { charter: 1, bound: Some(room + 7), room }.words();
            let mut refused = false;
            for output in &outputs {
                if let Output::Jig(Peer::Party(core::engine::party::Out::Reply {
                    reply: people::Reply::Refused(people::Refusal::Judged { at: 0, setting: named, why }),
                    ..
                })) = output
                {
                    assert_eq!((*named, why.as_ref()), (setting, expected.as_ref()));
                    refused = true;
                }
            }
            assert!(refused, "oversize charter refusal: {outputs:?}");
            assert_eq!(test_access::core(&domain.engine).settings.current().newest(), against);
        }
    }
}

#[test]
fn a_restored_charter_fits_before_the_start_leaves_load_core() {
    for short in [true, false] {
        let (mut domain, env, _) = exact_charter_room();
        let load = load_core(&mut domain, &env);
        let settings = settings_items(&domain);
        let mut rows = List::with_capacity(u32::try_from(settings.len() + 1).unwrap());
        for item in settings {
            rows.push(item).unwrap();
        }
        let setting = core::settings::Setting::Charter(1);
        rows.push(store::Item::Record(core::Record::Core(core::CoreRecord::Settings(
            core::settings::Record::Changed {
                setting,
                changed: core::settings::Changed { value: Some(charter_overlay(short)), revision: 1 },
            },
        ))))
        .unwrap();
        step(&mut domain, &env, page(load, rows.into_boxed(), None));
        let outputs = super::settle(&mut domain, &env);
        if short {
            assert!(domain.ready(), "fitting restore opens: {:?}, {outputs:?}", domain.start_failure());
            assert!(test_access::core(&domain.engine).settings.current().changed(setting));
        } else {
            assert!(!domain.ready());
            let [
                Output::Jig(Peer::Application(application::Out::Refused { phase: Phase::LoadCore, .. })),
                Output::Stop,
            ] = outputs.as_ref()
            else {
                panic!("oversize restore: {outputs:?}")
            };
            assert_eq!(
                domain.start_failure(),
                Some((
                    Phase::LoadCore,
                    core::start::Failure::Settings {
                        failure: core::settings::Failure { setting, fault: core::settings::Fault::Shape, detail: None },
                        changed: true,
                    }
                ))
            );
        }
    }
}

#[test]
fn the_seed_and_its_start_continuation_share_one_decision() {
    let (mut domain, env) = fixture();
    assert!(!domain.ready(), "the root must start before accepting work");
    let load = load_core(&mut domain, &env);
    step(&mut domain, &env, page(load, Box::new([]), None));
    let outputs = take_without_start(&mut domain, &env);
    let [Output::Commit { number, writes }] = outputs.as_ref() else { panic!("one seed commit") };
    assert!(!writes.is_empty());
    assert!(!domain.ready());
    assert!(take(&mut domain, &env).is_empty(), "the continuation waits for the seed");
    step(&mut domain, &env, Event::Store(Store::Committed { number: *number, fill: 0 }));
    let outputs = take_without_start(&mut domain, &env);
    let [Output::ToChild(event)] = outputs.as_ref() else { panic!("one durable seed continuation") };
    let Event::Jig(core::Event::Resume(resume)) = **event else { panic!("resume the engine's seed") };
    assert!(!domain.ready(), "a released continuation still needs its input");
    step(&mut domain, &env, Event::Jig(core::Event::Resume(resume)));
    assert_eq!(domain.start_phase(), Some(Phase::LoadInbox));
    let outputs = take_without_start(&mut domain, &env);
    let [Output::Jig(Peer::Store(store::Out::Load { .. }))] = outputs.as_ref() else {
        panic!("the inbox load follows the seed")
    };
}

#[test]
fn a_recorded_fit_failure_stops_at_its_start_phase() {
    use jig_domain_people as people;
    let (mut domain, mut env) = fixture();
    env.limits.engine.people.people = 1;
    let load = load_core(&mut domain, &env);
    let mut items = List::with_capacity(2);
    for number in [1_u64, 2] {
        items
            .push(store::Item::Record(core::Record::People(people::Stored::Person {
                number,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: number.to_le_bytes().into() },
                    login: b"person".as_slice().into(),
                    name: b"Person".as_slice().into(),
                },
            })))
            .expect("two identities");
    }
    step(&mut domain, &env, page(load, items.into_boxed(), None));
    let outputs = take_without_start(&mut domain, &env);
    let [Output::Jig(Peer::Application(application::Out::Refused { phase: Phase::LoadCore, .. })), Output::Stop] =
        outputs.as_ref()
    else {
        panic!("the recorded fit failure stops the root: {outputs:?}")
    };
    assert_eq!(domain.start_phase(), Some(Phase::LoadCore));
    assert_eq!(
        domain.start_failure(),
        Some((
            Phase::LoadCore,
            core::start::Failure::LiveSet {
                set: core::start::LiveSet::PeopleBound(people::RestoreBound::People),
                key: core::Key::People(people::Key::Person(2)),
                held: 2,
                limit: 1,
            }
        ))
    );
    assert!(!domain.ready());
    assert!(take(&mut domain, &env).is_empty());
}

#[test]
fn restoring_numbering_keeps_the_next_page_and_numbers_the_first_commit() {
    const COMMITS: u64 = 41;
    let (mut domain, env) = fixture();
    let load = load_core(&mut domain, &env);
    let mut header = test_access::core(&domain.engine).counters.deployment();
    header.commits = COMMITS;
    let cursor = store::Cursor { interval: 1, after: Box::from([7]) };
    step(
        &mut domain,
        &env,
        page(
            load,
            Box::new([store::Item::Record(core::Record::Core(core::CoreRecord::Deployment(header)))]),
            Some(store::Cursor { interval: cursor.interval, after: cursor.after.clone() }),
        ),
    );
    let outputs = take_without_start(&mut domain, &env);
    let [
        Output::Jig(Peer::Store(store::Out::Load {
            load: next,
            range: store::Range::Start { after: Some(after), .. },
        })),
    ] = outputs.as_ref()
    else {
        panic!("numbering must preserve the held page without a commit: {outputs:?}")
    };
    assert_ne!(*next, load);
    assert_eq!(*after, cursor);
    let items = settings_items(&domain);
    step(&mut domain, &env, page(*next, items, None));
    for _ in 0..16_u32 {
        let outputs = take_without_start(&mut domain, &env);
        match outputs.as_ref() {
            [Output::Jig(Peer::Store(store::Out::Load { load, range: store::Range::Start { after: None, .. } }))] => {
                step(&mut domain, &env, page(*load, Box::new([]), None));
            }
            [
                output @ (Output::Infrastructure(infrastructure::Held::LoadRestore)
                | Output::Observability(ObservabilityOutput::Held(observability::Held::LoadRestore))),
            ] => {
                step(&mut domain, &env, empty_connector(load_range(output).expect("connector restore request")));
            }
            [Output::Jig(Peer::Store(store::Out::Switch))] => step(&mut domain, &env, switched()),
            [Output::Commit { number, writes }] => {
                assert_eq!(*number, COMMITS + 1);
                let mut wires = false;
                for write in writes {
                    wires |= *write == Write::Wires;
                }
                assert!(wires);
                return;
            }
            other => panic!("unexpected start output: {other:?}"),
        }
    }
    panic!("the first commit must leave");
}

#[test]
fn a_crash_after_the_wires_commit_starts_afresh_and_reaches_open() {
    let (original, env) = fixture();
    let mut rows = Map::uncapped();
    let _abandoned = {
        let mut original = original;
        step(&mut original, &env, Event::Jig(core::Event::Store(store::In::Opened { pending: false })));
        let continuation = drive(&mut original, &env, &mut rows, true).expect("the durable Wires continuation");
        assert_eq!(original.start_phase(), Some(Phase::Wires));
        assert!(!original.ready());
        continuation
    };
    let (mut restarted, _) = fixture();
    step(&mut restarted, &env, Event::Jig(core::Event::Store(store::In::Opened { pending: false })));
    assert!(drive(&mut restarted, &env, &mut rows, false).is_none());
    assert!(restarted.ready());
    assert_eq!(restarted.start_phases.as_slice().first(), Some(&Phase::LoadCore));
    assert_eq!(restarted.start_phases.as_slice().last(), Some(&Phase::Open));
}

#[test]
fn a_rehearsing_snapshot_stops_before_switch_while_a_normal_start_switches() {
    let (mut original, env) = fixture();
    let mut rows = Map::uncapped();
    step(&mut original, &env, Event::Jig(core::Event::Store(store::In::Opened { pending: false })));
    assert!(drive(&mut original, &env, &mut rows, false).is_none());
    assert!(original.ready());
    let snapshot = rows.clone();

    let (mut rehearsal, _) = fixture();
    step(&mut rehearsal, &env, Event::Jig(core::Event::Store(store::In::Opened { pending: false })));
    assert!(drive_start(&mut rehearsal, &env, &mut rows, false, true).is_none());
    assert_eq!(rehearsal.start_phase(), Some(Phase::Switch));
    assert_eq!(rehearsal.start_failure(), None);
    assert!(!rehearsal.ready());
    assert!(rows.iter().eq(snapshot.iter()), "a rehearsal makes no start mark");
    assert!(take(&mut rehearsal, &env).is_empty(), "no effect follows an unanswered switch");

    let (mut restarted, _) = fixture();
    step(&mut restarted, &env, Event::Jig(core::Event::Store(store::In::Opened { pending: false })));
    assert!(drive(&mut restarted, &env, &mut rows, false).is_none());
    assert!(restarted.ready());
    assert_eq!(restarted.start_phase(), None);
}

/// Serve an empty application's durable snapshot, cutting only after Wires.
pub(super) fn drive(domain: &mut Domain, env: &Env<Limits>, rows: &mut Map<Key, Record>, cut: bool) -> Option<Resume> {
    drive_start(domain, env, rows, cut, false)
}

fn drive_start(
    domain: &mut Domain,
    env: &Env<Limits>,
    rows: &mut Map<Key, Record>,
    cut: bool,
    stop_before_switch: bool,
) -> Option<Resume> {
    let mut wires = false;
    for _ in 0..64_u32 {
        for output in take(domain, env) {
            match output {
                Output::Jig(Peer::Store(store::Out::Load {
                    load,
                    range: store::Range::Start { ranges, after: None },
                })) => {
                    let mut items = List::with_capacity(rows.len());
                    for range in ranges {
                        for (key, row) in &*rows {
                            if let Key::Core(key) = key
                                && let Record::Core(row) = row
                                && range.admits(key)
                            {
                                items.push(store::Item::Record(row.clone())).expect("each row belongs to one interval");
                            }
                        }
                    }
                    step(domain, env, page(load, items.into_boxed(), None));
                }
                output @ (Output::Infrastructure(infrastructure::Held::LoadRestore)
                | Output::Observability(ObservabilityOutput::Held(observability::Held::LoadRestore))) => {
                    step(domain, env, empty_connector(load_range(&output).expect("connector restore request")));
                }
                Output::Jig(Peer::Store(store::Out::Switch)) => {
                    if stop_before_switch {
                        return None;
                    }
                    step(domain, env, switched());
                }
                Output::Commit { number, mut writes } => {
                    for _ in 0..writes.len() {
                        match writes.pop().expect("snapshot transaction writes") {
                            Write::Save(row) => {
                                let _previous = rows.insert(row.key(), row).unwrap();
                            }
                            Write::Erase(key) => {
                                let _previous = rows.remove(&key);
                            }
                            Write::Wires => wires = true,
                            Write::DropHistory { .. } | Write::Output { .. } | Write::DropTranscript { .. } => {
                                panic!("start preserves transcripts")
                            }
                            Write::CopySettingsRevision(_) => panic!("unchanged settings"),
                        }
                    }
                    step(domain, env, Event::Store(Store::Committed { number, fill: 0 }));
                    assert!(!cut || !domain.ready(), "Wires release precedes Open");
                }
                Output::ToChild(child) => {
                    if let Event::Jig(core::Event::Resume(continuation)) = *child
                        && wires
                        && cut
                    {
                        return Some(continuation);
                    }
                    step(domain, env, *child);
                }
                Output::Jig(Peer::Account(_) | Peer::Application(application::Out::Start { .. })) => {}
                other @ (Output::ApplicationDocument { .. }
                | Output::Application { .. }
                | Output::Jig(_)
                | Output::Observability(_)
                | Output::Infrastructure(_)
                | Output::Stop) => panic!("an empty start only loads and commits: {other:?}"),
            }
        }
        if domain.ready() {
            return None;
        }
    }
    panic!("the finite start did not finish");
}
