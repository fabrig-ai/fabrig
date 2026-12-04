//! Proposal admission for application settings (jig/docs/design/domain/engine/settings-proposals.md, 1).
#![expect(
    clippy::wildcard_enum_match_arm,
    clippy::match_like_matches_macro,
    reason = "unit tests inspect selected boundary outputs"
)]
use crate::engine::{Peer, Request};
use crate::settings::{self as s, Kind, KindScope};
use crate::tests::new_core;
use crate::tests::*;
use jig_domain_contract as contract;

// A proposal, its extent, and an acceptance's revision and application state.
const SNAPSHOT_ROWS: u32 = 4;

fn application_config() -> Config {
    let mut configured = config(41);
    configured.kinds = Box::new([kind(1, 2), kind(2, 2), kind(3, 3)]);
    configured.connectors = Box::new([2, 3]);
    configured
}

fn application_core() -> (Core, Limits) {
    configured_core(application_config(), limits(), Box::default())
}

fn configured_core(configured: Config, mut limits: Limits, project_roles: Box<[people::Stored]>) -> (Core, Limits) {
    let (owner, _) = core();
    limits.people.projects = u32::try_from(configured.seed_projects.len()).unwrap().checked_add(1).unwrap();
    limits.people.requests = 16;
    let mut core = seeded_core(configured, &limits).unwrap();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people };
    for record in [
        people::Stored::Person { number: 1, identity: owner.people.identity(1).unwrap().clone() },
        people::Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()) },
        people::Stored::Roles {
            project: 0,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        },
    ]
    .into_iter()
    .chain(project_roles)
    {
        people::step(&mut core.people, &env, people::Event::Restore { record }, &mut Queue::uncapped());
    }
    finish_people(&mut core.people, &env);
    let _message = fresh(&mut core.counters, Family::Message).unwrap();
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    (core, limits)
}
fn kind(number: u32, connector: u16) -> Kind {
    Kind { number, scope: KindScope::Deployment, connector, value_bytes: 8, per_scope: 4, charters: 0 }
}
fn item(kind: u32, number: u32, edit: s::Edit) -> s::Item {
    s::Item { setting: s::Setting::Application { kind, scope: 0, number }, edit }
}
fn set(kind: u32, number: u32) -> s::Item {
    item(kind, number, s::Edit::Set(s::Value::Application(b"value".as_slice().into())))
}

/// The scripted root answers every judge within the same decision.
fn send(core: &mut Core, limits: &Limits, event: CoreEvent, answers: Box<[Box<[connector::Judged]>]>) -> Box<[Output]> {
    let mut events = Queue::uncapped();
    let mut script = answers.into_iter();
    let mut output = List::with_capacity(512);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits };
    let mut out = step(core, &env, event);
    loop {
        while let Some(request) = out.pop() {
            if let Output::Port(Request::Ask(
                contract::Connector(connector),
                contract::Ask::Settings(contract::settings::Ask::Judge { owner, .. }),
            )) = &request
            {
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
    assert!(script.next().is_none(), "every scripted answer was used");
    core.reclaim();
    output.into_boxed()
}
fn propose(core: &mut Core, limits: &Limits, items: Box<[s::Item]>) -> Box<[Output]> {
    send(
        core,
        limits,
        {
            let change = Box::new(s::Proposed { against: 1, reason: b"review".as_slice().into(), items });
            CoreEvent::Act {
                act: Box::new(ops::Act::one(
                    ops::Actor::Party { reply: ReplyTo::new(Token::new(91)), sign_in: 10, key: [1; 16] },
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    ops::Op::Propose {
                        proposed: ops::Proposed::Settings { against: change.against, digest: [1; 32] },
                        reason: change.reason.clone(),
                        as_holder: false,
                    },
                )),
                carrying: Some(Carrying::Proposed(change)),
                models: Box::new([]),
            }
        },
        Box::default(),
    )
}
fn ask(
    core: &mut Core,
    limits: &Limits,
    ask: jig_domain_people::PartyIntent,
    answers: Box<[Box<[connector::Judged]>]>,
) -> Box<[Output]> {
    send(
        core,
        limits,
        CoreEvent::Act {
            act: Box::new({
                let intent = ask;
                ops::Act {
                    by: ops::Actor::Party { reply: ReplyTo::new(Token::new(92)), sign_in: 10, key: [2; 16] },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::default(),
        },
        answers,
    )
}
fn outcome(output: &[Output]) -> people::Outcome {
    for request in output {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Party(crate::engine::party::Out::Reply { reply: people::Reply::Outcome(outcome), .. }) = held
        {
            return outcome.clone();
        }
    }
    panic!("keyed outcome: {output:?}")
}
fn proposed(output: &[Output]) -> u32 {
    let people::Outcome::Proposed { proposal, to } = outcome(output) else { panic!("proposal: {output:?}") };
    assert_eq!(to, people::Role::Owner.number());
    u32::try_from(proposal).unwrap()
}
fn decision(proposal: u32, decision: people::ProposalDecision) -> jig_domain_people::PartyIntent {
    let running = match decision {
        people::ProposalDecision::Accept => Some(people::Running::Stays),
        people::ProposalDecision::Reject { .. } | people::ProposalDecision::Pass => None,
    };
    jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(0),
        ops::Op::DecideProposal { proposer: Proposer::Party(1), proposal: u64::from(proposal), decision, running },
    )
}
fn drops(output: &[Output]) -> Box<[(u16, u64)]> {
    let mut drops = List::with_capacity(8);
    for request in output {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Settings(contract::settings::Ask::DropProposal { proposal }),
        )) = request
        {
            drops.push((*connector, *proposal)).unwrap();
        }
    }
    drops.into_boxed()
}
fn assert_no_application_writes(output: &[Output]) {
    for request in output {
        assert!(
            match request {
                Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(
                    s::Record::Application { .. } | s::Record::Revision { .. },
                ))))) => false,
                _ => true,
            },
            "{request:?}"
        );
    }
}

