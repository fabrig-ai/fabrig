//! Application settings are judged and kept by their connectors.
use crate::engine::{Peer, Request};
use crate::settings::{Kind, KindScope};
use crate::tests::new_core;
use crate::tests::*;
use jig_domain_contract as contract;

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::wildcard_enum_match_arm,
    reason = "unit proof skips the two settings notifications and compares the other Debug outputs"
)]
fn declared_kinds_with_defaults_preserve_start_outputs_and_save_each_connector() {
    for seed in [0, 1, u64::MAX] {
        let limits = limits();
        let configured = Config {
            kinds: Box::new([Kind {
                number: 1,
                scope: KindScope::Project,
                connector: 2,
                value_bytes: 64,
                per_scope: 4,
                charters: 1,
            }]),
            ..config(seed)
        };
        let mut declared = new_core(configured, &limits).unwrap();
        let mut empty = new_core(config(seed), &limits).unwrap();
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let action = declared.start_begin(false, env.wall);
        assert!(
            connector_step(
                &mut declared,
                &env,
                2,
                contract::Up::Settings(contract::settings::Up::Defaults {
                    defaults: Box::default(),
                    dropped: Box::new([])
                }),
            )
            .is_empty()
        );
        let mut declared_outputs = finish_started(&mut declared, &env, action);
        let mut without_settings_asks = Queue::uncapped();
        let mut saves = 0_u32;
        let mut notifications = 0_u32;
        while let Some(request) = declared_outputs.pop() {
            match request {
                Output::Port(Request::Ask(
                    contract::Connector(2),
                    contract::Ask::Settings(contract::settings::Ask::SaveDefaults { revision }),
                )) => {
                    assert_eq!(revision, Some(1));
                    saves += 1;
                }
                Output::Port(Request::Ask(
                    contract::Connector(2),
                    contract::Ask::Settings(contract::settings::Ask::Revision { facts }),
                )) => {
                    assert_eq!(saves, 1, "notification follows saving defaults");
                    assert_eq!(facts.against, declared.settings.current().newest());
                    notifications += 1;
                }
                other => without_settings_asks.push(other),
            }
        }
        assert_eq!((saves, notifications), (1, 1));
        let empty_outputs = finish_start(&mut empty, &env);
        assert!(!empty_outputs.is_empty(), "the start emits its writes and asks");
        assert_eq!(format!("{without_settings_asks:?}"), format!("{empty_outputs:?}"), "seed {seed}");
    }
}

use crate::settings::{self as s, application as app};

fn kind(number: u32, connector: u16) -> Kind {
    Kind { number, connector, scope: KindScope::Deployment, value_bytes: 8, per_scope: 2, charters: 1 }
}
fn setting(number: u32) -> s::Setting {
    s::Setting::Application { kind: 1, scope: 0, number }
}
fn item(number: u32, edit: s::Edit) -> s::Item {
    s::Item { setting: setting(number), edit }
}
fn set(number: u32) -> s::Item {
    item(number, s::Edit::Set(s::Value::Application(Box::from(b"value".as_slice()))))
}
fn accept(size: u32, charters: &[u32]) -> connector::Judged {
    connector::Judged::Accept { size, charters: charters.into() }
}
pub(super) fn application_core() -> (Core, Limits) {
    application_core_with(Box::new([kind(1, 2), kind(2, 2), kind(3, 3)]))
}
fn application_core_with(kinds: Box<[Kind]>) -> (Core, Limits) {
    let (old, mut limits) = core();
    limits.people.projects = 2;
    limits.people.requests = 16;
    let mut configured = config(41);
    configured.kinds = kinds;
    configured.connectors = Box::new([2, 3]);
    let mut core = seeded_core(configured, &limits).unwrap();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people };
    for record in [
        people::Stored::Person { number: 1, identity: old.people.identity(1).unwrap().clone() },
        people::Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()) },
        people::Stored::Roles {
            project: 0,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        },
        people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        },
    ] {
        people::step(&mut core.people, &env, people::Event::Restore { record }, &mut Queue::uncapped());
    }
    finish_people(&mut core.people, &env);
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    (core, limits)
}