#[test]
fn application_only_proposal_keeps_its_sized_set() {
    let (mut core, limits) = application_core();
    let output =
        propose(&mut core, &limits, Box::new([set(1, 1), item(2, 2, s::Edit::Removed), item(3, 3, s::Edit::Reset)]));
    let proposal = proposed(&output);
    let set = core.settings.proposals().get(&(Proposer::Party(1), proposal)).unwrap();
    let key = set.key.unwrap();
    assert_ne!(key, u64::from(proposal));
    assert!(set.items.is_empty());
    assert_eq!(
        set.applications.as_ref(),
        &[
            s::application::Recorded { kind: 1, scope: 0, number: 1, edit: s::application::SizedEdit::Set { size: 5 } },
            s::application::Recorded { kind: 2, scope: 0, number: 2, edit: s::application::SizedEdit::Remove },
            s::application::Recorded { kind: 3, scope: 0, number: 3, edit: s::application::SizedEdit::Reset },
        ]
    );
    let mut groups = List::with_capacity(2);
    for request in &output {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Settings(contract::settings::Ask::KeepProposal { proposal: number, items }),
        )) = request
        {
            assert_eq!(*number, key);
            groups.push((*connector, items.clone())).unwrap();
        }
        if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(s::Record::Proposal {
            value,
            ..
        }))))) = request
        {
            assert_eq!(value, set);
        }
    }
    assert_eq!(
        groups.into_boxed().as_ref(),
        &[
            (
                2,
                Box::from(
                    [
                        s::application::Item {
                            kind: 1,
                            scope: 0,
                            number: 1,
                            edit: s::application::Edit::Set(b"value".as_slice().into())
                        },
                        s::application::Item { kind: 2, scope: 0, number: 2, edit: s::application::Edit::Remove },
                    ]
                    .as_slice()
                )
            ),
            (
                3,
                Box::from(
                    [s::application::Item { kind: 3, scope: 0, number: 3, edit: s::application::Edit::Reset }]
                        .as_slice()
                )
            ),
        ]
    );
    assert!(core.settings.current().applications.is_empty());
    assert!(drops(&output).is_empty());
    assert_no_application_writes(&output);
}

#[test]
fn a_partys_settings_proposal_neither_tells_nor_counts_in_task_arrivals() {
    let (mut core, limits) = application_core();
    let output = propose(&mut core, &limits, Box::new([set(1, 1)]));
    let _proposal = proposed(&output);
    for request in &output {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Party(crate::engine::party::Out::NeedArrived { .. }) = held
        {
            panic!("a party's settings proposal does not tell arrivals");
        }
    }
    assert_eq!(core.settings_needs(1), 1, "settings proposal waits outside the task census");
    let _roles = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::People(people::Event::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Member }]),
        }),
    );
    let output = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::People(people::Event::Waiting {
            first_questions: 0,
            source: people::NeedSource::Task(7),
            entries: Box::new([people::Entry {
                task: 7,
                project: 1,
                whom: people::Whom::Person(1),
                kind: people::EntryKind::Question { message: 11 },
                at: Wall::EPOCH,
            }]),
        }),
    );
    let [Output::Port(Request::Held(held))] = output.as_ref() else { panic!("one held arrival: {output:?}") };
    let Peer::Party(crate::engine::party::Out::NeedArrived { party, project, task, needs, .. }) = held else {
        panic!("arrival: {held:?}")
    };
    assert_eq!((*party, *project, *task, *needs), (1, 1, 7, 1));
}

#[test]
fn application_proposal_withdrawn_by_a_revision_drops_each_connector_once() {
    let (mut core, limits) = application_core();
    let proposal = proposed(&propose(&mut core, &limits, Box::new([set(1, 1), set(2, 2), set(3, 3)])));
    let key = core.settings.proposals().get(&(Proposer::Party(1), proposal)).unwrap().key.unwrap();
    let output = send(
        &mut core,
        &limits,
        {
            let change = Box::new(s::Change { against: 1, items: Box::new([set(1, 4)]), running: s::Running::Stays });
            CoreEvent::Act {
                act: Box::new(ops::Act::one(
                    ops::Actor::Party { reply: ReplyTo::new(Token::new(93)), sign_in: 10, key: [2; 16] },
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    ops::Op::ChangeSettings {
                        against: change.against,
                        digest: [2; 32],
                        projects: crate::settings::application::projects(&change.items),
                    },
                )),
                carrying: Some(Carrying::Settings(change)),
                models: Box::new([]),
            }
        },
        Box::new([Box::new([connector::Judged::Accept { size: 5, charters: Box::default() }])]),
    );
    assert_eq!(outcome(&output), people::Outcome::SettingsChanged { revision: 2 });
    assert_eq!(drops(&output).as_ref(), &[(2, key), (3, key)]);
    assert!(core.settings.proposals().is_empty());
}

#[test]
fn application_proposal_rejected_or_withdrawn_drops_each_connector_once() {
    for withdraw in [false, true] {
        let (mut core, limits) = application_core();
        let proposal = proposed(&propose(&mut core, &limits, Box::new([set(1, 1), set(2, 2), set(3, 3)])));
        let key = core.settings.proposals().get(&(Proposer::Party(1), proposal)).unwrap().key.unwrap();
        let action = if withdraw {
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(0),
                ops::Op::Withdraw { proposal: u64::from(proposal) },
            )
        } else {
            decision(proposal, people::ProposalDecision::Reject { reason: b"later".as_slice().into() })
        };
        let output = ask(&mut core, &limits, action, Box::default());
        assert_eq!(drops(&output).as_ref(), &[(2, key), (3, key)]);
        assert!(core.settings.proposals().is_empty());
        assert_no_application_writes(&output);
    }
}

fn judge_facts(output: &[Output]) -> &contract::settings::Facts {
    for request in output {
        if let Output::Port(Request::Ask(_, contract::Ask::Settings(contract::settings::Ask::Judge { facts, .. }))) =
            request
        {
            return facts;
        }
    }
    panic!("accepted proposal reaches its application judge: {output:?}");
}

#[test]
fn project_judge_carries_the_live_standing_task_not_the_ended_one() {
    const PROJECT: u32 = 1;
    const LIVE: u64 = 1;
    const ENDED: u64 = 2;
    const STANDING: u32 = 3;
    let mut configured = application_config();
    configured.kinds[0].scope = KindScope::Project;
    let (mut core, limits) = configured_core(
        configured,
        limits(),
        Box::new([people::Stored::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        }]),
    );
    send_task(
        &mut core,
        &limits,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(1)), project: PROJECT, period: 1, budget: 1000 },
    );
    for number in [LIVE, ENDED] {
        let row = tasks::New {
            label: STANDING,
            ..new_row(&core, number, tasks::Funder::Period { project: PROJECT, period: 1 }, None)
        };
        fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([row]));
    }
    assert_eq!(core.tasks.task(ENDED).unwrap().label, STANDING);
    for event in [
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(2)),
            by: tasks::Party::Person(1),
            operation: tasks::Cancel { task: ENDED, reason: Box::new([]), grace: None, message: None },
        },
        tasks::Event::EffectsSettled { task: ENDED },
        tasks::Event::Settled { task: ENDED },
    ] {
        send_task(&mut core, &limits, event);
    }
    assert!(core.tasks.task(ENDED).is_none());

    let mut edit = set(1, 1);
    edit.setting = s::Setting::Application { kind: 1, scope: PROJECT, number: 1 };
    let output = super::application::change(
        &mut core,
        &limits,
        Box::new([edit]),
        Box::new([Box::new([connector::Judged::Accept { size: 5, charters: Box::default() }])]),
    );
    assert_eq!(
        judge_facts(&output).tasks.as_ref(),
        &[contract::settings::Task {
            number: LIVE,
            project: PROJECT,
            requester: tasks::Party::Person(1),
            label: STANDING,
            phase: tasks::Phase::Active(tasks::Active::Due),
            executor: tasks::Executor::Agent { charter: 1 },
        }]
    );
}

#[test]
fn deployment_judge_carries_every_project_roster_and_member_identity() {
    use contract::settings::{Member, PartyKind, Roster};
    let mut configured = application_config();
    let first = configured.seed_projects[0].clone();
    let second = SeedProject { number: 2, name: Box::from("Second project"), ..first.clone() };
    configured.seed_projects = Box::new([first, second]);
    let service = contract::lifecycle::IdentityKey {
        provider: configured.settings.deployment_provider,
        subject: Box::from(b"project service".as_slice()),
    };
    let mut limits = limits();
    limits.authority.projects = 2;
    let (mut core, limits) = configured_core(
        configured,
        limits,
        Box::new([
            people::Stored::Person {
                number: 2,
                identity: people::Identity {
                    key: service.clone(),
                    login: Box::from(b"helper".as_slice()),
                    name: Box::new([]),
                },
            },
            people::Stored::Roles {
                project: 1,
                holdings: Box::new([people::Holding { person: 1, role: people::Role::Observer }]),
            },
            people::Stored::Roles {
                project: 2,
                holdings: Box::new([people::Holding { person: 2, role: people::Role::Maintainer }]),
            },
        ]),
    );
    let identity = core.people.identity(1).unwrap().key.clone();
    let output = super::application::change(
        &mut core,
        &limits,
        Box::new([set(1, 1)]),
        Box::new([Box::new([connector::Judged::Accept { size: 5, charters: Box::default() }])]),
    );
    assert_eq!(
        judge_facts(&output).rosters.as_ref(),
        &[
            Roster {
                scope: 0,
                members: Box::new([Member {
                    number: 1,
                    kind: PartyKind::Person,
                    role: people::Role::Owner,
                    identity: identity.clone()
                }]),
            },
            Roster {
                scope: 1,
                members: Box::new([Member {
                    number: 1,
                    kind: PartyKind::Person,
                    role: people::Role::Observer,
                    identity
                }]),
            },
            Roster {
                scope: 2,
                members: Box::new([Member {
                    number: 2,
                    kind: PartyKind::Service,
                    role: people::Role::Maintainer,
                    identity: service
                }]),
            },
        ]
    );
}