/// The scripted root feeds every judge's answer before returning its gathered decision.
pub(super) fn change(
    core: &mut Core,
    limits: &Limits,
    items: Box<[s::Item]>,
    answers: Box<[Box<[connector::Judged]>]>,
) -> Box<[Output]> {
    let key = [u8::try_from(core.settings.current().newest()).unwrap(); 16];
    change_key(core, limits, items, answers, key)
}
fn change_key(
    core: &mut Core,
    limits: &Limits,
    items: Box<[s::Item]>,
    answers: Box<[Box<[connector::Judged]>]>,
    key: [u8; 16],
) -> Box<[Output]> {
    let previous = core.settings.current().newest();
    let mut events = Queue::uncapped();
    let event = {
        let change = Box::new(s::Change { against: previous, items, running: s::Running::Stays });
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(91)), sign_in: 10, key },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [u8::try_from(previous).unwrap(); 32],
                    projects: crate::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(Carrying::Settings(change)),
            models: Box::new([]),
        }
    };
    let mut script = answers.into_iter();
    let mut output = List::with_capacity(256);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits };
    let mut out = step(core, &env, event);
    loop {
        while let Some(request) = out.pop() {
            if let Output::Port(Request::Ask(
                contract::Connector(connector),
                contract::Ask::Settings(contract::settings::Ask::Judge { owner, revision, proposal, .. }),
            )) = &request
            {
                assert_eq!(core.settings.current().newest(), previous, "no change before all judges answer");
                assert_eq!(*revision, u64::from(previous.checked_add(1).unwrap()));
                assert_eq!(*proposal, None);
                events.push((
                    *connector,
                    contract::Up::Settings(contract::settings::Up::Judged {
                        owner: *owner,
                        judged: script.next().expect("scripted judge answer"),
                    }),
                ));
            }
            output.push(request).unwrap();
        }
        let Some((connector, up)) = events.pop() else { break };
        out = connector_step(core, &env, connector, up);
    }
    assert!(script.next().is_none(), "every scripted judge was asked: {output:?}");
    core.reclaim();
    output.into_boxed()
}
fn outcome(output: &[Output]) -> people::Outcome {
    let mut result = None;
    for request in output {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Party(crate::engine::party::Out::Reply { reply: people::Reply::Outcome(outcome), .. }) = held
        {
            assert!(result.is_none(), "one keyed answer");
            result = Some(outcome.clone());
        }
    }
    result.expect("keyed outcome")
}
fn kept(output: &[Output]) -> Box<[app::Item]> {
    let mut items = List::with_capacity(16);
    for request in output {
        if let Output::Port(Request::Ask(
            _,
            contract::Ask::Settings(contract::settings::Ask::Keep { revision, proposal, items: group, .. }),
        )) = request
        {
            assert!(*revision > 1);
            assert_eq!(*proposal, None);
            for item in group {
                items.push(item.clone()).unwrap();
            }
        }
    }
    items.into_boxed()
}
pub(super) fn committed_facts(output: &[Output], connector: u16, head: u32) -> &contract::settings::Facts {
    let mut saved = false;
    let mut told = None;
    for request in output {
        if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(s::Record::Revision {
            revision,
            history: false,
        }))))) = request
        {
            saved = revision.head.number == head;
        }
        if let Output::Port(Request::Ask(
            contract::Connector(owner),
            contract::Ask::Settings(contract::settings::Ask::Revision { facts }),
        )) = request
            && *owner == connector
        {
            assert!(saved, "notification follows the revision write");
            assert_eq!(facts.against, head);
            assert_eq!(facts.staged, None);
            assert!(told.replace(facts.as_ref()).is_none(), "one notification per connector");
        }
    }
    told.expect("connector was told the committed revision")
}