#[test]
fn proposal_judge_carries_staged_templates_and_scoped_members() {
    use contract::settings::{Member, PartyKind, Roster};
    const MEMBER: u64 = 1;
    const MEMBER_PROJECT: u32 = 1;
    const OTHER_PROJECT: u32 = 2;
    const APP_KIND: u32 = 1;
    const APP_NUMBER: u32 = 1;
    const OTHER_NAME: &str = "Second project";
    const PERSON_BYTES: u32 = 8; // One big-endian party number in the connector's opaque value.
    let mut configured = application_config();
    configured.kinds[0].scope = KindScope::Project;
    let first = configured.seed_projects[0].clone();
    let second = SeedProject { number: OTHER_PROJECT, name: Box::from(OTHER_NAME), ..first.clone() };
    configured.seed_projects = Box::new([first, second]);
    let template = Template { resources: Box::default(), ..super::templates::template() };
    configured.defaults.templates = Box::new([template.clone()]);
    let staged = Template { shown: Box::from(b"staged work".as_slice()), ..template.clone() };
    let mut limits = limits();
    limits.authority.projects = OTHER_PROJECT;
    let (mut core, limits) = configured_core(
        configured,
        limits,
        Box::new([people::Stored::Roles {
            project: MEMBER_PROJECT,
            holdings: Box::new([people::Holding { person: MEMBER, role: people::Role::Owner }]),
        }]),
    );
    let mut items = List::with_capacity(3); // One template and the same member named in two application edits.
    items
        .push(s::Item {
            setting: s::Setting::Template(staged.number),
            edit: s::Edit::Set(s::Value::Template(Box::new(staged.clone()))),
        })
        .unwrap();
    for scope in [MEMBER_PROJECT, OTHER_PROJECT] {
        items
            .push(s::Item {
                setting: s::Setting::Application { kind: APP_KIND, scope, number: APP_NUMBER },
                edit: s::Edit::Set(s::Value::Application(Box::from(MEMBER.to_be_bytes()))),
            })
            .unwrap();
    }
    let proposal = proposed(&propose(&mut core, &limits, items.into_boxed()));
    let accepted = connector::Judged::Accept { size: PERSON_BYTES, charters: Box::default() };
    let output = ask(
        &mut core,
        &limits,
        decision(proposal, people::ProposalDecision::Accept),
        Box::new([Box::new([accepted.clone(), accepted])]),
    );
    let facts = judge_facts(&output);
    assert_eq!(facts.current.templates.as_ref(), &[template]);
    assert_eq!(facts.staged.as_ref().unwrap().templates.as_ref(), &[staged]);
    assert_eq!(
        facts.projects.as_ref(),
        &[(MEMBER_PROJECT, "Project 1"), (OTHER_PROJECT, OTHER_NAME)].map(|(number, name)| {
            contract::settings::Project {
                number,
                name: Some(Box::from(name)),
                open: true,
                template_overrides: Box::default(),
                staged_template_overrides: None,
                charter_set: None,
                older_charter_sets: Box::new([]),
            }
        }),
    );
    assert_eq!(
        facts.rosters.as_ref(),
        &[
            Roster {
                scope: MEMBER_PROJECT,
                members: Box::new([Member {
                    number: MEMBER,
                    kind: PartyKind::Person,
                    role: people::Role::Owner,
                    identity: core.people.identity(MEMBER).unwrap().key.clone(),
                }])
            },
            Roster { scope: OTHER_PROJECT, members: Box::default() },
        ]
    );
}

#[test]
fn proposal_judge_carries_a_made_charter_and_its_overlay() {
    const CHARTER: u32 = 1;
    const APP_KIND: u32 = 1;
    const APP_NUMBER: u32 = 1;
    const VALUE_BYTES: u32 = 5; // The fixture's opaque `value`.
    let mut configured = application_config();
    let base = &mut configured.defaults.charters[0];
    base.policy.resume = false;
    base.policy.instructions = Box::from(b"base".as_slice());
    let part = CharterPart { on: tasks::Reasons::FIRST, instructions: Box::from(b"a part".as_slice()) };
    let overlay = s::Overlay {
        instructions: Box::from(b"overlay".as_slice()),
        parts: Box::new([part.clone()]),
        ..s::Overlay::empty()
    };
    let (mut core, limits) = configured_core(configured, limits(), Box::default());
    let items = Box::new([
        s::Item {
            setting: s::Setting::Charter(CHARTER),
            edit: s::Edit::Set(s::Value::Overlay(Box::new(overlay.clone()))),
        },
        set(APP_KIND, APP_NUMBER),
    ]);
    let proposal = proposed(&propose(&mut core, &limits, items));
    let output = ask(
        &mut core,
        &limits,
        decision(proposal, people::ProposalDecision::Accept),
        Box::new([Box::new([connector::Judged::Accept { size: VALUE_BYTES, charters: Box::default() }])]),
    );
    let staged = judge_facts(&output).staged.as_ref().unwrap();
    let [charter] = staged.charters.as_ref() else { panic!("one staged charter") };
    assert_eq!(charter.made.number, CHARTER);
    assert_eq!(charter.made.policy.instructions.as_ref(), b"base\n\noverlay");
    assert_eq!(charter.made.parts.as_ref(), &[part]);
    assert_eq!(charter.offered.as_deref().unwrap().policy.instructions.as_ref(), b"base\n\noverlay");
    assert_eq!(charter.overlay.as_deref(), Some(&overlay));
}

#[test]
fn accepting_a_stock_return_proposal_judges_the_completed_catalogue() {
    use crate::tests::fixtures::{RETURN_OWN, RETURN_STOCK, omitted_stock};
    let (mut core, limits) = application_core();
    let model = core.settings.configured().models[0].clone();
    let stock = omitted_stock(core.settings.current_mut(), model, RETURN_OWN);
    let items = Box::new([s::Item { setting: s::Setting::Model(RETURN_OWN), edit: s::Edit::Removed }, set(1, 1)]);
    let proposal = proposed(&propose(&mut core, &limits, items));
    let output = ask(
        &mut core,
        &limits,
        decision(proposal, people::ProposalDecision::Accept),
        Box::new([Box::new([connector::Judged::Accept { size: 7, charters: Box::default() }])]),
    );
    let facts = judge_facts(&output);
    assert!(catalogue_row(&facts.current.catalogue, RETURN_OWN).is_some());
    let staged = &facts.staged.as_ref().unwrap().catalogue;
    assert_eq!(catalogue_row(staged, RETURN_OWN), None);
    assert_eq!(catalogue_row(staged, RETURN_STOCK), Some(&stock));
}

#[expect(clippy::manual_find, reason = "step tests use the same search without a closure")]
fn catalogue_row(catalogue: &[s::CatalogueModel], number: u32) -> Option<&s::CatalogueModel> {
    for row in catalogue {
        if row.number == number {
            return Some(row);
        }
    }
    None
}

#[test]
fn application_proposal_accepted_judges_and_keeps_the_connectors_values() {
    let (mut core, limits) = application_core();
    let proposal = proposed(&propose(&mut core, &limits, Box::new([set(1, 1)])));
    let key = core.settings.proposals().get(&(Proposer::Party(1), proposal)).unwrap().key.unwrap();
    let output = ask(
        &mut core,
        &limits,
        decision(proposal, people::ProposalDecision::Accept),
        Box::new([Box::new([connector::Judged::Accept { size: 7, charters: Box::default() }])]),
    );
    assert!(match outcome(&output) {
        people::Outcome::ProposalDecided { choice: people::ProposalChoice::Accepted, .. } => true,
        _ => false,
    });
    let expected =
        [s::application::Item { kind: 1, scope: 0, number: 1, edit: s::application::Edit::Set(Box::default()) }];
    let mut judges = 0_u32;
    let mut keeps = 0_u32;
    for request in &output {
        match request {
            Output::Port(Request::Ask(
                contract::Connector(2),
                contract::Ask::Settings(contract::settings::Ask::Judge { revision, proposal: number, items, .. }),
            )) => {
                judges += 1;
                assert_eq!((*revision, *number), (2, Some(key)));
                assert_eq!(items.as_ref(), &expected);
                assert_eq!(keeps, 0);
            }
            Output::Port(Request::Ask(
                contract::Connector(2),
                contract::Ask::Settings(contract::settings::Ask::Keep { revision, proposal: number, items, facts }),
            )) => {
                keeps += 1;
                assert_eq!((*revision, *number), (2, Some(key)));
                assert_eq!(items.as_ref(), &expected);
                assert_eq!(judges, 1);
                assert_eq!(facts.against, 1);
                assert_eq!(
                    facts.applications.as_ref(),
                    &[contract::settings::Application {
                        kind: 1,
                        scope: 0,
                        number: 1,
                        follows: contract::settings::Follows::Changed { revision: 2 },
                    }]
                );
            }
            _ => {}
        }
    }
    assert_eq!((judges, keeps), (1, 1));
    assert_eq!(
        core.settings.current().applications.get(&set(1, 1).setting).unwrap().size,
        7,
        "the judge reads the kept value"
    );
    assert_eq!(core.settings.current().head.proposal, Some((Proposer::Party(1), proposal)));
    assert!(core.settings.proposals().is_empty());
    assert!(drops(&output).is_empty());
}

#[test]
fn application_proposal_refused_acceptance_stays_pending_without_a_drop_or_keep() {
    for answer in [
        connector::Judged::Refuse { why: b"not permitted".as_slice().into() },
        connector::Judged::Accept { size: 9, charters: Box::default() },
        connector::Judged::Same,
    ] {
        let (mut core, limits) = application_core();
        let proposal = proposed(&propose(&mut core, &limits, Box::new([set(1, 1)])));
        let before = core.settings.proposals().get(&(Proposer::Party(1), proposal)).unwrap().clone();
        let output = ask(
            &mut core,
            &limits,
            decision(proposal, people::ProposalDecision::Accept),
            Box::new([Box::new([answer.clone()])]),
        );
        let expected = match answer {
            connector::Judged::Refuse { why } => people::Refusal::Judged { at: 0, setting: set(1, 1).setting, why },
            connector::Judged::Accept { .. } => people::Refusal::NotWellFormed {
                at: 0,
                why: people::Malformed::Settings { setting: set(1, 1).setting, fault: s::Fault::Shape, detail: None },
            },
            connector::Judged::Same => {
                people::Refusal::NotWellFormed { at: 0, why: people::Malformed::SettingsUnchanged }
            }
        };
        assert_eq!(outcome(&output), people::Outcome::refused(expected));
        assert_eq!(core.settings.proposals().get(&(Proposer::Party(1), proposal)), Some(&before));
        assert!(core.tasks.person_proposal(1, u64::from(proposal)).is_some());
        assert_eq!(core.settings.current().newest(), 1);
        assert!(drops(&output).is_empty());
        for request in &output {
            assert!(match request {
                Output::Port(Request::Ask(_, contract::Ask::Settings(contract::settings::Ask::Keep { .. }))) => false,
                _ => true,
            });
        }
        assert_no_application_writes(&output);
    }
}