fn application_writes(output: &[Output]) -> u32 {
    let mut count = 0_u32;
    for request in output {
        if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(s::Record::Application {
            ..
        }))))) = request
        {
            count = count.checked_add(1).unwrap();
        }
    }
    count
}
fn assert_refused(core: &Core, output: &[Output], why: people::Refusal) {
    assert_eq!(outcome(output), people::Outcome::refused(why));
    assert_eq!(core.settings.current().newest(), 1);
    assert!(core.settings.current().applications.is_empty());
    assert!(kept(output).is_empty());
    assert_eq!(application_writes(output), 0);
    for request in output {
        if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(s::Record::Revision {
            ..
        }))))) = request
        {
            panic!("refused settings wrote a revision");
        }
    }
}

#[test]
fn application_set_is_judged_kept_and_recorded_without_its_bytes() {
    let (mut core, limits) = application_core();
    let out = change(&mut core, &limits, Box::new([set(1)]), Box::new([Box::new([accept(5, &[])])]));
    assert_eq!(outcome(&out), people::Outcome::SettingsChanged { revision: 2 });
    assert_eq!(
        kept(&out).as_ref(),
        &[app::Item { kind: 1, scope: 0, number: 1, edit: app::Edit::Set(Box::from(b"value".as_slice())) }]
    );
    assert_eq!(
        core.settings.current().applications.get(&setting(1)),
        Some(&app::State { follows: app::Follows::Changed { revision: 2 }, size: 5, charters: Box::default() })
    );
    assert_eq!(application_writes(&out), 1);
    assert!(!core.settings.current().changes.contains_key(&setting(1)));
    let mut saved = None;
    for request in &out {
        if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(s::Record::Revision {
            revision,
            history: false,
        }))))) = request
        {
            saved = Some(revision);
        }
    }
    let revision = saved.unwrap();
    assert!(revision.items.is_empty());
    assert_eq!(
        revision.applications.as_ref(),
        &[app::RevisionRecorded {
            kind: 1,
            scope: 0,
            number: 1,
            edit: app::SizedEdit::Set { size: 5 },
            replaced: app::Replaced::NotOffered
        }]
    );
    let facts = committed_facts(&out, 2, 2);
    assert_eq!(
        facts.applications.as_ref(),
        &[contract::settings::Application {
            kind: 1,
            scope: 0,
            number: 1,
            follows: app::Follows::Changed { revision: 2 }
        }]
    );
    assert!(
        committed_facts(&out, 3, 2).applications.is_empty(),
        "an unedited owner is also told, without foreign entries"
    );
    assert!(
        core.decision.judgements().outstanding().is_none(),
        "keeps and revision notifications do not need an answer"
    );
    drop(finish_decision(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }));
}
#[test]
fn rules_save_tells_each_settings_connector_the_new_revision() {
    let (mut core, limits) = application_core();
    let mut rules = core.settings.current().rules().clone();
    rules.minimum_run_spend += 1;
    let out = change(
        &mut core,
        &limits,
        Box::new([s::Item {
            setting: s::Setting::Rules,
            edit: s::Edit::Set(s::Value::Rules(Box::new(rules.clone()))),
        }]),
        Box::new([]),
    );
    assert_eq!(outcome(&out), people::Outcome::SettingsChanged { revision: 2 });
    assert!(kept(&out).is_empty(), "no application values to keep");
    for connector in [2, 3] {
        assert_eq!(committed_facts(&out, connector, 2).current.rules, rules);
    }
}

const FOLLOWER: u16 = 1;
const KIND_OWNER: u16 = 2;