#[test]
fn application_proposal_set_restores_its_sized_edits() {
    let (mut core, limits) = application_core();
    let output =
        propose(&mut core, &limits, Box::new([set(1, 1), item(2, 2, s::Edit::Removed), item(3, 3, s::Edit::Reset)]));
    let proposal = proposed(&output);
    let mut rows = Map::with_capacity(SNAPSHOT_ROWS);
    remember(&mut rows, &output);
    let mut restarted = restart(&core, &limits, &rows);
    let next = offer(&mut restarted, Proposer::Task(2), 7);
    assert_eq!(keeps(&next).as_ref(), &[(2, 2)]);
    assert_eq!(
        restarted.settings.proposals().get(&(Proposer::Party(1), proposal)),
        core.settings.proposals().get(&(Proposer::Party(1), proposal))
    );
}

#[test]
fn empty_or_malformed_application_proposals_keep_nothing() {
    let (fixture, _) = application_core();
    let charter = fixture.settings.current().charter(1).unwrap().clone();
    for items in [
        Box::<[s::Item]>::default(),
        Box::from([set(99, 1)].as_slice()),
        Box::from([set(1, 0)].as_slice()),
        Box::from([item(1, 1, s::Edit::Set(s::Value::Charter(Box::new(charter))))].as_slice()),
        Box::from([set(1, 1), set(1, 1)].as_slice()),
        Box::from([item(1, 1, s::Edit::Set(s::Value::Application(b"123456789".as_slice().into())))].as_slice()),
        Box::from([set(1, 1), set(1, 2), set(1, 3), set(1, 4), set(1, 5)].as_slice()),
    ] {
        let (mut core, limits) = application_core();
        let output = propose(&mut core, &limits, items);
        assert!(
            match outcome(&output) {
                people::Outcome::Refused(people::Refused {
                    at: None,
                    why: people::Why::Refusal(people::Refusal::NotWellFormed { .. }),
                }) => true,
                _ => false,
            },
            "{output:?}"
        );
        assert!(core.settings.proposals().is_empty());
        assert_no_application_writes(&output);
        for request in &output {
            assert!(
                match request {
                    Output::Port(Request::Ask(_, contract::Ask::Settings(_))) => false,
                    _ => true,
                },
                "no connector handoff for invalid set"
            );
        }
    }
}

#[test]
fn accepted_proposal_finishes_connectors_whose_items_are_all_unchanged() {
    let (mut core, limits) = application_core();
    let proposal = proposed(&propose(&mut core, &limits, Box::new([set(1, 1), set(3, 1)])));
    let key = core.settings.proposals().get(&(Proposer::Party(1), proposal)).unwrap().key.unwrap();
    let output = ask(
        &mut core,
        &limits,
        decision(proposal, people::ProposalDecision::Accept),
        Box::new([
            Box::from([connector::Judged::Same].as_slice()),
            Box::from([connector::Judged::Accept { size: 5, charters: Box::default() }].as_slice()),
        ]),
    );
    assert_eq!(core.settings.current().newest(), 2);
    assert!(core.settings.proposals().is_empty());
    assert!(drops(&output).is_empty());
    let mut connectors = List::with_capacity(2);
    for request in &output {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Settings(contract::settings::Ask::Keep { proposal: number, items, .. }),
        )) = request
        {
            assert_eq!(*number, Some(key));
            if *connector == 2 {
                assert!(items.is_empty(), "unchanged items make no changes");
            } else {
                assert_eq!(items.len(), 1);
            }
            connectors.push(*connector).unwrap();
        }
    }
    assert_eq!(connectors.as_slice(), &[2, 3], "every connector must finish its kept proposal");
    assert!(!core.settings.current().applications.contains_key(&set(1, 1).setting));
}

fn offered_set(core: &Core) -> s::Proposal {
    s::Proposal {
        key: None,
        against: core.settings.current().newest(),
        items: Box::new([set(1, 1)]),
        applications: Box::default(),
    }
}

#[test]
fn a_settings_offering_is_discarded_only_by_its_own_request_refusal() {
    let (mut core, limits) = application_core();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let caller = Token::new(94);
    let request = core
        .flights
        .fly_goal(caller, GoalRoute::Offering { proposal: 7, to: people::Role::Owner.number(), stubs: Box::default() });
    core.flights.stage_settings_offer(request, Proposer::Party(1), 7, offered_set(&core));
    let other = core
        .flights
        .fly_goal(caller, GoalRoute::Offering { proposal: 8, to: people::Role::Owner.number(), stubs: Box::default() });
    for (token, kept) in [(other, true), (request, false)] {
        let mut child = Queue::uncapped();
        child.push(tasks::Request::Refused {
            reply_to: ReplyTo::new(token),
            problem: tasks::Problem::new(None, tasks::Refusal::Busy),
        });
        drop(crate::routing::task::tag_task_outputs(&mut core, &env, child));
        assert_eq!(core.flights.has_settings_offer(), kept);
    }
    assert!(core.flights.is_empty());
}