fn start_with_revision_follower(kinds: Box<[Kind]>, owner_also_follows: bool) -> (Core, Env<Limits>, Box<[Output]>) {
    let configured = Config { kinds, ..config(41) };
    let has_kind = !configured.kinds.is_empty();
    let mut owner = Declaration::empty(contract::Connector(KIND_OWNER));
    owner.settings_revisions = owner_also_follows;
    let follower = Declaration { settings_revisions: true, ..Declaration::empty(contract::Connector(FOLLOWER)) };
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    let mut core = Core::new(configured, &[owner, follower], &env.limits).unwrap();
    let action = core.start_begin(false, env.wall);
    if has_kind {
        let default =
            connector::DefaultState { kind: 1, scope: 0, number: 1, size: 3, charters: Box::new([]), differs: true };
        assert!(
            connector_step(
                &mut core,
                &env,
                KIND_OWNER,
                contract::Up::Settings(contract::settings::Up::Defaults {
                    defaults: Box::new([default]),
                    dropped: Box::new([]),
                }),
            )
            .is_empty()
        );
    }
    let start = finish_started(&mut core, &env, action).into_boxed();
    settle_fleet(&mut core.fleet, &env.with(env.limits.fleet));
    let identity = core.people.identity(1).expect("seeded owner").clone();
    drop(step(
        &mut core,
        &env,
        CoreEvent::People(people::Event::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(90)),
            person: 1,
            sign_in: 10,
            identity,
            kind: people::Kind::Person,
        }),
    ));
    (core, env, start)
}

fn revise_rules(core: &mut Core, limits: &Limits) -> Box<[Output]> {
    let mut rules = core.settings.current().rules().clone();
    rules.minimum_run_spend = rules.minimum_run_spend.checked_add(1).unwrap();
    let out = change(
        core,
        limits,
        Box::new([s::Item { setting: s::Setting::Rules, edit: s::Edit::Set(s::Value::Rules(Box::new(rules))) }]),
        Box::new([]),
    );
    assert_eq!(outcome(&out), people::Outcome::SettingsChanged { revision: 2 });
    out
}

fn assert_revision_recipients(output: &[Output], expected: &[u16]) {
    let mut actual = List::with_capacity(u32::try_from(output.len()).unwrap());
    for request in output {
        if let Output::Port(Request::Ask(
            contract::Connector(number),
            contract::Ask::Settings(contract::settings::Ask::Revision { .. }),
        )) = request
        {
            actual.push(*number).unwrap();
        }
    }
    assert_eq!(actual.as_slice(), expected, "revision recipients in connector order");
}

#[test]
fn a_declared_follower_hears_revisions_without_any_settings_kinds() {
    let (mut core, env, start) = start_with_revision_follower(Box::new([]), false);
    let revised = revise_rules(&mut core, &env.limits);
    for (out, revision) in [(&start, 1), (&revised, 2)] {
        assert_revision_recipients(out, &[FOLLOWER]);
        assert!(committed_facts(out, FOLLOWER, revision).applications.is_empty());
    }
    assert_eq!(committed_facts(&revised, FOLLOWER, 2).current.rules, *core.settings.current().rules());
}

#[test]
fn kind_owners_and_declared_followers_each_hear_revisions_once() {
    for owner_also_follows in [false, true] {
        let (mut core, env, start) = start_with_revision_follower(Box::new([kind(1, KIND_OWNER)]), owner_also_follows);
        let revised = revise_rules(&mut core, &env.limits);
        for (out, revision) in [(&start, 1), (&revised, 2)] {
            assert_revision_recipients(out, &[FOLLOWER, KIND_OWNER]);
            assert!(committed_facts(out, FOLLOWER, revision).applications.is_empty());
            assert_eq!(
                committed_facts(out, KIND_OWNER, revision).applications.as_ref(),
                &[contract::settings::Application { kind: 1, scope: 0, number: 1, follows: app::Follows::Default }],
            );
        }
    }
}

#[test]
fn application_refusal_keeps_its_words_and_commits_nothing() {
    let (mut core, limits) = application_core();
    let out = change(
        &mut core,
        &limits,
        Box::new([set(1)]),
        Box::new([Box::new([connector::Judged::Refuse { why: Box::from(b"not permitted".as_slice()) }])]),
    );
    assert_refused(
        &core,
        &out,
        people::Refusal::Judged { at: 0, setting: setting(1), why: Box::from(b"not permitted".as_slice()) },
    );
}
#[test]
fn application_same_is_empty_without_a_keep_or_state_write() {
    let (mut core, limits) = application_core();
    let out = change(&mut core, &limits, Box::new([set(1)]), Box::new([Box::new([connector::Judged::Same])]));
    assert_refused(&core, &out, people::Refusal::NotWellFormed { at: 0, why: people::Malformed::SettingsUnchanged });
}
#[test]
fn application_same_beside_a_change_is_neither_kept_nor_part_of_the_revision() {
    let (mut core, limits) = application_core();
    let out = change(
        &mut core,
        &limits,
        Box::new([set(1), set(2)]),
        Box::new([Box::new([connector::Judged::Same, accept(5, &[])])]),
    );
    assert_eq!(outcome(&out), people::Outcome::SettingsChanged { revision: 2 });
    let items = kept(&out);
    assert_eq!(items.len(), 1, "only the changed item is kept");
    assert_eq!(items[0].number, 2);
    assert_eq!(application_writes(&out), 1);
    let told = &committed_facts(&out, 2, 2).applications;
    assert_eq!(told.len(), 1, "the connector is told of the changed item alone");
    assert_eq!(told[0].number, 2);
    assert!(core.settings.current().applications.get(&setting(1)).is_none(), "the same item leaves no state");
    assert!(core.settings.current().applications.get(&setting(2)).is_some());
}
#[test]
fn application_removal_stays_removed_and_reset_follows_the_default() {
    let (mut core, limits) = application_core();
    change(&mut core, &limits, Box::new([set(1)]), Box::new([Box::new([accept(5, &[])])]));
    let removed =
        change(&mut core, &limits, Box::new([item(1, s::Edit::Removed)]), Box::new([Box::new([accept(0, &[])])]));
    assert_eq!(outcome(&removed), people::Outcome::SettingsChanged { revision: 3 });
    assert_eq!(
        core.settings.current().applications.get(&setting(1)).unwrap(),
        &app::State { follows: app::Follows::Removed { revision: 3 }, size: 0, charters: Box::default() }
    );
    assert_eq!(kept(&removed)[0].edit, app::Edit::Remove);
    let reset = change(&mut core, &limits, Box::new([item(1, s::Edit::Reset)]), Box::new([Box::new([accept(3, &[])])]));
    assert_eq!(outcome(&reset), people::Outcome::SettingsChanged { revision: 4 });
    assert_eq!(
        core.settings.current().applications.get(&setting(1)).unwrap(),
        &app::State { follows: app::Follows::Default, size: 3, charters: Box::default() }
    );
    assert_eq!(kept(&reset)[0].edit, app::Edit::Reset);
}
#[test]
fn application_charter_reference_prevents_removing_the_offered_charter() {
    let (mut core, mut limits) = application_core();
    limits.tasks.charters = 2;
    let mut charter = core.settings.current().charter(1).unwrap().clone();
    charter.number = 3;
    core.settings
        .current_mut()
        .defaults
        .insert(s::Setting::Charter(3), s::Default { value: s::Value::Charter(Box::new(charter)), revision: 1 })
        .unwrap();
    let out = change(&mut core, &limits, Box::new([set(1)]), Box::new([Box::new([accept(5, &[3])])]));
    assert_eq!(outcome(&out), people::Outcome::SettingsChanged { revision: 2 });
    let refused = change(
        &mut core,
        &limits,
        Box::new([s::Item { setting: s::Setting::Charter(3), edit: s::Edit::Removed }]),
        Box::default(),
    );
    assert_eq!(
        outcome(&refused),
        people::Outcome::refused(people::Refusal::NotWellFormed {
            at: 0,
            why: people::Malformed::Settings { setting: setting(1), fault: s::Fault::Reference, detail: None }
        })
    );
    assert_eq!(core.settings.current().newest(), 2);
    assert!(core.settings.current().charter(3).is_some());
    assert!(kept(&refused).is_empty());
}
#[test]
fn application_bad_names_scopes_and_oversized_values_are_shape_before_judging() {
    for item in [
        s::Item { setting: s::Setting::Application { kind: 99, scope: 0, number: 1 }, ..set(1) },
        s::Item { setting: s::Setting::Application { kind: 1, scope: 1, number: 1 }, ..set(1) },
        set(0),
        item(1, s::Edit::Set(s::Value::Application(Box::from(b"123456789".as_slice())))),
    ] {
        let (mut core, limits) = application_core();
        let setting = item.setting;
        let out = change(&mut core, &limits, Box::new([item]), Box::default());
        assert_refused(
            &core,
            &out,
            people::Refusal::NotWellFormed {
                at: 0,
                why: people::Malformed::Settings { setting, fault: s::Fault::Shape, detail: None },
            },
        );
    }
}
#[test]
fn application_count_cannot_pass_per_scope() {
    let (mut core, limits) = application_core();
    let out = change(&mut core, &limits, Box::new([set(1), set(2), set(3)]), Box::default());
    assert_refused(
        &core,
        &out,
        people::Refusal::NotWellFormed {
            at: 0,
            why: people::Malformed::Settings { setting: setting(1), fault: s::Fault::Count, detail: None },
        },
    );
}