// The tasks child saves a proposal under its proposer's number, which can coincide.
fn offer(core: &mut Core, proposer: Proposer, number: u32) -> Box<[Output]> {
    let by = match proposer {
        Proposer::Party(by) | Proposer::Task(by) => by,
    };
    core.flights.stage_settings_offer(Token::new(94), proposer, number, offered_set(core));
    let mut out = Queue::uncapped();
    let row = match proposer {
        Proposer::Party(_) => tasks::Stored::PersonProposal(Box::new(tasks::PersonProposal {
            number: u64::from(number),
            proposer: by,
            project: 0,
            action: tasks::PersonAction::Settings { against: core.settings.current().newest(), items: Box::default() },
            reason: Box::default(),
            state: tasks::PersonProposalState::Pending { since: Wall::EPOCH },
        })),
        Proposer::Task(_) => {
            let mut history = tasks::History {
                task: by,
                revision: 1,
                by: tasks::Party::Person(1),
                change: tasks::Change::Proposed,
                reason: Box::default(),
                proposal: None,
                at: Wall::EPOCH,
                amendment: None,
            };
            history.proposal = Some(Box::new(tasks::Proposal {
                number: u64::from(number),
                proposer: by,
                project: 0,
                action: tasks::ProposalAction::Settings {
                    projects: Box::default(),
                    against: core.settings.current().newest(),
                    items: Box::default(),
                },
                reason: Box::default(),
                as_holder: false,
                state: tasks::ProposalState::Pending {
                    holder: tasks::ProposalHolder::Policy { project: 0, kind: tasks::ProposalKind::Settings },
                    since: Wall::EPOCH,
                    holding: None,
                },
            }));
            tasks::Stored::History(history)
        }
    };
    crate::routing::settings::dispatch::proposal_saved(core, &row, &mut out);
    let mut output = List::with_capacity(out.len());
    while let Some(request) = out.pop() {
        output.push(request).unwrap();
    }
    output.into_boxed()
}
fn keeps(output: &[Output]) -> Box<[(u16, u64)]> {
    let mut keys = List::with_capacity(u32::try_from(output.len()).unwrap());
    for request in output {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Settings(contract::settings::Ask::KeepProposal { proposal, .. }),
        )) = request
        {
            keys.push((*connector, *proposal)).unwrap();
        }
    }
    keys.into_boxed()
}
fn remember(rows: &mut Map<s::Key, s::Record>, output: &[Output]) {
    for request in output {
        match request {
            Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(row))))) => {
                rows.insert(row.key(), row.clone()).unwrap();
            }
            Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Settings(key))))) => {
                rows.remove(key);
            }
            _ => {}
        }
    }
}
fn restart(core: &Core, limits: &Limits, rows: &Map<s::Key, s::Record>) -> Core {
    let mut restarted = load_settings(core, limits, rows);
    assert!(restarted.finish_restored_settings(
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        &mut Queue::uncapped()
    ));
    restarted
}
fn load_settings(core: &Core, limits: &Limits, rows: &Map<s::Key, s::Record>) -> Core {
    let mut configured = config(41);
    configured.kinds = Box::from(core.settings.kinds());
    configured.connectors = Box::new([2, 3]);
    let mut restarted = new_core(configured, limits).unwrap();
    let _begin = restarted.start_begin(false, Wall::EPOCH);
    for (&setting, default) in &core.settings.current().defaults {
        assert!(restarted.restore_setting(s::Record::Default { setting, default: default.clone() }, limits));
    }
    assert!(restarted.restore_setting(
        s::Record::Revision {
            history: false,
            revision: s::Revision {
                head: core.settings.current().head.clone(),
                items: Box::default(),
                applications: Box::default()
            },
        },
        limits
    ));
    for (_, row) in rows {
        match row {
            s::Record::Proposal { .. } | s::Record::Extent { .. } => {
                assert!(restarted.restore_setting(row.clone(), limits));
            }
            _ => {}
        }
    }
    restarted
}
#[test]
fn two_proposers_with_one_number_reach_distinct_connector_keys() {
    let (mut core, limits) = application_core();
    let first = offer(&mut core, Proposer::Party(1), 7);
    let second = offer(&mut core, Proposer::Task(1), 7);
    assert_eq!(keeps(&first).as_ref(), &[(2, 1)]);
    assert_eq!(keeps(&second).as_ref(), &[(2, 2)]);
    let mut rows = Map::with_capacity(SNAPSHOT_ROWS);
    remember(&mut rows, &first);
    remember(&mut rows, &second);
    let mut restarted = restart(&core, &limits, &rows);
    assert_eq!(restarted.settings.proposals().get(&(Proposer::Party(1), 7)).unwrap().key, Some(1));
    assert_eq!(restarted.settings.proposals().get(&(Proposer::Task(1), 7)).unwrap().key, Some(2));
    assert_eq!(keeps(&offer(&mut restarted, Proposer::Party(2), 7)).as_ref(), &[(2, 3)]);
}
fn pending_application() -> (Core, Limits, u32, Map<s::Key, s::Record>) {
    let (mut core, limits) = application_core();
    let output = propose(&mut core, &limits, Box::new([set(1, 1)]));
    let proposal = proposed(&output);
    let mut rows = Map::with_capacity(SNAPSHOT_ROWS);
    remember(&mut rows, &output);
    (core, limits, proposal, rows)
}
#[test]
fn restart_keeps_the_counter_after_every_proposal_was_decided() {
    let (mut core, limits, proposal, mut rows) = pending_application();
    let output = ask(
        &mut core,
        &limits,
        decision(proposal, people::ProposalDecision::Reject { reason: Box::default() }),
        Box::default(),
    );
    remember(&mut rows, &output);
    assert!(core.settings.proposals().is_empty());
    let mut restarted = restart(&core, &limits, &rows);
    assert!(restarted.settings.proposals().is_empty());
    assert_eq!(keeps(&offer(&mut restarted, Proposer::Party(1), 7)).as_ref(), &[(2, 2)]);
}
#[test]
fn jig_only_proposals_draw_no_key_and_send_no_connector_ask() {
    for keys in [1, u64::MAX] {
        let (mut core, limits) = application_core();
        core.settings.current_mut().keys = keys;
        let mut charter = core.settings.current().charter(1).unwrap().clone();
        charter.policy.instructions = b"changed".as_slice().into();
        let output = propose(
            &mut core,
            &limits,
            Box::new([s::Item {
                setting: s::Setting::Charter(1),
                edit: s::Edit::Set(s::Value::Charter(Box::new(charter))),
            }]),
        );
        let proposal = proposed(&output);
        assert_eq!(core.settings.proposals().get(&(Proposer::Party(1), proposal)).unwrap().key, None);
        assert_eq!(core.settings.current().keys, keys);
        for request in output {
            assert!(match request {
                Output::Port(Request::Ask(_, contract::Ask::Settings(_))) => false,
                _ => true,
            });
        }
    }
}
#[test]
fn proposal_key_overflow_is_refused_before_retaining_the_set() {
    let (mut core, limits) = application_core();
    core.settings.current_mut().keys = u64::MAX;
    let output = propose(&mut core, &limits, Box::new([set(1, 1)]));
    assert_eq!(
        outcome(&output),
        people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Arithmetic })
    );
    assert_eq!(core.settings.current().keys, u64::MAX);
    assert!(core.settings.proposals().is_empty());
    assert!(keeps(&output).is_empty());
}
#[test]
fn restart_refuses_a_proposal_key_at_or_past_the_counter() {
    use crate::start::{Action, Failure, Linked, Phase, SweepInput};

    for key in [1, 2, 3] {
        let (mut core, limits) = application_core();
        let output = propose(&mut core, &limits, Box::new([set(1, 1)]));
        let mut rows = Map::with_capacity(SNAPSHOT_ROWS);
        remember(&mut rows, &output);
        let row = rows.get_mut(&s::Key::Proposal { proposer: Proposer::Party(1), proposal: 2 }).unwrap();
        let s::Record::Proposal { value, .. } = row else { panic!("proposal row") };
        value.key = Some(key);
        let mut restarted = load_settings(&core, &limits, &rows);
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        assert_eq!(restarted.settings.current().keys, 2);
        assert_eq!(restarted.finish_restored_settings(&env, &mut Queue::uncapped()), key < 2);
        if key >= 2 {
            let expected = Failure::Link {
                record: Key::Core(CoreKey::Settings(s::Key::Proposal { proposer: Proposer::Party(1), proposal: 2 })),
                linked: Linked::SettingsProposal { proposer: Proposer::Party(1), proposal: 2 },
            };
            assert_eq!(restarted.start_failure(), Some(expected.clone()));
            assert!(!restarted.start_opened());
            assert!(!restarted.finish_restored_settings(&env, &mut Queue::uncapped()));
            assert_eq!(restarted.start_failure(), Some(expected));
            continue;
        }
        // Supply the proposal's owner and tasks row before linking the valid set.
        let person = people::Stored::Person { number: 1, identity: core.people.identity(1).unwrap().clone() };
        assert_ne!(restarted.restore(&env, Record::People(person)), Restore::Refused);
        for request in &output {
            if let Output::Port(Request::Write(Write::Save(Record::Tasks(row)))) = request {
                assert_ne!(restarted.restore(&env, Record::Tasks(row.clone())), Restore::Refused);
            }
        }
        let mut out = Queue::uncapped();
        let mut action = restarted.start_done(&env, Phase::LoadCore, &mut out);
        for _ in 0_u32..64 {
            action = match action {
                Action::Step(Phase::RestoreConnector { connector }) => {
                    let _out = connector_step(
                        &mut restarted,
                        &env,
                        connector,
                        contract::Up::Settings(contract::settings::Up::Defaults {
                            defaults: Box::default(),
                            dropped: Box::default(),
                        }),
                    );
                    restarted.start_done(&env, Phase::RestoreConnector { connector }, &mut out)
                }
                Action::Step(Phase::Sweep) => restarted.start_sweep(&env, SweepInput::Finished, &mut out),
                Action::Step(phase) => restarted.start_done(&env, phase, &mut out),
                Action::Commit(token) => restarted.start_resume(&env, token, &mut out),
                Action::Idle => break,
                Action::Refused(failure) => panic!("key below the counter restores: {failure:?}"),
            };
        }
        assert_eq!(restarted.start_failure(), None);
        assert!(restarted.start_opened());
    }
}

#[test]
fn the_last_drawable_proposal_key_advances_without_wrapping() {
    let (mut core, limits) = application_core();
    core.settings.current_mut().keys = u64::MAX - 1;
    let output = propose(&mut core, &limits, Box::new([set(1, 1)]));
    let proposal = proposed(&output);
    assert_eq!(core.settings.proposals().get(&(Proposer::Party(1), proposal)).unwrap().key, Some(u64::MAX - 1));
    assert_eq!(core.settings.current().keys, u64::MAX);
    assert_eq!(keeps(&output).as_ref(), &[(2, u64::MAX - 1)]);
}
#[test]
fn accepting_the_last_proposal_preserves_the_counter_in_its_revision() {
    let (mut core, limits, proposal, mut rows) = pending_application();
    let output = ask(
        &mut core,
        &limits,
        decision(proposal, people::ProposalDecision::Accept),
        Box::new([Box::new([connector::Judged::Accept { size: 7, charters: Box::default() }])]),
    );
    remember(&mut rows, &output);
    assert!(core.settings.proposals().is_empty());
    let mut restarted = restart(&core, &limits, &rows);
    assert_eq!(keeps(&offer(&mut restarted, Proposer::Party(1), 7)).as_ref(), &[(2, 2)]);
}