#[test]
fn application_removed_states_hold_their_slots() {
    let (mut core, limits) = application_core_with(Box::new([kind(1, 2)]));
    assert_eq!(core.settings.current().applications.capacity(), 2);
    for number in 1..=2 {
        let out = change(&mut core, &limits, Box::new([set(number)]), Box::new([Box::new([accept(5, &[])])]));
        assert_eq!(outcome(&out), people::Outcome::SettingsChanged { revision: number * 2 });
        let out = change(
            &mut core,
            &limits,
            Box::new([item(number, s::Edit::Removed)]),
            Box::new([Box::new([accept(0, &[])])]),
        );
        assert_eq!(outcome(&out), people::Outcome::SettingsChanged { revision: number * 2 + 1 });
    }
    let refused = change(&mut core, &limits, Box::new([set(3)]), Box::default());
    assert_eq!(
        outcome(&refused),
        people::Outcome::refused(people::Refusal::NotWellFormed {
            at: 0,
            why: people::Malformed::Settings { setting: setting(3), fault: s::Fault::Count, detail: None },
        })
    );
    assert_eq!(core.settings.current().newest(), 5);
    assert_eq!(core.settings.current().applications.len(), 2);
    assert!(kept(&refused).is_empty());
    assert_eq!(application_writes(&refused), 0);
    for number in 1..=2 {
        assert_eq!(
            core.settings.current().applications.get(&setting(number)).unwrap().follows,
            app::Follows::Removed { revision: number * 2 + 1 }
        );
    }
    let updated = change_key(&mut core, &limits, Box::new([set(1)]), Box::new([Box::new([accept(5, &[])])]), [99; 16]);
    assert_eq!(outcome(&updated), people::Outcome::SettingsChanged { revision: 6 });
    assert_eq!(core.settings.current().applications.len(), 2);
    assert_eq!(
        core.settings.current().applications.get(&setting(1)).unwrap().follows,
        app::Follows::Changed { revision: 6 }
    );
}

#[test]
fn application_removal_and_reset_of_new_numbers_take_slots() {
    for edit in [s::Edit::Removed, s::Edit::Reset] {
        let (mut core, limits) = application_core_with(Box::new([kind(1, 2)]));
        let kept = change(
            &mut core,
            &limits,
            Box::new([item(1, edit.clone()), item(2, edit.clone())]),
            Box::new([Box::new([accept(0, &[]), accept(0, &[])])]),
        );
        assert_eq!(outcome(&kept), people::Outcome::SettingsChanged { revision: 2 });
        let refused = change(&mut core, &limits, Box::new([item(3, edit)]), Box::default());
        assert_eq!(
            outcome(&refused),
            people::Outcome::refused(people::Refusal::NotWellFormed {
                at: 0,
                why: people::Malformed::Settings { setting: setting(3), fault: s::Fault::Count, detail: None },
            })
        );
        assert_eq!(core.settings.current().newest(), 2);
        assert_eq!(core.settings.current().applications.len(), 2);
        assert_eq!(application_writes(&refused), 0);
    }
}
