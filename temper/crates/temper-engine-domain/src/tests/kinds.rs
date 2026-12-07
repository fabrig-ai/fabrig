//! The root's typed settings routes (temper/docs/design/domain/routing.md, 6;
//! temper/docs/design/protocol/configuration/settings-kinds.md, 1).

use jig_domain_core::test_access;
mod copy;
mod limit_reads;
use super::*;
use crate::{Domain, KindValue, Limits as RootLimits, Work};
use jig_domain_authority as authority;
use jig_domain_core::engine::store as engine_store;
use jig_domain_core::{effects::connector, settings::application};
use skein_lib::Env;
use temper_client_protocol_wire::v1::Record as CodecRecord;
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_step_kit::project_kinds::{
    CI_COMMIT, CI_REPOSITORY, KIND_LANDING, LANDING_NUMBER, PROJECT, PROJECT_RULE, PROJECT_RULES, REFUSED_CI_COMMIT,
    RULE, RULE_BYTES, changed_landing_kinds, home_revision, landing_file_revision, landing_item, landing_kind_row,
    project_rule_value, rule, seed_landing_kinds, sized_landing, stored_queue,
};

const PROPOSAL: u64 = 7;
const WITHDRAWN_PROPOSAL: u64 = 8;
const CHARTERS: u32 = 8;
const OWNER: Token = Token::new(19);
const RESTORE_OWNER: Token = Token::new(20);
// A charter's encoded u32 occupies four bytes.
const CHARTER_BYTES: u32 = 4;

fn charter(number: u32) -> settings::SizedValue {
    settings::SizedValue { value: settings::Value::Charter(number), size: CHARTER_BYTES }
}

fn root() -> (Domain, Env<RootLimits>) {
    root_with_limits(&resume_fixture::limits())
}

fn root_with_limits(limits: &RootLimits) -> (Domain, Env<RootLimits>) {
    root_with_config(resume_fixture::config(7), *limits)
}

fn root_with_config(config: crate::Config, mut limits: RootLimits) -> (Domain, Env<RootLimits>) {
    limits.tasks.charters = CHARTERS;
    let (mut domain, env) = resume_fixture::root_with_config_and_limits(config, &limits);
    domain.forge.give_settings_defaults(Box::new([
        settings::Stock { kind: 1, scope: 0, number: RULE, value: rule(true) },
        settings::Stock { kind: 3, scope: 0, number: 1, value: charter(2) },
        settings::Stock { kind: 3, scope: 0, number: 2, value: charter(4) },
    ]));
    (domain, env)
}

fn project_rule(edit: application::Edit) -> application::Item {
    application::Item { kind: 2, scope: PROJECT, number: RULE, edit }
}

fn values(value: settings::SizedValue) -> Box<[KindValue]> {
    Box::new([KindValue { kind: 2, scope: PROJECT, number: RULE, value }])
}

fn ask(domain: &mut Domain, env: &Env<RootLimits>, decision: &mut Decision, ask: jig_domain_contract::settings::Ask) {
    let mut requests = Queue::uncapped();
    requests.push(jig_domain_core::Request::Ask(
        jig_domain_contract::Connector(domain.config.forge_connector),
        jig_domain_contract::Ask::Settings(ask),
    ));
    route_requests_for_test(domain, env, decision, requests);
}

// Structural tests step the root at a handoff; copy its fixture's facts into that handoff.
#[expect(clippy::manual_map, reason = "fixture boxes optional charter facts without closures")]
pub(crate) fn facts(domain: &Domain) -> Box<jig_domain_contract::settings::Facts> {
    use jig_domain_contract::settings::{CharterFacts, Facts, Member, Project, Roster};
    let core = test_access::core(&domain.engine);
    let mut facts = Facts::rules_only(core.settings.current().newest(), core.settings.current().rules().clone());
    let mut projects = List::with_capacity(core.projects.numbers().len());
    for &number in core.projects.numbers() {
        projects
            .push(Project {
                number,
                name: None,
                open: core.open_project(number),
                template_overrides: Box::default(),
                staged_template_overrides: None,
                charter_set: None,
                older_charter_sets: Box::new([]),
            })
            .unwrap();
    }
    facts.projects = projects.into_boxed();
    let mut scopes = skein_lib::Set::with_capacity(
        core.projects
            .numbers()
            .len()
            .checked_add(u32::try_from(domain.kinds.len()).unwrap())
            .unwrap()
            .checked_add(1)
            .unwrap(),
    );
    for scope in ::core::iter::once(0).chain(core.projects.numbers().iter().copied()) {
        scopes.insert(scope).unwrap();
    }
    // Some structural fixtures seed a people roster without a core project.
    for item in &domain.kinds {
        scopes.insert(item.scope).unwrap();
    }
    let mut rosters = List::with_capacity(scopes.len());
    for &scope in &scopes {
        let mut members = List::uncapped();
        for holder in core.people.project_members(scope).unwrap_or_default() {
            members
                .push(Member {
                    number: holder.person,
                    kind: core.people.kind(holder.person).unwrap(),
                    role: holder.role,
                    identity: core.people.identity(holder.person).unwrap().key.clone(),
                })
                .unwrap();
        }
        rosters.push(Roster { scope, members: members.into_boxed() }).unwrap();
    }
    facts.rosters = rosters.into_boxed();
    facts.tasks = core.tasks.settings_tasks(&scopes);
    facts.current.templates = core.project_templates(0);
    facts.current.catalogue = jig_domain_core::settings::catalogue::entries(core.settings.current());
    let mut charters = List::uncapped();
    for number in core.settings.current().offered_charters() {
        charters
            .push(CharterFacts {
                made: core.settings.current().made_charter(number, false, &[]).unwrap(),
                offered: match core.charter(number) {
                    Some(charter) => Some(Box::new(charter.clone())),
                    None => None,
                },
                overlay: match core.settings.current().overlay(jig_domain_core::settings::Setting::Charter(number)) {
                    Some(overlay) => Some(Box::new(overlay.clone())),
                    None => None,
                },
            })
            .unwrap();
    }
    facts.current.charters = charters.into_boxed();
    Box::new(facts)
}

fn judge(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    decision: &mut Decision,
    proposal: Option<u64>,
    items: Box<[application::Item]>,
) {
    ask(
        domain,
        env,
        decision,
        jig_domain_contract::settings::Ask::Judge { facts: facts(domain), owner: OWNER, revision: 2, proposal, items },
    );
}

fn answer(domain: &mut Domain) -> Box<[connector::Judged]> {
    let Some(Work::Connector(
        _,
        jig_domain_contract::Up::Settings(jig_domain_contract::settings::Up::Judged { owner, judged }),
    )) = domain.work.pop()
    else {
        panic!("the same step returns SettingsJudged to the core");
    };
    assert_eq!(owner, OWNER);
    assert!(domain.work.is_empty());
    judged
}

fn keep_project_rule(domain: &mut Domain, env: &Env<RootLimits>) -> Decision {
    domain.kinds = values(rule(false));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    ask(
        domain,
        env,
        &mut decision,
        jig_domain_contract::settings::Ask::Keep {
            facts: facts(domain),
            revision: 2,
            proposal: None,
            items: Box::new([project_rule(application::Edit::Set(Box::default()))]),
        },
    );
    decision
}

fn assert_status_marked(edit: application::Edit) {
    let (mut domain, env) = root();
    let value =
        settings::SizedValue { value: settings::Value::StatusAgent(settings::StatusAgent { on: true }), size: 1 };
    let on = match &edit {
        application::Edit::Set(_) => true,
        application::Edit::Remove | application::Edit::Reset => false,
    };
    if on {
        domain.kinds = Box::new([KindValue { kind: 23, scope: PROJECT, number: 1, value }]);
    } else {
        domain.forge.keep_settings(
            &env.with(env.limits.forge),
            2,
            None,
            &[settings::Asked { kind: 23, scope: PROJECT, number: 1, edit: settings::Edit::Set(value) }],
            &mut Queue::uncapped(),
        );
    }
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let facts = facts(&domain);
    ask(
        &mut domain,
        &env,
        &mut decision,
        jig_domain_contract::settings::Ask::Keep {
            facts,
            revision: 3,
            proposal: None,
            items: Box::new([application::Item { kind: 23, scope: PROJECT, number: 1, edit }]),
        },
    );
    assert_eq!(domain.forge.status_agent(PROJECT), on);
    let mut marked = false;
    for work in &domain.work {
        if let Work::ForgeSettings(out) = work {
            for effect in out {
                if let forge::Request::Marked { tasks } = effect {
                    marked |= tasks.as_ref() == [forge::status_subject(PROJECT)];
                }
            }
        }
    }
    assert!(marked, "the project's status is marked");
}

#[test]
fn saving_the_status_agent_switch_marks_status() {
    assert_status_marked(application::Edit::Set(Box::default()));
}

#[test]
fn removing_the_status_agent_switch_marks_status() {
    assert_status_marked(application::Edit::Remove);
}

#[test]
fn resetting_the_status_agent_switch_marks_status() {
    assert_status_marked(application::Edit::Reset);
}

fn restored(kind: u32, scope: u32, number: u32, edit: application::RestoredEdit) -> application::Restored {
    application::Restored { kind, scope, number, edit }
}

fn restore_proposal(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    decision: &mut Decision,
    owner: Token,
    items: Box<[application::Restored]>,
) {
    ask(
        domain,
        env,
        decision,
        jig_domain_contract::settings::Ask::Restore { facts: facts(domain), owner, proposal: PROPOSAL, items },
    );
}

fn restored_answer(domain: &mut Domain, expected_owner: Token) -> Box<[connector::Judged]> {
    let Some(Work::Connector(
        _,
        jig_domain_contract::Up::Settings(jig_domain_contract::settings::Up::Restored { owner, judged }),
    )) = domain.work.pop()
    else {
        panic!("the same step returns SettingsRestored to the core");
    };
    assert_eq!(owner, expected_owner);
    judged
}

fn committed_writes(domain: &mut Domain, env: &Env<RootLimits>, decision: Decision) -> Box<[Write]> {
    let mut out = Queue::uncapped();
    crate::domain::close(domain, env, decision, &mut out);
    let Some(Output::Commit { writes, .. }) = crate::decision::commit(&mut domain.journal, &env.limits.journal) else {
        panic!("the settings rows commit in the root's decision");
    };
    writes
}

fn saved(slot: settings::SettingSlot, edit: settings::Edit) -> Write {
    Write::Save(Record::Forge {
        row: Box::new(forge::Stored::Setting(settings::SettingRow {
            key: settings::SettingKey { kind: 2, scope: PROJECT, number: RULE, slot },
            edit,
        })),
    })
}

#[test]
fn a_judge_ask_is_answered_in_the_same_step() {
    let (mut domain, env) = root();
    domain.kinds = values(rule(false));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(&mut domain, &env, &mut decision, None, Box::new([project_rule(application::Edit::Set(Box::default()))]));
    assert_eq!(
        answer(&mut domain).as_ref(),
        &[connector::Judged::Accept { size: RULE_BYTES, charters: Box::default() }]
    );
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    assert!(domain.kinds.is_empty(), "typed values end with the decision");
}

#[test]
fn a_refusal_carries_the_forges_words() {
    let (mut domain, env) = root();
    domain.kinds = Box::new([KindValue { kind: 3, scope: 0, number: 1, value: charter(0) }]);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(
        &mut domain,
        &env,
        &mut decision,
        None,
        Box::new([application::Item { kind: 3, scope: 0, number: 1, edit: application::Edit::Set(Box::default()) }]),
    );
    assert_eq!(answer(&mut domain).as_ref(), &[connector::Judged::Refuse { why: settings::Refusal::Charter.words() }]);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the refusal table assembles its expected text independently")]
fn a_named_charter_owner_is_judged_by_form_not_existence() {
    use settings::{Area, AreaOwner, ProjectAreas, ProjectTriager};
    let (mut domain, env) = root();
    assert_eq!(test_access::core(&domain.engine).charter_named(b"nobody"), None);
    for (owner, owner_bytes, refused) in [
        (AreaOwner::CharterNamed(b"Triager".as_slice().into()), 1 + 4 + 7, Some("charter Triager")),
        (AreaOwner::Charter(65), 1 + 4, Some("charter 65")),
        (AreaOwner::CharterNamed(b"nobody".as_slice().into()), 1 + 4 + 6, None),
        (AreaOwner::Charter(64), 1 + 4, None),
    ] {
        for (kind, value, size, label) in [
            (
                14,
                settings::Value::ProjectAreas(ProjectAreas {
                    areas: Box::new([Area {
                        name: b"tests".as_slice().into(),
                        words: b"C tests".as_slice().into(),
                        owner: owner.clone(),
                    }]),
                }),
                4 + (4 + 5) + (4 + 7) + owner_bytes,
                "area tests",
            ),
            (15, settings::Value::ProjectTriager(ProjectTriager { owner }), owner_bytes, "triager"),
        ] {
            domain.kinds =
                Box::new([KindValue { kind, scope: PROJECT, number: 1, value: settings::SizedValue { value, size } }]);
            let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
            judge(
                &mut domain,
                &env,
                &mut decision,
                None,
                Box::new([application::Item {
                    kind,
                    scope: PROJECT,
                    number: 1,
                    edit: application::Edit::Set(Box::default()),
                }]),
            );
            let expected = if let Some(owner) = refused {
                connector::Judged::Refuse {
                    why: format!("{label}: owner {owner} is not of the project").into_bytes().into_boxed_slice(),
                }
            } else {
                connector::Judged::Accept { size, charters: Box::default() }
            };
            assert_eq!(answer(&mut domain).as_ref(), &[expected]);
            crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
        }
    }
}

#[test]
fn a_set_without_its_typed_value_is_refused_as_another_kind() {
    let (mut domain, env) = root();
    // None of kind, scope and number can substitute for another item's value.
    domain.kinds = Box::new([
        KindValue { kind: 1, scope: PROJECT, number: RULE, value: rule(false) },
        KindValue { kind: 2, scope: PROJECT + 1, number: RULE, value: rule(false) },
        KindValue { kind: 2, scope: PROJECT, number: RULE + 1, value: rule(false) },
    ]);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(
        &mut domain,
        &env,
        &mut decision,
        None,
        Box::new([project_rule(application::Edit::Set(b"opaque bytes".as_slice().into()))]),
    );
    assert_eq!(answer(&mut domain).as_ref(), &[connector::Judged::Refuse { why: settings::Refusal::Value.words() }]);
}

#[test]
fn a_keep_ask_writes_the_forges_rows() {
    let (mut domain, env) = root();
    let decision = keep_project_rule(&mut domain, &env);
    let writes = committed_writes(&mut domain, &env, decision);
    assert!(writes.contains(&saved(settings::SettingSlot::Change, settings::Edit::Set(rule(false)))));
    assert_eq!(domain.forge.setting(2, PROJECT, RULE), Some(&rule(false)));
    assert!(domain.kinds.is_empty());
}

#[test]
fn a_proposal_is_kept_judged_from_its_kept_values_and_dropped() {
    let (mut domain, env) = root();
    domain.kinds = values(rule(false));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    // Set, Remove and Reset stay in the connector's item order.
    let items = Box::new([
        project_rule(application::Edit::Set(Box::default())),
        application::Item { kind: 1, scope: 0, number: RULE, edit: application::Edit::Remove },
        application::Item { kind: 3, scope: 0, number: 1, edit: application::Edit::Reset },
    ]);
    ask(
        &mut domain,
        &env,
        &mut decision,
        jig_domain_contract::settings::Ask::KeepProposal { proposal: PROPOSAL, items: items.clone() },
    );
    let writes = committed_writes(&mut domain, &env, decision);
    assert!(writes.contains(&saved(settings::SettingSlot::Proposal(PROPOSAL), settings::Edit::Set(rule(false)))));
    // The next decision has no entrance values; the forge owns the proposal's.
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(&mut domain, &env, &mut decision, Some(PROPOSAL), items.clone());
    assert_eq!(
        answer(&mut domain).as_ref(),
        &[
            connector::Judged::Accept { size: RULE_BYTES, charters: Box::default() },
            connector::Judged::Accept { size: 0, charters: Box::default() },
            connector::Judged::Same,
        ]
    );
    let facts = facts(&domain);
    ask(
        &mut domain,
        &env,
        &mut decision,
        jig_domain_contract::settings::Ask::Keep { facts, revision: 2, proposal: Some(PROPOSAL), items },
    );
    let writes = committed_writes(&mut domain, &env, decision);
    assert!(writes.contains(&saved(settings::SettingSlot::Change, settings::Edit::Set(rule(false)))));
    assert!(writes.contains(&Write::Erase(Key::Forge(forge::Key::Setting(settings::SettingKey {
        kind: 2,
        scope: PROJECT,
        number: RULE,
        slot: settings::SettingSlot::Proposal(PROPOSAL),
    })))));
    assert!(domain.forge.proposal_settings(PROPOSAL).is_empty());
    domain.kinds = values(rule(true));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    ask(
        &mut domain,
        &env,
        &mut decision,
        jig_domain_contract::settings::Ask::KeepProposal {
            proposal: WITHDRAWN_PROPOSAL,
            items: Box::new([project_rule(application::Edit::Set(Box::default()))]),
        },
    );
    committed_writes(&mut domain, &env, decision);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    ask(
        &mut domain,
        &env,
        &mut decision,
        jig_domain_contract::settings::Ask::DropProposal { proposal: WITHDRAWN_PROPOSAL },
    );
    let writes = committed_writes(&mut domain, &env, decision);
    assert!(writes.contains(&Write::Erase(Key::Forge(forge::Key::Setting(settings::SettingKey {
        kind: 2,
        scope: PROJECT,
        number: RULE,
        slot: settings::SettingSlot::Proposal(WITHDRAWN_PROPOSAL),
    })))));
    assert!(domain.forge.proposal_settings(WITHDRAWN_PROPOSAL).is_empty());
    assert_eq!(domain.forge.setting(2, PROJECT, RULE), Some(&rule(false)));
}

#[test]
fn a_restore_ask_reaches_the_forge_and_its_answer_reaches_the_core() {
    let (mut domain, env) = root();
    let forge_env = crate::translate::environment_forge(&env);
    let previous = [
        settings::Asked { kind: 2, scope: PROJECT, number: RULE, edit: settings::Edit::Set(rule(false)) },
        settings::Asked { kind: 3, scope: 0, number: 1, edit: settings::Edit::Set(charter(6)) },
    ];
    let current = [
        settings::Asked { edit: settings::Edit::Set(rule(true)), ..previous[0].clone() },
        settings::Asked { edit: settings::Edit::Set(charter(2)), ..previous[1].clone() },
    ];
    domain.forge.keep_settings(&forge_env, 2, None, &previous, &mut Queue::uncapped());
    domain.forge.keep_settings(&forge_env, 3, None, &current, &mut Queue::uncapped());
    domain.kinds = values(rule(true));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    restore_proposal(
        &mut domain,
        &env,
        &mut decision,
        RESTORE_OWNER,
        Box::new([
            restored(3, 0, 1, application::RestoredEdit::Set { revision: 3 }),
            restored(2, PROJECT, RULE + 1, application::RestoredEdit::Set { revision: 3 }),
            restored(2, PROJECT, RULE, application::RestoredEdit::Set { revision: 3 }),
            restored(1, 0, RULE, application::RestoredEdit::Remove),
            restored(3, 0, 2, application::RestoredEdit::Reset),
        ]),
    );
    let judged = restored_answer(&mut domain, RESTORE_OWNER);
    assert_eq!(
        judged.as_ref(),
        &[
            connector::Judged::Accept { size: CHARTER_BYTES, charters: Box::new([6]) },
            connector::Judged::Refuse { why: settings::Refusal::Replaced.words() },
            connector::Judged::Accept { size: RULE_BYTES, charters: Box::default() },
            connector::Judged::Accept { size: 0, charters: Box::default() },
            connector::Judged::Accept { size: CHARTER_BYTES, charters: Box::new([4]) },
        ]
    );
    let writes = committed_writes(&mut domain, &env, decision);
    assert!(writes.contains(&saved(settings::SettingSlot::Proposal(PROPOSAL), settings::Edit::Set(rule(false)))));
    let kept = domain.forge.proposal_settings(PROPOSAL);
    assert_eq!(kept.len(), 4);
    for (key, edit) in &kept {
        assert!(writes.contains(&Write::Save(Record::Forge {
            row: Box::new(forge::Stored::Setting(settings::SettingRow { key: *key, edit: edit.clone() })),
        })));
    }
    assert_eq!(domain.forge.setting(2, PROJECT, RULE), Some(&rule(true)));
    assert_eq!(domain.forge.charters(), forge::ForgeCharters { change: 2, review: 4 });
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(
        &mut domain,
        &env,
        &mut decision,
        Some(PROPOSAL),
        Box::new([project_rule(application::Edit::Set(Box::default()))]),
    );
    assert_eq!(
        answer(&mut domain).as_ref(),
        &[connector::Judged::Accept { size: RULE_BYTES, charters: Box::default() }]
    );
}

#[test]
fn a_forget_ask_erases_only_older_replaced_rows_in_the_roots_decision() {
    let (mut domain, env) = root();
    let forge_env = crate::translate::environment_forge(&env);
    for (revision, value) in [(1, rule(true)), (2, rule(false)), (3, rule(true))] {
        domain.forge.keep_settings(
            &forge_env,
            revision,
            None,
            &[settings::Asked { kind: 2, scope: PROJECT, number: RULE, edit: settings::Edit::Set(value) }],
            &mut Queue::uncapped(),
        );
    }
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    ask(&mut domain, &env, &mut decision, jig_domain_contract::settings::Ask::ForgetReplaced { before: 3 });
    let writes = committed_writes(&mut domain, &env, decision);
    let setting_key =
        settings::SettingKey { kind: 2, scope: PROJECT, number: RULE, slot: settings::SettingSlot::Replaced(2) };
    assert!(writes.contains(&Write::Erase(Key::Forge(forge::Key::Setting(setting_key)))));
    assert!(!writes.contains(&Write::Erase(Key::Forge(forge::Key::Setting(settings::SettingKey {
        slot: settings::SettingSlot::Replaced(3),
        ..setting_key
    })))));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    restore_proposal(
        &mut domain,
        &env,
        &mut decision,
        OWNER,
        Box::new([
            restored(2, PROJECT, RULE, application::RestoredEdit::Set { revision: 2 }),
            restored(2, PROJECT, RULE, application::RestoredEdit::Set { revision: 3 }),
        ]),
    );
    let judged = restored_answer(&mut domain, OWNER);
    assert_eq!(
        judged.as_ref(),
        &[
            connector::Judged::Refuse { why: settings::Refusal::Replaced.words() },
            connector::Judged::Accept { size: RULE_BYTES, charters: Box::default() },
        ]
    );
    assert_eq!(domain.forge.setting(2, PROJECT, RULE), Some(&rule(true)));
}

pub(super) fn connector_restore_config(limits: &RootLimits, declared: bool) -> crate::Config {
    use jig_domain_core::settings::{Kind, KindScope};
    let mut config = resume_fixture::config(7);
    config.kinds_stock = Box::new([
        settings::Stock { kind: 1, scope: 0, number: RULE, value: rule(true) },
        settings::Stock { kind: 3, scope: 0, number: 1, value: charter(1) },
    ]);
    if declared {
        config.core.kinds = Box::new([
            Kind {
                number: 1,
                scope: KindScope::Deployment,
                connector: 0,
                value_bytes: RULE_BYTES,
                per_scope: limits.forge.landing_rules,
                charters: 0,
            },
            Kind {
                number: 3,
                scope: KindScope::Deployment,
                connector: 0,
                value_bytes: CHARTER_BYTES,
                per_scope: 2,
                charters: 1,
            },
        ]);
    }
    config
}

fn at_connector_restore(declared: bool) -> (Domain, Env<RootLimits>) {
    use jig_domain_core::start::Phase;
    let limits = resume_fixture::limits();
    let config = connector_restore_config(&limits, declared);
    let mut domain = Domain::new(config, &limits).unwrap();
    let env = Env { now: skein_lib::Time::ZERO, wall: Wall::EPOCH, limits };
    crate::step(&mut domain, &env, crate::Event::Restart { pending: false });
    resume_fixture::StartStore::new().advance(
        &mut domain,
        &env,
        resume_fixture::Until::Phase(Phase::RestoreConnector { connector: 0 }),
    );
    assert_eq!(domain.start_phase(), Some(Phase::RestoreConnector { connector: 0 }));
    (domain, env)
}

#[test]
fn a_start_gives_the_forge_its_defaults() {
    use jig_domain_core::start::Phase;
    let (mut domain, env) = at_connector_restore(true);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    for (kind, value) in [(1, rule(true)), (3, charter(2))] {
        forge::step(
            &mut domain.forge,
            &crate::translate::environment_forge(&env),
            forge::Event::Restore {
                record: forge::Stored::Setting(settings::SettingRow {
                    key: settings::SettingKey { kind, scope: 0, number: 1, slot: settings::SettingSlot::Default },
                    edit: settings::Edit::Set(value),
                }),
            },
            &mut Queue::uncapped(),
        );
    }
    assert_eq!(domain.forge.setting(3, 0, 1), Some(&charter(2)), "the stored default reached the forge");
    crate::route::forge_route::restore_page(&mut domain, &env, &mut decision, Box::new([]), None);
    assert_eq!(domain.start_phase(), Some(Phase::RestoreConnector { connector: 0 }));
    let Some(Work::Connector(
        jig_domain_contract::Connector(0),
        jig_domain_contract::Up::Settings(jig_domain_contract::settings::Up::Defaults { defaults, dropped: _ }),
    )) = domain.work.pop()
    else {
        panic!("the core receives the defaults before the restore completes");
    };
    assert_eq!(
        defaults.as_ref(),
        &[
            connector::DefaultState {
                kind: 1,
                scope: 0,
                number: RULE,
                size: RULE_BYTES,
                charters: Box::default(),
                differs: false
            },
            connector::DefaultState {
                kind: 3,
                scope: 0,
                number: 1,
                size: CHARTER_BYTES,
                charters: Box::new([1]),
                differs: true
            },
        ]
    );
    let Some(Work::Connector(
        jig_domain_contract::Connector(0),
        jig_domain_contract::Up::Lifecycle(jig_domain_contract::lifecycle::Up::Done {
            stage: forge::RestartStage::Restored,
        }),
    )) = domain.work.pop()
    else {
        panic!("the forge restore completes after its defaults");
    };
    assert!(domain.work.is_empty());
    assert!(domain.kinds_stock.is_none(), "defaults are given once at this start");
    assert_eq!(domain.forge.setting(3, 0, 1), Some(&charter(1)));
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
}

#[test]
fn save_settings_defaults_writes_the_forges_rows() {
    let (mut domain, env) = root();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    ask(&mut domain, &env, &mut decision, jig_domain_contract::settings::Ask::SaveDefaults { revision: Some(2) });
    crate::route::route_into(&mut domain, &env, &mut decision);
    let writes = committed_writes(&mut domain, &env, decision);
    for (kind, number, value) in [(1, RULE, rule(true)), (3, 1, charter(2)), (3, 2, charter(4))] {
        assert!(writes.contains(&Write::Save(Record::Forge {
            row: Box::new(forge::Stored::Setting(settings::SettingRow {
                key: settings::SettingKey { kind, scope: 0, number, slot: settings::SettingSlot::Default },
                edit: settings::Edit::Set(value),
            })),
        })));
    }
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    ask(&mut domain, &env, &mut decision, jig_domain_contract::settings::Ask::SaveDefaults { revision: None });
    crate::route::route_into(&mut domain, &env, &mut decision);
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    assert!(
        crate::decision::commit(&mut domain.journal, &env.limits.journal).is_none(),
        "matching defaults need no further rows, even without a revision"
    );
}

#[test]
fn no_kinds_declared_gives_the_forge_defaults_without_a_core_event() {
    let (mut domain, env) = at_connector_restore(false);
    assert!(domain.kinds_stock.is_none(), "undeclared stock goes to the forge during construction");
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::forge_route::restore_page(&mut domain, &env, &mut decision, Box::new([]), None);
    let Some(Work::Connector(
        jig_domain_contract::Connector(0),
        jig_domain_contract::Up::Lifecycle(jig_domain_contract::lifecycle::Up::Done {
            stage: forge::RestartStage::Restored,
        }),
    )) = domain.work.pop()
    else {
        panic!("the forge restore completes after its defaults");
    };
    assert!(domain.work.is_empty(), "no SettingsDefaults precedes the restore completion");
    assert_eq!(domain.forge.setting(1, 0, RULE), Some(&rule(true)));
}

#[test]
fn the_rules_default_carries_the_standing_requirements() {
    let limits = resume_fixture::limits();
    let mut config = resume_fixture::config(7);
    let base = config.core.defaults.rules.requirements.clone();
    // Supplying one standing requirement already must not duplicate it.
    let standing = temper_engine_domain_translate::landing_policy::standing_requirements(0);
    let mut supplied = List::uncapped();
    for requirement in &base {
        supplied.push(requirement.clone()).unwrap();
    }
    supplied.push(standing[0].clone()).unwrap();
    config.core.defaults.rules.requirements = supplied.into_boxed();
    let (domain, _) = resume_fixture::root_with_config_and_limits(config, &limits);
    let requirements = &test_access::core(&domain.engine).settings.current().rules().requirements;
    assert_eq!(requirements.len(), base.len() + 2);
    for (number, guard, must_be_guarded) in [
        (5, authority::Guard::Guarded, true),
        (6, authority::Guard::Observed { freshness: skein_lib::Duration::ZERO }, false),
    ] {
        let mut count: u32 = 0;
        let mut found = None;
        for requirement in requirements {
            if requirement.judge.requirement == number {
                count += 1;
                found = Some(requirement);
            }
        }
        assert_eq!(count, 1);
        let requirement = found.unwrap();
        assert_eq!(requirement.connector, 0);
        assert_eq!(requirement.kind, 4);
        assert_eq!(requirement.pattern.segments.as_ref(), &[Box::from(b"forge".as_slice())]);
        assert_eq!(requirement.pattern.last, authority::Last::Open(Box::new([])));
        assert_eq!(requirement.judge, authority::Judge { connector: 0, requirement: number, parameters: 0 });
        assert_eq!(requirement.guard, guard);
        assert_eq!(requirement.must_be_guarded, must_be_guarded);
    }
}

#[test]
fn a_worlds_rule_reaches_the_forge_as_a_default() {
    let limits = resume_fixture::limits();
    let mut config = resume_fixture::config(7);
    let deployment = Box::new([crate::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        pattern: authority::Pattern {
            segments: Box::new([Box::from(b"forge".as_slice())]),
            last: authority::Last::Open(Box::new([])),
        },
        enforce: true,
        ci: false,
        up_to_date: true,
        gates: Box::new([crate::Gate { number: 1, blocking: true, freshness: crate::Freshness::Clean }]),
        approvals: Box::new([crate::Approval { role: 0, people: 1, freshness: crate::Freshness::Exact }]),
    }]);
    let mut projects = skein_lib::Map::with_capacity(1);
    let mut project = deployment.clone();
    project[0].sets = Box::new([3, 1]);
    projects.insert(PROJECT, project.as_slice().into()).unwrap();
    config.kinds_stock = crate::landing_stock(deployment.as_slice(), &projects, 1, 4);
    for item in &mut config.kinds_stock {
        if item.kind == 3 {
            item.value.size = CHARTER_BYTES;
        }
    }
    // Restored defaults must not replace this start's world defaults.
    let records = [Record::Forge {
        row: Box::new(forge::Stored::Setting(settings::SettingRow {
            key: settings::SettingKey { kind: 1, scope: 0, number: 1, slot: settings::SettingSlot::Default },
            edit: settings::Edit::Set(rule(true)),
        })),
    }];
    let (domain, _) = resume_fixture::root_with_records(config, &limits, &records);
    let expected = settings::SizedValue {
        size: 0,
        value: settings::Value::Rule(settings::LandingRule {
            sets: Box::new([]),
            pattern: forge::GatePattern {
                segments: Box::new([Box::from(b"forge".as_slice())]),
                last: forge::GateLast::Open(Box::new([])),
            },
            enforce: true,
            ci: false,
            up_to_date: true,
            gates: Box::new([settings::RuleGate {
                number: 1,
                blocking: true,
                freshness: forge::JudgeFreshness::Clean,
            }]),
            approvals: Box::new([settings::RuleApproval {
                role: 0,
                people: 1,
                freshness: forge::JudgeFreshness::Exact,
            }]),
        }),
    };
    assert_eq!(domain.forge.setting(1, 0, 1), Some(&expected));
    let settings::Value::Rule(mut project) = expected.value.clone() else { panic!("rule fixture") };
    project.sets = Box::new([3, 1]);
    let expected_project = settings::SizedValue { size: 0, value: settings::Value::Rule(project) };
    assert_eq!(domain.forge.setting(2, PROJECT, 1), Some(&expected_project));
    assert_eq!(
        domain.forge.setting(3, 0, 1),
        Some(&settings::SizedValue { size: CHARTER_BYTES, value: settings::Value::Charter(1) })
    );
    assert_eq!(
        domain.forge.setting(3, 0, 2),
        Some(&settings::SizedValue { size: CHARTER_BYTES, value: settings::Value::Charter(4) })
    );
}

const READ_SIGN_IN: u64 = 10;
const READ_REPLY: skein_lib::ReplyTo = skein_lib::ReplyTo::new(Token::new(93));
fn reader(role: Option<jig_domain_people::Role>) -> (Domain, Env<RootLimits>) {
    reader_in(role, jig_domain_people::DEPLOYMENT)
}
fn reader_in(role: Option<jig_domain_people::Role>, project: u32) -> (Domain, Env<RootLimits>) {
    reader_with_identity(
        role,
        project,
        jig_domain_people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
    )
}
fn reader_with_identity(
    role: Option<jig_domain_people::Role>,
    project: u32,
    key: jig_domain_people::IdentityKey,
) -> (Domain, Env<RootLimits>) {
    ready_reader(root(), role, project, key)
}

fn ready_reader(
    (mut domain, env): (Domain, Env<RootLimits>),
    role: Option<jig_domain_people::Role>,
    project: u32,
    key: jig_domain_people::IdentityKey,
) -> (Domain, Env<RootLimits>) {
    use jig_domain_people as people;
    let mut out = Queue::uncapped();
    restore_people(
        &mut domain,
        &env,
        [
            people::Stored::Person {
                number: 1,
                identity: people::Identity { key, login: Box::new([]), name: Box::new([]) },
            },
            people::Stored::SignIn { number: READ_SIGN_IN, person: 1, expires: Wall::from_nanos(100) },
            people::Stored::Roles {
                project,
                holdings: match role {
                    Some(role) => Box::new([people::Holding { person: 1, role }]),
                    None => Box::new([]),
                },
            },
        ],
        Some(&mut out),
    );
    (domain, env)
}
fn read_forge(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    sign_in: u64,
    scope: jig_domain_people::ApplicationScope,
    query: crate::ForgeRead,
) -> Delivery {
    read_forge_with_revision(domain, env, sign_in, scope, query, None)
}
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "the fixture handles store acknowledgements and one party read answer"
)]
fn read_forge_with_revision(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    sign_in: u64,
    scope: jig_domain_people::ApplicationScope,
    query: crate::ForgeRead,
    revision: Option<&jig_domain_core::settings::Revision>,
) -> Delivery {
    crate::try_step(
        domain,
        env,
        crate::Event::Party(crate::PartyInput::ForgeRead { reply: READ_REPLY, sign_in, scope, query }),
    )
    .unwrap();
    let mut out = Queue::uncapped();
    for _ in 0_u32..32 {
        crate::release(domain, env, &mut out);
        while let Some(request) = out.pop() {
            match request {
                crate::Request::Party(crate::PartyRequest::Deliver(delivery)) => return delivery,
                crate::Request::Store(crate::StoreRequest::Engine(engine_store::Out::Load { load, .. })) => {
                    crate::try_step(
                        domain,
                        env,
                        crate::Event::Store(crate::StoreInput::Engine(engine_store::In::Loaded {
                            load,
                            result: engine_store::Answer::Rows(engine_store::Rows::Read {
                                rows: match revision {
                                    None => Box::from([]),
                                    Some(revision) => Box::from([jig_domain_core::reads::Row {
                                        value: jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                                            jig_domain_core::settings::Record::Revision {
                                                history: false,
                                                revision: revision.clone(),
                                            },
                                        )),
                                        owner: None,
                                        summary: None,
                                        ancestors: Box::new([]),
                                        related: None,
                                        unjoined: None,
                                        ended_read: None,
                                        linked: Box::new([]),
                                        inbox: None,
                                    }]),
                                },
                                next: None,
                            }),
                        })),
                    )
                    .unwrap();
                }
                crate::Request::Store(crate::StoreRequest::Commit { number, .. }) => {
                    crate::try_step(domain, env, crate::Event::Store(crate::StoreInput::Committed { number, fill: 0 }))
                        .unwrap();
                }
                crate::Request::ToChild(released) => {
                    crate::try_step(domain, env, crate::Event::Released(released)).unwrap();
                }
                other => panic!("unexpected read output: {other:?}"),
            }
        }
    }
    panic!("one read answer");
}
#[test]
fn forge_setting_reads_follow_kept_removed_and_reset_values() {
    use jig_domain_people::{ApplicationScope, Role};
    let (mut domain, env) = reader(Some(Role::Observer));
    for (kind, default, changed) in [
        (1, rule(true), rule(false)),
        (
            11,
            settings::SizedValue {
                value: settings::Value::Goal(settings::TemplateGoal { design: false, close_out: false }),
                size: 2,
            },
            settings::SizedValue {
                value: settings::Value::Goal(settings::TemplateGoal { design: true, close_out: true }),
                size: 2,
            },
        ),
    ] {
        domain.forge.give_settings_defaults(Box::new([settings::Stock {
            kind,
            scope: 0,
            number: RULE,
            value: default.clone(),
        }]));
        let query = crate::ForgeRead::Setting { kind, scope: 0, number: RULE };
        for edit in [settings::Edit::Set(changed), settings::Edit::Remove, settings::Edit::Reset] {
            let mut out = Queue::uncapped();
            domain.forge.keep_settings(
                &crate::translate::environment_forge(&env),
                2,
                None,
                &[settings::Asked { kind, scope: 0, number: RULE, edit: edit.clone() }],
                &mut out,
            );
            let expected = match edit {
                settings::Edit::Set(value) => Some(Box::new(value)),
                settings::Edit::Remove => None,
                settings::Edit::Reset => Some(Box::new(default.clone())),
            };
            assert_eq!(
                read_forge(&mut domain, &env, READ_SIGN_IN, ApplicationScope::Deployment, query.clone()),
                Delivery::ForgeRead {
                    reply: READ_REPLY,
                    answer: crate::ForgeReadAnswer::Setting {
                        areas_from: None,
                        combine_from: None,
                        stock: None,
                        files: Box::default(),
                        value: expected,
                        revision: None
                    }
                }
            );
        }
        assert_eq!(
            read_forge(
                &mut domain,
                &env,
                READ_SIGN_IN,
                ApplicationScope::Deployment,
                crate::ForgeRead::Setting { kind, scope: 0, number: RULE + 1 }
            ),
            Delivery::ForgeRead {
                reply: READ_REPLY,
                answer: crate::ForgeReadAnswer::Setting {
                    areas_from: None,
                    combine_from: None,
                    stock: None,
                    files: Box::default(),
                    value: None,
                    revision: None
                }
            }
        );
    }
}

#[test]
fn a_revision_setting_answer_names_the_revision_it_read() {
    use jig_domain_core::settings::{self as s, application as a};
    use jig_domain_people::{ApplicationScope, Role};
    for has_value in [false, true] {
        let (mut domain, env) = reader_in(Some(Role::Member), PROJECT);
        let revision = test_access::core(&domain.engine).settings.current().newest();
        domain.forge.keep_settings(
            &crate::translate::environment_forge(&env),
            u64::from(revision),
            None,
            &[settings::Asked { kind: 6, scope: PROJECT, number: 1, edit: settings::Edit::Set(stored_questions()) }],
            &mut Queue::uncapped(),
        );
        let record = s::Revision {
            head: test_access::core(&domain.engine).settings.current().newest_head().clone(),
            items: Box::new([]),
            applications: if has_value {
                Box::from([a::RevisionRecorded {
                    kind: 6,
                    scope: PROJECT,
                    number: 1,
                    edit: a::SizedEdit::Set { size: 1 },
                    replaced: a::Replaced::NotOffered,
                }])
            } else {
                Box::from([])
            },
        };
        assert_eq!(
            read_forge_with_revision(
                &mut domain,
                &env,
                READ_SIGN_IN,
                ApplicationScope::Project(PROJECT),
                crate::ForgeRead::RevisionSetting { kind: 6, scope: PROJECT, number: 1, revision },
                Some(&record),
            ),
            Delivery::ForgeRead {
                reply: READ_REPLY,
                answer: crate::ForgeReadAnswer::Setting {
                    areas_from: None,
                    combine_from: None,
                    stock: None,
                    files: Box::default(),
                    value: if has_value { Some(Box::new(stored_questions())) } else { None },
                    revision: Some(revision),
                },
            }
        );
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the fixture checks the same application kind through settings admission and replay"
)]
fn a_setting_answer_names_the_same_revision_as_its_committed_inventory() {
    use jig_domain_core::settings::{self as s, Kind, KindScope};
    use jig_domain_people::{self as people, ApplicationScope};
    let mut config = resume_fixture::config(7);
    config.core.kinds = Box::new([
        Kind { number: 2, scope: KindScope::Project, connector: 0, value_bytes: 4096, per_scope: 1, charters: 0 },
        Kind { number: 4, scope: KindScope::Project, connector: 0, value_bytes: 4096, per_scope: 1, charters: 0 },
    ]);
    config.kinds_stock = Box::new([settings::Stock { kind: 2, scope: PROJECT, number: 1, value: rule(true) }]);
    let identity = config.core.owners[0].identity.clone();
    let limits = resume_fixture::limits();
    let mut domain = Domain::new(config, &limits).unwrap();
    let env = Env { now: skein_lib::Time::ZERO, wall: Wall::EPOCH, limits };
    crate::step(&mut domain, &env, crate::Event::Restart { pending: false });
    resume_fixture::StartStore::new().run(&mut domain, &env, false);
    let people::Reply::SignedIn { sign_in, .. } = room_checks::settled(
        &mut domain,
        &env,
        crate::PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: READ_REPLY,
            identity: people::Identity { key: identity, login: Box::new([]), name: Box::new([]) },
        },
    ) else {
        panic!("the configured owner signs in")
    };
    let setting = s::Setting::Application { kind: 2, scope: PROJECT, number: 1 };
    let query = crate::ForgeRead::Setting { kind: 2, scope: PROJECT, number: 1 };
    let read = |domain: &mut Domain, expected, revision| {
        let inventory = jig_domain_core::documents::settings_inventory(test_access::core(&domain.engine));
        let mut found = None;
        for line in &inventory.settings {
            if line.setting == setting {
                found = Some(line);
            }
        }
        assert_eq!(found.expect("project rule inventory line").last, revision);
        assert_eq!(
            read_forge(domain, &env, sign_in, ApplicationScope::Project(PROJECT), query.clone()),
            Delivery::ForgeRead {
                reply: READ_REPLY,
                answer: crate::ForgeReadAnswer::Setting {
                    areas_from: None,
                    combine_from: None,
                    stock: None,
                    files: Box::default(),
                    value: expected,
                    revision
                }
            }
        );
        domain.reclaim();
    };
    read(&mut domain, Some(Box::new(rule(true))), None);
    let changed = rule(false);
    for (key, kind, edit, expected, revision) in [
        (1, 2, settings::Edit::Set(changed.clone()), Some(Box::new(changed.clone())), Some(2)),
        (
            2,
            4,
            settings::Edit::Set(sized_landing(settings::Value::Landing(settings::ProjectLanding::default()))),
            Some(Box::new(changed)),
            Some(2),
        ),
        (3, 2, settings::Edit::Remove, None, Some(4)),
        (4, 2, settings::Edit::Reset, Some(Box::new(rule(true))), None),
    ] {
        let core_edit = match &edit {
            settings::Edit::Set(_) => s::Edit::Set(s::Value::Application(Box::new([]))),
            settings::Edit::Remove => s::Edit::Removed,
            settings::Edit::Reset => s::Edit::Reset,
        };
        let kinds = match edit {
            settings::Edit::Set(value) => Box::from([KindValue { kind, scope: PROJECT, number: 1, value }]),
            settings::Edit::Remove | settings::Edit::Reset => Box::from([]),
        };
        let against = test_access::core(&domain.engine).settings.current().newest();
        assert_eq!(
            room_checks::settled(&mut domain, &env, {
                let change = Box::new(s::Change {
                    against,
                    items: Box::new([s::Item {
                        setting: s::Setting::Application { kind, scope: PROJECT, number: 1 },
                        edit: core_edit,
                    }]),
                    running: s::Running::Stays,
                });
                crate::PartyInput::Act {
                    act: Box::new(jig_domain_contract::ops::Act::one(
                        jig_domain_contract::ops::Actor::Party { reply: READ_REPLY, sign_in, key: [key; 16] },
                        ApplicationScope::Deployment,
                        jig_domain_contract::ops::Op::ChangeSettings {
                            against: change.against,
                            digest: [key; 32],
                            projects: application::projects(&change.items),
                        },
                    )),
                    carrying: Some(jig_domain_core::Carrying::Settings(change)),
                    models: Box::new([]),
                    kinds,
                }
            }),
            jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::SettingsChanged { revision: against + 1 })
        );
        read(&mut domain, expected, revision);
    }
}

#[test]
fn forge_proposal_reads_use_the_deployment_unique_key_and_preserve_edits() {
    use jig_domain_people::{ApplicationScope, Role};
    let (mut domain, env) = reader(Some(Role::Member));
    let items = [
        settings::Asked { kind: 2, scope: PROJECT, number: RULE, edit: settings::Edit::Set(rule(false)) },
        settings::Asked { kind: 1, scope: 0, number: RULE, edit: settings::Edit::Remove },
        settings::Asked { kind: 3, scope: 0, number: 1, edit: settings::Edit::Reset },
    ];
    domain.forge.keep_proposal_settings(PROPOSAL, &items, &mut Queue::uncapped());
    domain.forge.keep_proposal_settings(
        WITHDRAWN_PROPOSAL,
        &[settings::Asked { kind: 3, scope: 0, number: 2, edit: settings::Edit::Set(charter(6)) }],
        &mut Queue::uncapped(),
    );
    let expected = domain.forge.proposal_settings(PROPOSAL);
    assert_eq!(expected.len(), 3);
    assert_eq!(
        read_forge(
            &mut domain,
            &env,
            READ_SIGN_IN,
            ApplicationScope::Deployment,
            crate::ForgeRead::ProposalItems { key: PROPOSAL }
        ),
        Delivery::ForgeRead {
            reply: READ_REPLY,
            answer: crate::ForgeReadAnswer::ProposalItems { items: expected, owned_approval: false }
        }
    );
    assert_eq!(
        read_forge(
            &mut domain,
            &env,
            READ_SIGN_IN,
            ApplicationScope::Deployment,
            crate::ForgeRead::ProposalItems { key: PROPOSAL + 10 }
        ),
        Delivery::ForgeRead {
            reply: READ_REPLY,
            answer: crate::ForgeReadAnswer::ProposalItems { items: Box::new([]), owned_approval: false }
        }
    );
}
#[test]
fn a_proposals_items_say_whether_an_approval_covers_an_owned_forgejo() {
    use forge::Mode::{Connected, Owned};
    use jig_domain_people::{ApplicationScope, Role};
    // Kind, scope, mode, enforcing, approval, coverage, branch pattern, set, writable, expected.
    for (kind, scope, mode, enforce, approval, covers, branch, set, writable, expected) in [
        (2, PROJECT, Owned, true, true, true, false, true, true, true),
        (2, PROJECT, Connected, true, true, true, false, true, true, false),
        (2, PROJECT, Owned, false, true, true, false, true, true, false),
        (2, PROJECT, Owned, true, false, true, false, true, true, false),
        (2, PROJECT, Owned, true, true, false, false, true, true, false),
        (2, PROJECT, Owned, true, true, true, false, false, true, false),
        (2, PROJECT, Owned, true, true, true, false, true, false, false),
        (2, PROJECT + 1, Owned, true, true, true, false, true, true, false),
        (1, 0, Owned, true, true, true, false, true, true, true),
        (2, PROJECT, Owned, true, true, true, true, true, true, true),
    ] {
        let (mut reader, _) = reader(Some(Role::Member));
        let mut config = resume_fixture::config(7);
        config.forges.first_mut().unwrap().mode = mode;
        let mut repository = owned_repository(1);
        repository.project = PROJECT;
        repository.prefix = Box::new([]);
        repository.ci = false;
        repository.kinds.push = writable;
        repository.settings.squash = false;
        let (mut domain, env) = resume_fixture::root_with_config(config);
        ::core::mem::swap(
            &mut test_access::core_mut(&mut domain.engine).people,
            &mut test_access::core_mut(&mut reader.engine).people,
        );
        domain.forge.restore_begin(env.wall);
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record: forge::Stored::Repository(repository) },
            &mut Queue::uncapped(),
        );
        let mut value = rule(false);
        let settings::Value::Rule(rule) = &mut value.value else { panic!("landing rule") };
        rule.enforce = enforce;
        if approval {
            rule.approvals =
                Box::new([settings::RuleApproval { role: 1, people: 1, freshness: forge::JudgeFreshness::Exact }]);
        }
        if branch {
            rule.pattern.segments = Box::new([b"branch".as_slice().into()]);
        }
        if !covers {
            rule.pattern.segments = Box::new([Box::from(b"elsewhere".as_slice())]);
        }
        let edit = if set { settings::Edit::Set(value) } else { settings::Edit::Remove };
        domain.forge.keep_proposal_settings(
            PROPOSAL,
            &[settings::Asked { kind, scope, number: RULE, edit }],
            &mut Queue::uncapped(),
        );
        let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::ProposalItems { items, owned_approval }, .. } =
            read_forge(
                &mut domain,
                &env,
                READ_SIGN_IN,
                ApplicationScope::Deployment,
                crate::ForgeRead::ProposalItems { key: PROPOSAL },
            )
        else {
            panic!("proposal items answer")
        };
        assert_eq!(items.len(), 1);
        assert_eq!(
            owned_approval, expected,
            "kind {kind}, scope {scope}, mode {mode:?}, enforce {enforce}, approval {approval}, covers {covers}, set {set}, writable {writable}"
        );
    }
}

#[test]
fn forge_reads_refuse_the_same_missing_membership_and_sign_in_as_settings() {
    use jig_domain_core::reads::{Answer, Why};
    use jig_domain_people::{ApplicationScope, Role};
    for query in
        [crate::ForgeRead::Setting { kind: 3, scope: 0, number: 1 }, crate::ForgeRead::ProposalItems { key: PROPOSAL }]
    {
        for (role, sign_in, scope, why) in [
            (None, READ_SIGN_IN, ApplicationScope::Deployment, Why::Unknown),
            (Some(Role::Owner), READ_SIGN_IN + 1, ApplicationScope::Deployment, Why::SignedOut),
            (Some(Role::Owner), READ_SIGN_IN, ApplicationScope::Own, Why::Unknown),
            (Some(Role::Owner), READ_SIGN_IN, ApplicationScope::Project(PROJECT), Why::Unknown),
        ] {
            let (mut domain, env) = reader(role);
            assert_eq!(
                read_forge(&mut domain, &env, sign_in, scope, query.clone()),
                Delivery::Read { reply: READ_REPLY, answer: Answer::None(why) }
            );
        }
    }
}

#[test]
fn forge_reads_wait_for_the_preceding_settings_commit() {
    use jig_domain_people::{ApplicationScope, Role};
    let (mut domain, env) = reader(Some(Role::Observer));
    let decision = keep_project_rule(&mut domain, &env);
    let mut out = Queue::uncapped();
    crate::domain::close(&mut domain, &env, decision, &mut out);
    crate::domain::send_commit(&mut domain, &mut out);
    let Some(crate::Request::Store(crate::StoreRequest::Commit { number, .. })) = out.pop() else {
        panic!("the settings change waits for its commit")
    };
    crate::try_step(
        &mut domain,
        &env,
        crate::Event::Party(crate::PartyInput::ForgeRead {
            reply: READ_REPLY,
            sign_in: READ_SIGN_IN,
            scope: ApplicationScope::Deployment,
            query: crate::ForgeRead::Setting { kind: 2, scope: PROJECT, number: RULE },
        }),
    )
    .unwrap();
    crate::release(&mut domain, &env, &mut out);
    assert!(out.is_empty(), "a read cannot escape before the settings commit");
    crate::try_step(&mut domain, &env, crate::Event::Store(crate::StoreInput::Committed { number, fill: 0 })).unwrap();
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(
        out.pop(),
        Some(crate::Request::Party(crate::PartyRequest::Deliver(Delivery::ForgeRead {
            reply: READ_REPLY,
            answer: crate::ForgeReadAnswer::Setting {
                areas_from: None,
                combine_from: None,
                stock: None,
                files: Box::default(),
                value: Some(Box::new(rule(false))),
                revision: None
            },
        })))
    );
    assert!(out.is_empty());
}

fn stored_questions() -> settings::SizedValue {
    settings::SizedValue { value: settings::Value::Questions(temper_engine_domain_forge_change::Route::None), size: 1 }
}

fn keep_then_remove(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    kind: u32,
    value: settings::SizedValue,
    out: &mut Queue<forge::Request>,
) {
    for (revision, edit) in [(2, settings::Edit::Set(value)), (3, settings::Edit::Remove)] {
        let row = settings::Asked { kind, scope: PROJECT, number: 1, edit };
        domain.forge.keep_settings(&crate::translate::environment_forge(env), revision, None, &[row], out);
    }
}

#[test]
fn a_restore_refuses_a_retired_project_setting() {
    for (kind, value, why) in [
        (7, settings::SizedValue { value: settings::Value::Ways, size: 7 }, settings::Refusal::RetiredWays),
        (
            8,
            settings::SizedValue {
                value: settings::Value::Classes(temper_protocol_reaches::Classes::stock()),
                size: 128,
            },
            settings::Refusal::RetiredClasses,
        ),
    ] {
        let (mut domain, env) =
            resume_fixture::root_with_config_and_limits(resume_fixture::config(7), &resume_fixture::limits());
        let mut out = Queue::uncapped();
        keep_then_remove(&mut domain, &env, kind, value, &mut out);
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        restore_proposal(
            &mut domain,
            &env,
            &mut decision,
            RESTORE_OWNER,
            Box::new([restored(kind, PROJECT, 1, application::RestoredEdit::Set { revision: 3 })]),
        );
        assert_eq!(
            restored_answer(&mut domain, RESTORE_OWNER).as_ref(),
            &[connector::Judged::Refuse { why: why.words() }]
        );
        assert!(domain.forge.proposal_settings(PROPOSAL).is_empty());
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
}

#[test]
fn a_project_reads_its_own_kinds_with_a_role_there() {
    use jig_domain_core::reads::{Answer, Why};
    use jig_domain_people::{ApplicationScope, DEPLOYMENT, Role};
    for kind in [2, 6, 12, 13, 14, 15, 23] {
        for (role, membership, scope, query_scope, good) in [
            (Some(Role::Member), PROJECT, ApplicationScope::Project(PROJECT), PROJECT, true),
            (None, PROJECT, ApplicationScope::Project(PROJECT), PROJECT, false),
            (Some(Role::Member), PROJECT, ApplicationScope::Project(PROJECT + 1), PROJECT + 1, false),
            (Some(Role::Member), PROJECT, ApplicationScope::Project(PROJECT), PROJECT + 1, false),
            (Some(Role::Member), DEPLOYMENT, ApplicationScope::Project(PROJECT), PROJECT, false),
            (Some(Role::Observer), DEPLOYMENT, ApplicationScope::Deployment, PROJECT, true),
        ] {
            let (mut domain, env) = reader_in(role, membership);
            let value = match kind {
                2 => rule(false),
                6 => settings::SizedValue {
                    value: settings::Value::Questions(temper_engine_domain_forge_change::Route::Up),
                    size: 1,
                },
                13 => settings::SizedValue {
                    value: settings::Value::Dependency(settings::Dependency { project: 2 }),
                    size: 4,
                },
                12 => settings::SizedValue { value: settings::Value::Follow(follow_value()), size: 128 },
                14 => settings::SizedValue {
                    value: settings::Value::ProjectAreas(settings::ProjectAreas { areas: Box::new([]) }),
                    size: 4,
                },
                15 => settings::SizedValue {
                    value: settings::Value::ProjectTriager(settings::ProjectTriager {
                        owner: settings::AreaOwner::Role(0),
                    }),
                    size: 5,
                },
                23 => settings::SizedValue {
                    value: settings::Value::StatusAgent(settings::StatusAgent { on: true }),
                    size: 1,
                },
                _ => unreachable!("table kind"),
            };
            domain.forge.keep_settings(
                &crate::translate::environment_forge(&env),
                2,
                None,
                &[settings::Asked { kind, scope: query_scope, number: 1, edit: settings::Edit::Set(value.clone()) }],
                &mut Queue::uncapped(),
            );
            for (query, read_value, revision) in [
                (crate::ForgeRead::Setting { kind, scope: query_scope, number: 1 }, Some(Box::new(value)), None),
                (crate::ForgeRead::RevisionSetting { kind, scope: query_scope, number: 1, revision: 1 }, None, None),
            ] {
                let answer = read_forge(&mut domain, &env, READ_SIGN_IN, scope, query);
                let expected = if good {
                    Delivery::ForgeRead {
                        reply: READ_REPLY,
                        answer: crate::ForgeReadAnswer::Setting {
                            areas_from: None,
                            combine_from: None,
                            stock: None,
                            files: Box::default(),
                            value: read_value,
                            revision,
                        },
                    }
                } else {
                    Delivery::Read { reply: READ_REPLY, answer: Answer::None(Why::Unknown) }
                };
                assert_eq!(answer, expected, "kind {kind}, membership {membership}, scope {scope:?}");
            }
        }
    }
    for query in [
        crate::ForgeRead::Setting { kind: 1, scope: PROJECT, number: 1 },
        crate::ForgeRead::Setting { kind: 3, scope: PROJECT, number: 1 },
        crate::ForgeRead::Setting { kind: 11, scope: PROJECT, number: 1 },
        crate::ForgeRead::RevisionSetting { kind: 1, scope: PROJECT, number: 1, revision: 1 },
        crate::ForgeRead::RevisionSetting { kind: 3, scope: PROJECT, number: 1, revision: 1 },
        crate::ForgeRead::RevisionSetting { kind: 6, scope: PROJECT + 1, number: 1, revision: 1 },
        crate::ForgeRead::RevisionSetting { kind: 10, scope: PROJECT + 1, number: 1, revision: 1 },
        crate::ForgeRead::ProposalItems { key: PROPOSAL },
    ] {
        let (mut domain, env) = reader_in(Some(Role::Owner), PROJECT);
        assert_eq!(
            read_forge(&mut domain, &env, READ_SIGN_IN, ApplicationScope::Project(PROJECT), query),
            Delivery::Read { reply: READ_REPLY, answer: Answer::None(Why::Unknown) }
        );
    }
}

#[test]
fn only_the_owner_reads_the_program_environment() {
    use jig_domain_core::reads::{Answer, Why};
    use jig_domain_people::{ApplicationScope, Role};
    let (mut domain, env) = reader(Some(Role::Owner));
    assert_eq!(
        read_forge(&mut domain, &env, READ_SIGN_IN, ApplicationScope::Deployment, crate::ForgeRead::ProgramEnvironment),
        Delivery::ForgeRead { reply: READ_REPLY, answer: crate::ForgeReadAnswer::ProgramEnvironment }
    );
    for (role, sign_in, scope, why) in [
        (Some(Role::Observer), READ_SIGN_IN, ApplicationScope::Deployment, Why::Unknown),
        (Some(Role::Owner), READ_SIGN_IN + 1, ApplicationScope::Deployment, Why::SignedOut),
        (Some(Role::Owner), READ_SIGN_IN, ApplicationScope::Project(PROJECT), Why::Unknown),
    ] {
        let (mut domain, env) = reader(role);
        assert_eq!(
            read_forge(&mut domain, &env, sign_in, scope, crate::ForgeRead::ProgramEnvironment),
            Delivery::Read { reply: READ_REPLY, answer: Answer::None(why) }
        );
    }
}

fn follow_value() -> settings::Follow {
    settings::Follow {
        source: settings::FollowSource {
            repository: skein_forge::api::Repository { forge: 1, repository: 13 },
            branch: b"main".as_slice().into(),
            paths: Box::new([b"src".as_slice().into()]),
        },
        target: settings::FollowTarget {
            repository: skein_forge::api::Repository { forge: 1, repository: 12 },
            branch: b"stable".as_slice().into(),
        },
        owner: settings::FollowOwner::Person(1),
        start: settings::FollowStart::Owner,
        way: None,
        check: settings::FollowCheck {
            workflow: b"tests.yml".as_slice().into(),
            artifact: b"results".as_slice().into(),
            format: temper_engine_domain_forge_tiers::Format::Junit,
        },
    }
}

fn follow_repository(number: u32, role: forge::Role, push: bool) -> forge::Repository {
    let mut repository = owned_repository(1);
    repository.project = 2;
    repository.home = false;
    repository.provider.repository = number;
    repository.prefix = Box::new([]);
    repository.role = role;
    repository.kinds = forge::Kinds {
        read: true,
        push,
        open: push,
        land: push,
        review: push,
        status: push,
        comment: push,
        issue: push,
        branch: push,
    };
    if role != forge::Role::Context {
        repository.landing = b"stable".as_slice().into();
        repository.settings.default_branch = repository.landing.clone();
    }
    repository.settings.squash = false;
    repository
}

pub(crate) fn follow_way_settings(domain: &mut Domain, env: &mut Env<RootLimits>) {
    use jig_domain_people as people;
    use jig_domain_tasks as tasks;
    // The tiny fixture's spec bound holds a task's words but not a stock change recipe.
    env.limits.tasks.spec_bytes = 2048;
    let mut facts = facts(domain);
    let exemplar = facts.current.charters.first().expect("the test's charter").made.clone();
    facts.current.charters = [(2, b"implementer".as_slice()), (4, b"reviewer")]
        .map(|(number, name)| {
            let mut charter = exemplar.clone();
            charter.number = number;
            charter.name = Some(name.into());
            jig_domain_contract::settings::CharterFacts {
                made: charter.clone(),
                offered: Some(Box::new(charter)),
                overlay: None,
            }
        })
        .into();
    facts.current.templates = [1, 2, 8]
        .map(|number| jig_domain_core::Template {
            cadence: None,
            name: None,
            number,
            shown: b"way".as_slice().into(),
            executor: people::TemplateExecutor::Chosen,
            contract: tasks::Contract::Report { words: 32 },
            shallower: 1,
            budget: people::TemplateBudget::Given,
            deadline: people::TemplateDeadline::Given,
            tracked: None,
            flags: tasks::Flags::PLAIN,
            label: 0,
            grace: None,
            llm: None,
            resources: Box::new([]),
        })
        .into();
    domain.give_deployment_charters(&facts.current.charters, &facts.current.catalogue);
    domain.work_settings.revision(&facts);
}

fn follow_root() -> (Domain, Env<RootLimits>) {
    let (mut domain, mut env) = reader_in(Some(jig_domain_people::Role::Observer), 2);
    follow_way_settings(&mut domain, &mut env);
    domain.forge.give_settings_defaults(Box::new([settings::Stock {
        kind: 3,
        scope: 0,
        number: 1,
        value: charter(1),
    }]));
    domain.forge.restore_begin(env.wall);
    for repository in
        [follow_repository(12, forge::Role::Owned, true), follow_repository(13, forge::Role::Context, false)]
    {
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record: forge::Stored::Repository(repository) },
            &mut Queue::uncapped(),
        );
    }
    (domain, env)
}

fn judge_follow(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    number: u32,
    follow: settings::Follow,
) -> connector::Judged {
    domain.kinds = Box::new([KindValue {
        kind: 12,
        scope: 2,
        number,
        value: settings::SizedValue { value: settings::Value::Follow(follow), size: 128 },
    }]);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(
        domain,
        env,
        &mut decision,
        None,
        Box::new([application::Item { kind: 12, scope: 2, number, edit: application::Edit::Set(Box::new([])) }]),
    );
    let answer = answer(domain)[0].clone();
    crate::domain::close(domain, env, decision, &mut Queue::uncapped());
    answer
}

fn make_follow_owner_task(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    project: u32,
    label: u32,
    standing: &jig_domain_tasks::TaskRecord,
) {
    use super::projection_settled::{funded_task, start_task};
    let mut new = funded_task(52, project, standing.executor(), standing.authority.clone());
    new.label = label;
    new.flags = standing.flags;
    new.spec = standing.spec.clone();
    new.contract = standing.contract.clone();
    start_task(domain, env, jig_domain_tasks::Party::Person(1), [READ_REPLY, READ_REPLY], false, new);
}

#[test]
fn a_follow_task_owner_must_be_a_live_standing_role_of_its_project() {
    use jig_domain_tasks as tasks;
    let (source, _, task) = live_task(None, tasks::Executor::Agent { charter: 1 });
    let standing = test_access::core(&source.engine).tasks.task(task).unwrap().clone();
    let refusal = "follow 1: its owner task 52 is not a live standing role of project 2";
    for (project, label, present, ended, expected) in [
        (2, 3, true, false, None),
        (2, 2, true, false, Some(refusal)),
        (3, 3, true, false, Some(refusal)),
        (2, 3, true, true, Some(refusal)),
        (2, 3, false, false, Some(refusal)),
    ] {
        let (mut domain, env) = follow_root();
        if present {
            make_follow_owner_task(&mut domain, &env, project, label, &standing);
            assert!(test_access::core(&domain.engine).tasks.task(52).is_some());
            if ended {
                for event in [
                    tasks::Event::Cancel {
                        reply_to: READ_REPLY,
                        by: tasks::Party::Deployment { project },
                        operation: tasks::Cancel { task: 52, reason: Box::new([]), grace: None, message: None },
                    },
                    tasks::Event::EffectsSettled { task: 52 },
                    tasks::Event::Settled { task: 52 },
                ] {
                    tasks::step(
                        &mut test_access::core_mut(&mut domain.engine).tasks,
                        &env.with(env.limits.tasks),
                        event,
                        &mut Queue::uncapped(),
                    );
                }
                assert!(test_access::core(&domain.engine).tasks.task(52).is_none(), "the standing role ended");
            }
        }
        let mut value = follow_value();
        value.owner = settings::FollowOwner::Task(52);
        let record = settings::follow_record(&value).unwrap();
        assert_eq!(settings::follow_from(record), value);
        let answer = judge_follow(&mut domain, &env, 1, value);
        match expected {
            Some(why) => assert_eq!(answer, connector::Judged::Refuse { why: why.as_bytes().into() }),
            None => {
                let connector::Judged::Accept { .. } = answer else { panic!("{answer:?}") };
            }
        }
    }
}

#[test]
fn a_task_owned_follows_hold_is_admitted_only_for_a_project_owner() {
    use jig_domain_people::{ApplicationScope, Role};
    for (role, task, authorized) in [(Role::Owner, 52, true), (Role::Observer, 52, false), (Role::Observer, 1, false)] {
        let (mut domain, env) = reader_in(Some(role), 2);
        let mut value = follow_value();
        value.owner = settings::FollowOwner::Task(task);
        domain.forge.keep_settings(
            &env.with(env.limits.forge),
            2,
            None,
            &[settings::Asked {
                kind: 12,
                scope: 2,
                number: 1,
                edit: settings::Edit::Set(settings::SizedValue { size: 128, value: settings::Value::Follow(value) }),
            }],
            &mut Queue::uncapped(),
        );
        let act = forge::FollowAct::Hold { after: [0xaa; 32], reason: b"wait for source fix".as_slice().into() };
        domain.application = Some((OWNER, crate::Application::Follow { project: 2, follow: 1, act: act.clone() }));
        let mut requests = Queue::uncapped();
        requests.push(jig_domain_core::Request::Ask(
            jig_domain_contract::Connector(domain.config.forge_connector),
            jig_domain_contract::Ask::Requests(jig_domain_contract::requests::Ask::Decide {
                named_tasks: Box::new([]),
                request: Token::new(21),
                token: Token::new(22),
                owner: OWNER,
                person: 1,
                scope: ApplicationScope::Project(2),
                role: Some(role),
                facts: jig_domain_contract::requests::PartyFacts {
                    login: Box::new([]),
                    kind: jig_domain_contract::requests::PartyKind::Person,
                    deployment_role: None,
                    project_roles: Box::new([]),
                    creating_offer: None,
                    roster: None,
                },
                retention: skein_lib::Duration::from_secs(60),
            }),
        ));
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        route_requests_for_test(&mut domain, &env, &mut decision, requests);
        let Some(Work::Forge(forge::Event::FollowAct { authorized: admitted, act: received, .. })) = domain.work.pop()
        else {
            panic!("follow act")
        };
        assert_eq!(received, act);
        assert_eq!(admitted, authorized, "{role:?}");
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
}

#[test]
fn a_follow_refusal_names_the_follow_and_the_failing_member() {
    let base = follow_value();
    // Each change reaches one refusal after the forge's structural judgement.
    for (fault, expected) in [
        ("source", "follow 1: its source 1/12 is not adopted by project 2 as context"),
        ("target", "follow 1: its target 1/13 is not a repository project 2 owns and temper writes"),
        ("readonly", "follow 1: its target 1/12 is not a repository project 2 owns and temper writes"),
        ("owner", "follow 1: its owner 99 is not a person of project 2"),
        ("deployment owner", "follow 1: its owner 1 is not a person of project 2"),
        ("paths", "follow 1: more paths than forge.follow_paths"),
        ("/src", "follow 1: a malformed path or one past 256 bytes"),
        ("src/", "follow 1: a malformed path or one past 256 bytes"),
        ("a//b", "follow 1: a malformed path or one past 256 bytes"),
        ("", "follow 1: a malformed path or one past 256 bytes"),
        ("workflow empty", "follow 1: a check with an empty member or one past 256 bytes"),
        ("workflow long", "follow 1: a check with an empty member or one past 256 bytes"),
        ("artifact empty", "follow 1: a check with an empty member or one past 256 bytes"),
        ("artifact long", "follow 1: a check with an empty member or one past 256 bytes"),
        ("fixed source", "follow 1: its source and target are fixed; remove it and add another"),
        ("fixed target", "follow 1: its source and target are fixed; remove it and add another"),
        ("zero", "follow 0: a number this kind does not have"),
        ("past", "follow 3: a number this kind does not have"),
    ] {
        let (mut domain, env) = follow_root();
        let mut value = base.clone();
        let mut number = 1;
        match fault {
            "source" => value.source.repository = value.target.repository,
            "target" => value.target.repository = value.source.repository,
            "readonly" => forge::step(
                &mut domain.forge,
                &env.with(env.limits.forge),
                forge::Event::Restore {
                    record: forge::Stored::Repository(follow_repository(12, forge::Role::Owned, false)),
                },
                &mut Queue::uncapped(),
            ),
            "owner" => value.owner = settings::FollowOwner::Person(99),
            "deployment owner" => {
                let (mut reader, _) = reader_in(Some(jig_domain_people::Role::Owner), jig_domain_people::DEPLOYMENT);
                ::core::mem::swap(
                    &mut test_access::core_mut(&mut domain.engine).people,
                    &mut test_access::core_mut(&mut reader.engine).people,
                );
            }
            "paths" => {
                let mut paths = List::uncapped();
                for _ in 0..=env.limits.forge.follow_paths {
                    paths.push(b"src".as_slice().into()).unwrap();
                }
                value.source.paths = paths.into_boxed();
            }
            "/src" | "src/" | "a//b" | "" => value.source.paths = Box::new([fault.as_bytes().into()]),
            "workflow empty" => value.check.workflow = Box::new([]),
            "workflow long" => value.check.workflow = Box::new([b'w'; 257]),
            "artifact empty" => value.check.artifact = Box::new([]),
            "artifact long" => value.check.artifact = Box::new([b'a'; 257]),
            "fixed source" | "fixed target" => {
                let kept = settings::SizedValue { size: 128, value: settings::Value::Follow(base.clone()) };
                domain.forge.keep_settings(
                    &env.with(env.limits.forge),
                    2,
                    None,
                    &[settings::Asked { kind: 12, scope: 2, number: 1, edit: settings::Edit::Set(kept) }],
                    &mut Queue::uncapped(),
                );
                if fault == "fixed source" {
                    value.source.branch = b"other".as_slice().into();
                } else {
                    value.target.branch = b"other".as_slice().into();
                }
            }
            "zero" => number = 0,
            "past" => number = env.limits.forge.follows + 1,
            _ => unreachable!("fault table"),
        }
        assert_eq!(
            judge_follow(&mut domain, &env, number, value),
            connector::Judged::Refuse { why: expected.as_bytes().into() },
            "{fault}"
        );
    }
}

#[test]
fn follows_refuse_copy_and_offer_refs_by_name() {
    let (mut domain, env) = follow_root();
    for (branch, why) in [
        (b"own/7/p7".as_slice(), b"follow 1: its source own/7/p7 is a copy ref".as_slice()),
        (b"own/7/o7".as_slice(), b"follow 1: its source own/7/o7 is a copy ref".as_slice()),
    ] {
        let mut value = follow_value();
        let mut source = follow_repository(value.source.repository.repository, forge::Role::Context, false);
        source.prefix = b"own/".as_slice().into();
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record: forge::Stored::Repository(source) },
            &mut Queue::uncapped(),
        );
        value.source.branch = branch.into();
        assert_eq!(judge_follow(&mut domain, &env, 1, value), connector::Judged::Refuse { why: why.into() });
    }
}

fn follow_reader(role: Option<jig_domain_people::Role>) -> (Domain, Env<RootLimits>) {
    // The application read resolves membership only for a project that exists in jig.
    let mut config = resume_fixture::config_with_project_room(7, 2);
    let first = config.core.seed_projects.first().unwrap().clone();
    let second = jig_domain_core::SeedProject { number: 2, name: "project-2".into(), policy: first.policy.clone() };
    config.core.seed_projects = Box::new([first, second]);
    let mut limits = resume_fixture::limits();
    limits.people.projects = 3;
    limits.authority.projects = 2;
    let root = root_with_config(config, limits);
    let key = jig_domain_people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() };
    ready_reader(root, role, 2, key)
}

#[test]
fn follows_resolve_adopted_branches_and_allow_member_reads_but_not_outsiders() {
    use jig_domain_people::{ApplicationScope, Role};
    let (mut domain, env) = follow_root();
    let mut value = follow_value();
    value.source.branch = Box::new([]);
    value.target.branch = Box::new([]);
    value.way = Some(Box::new([]));
    let expected = follow_value();
    let size = settings::follow_record(&expected)
        .unwrap()
        .measure(&temper_client_protocol_wire::v1::CEILINGS)
        .expect("within ceilings");
    assert_eq!(
        judge_follow(&mut domain, &env, 1, value.clone()),
        connector::Judged::Accept { size, charters: Box::new([]) }
    );
    domain.kinds = Box::new([KindValue {
        kind: 12,
        scope: 2,
        number: 1,
        value: settings::SizedValue { value: settings::Value::Follow(value), size: 1 },
    }]);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let facts = facts(&domain);
    ask(
        &mut domain,
        &env,
        &mut decision,
        jig_domain_contract::settings::Ask::Keep {
            facts,
            revision: 2,
            proposal: None,
            items: Box::new([application::Item {
                kind: 12,
                scope: 2,
                number: 1,
                edit: application::Edit::Set(Box::new([])),
            }]),
        },
    );
    committed_writes(&mut domain, &env, decision);
    assert_eq!(domain.forge.follow(2, 1), Some(&expected));
    assert_eq!(
        crate::route::see::address(b"settings follow 1", 2),
        crate::route::see::Address::Setting(jig_domain_core::settings::Setting::Application {
            kind: 12,
            scope: 2,
            number: 1
        })
    );
    for role in [Some(Role::Observer), Some(Role::Member), None] {
        let (mut reader, read_env) = follow_reader(role);
        let value = settings::SizedValue { value: settings::Value::Follow(expected.clone()), size };
        reader.forge.keep_settings(
            &read_env.with(read_env.limits.forge),
            2,
            None,
            &[settings::Asked { kind: 12, scope: 2, number: 1, edit: settings::Edit::Set(value.clone()) }],
            &mut Queue::uncapped(),
        );
        let read = read_forge(
            &mut reader,
            &read_env,
            READ_SIGN_IN,
            ApplicationScope::Project(2),
            crate::ForgeRead::Setting { kind: 12, scope: 2, number: 1 },
        );
        if role.is_some() {
            assert_eq!(
                read,
                Delivery::ForgeRead {
                    reply: READ_REPLY,
                    answer: crate::ForgeReadAnswer::Setting {
                        areas_from: None,
                        combine_from: None,
                        stock: None,
                        files: Box::default(),
                        value: Some(Box::new(value)),
                        revision: None
                    }
                }
            );
        } else {
            assert_eq!(
                read,
                Delivery::Read {
                    reply: READ_REPLY,
                    answer: jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Unknown)
                }
            );
        }
    }
}

#[test]
fn restoring_a_retired_setting_names_it_and_keeps_current_settings() {
    for (kind, scope, number, words) in [
        (6, 2, 1, b"project-questions 2: retired stored setting".as_slice()),
        (3, 0, 3, b"forge-charter 3: retired stored setting".as_slice()),
    ] {
        let (mut domain, env) = root();
        domain.forge.restore_begin(env.wall);
        let key = settings::SettingKey { kind, scope, number, slot: settings::SettingSlot::Replaced(2) };
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        forge::step(
            &mut domain.forge,
            &crate::translate::environment_forge(&env),
            forge::Event::Restore { record: forge::Stored::RefusedSetting(key) },
            &mut Queue::uncapped(),
        );
        let before = domain.forge.setting(3, 0, 1).cloned();
        let current = test_access::core(&domain.engine).settings.current().newest();
        restore_proposal(
            &mut domain,
            &env,
            &mut decision,
            RESTORE_OWNER,
            Box::new([application::Restored {
                kind,
                scope,
                number,
                edit: application::RestoredEdit::Set { revision: 2 },
            }]),
        );
        let judged = restored_answer(&mut domain, RESTORE_OWNER);
        assert_eq!(judged.as_ref(), &[connector::Judged::Refuse { why: words.into() }]);
        assert_eq!(domain.forge.setting(3, 0, 1).cloned(), before);
        assert_eq!(test_access::core(&domain.engine).settings.current().newest(), current);
        assert!(domain.forge.proposal_settings(PROPOSAL).is_empty());
    }
}

#[test]
fn a_dependency_cannot_name_a_closed_project() {
    const CLOSED: u32 = 2;
    let (mut domain, env) = root();
    let mut facts = facts(&domain);
    let mut closed = jig_domain_contract::settings::Project {
        number: CLOSED,
        name: None,
        open: false,
        template_overrides: Box::default(),
        staged_template_overrides: None,
        charter_set: None,
        older_charter_sets: Box::new([]),
    };
    for open in [false, true] {
        domain.kinds = Box::new([KindValue {
            kind: 13,
            scope: PROJECT,
            number: 1,
            value: settings::SizedValue {
                value: settings::Value::Dependency(settings::Dependency { project: CLOSED }),
                size: 4,
            },
        }]);
        closed.open = open;
        facts.projects = Box::new([closed.clone()]);
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        ask(
            &mut domain,
            &env,
            &mut decision,
            jig_domain_contract::settings::Ask::Judge {
                owner: OWNER,
                revision: 2,
                proposal: None,
                items: Box::new([application::Item {
                    kind: 13,
                    scope: PROJECT,
                    number: 1,
                    edit: application::Edit::Set(Box::default()),
                }]),
                facts: facts.clone(),
            },
        );
        let result = answer(&mut domain);
        if open {
            let [connector::Judged::Accept { .. }] = result.as_ref() else { panic!("open target: {result:?}") };
        } else {
            assert_eq!(
                result.as_ref(),
                &[connector::Judged::Refuse {
                    why: b"dependency 1: project 2 is not a project of this deployment".as_slice().into(),
                }]
            );
        }
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
}

#[test]
fn dependency_structural_refusals_name_the_dependency_and_restore_rechecks_the_target() {
    for (scope, number, project, reason) in [
        (0, 1, 2, "dependency 1: a scope this kind does not have"),
        (PROJECT, 0, 2, "dependency 0: a number this kind does not have"),
        (PROJECT, 5, 2, "dependency 5: a number this kind does not have"),
        (PROJECT, 1, 0, "dependency 1: a value of another kind"),
    ] {
        let (mut domain, env) = root();
        domain.kinds = Box::new([KindValue {
            kind: 13,
            scope,
            number,
            value: settings::SizedValue {
                value: settings::Value::Dependency(settings::Dependency { project }),
                size: 4,
            },
        }]);
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        judge(
            &mut domain,
            &env,
            &mut decision,
            None,
            Box::new([application::Item { kind: 13, scope, number, edit: application::Edit::Set(Box::new([])) }]),
        );
        assert_eq!(answer(&mut domain).as_ref(), &[connector::Judged::Refuse { why: reason.as_bytes().into() }]);
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
    let (mut domain, env) = root();
    let mut out = Queue::uncapped();
    let value =
        settings::SizedValue { value: settings::Value::Dependency(settings::Dependency { project: 99 }), size: 4 };
    keep_then_remove(&mut domain, &env, 13, value, &mut out);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    restore_proposal(
        &mut domain,
        &env,
        &mut decision,
        RESTORE_OWNER,
        Box::new([restored(13, PROJECT, 1, application::RestoredEdit::Set { revision: 3 })]),
    );
    assert_eq!(
        restored_answer(&mut domain, RESTORE_OWNER).as_ref(),
        &[connector::Judged::Refuse {
            why: b"dependency 1: project 99 is not a project of this deployment".as_slice().into()
        }]
    );
    assert!(domain.forge.proposal_settings(PROPOSAL).is_empty());
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
}

#[test]
fn a_tier_act_admits_only_project_or_deployment_owners_and_carries_the_party() {
    use jig_domain_contract::requests::ProjectRole;
    use jig_domain_people::{ApplicationScope, Role};
    for (role, scope_project, admitted) in [
        (Role::Owner, 2, true),
        (Role::Owner, 0, true),
        (Role::Maintainer, 2, false),
        (Role::Member, 2, false),
        (Role::Observer, 2, false),
    ] {
        let (mut domain, env) = reader_in(Some(role), scope_project);
        let call = forge::TierActRequest {
            project: 2,
            repository: None,
            tier: b"browser".as_slice().into(),
            act: forge::TierAct::Hold { reason: b"maintenance".as_slice().into() },
        };
        domain.application = Some((OWNER, crate::Application::Tier(call.clone())));
        let mut requests = Queue::uncapped();
        requests.push(jig_domain_core::Request::Ask(
            jig_domain_contract::Connector(domain.config.forge_connector),
            jig_domain_contract::Ask::Requests(jig_domain_contract::requests::Ask::Decide {
                named_tasks: Box::new([]),
                request: Token::new(21),
                token: Token::new(22),
                owner: OWNER,
                person: 1,
                scope: ApplicationScope::Own,
                role: Some(role),
                facts: jig_domain_contract::requests::PartyFacts {
                    login: Box::new([]),
                    kind: jig_domain_contract::requests::PartyKind::Person,
                    deployment_role: if scope_project == 0 { Some(role) } else { None },
                    project_roles: if scope_project == 0 {
                        Box::new([])
                    } else {
                        Box::new([ProjectRole { project: scope_project, role }])
                    },
                    creating_offer: None,
                    roster: None,
                },
                retention: skein_lib::Duration::from_secs(60),
            }),
        ));
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        route_requests_for_test(&mut domain, &env, &mut decision, requests);
        let mut received = None;
        while let Some(work) = domain.work.pop() {
            if let Work::Forge(forge::Event::TierAct { party, call, .. }) = work {
                received = Some((party, call));
            }
        }
        assert_eq!(received, if admitted { Some((1, call)) } else { None }, "{role:?} of {scope_project}");
        if !admitted {
            assert_eq!(
                domain.forge.application_answer(Token::new(22)),
                Some(forge::Answered::Adopt(forge::ApplicationOutcome::CoreRefused(
                    jig_domain_people::Refusal::Role { held: Some(role) }
                )))
            );
        }
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
}

fn judge_landing_value(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    kind: u32,
    scope: u32,
    value: settings::Value,
) -> connector::Judged {
    domain.kinds = Box::new([KindValue { kind, scope, number: 1, value: sized_landing(value) }]);
    judge_landing_item(
        domain,
        env,
        None,
        application::Item { kind, scope, number: 1, edit: application::Edit::Set(Box::new([])) },
    )
}

fn judge_landing_item(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    proposal: Option<u64>,
    item: application::Item,
) -> connector::Judged {
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(domain, env, &mut decision, proposal, Box::new([item]));
    let answer = answer(domain)[0].clone();
    crate::domain::close(domain, env, decision, &mut Queue::uncapped());
    answer
}
#[test]
fn temper_dir_sign_off_is_accepted_on_every_forge() {
    use forge::Mode::{Connected, Fake};
    use jig_domain_people::Role::Owner;
    for mode in [Connected, Fake] {
        let (mut owner, _) = reader_with_identity(Some(Owner), PROJECT, forge::user_key(1, 7));
        let mut config = resume_fixture::config(7);
        let first = config.forges.first().unwrap().clone();
        let second = forge::Configured { number: 2, mode, ..first.clone() };
        config.forges = Box::new([first, second]);
        let (mut domain, env) = resume_fixture::root_with_config(config);
        ::core::mem::swap(
            &mut test_access::core_mut(&mut domain.engine).people,
            &mut test_access::core_mut(&mut owner.engine).people,
        );
        domain.forge.restore_begin(env.wall);
        for (number, host) in [(1, b"forge.example".as_slice()), (2, b"second.example")] {
            let mut repository = owned_repository(number);
            repository.project = PROJECT;
            repository.host = host.into();
            forge::step(
                &mut domain.forge,
                &env.with(env.limits.forge),
                forge::Event::Restore { record: forge::Stored::Repository(repository) },
                &mut Queue::uncapped(),
            );
        }
        for temper_dir_sign_off in [true, false] {
            let value = settings::Value::Landing(settings::ProjectLanding {
                temper_dir_sign_off,
                ..settings::ProjectLanding::default()
            });
            let judged = judge_landing_value(&mut domain, &env, 4, PROJECT, value);
            let connector::Judged::Accept { .. } = judged else { panic!("{mode:?}: {judged:?}") };
        }
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        judge(
            &mut domain,
            &env,
            &mut decision,
            None,
            Box::new([application::Edit::Remove, application::Edit::Reset].map(|edit| application::Item {
                kind: 4,
                scope: PROJECT,
                number: 1,
                edit,
            })),
        );
        for judgement in &answer(&mut domain) {
            if let connector::Judged::Refuse { why } = judgement {
                panic!("removal and reset are good: {why:?}");
            }
        }
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
}
#[test]
fn turn_settings_need_the_prepare_jobs_configured_capacity() {
    for (spec, result, field) in [
        (16_383, 4_096, Some(b"tasks.spec_bytes".as_slice())),
        (16_384, 4_095, Some(b"tasks.result_bytes".as_slice())),
        (16_384, 4_096, None),
    ] {
        let (mut domain, env) = root();
        domain.config.prepare_capacity = (spec, result);
        domain.config.turn_capacity = None; // This focused case admits the other turn resources.
        domain.config.prepare_kind = Some(jig_domain_link::JobBound {
            kind: jig_domain_link::JobKind(1),
            spec: 16_384,
            result: 4_096,
            deadline: skein_lib::Duration::from_secs(60),
        });
        let value = settings::Value::Landing(settings::ProjectLanding {
            by: temper_engine_domain_forge_change::Way::Turn,
            ..settings::ProjectLanding::default()
        });
        let judged = judge_landing_value(&mut domain, &env, 4, PROJECT, value);
        if let Some(field) = field {
            let connector::Judged::Refuse { why } = judged else { panic!("short prepare capacity must refuse") };
            assert!(skein_lib::bytes::find(&why, field).is_some());
            assert!(skein_lib::bytes::find(&why, b"prepare job kind 1").is_some());
        } else {
            let connector::Judged::Accept { .. } = judged else { panic!("valid landing setting accepted") };
        }
        let connector::Judged::Accept { .. } = judge_landing_value(
            &mut domain,
            &env,
            4,
            PROJECT,
            settings::Value::Landing(settings::ProjectLanding::default()),
        ) else {
            panic!("queue needs no prepare")
        };
    }
}
#[test]
fn gates_settings_name_a_repository_of_another_project() {
    for project in [1, 2] {
        let (mut domain, env) = follow_root();
        let value = settings::Value::Gates(settings::ProjectGates {
            repositories: Box::new([forge::RepositoryGates {
                repository: skein_forge::api::Repository { forge: 1, repository: 12 },
                gates: Box::new([]),
                tiers: Box::new([]),
            }]),
        });
        let judged = judge_landing_value(&mut domain, &env, 5, project, value);
        if project == 1 {
            let connector::Judged::Refuse { why } = judged else { panic!("repository belongs to project 2") };
            assert!(skein_lib::bytes::find(&why, b"repository 1/12 is not of project 1").is_some());
        } else {
            let connector::Judged::Accept { .. } = judged else { panic!("valid landing setting accepted") };
        }
    }
}

const GATES_KIND: u32 = 5;
const GATES_NUMBER: u32 = 1;
const SETTINGS_REPOSITORY: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 22 };
const FILE_HOLDS_GATES: &[u8] =
    b"repository org/repo's gates and tiers are in .temper/ci.toml at 0123456789ab: change them by a landing";

fn gates_value(repositories: Box<[forge::RepositoryGates]>) -> settings::SizedValue {
    sized_landing(settings::Value::Gates(settings::ProjectGates { repositories }))
}

fn repository_gates(repository: skein_forge::api::Repository, workflow: &[u8]) -> forge::RepositoryGates {
    forge::RepositoryGates {
        repository,
        gates: Box::new([temper_engine_domain_forge_landing::Gate {
            name: b"test".as_slice().into(),
            workflow: workflow.into(),
            ignored: Box::default(),
            blocking: true,
            base: false,
            report: None,
        }]),
        tiers: Box::default(),
    }
}

fn gates_revision(has_file: bool, refused: bool) -> forge::RepositoryRevision {
    forge::RepositoryRevision {
        repository: CI_REPOSITORY,
        project: PROJECT,
        number: 1,
        commit: Some(CI_COMMIT),
        files: if has_file {
            Box::new([forge::DotTemperFile {
                path: b".temper/ci.toml".as_slice().into(),
                bytes: b"format = 1\n".as_slice().into(),
            }])
        } else {
            Box::default()
        },
        observed: if refused { 2 } else { 1 },
        refused: if refused {
            Some(forge::DotTemperRefusal {
                commit: Some(REFUSED_CI_COMMIT),
                observed: 2,
                words: b"read refused".as_slice().into(),
            })
        } else {
            None
        },
    }
}

fn gates_root(
    revision: Option<forge::RepositoryRevision>,
    stored: Option<settings::SizedValue>,
) -> (Domain, Env<RootLimits>) {
    let (mut domain, env) = root();
    let forge_env = env.with(env.limits.forge);
    domain.forge.restore_begin(env.wall);
    let mut out = Queue::uncapped();
    for provider in [CI_REPOSITORY, SETTINGS_REPOSITORY] {
        let mut row = owned_repository(provider.forge);
        row.project = PROJECT;
        row.home = provider == CI_REPOSITORY;
        row.provider = provider;
        if !row.home {
            row.name = b"other".as_slice().into();
        }
        forge::step(
            &mut domain.forge,
            &forge_env,
            forge::Event::Restore { record: forge::Stored::Repository(row) },
            &mut out,
        );
    }
    if let Some(revision) = revision {
        let record = forge::Stored::RepositoryRevision(revision);
        forge::step(&mut domain.forge, &forge_env, forge::Event::Restore { record }, &mut out);
    }
    if let Some(value) = stored {
        let record = forge::Stored::Setting(settings::SettingRow {
            key: settings::SettingKey {
                kind: GATES_KIND,
                scope: PROJECT,
                number: GATES_NUMBER,
                slot: settings::SettingSlot::Change,
            },
            edit: settings::Edit::Set(value),
        });
        forge::step(&mut domain.forge, &forge_env, forge::Event::Restore { record }, &mut out);
    }
    (domain, env)
}

#[test]
fn only_current_project_landing_and_gates_reads_carry_the_ways_files() {
    use jig_domain_people::{ApplicationScope, Role};
    let (mut domain, env) = ready_reader(
        crate::route::ways::tests::file_root(),
        Some(Role::Owner),
        jig_domain_people::DEPLOYMENT,
        jig_domain_people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
    );
    temper_engine_step_kit::temper_dir::file_rows_fixture(&mut domain.forge, &env.with(env.limits.forge), PROJECT);
    let expected = temper_engine_domain_translate::project_ways::repository_files(&domain.forge, PROJECT);
    let [first, second, refused_at_start, last_refusal] = expected.as_ref() else { panic!("four files") };
    assert!(first.taken.is_some());
    assert!(second.taken.is_some());
    assert!(refused_at_start.not_taken.is_some() && refused_at_start.taken.is_none());
    assert!(last_refusal.refused.is_some() && last_refusal.taken.is_some());
    for kind in [4, 5, 6] {
        let answer = read_forge(
            &mut domain,
            &env,
            READ_SIGN_IN,
            ApplicationScope::Deployment,
            crate::ForgeRead::Setting { kind, scope: PROJECT, number: 1 },
        );
        let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Setting { files, .. }, .. } = answer else {
            panic!("project setting read: {answer:?}")
        };
        assert_eq!(files.as_ref(), if kind == 6 { &[] } else { expected.as_ref() }, "kind {kind}");
    }
}

fn setting_home_revision(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    revision: forge::ChecksRevision,
    path: &[u8],
    file: &[u8],
) {
    let mut row = home_revision(revision, path, file);
    row.files = Box::new([
        forge::DotTemperFile { path: path.into(), bytes: file.into() },
        forge::DotTemperFile {
            path: b".temper/ways/fast.toml".as_slice().into(),
            bytes: b"headline = 'Fast'\nstart = 'ask'\n[tasks.ask]\nexecutor = 'person'\n".as_slice().into(),
        },
    ]);
    restore_forge_setting_row(domain, env, forge::Stored::DotTemperRevision(row));
    forge::step(
        &mut domain.forge,
        &env.with(env.limits.forge),
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut Queue::uncapped(),
    );
}

fn restore_forge_setting_row(domain: &mut Domain, env: &Env<RootLimits>, record: forge::Stored) {
    forge::step(
        &mut domain.forge,
        &env.with(env.limits.forge),
        forge::Event::Restore { record },
        &mut Queue::uncapped(),
    );
}

const COMBINE_REVISION: forge::ChecksRevision = forge::ChecksRevision { number: 3, commit: [0xab; 32] };
const WAYS_WITH_COMBINE: &[u8] = b"offer = ['fast']\n[defaults]\ncombine = { other = 'merge' }\n";

#[test]
fn only_current_landing_settings_show_the_held_combine() {
    use jig_domain_people::{ApplicationScope, Role};
    let held = temper_engine_domain_ways::HeldCombine {
        home: b"org/repo".as_slice().into(),
        revision: COMBINE_REVISION,
        main: forge::LandingCombine::Merge,
        other: forge::LandingCombine::Merge,
    };
    for (file, kind, historical, expected) in [
        (WAYS_WITH_COMBINE, KIND_LANDING, false, Some(&held)),
        (WAYS_WITH_COMBINE, GATES_KIND, false, None),
        (WAYS_WITH_COMBINE, KIND_LANDING, true, None),
        (b"offer = ['fast']\n", KIND_LANDING, false, None),
    ] {
        let (mut domain, env) = ready_reader(
            gates_root(None, None),
            Some(Role::Owner),
            jig_domain_people::DEPLOYMENT,
            jig_domain_people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
        );
        let newest = jig_domain_core::test_access::core(&domain.engine).settings.current().newest_head();
        let record = jig_domain_core::settings::Revision {
            head: newest.clone(),
            items: Box::default(),
            applications: Box::default(),
        };
        let query = if historical {
            crate::ForgeRead::RevisionSetting { kind, scope: PROJECT, number: 1, revision: record.head.number }
        } else {
            crate::ForgeRead::Setting { kind, scope: PROJECT, number: 1 }
        };
        setting_home_revision(&mut domain, &env, COMBINE_REVISION, b".temper/ways.toml", file);
        let answer = read_forge_with_revision(
            &mut domain,
            &env,
            READ_SIGN_IN,
            ApplicationScope::Deployment,
            query.clone(),
            Some(&record),
        );
        let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Setting { combine_from, .. }, .. } = answer else {
            panic!("project setting read: {answer:?}");
        };
        assert_eq!(combine_from.as_deref(), expected, "{query:?}");
    }
}

#[test]
fn only_current_project_areas_show_the_home_file() {
    use jig_domain_people::{ApplicationScope, Role};
    const KIND: u32 = 14;
    const AREAS_REVISION: forge::ChecksRevision = forge::ChecksRevision { number: 4, commit: [0xcd; 32] };
    let (mut domain, env) = ready_reader(
        gates_root(None, None),
        Some(Role::Owner),
        jig_domain_people::DEPLOYMENT,
        jig_domain_people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
    );
    let latest = crate::ForgeRead::Setting { kind: KIND, scope: PROJECT, number: 1 };
    let fallback = read_forge(&mut domain, &env, READ_SIGN_IN, ApplicationScope::Deployment, latest.clone());
    let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Setting { areas_from: None, .. }, .. } = fallback else {
        panic!("no provenance before the file is read: {fallback:?}")
    };

    setting_home_revision(
        &mut domain,
        &env,
        AREAS_REVISION,
        b".temper/areas.toml",
        b"[[areas]]\nname = 'store'\nwords = 'The store'\n[[areas]]\nname = 'ci'\nwords = 'Checks'\n",
    );
    let held = crate::HeldAreas {
        home: b"org/repo".as_slice().into(),
        revision: AREAS_REVISION,
        names: Box::new([b"store".as_slice().into(), b"ci".as_slice().into()]),
    };
    let newest = jig_domain_core::test_access::core(&domain.engine).settings.current().newest_head().clone();
    let revision = jig_domain_core::settings::Revision {
        head: newest.clone(),
        items: Box::default(),
        applications: Box::default(),
    };
    for (query, expected) in [
        (latest, Some(&held)),
        (crate::ForgeRead::Setting { kind: KIND, scope: PROJECT, number: 2 }, None),
        (crate::ForgeRead::Setting { kind: 4, scope: PROJECT, number: 1 }, None),
        (crate::ForgeRead::RevisionSetting { kind: KIND, scope: PROJECT, number: 1, revision: newest.number }, None),
    ] {
        let answer = read_forge_with_revision(
            &mut domain,
            &env,
            READ_SIGN_IN,
            ApplicationScope::Deployment,
            query.clone(),
            Some(&revision),
        );
        let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Setting { areas_from, .. }, .. } = answer else {
            panic!("project setting read: {answer:?}")
        };
        assert_eq!(areas_from.as_deref(), expected, "{query:?}");
    }
}

#[test]
fn only_current_project_landing_gates_and_areas_reads_carry_stock() {
    use jig_domain_people::{ApplicationScope, Role};
    let (mut domain, env) = ready_reader(
        gates_root(None, None),
        Some(Role::Owner),
        jig_domain_people::DEPLOYMENT,
        jig_domain_people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
    );
    let revision = COMBINE_REVISION;
    setting_home_revision(&mut domain, &env, revision, b".temper/ways.toml", b"offer = ['missing']\n");
    let forge::InForce::Stock(cause) = domain.forge.temper_in_force(PROJECT) else { panic!("faulting method") };
    let words = cause.words.clone();
    for (kind, has_stock) in [(4, true), (5, true), (14, true), (6, false)] {
        let answer = read_forge(
            &mut domain,
            &env,
            READ_SIGN_IN,
            ApplicationScope::Deployment,
            crate::ForgeRead::Setting { kind, scope: PROJECT, number: 1 },
        );
        let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Setting { stock, .. }, .. } = answer else {
            panic!("project setting read: {answer:?}")
        };
        if has_stock {
            let stock = stock.expect("stock notice on the setting");
            assert_eq!((stock.commit, &stock.words), (Some(revision.commit), &words));
        } else {
            assert!(stock.is_none(), "kind {kind}");
        }
    }
}

fn gates_item(edit: application::Edit) -> application::Item {
    application::Item { kind: GATES_KIND, scope: PROJECT, number: GATES_NUMBER, edit }
}

fn judge_gates_value(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    value: settings::SizedValue,
    proposal: Option<u64>,
) -> connector::Judged {
    judge_setting_value(
        domain,
        env,
        KindValue { kind: GATES_KIND, scope: PROJECT, number: GATES_NUMBER, value },
        proposal,
    )
}

fn judge_setting_value(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    value: KindValue,
    proposal: Option<u64>,
) -> connector::Judged {
    let item = application::Item {
        kind: value.kind,
        scope: value.scope,
        number: value.number,
        edit: application::Edit::Set(Box::default()),
    };
    domain.kinds = Box::new([value]);
    if let Some(proposal) = proposal {
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        ask(
            domain,
            env,
            &mut decision,
            jig_domain_contract::settings::Ask::KeepProposal { proposal, items: Box::new([item.clone()]) },
        );
        committed_writes(domain, env, decision);
        domain.kinds = Box::default();
    }
    judge_landing_item(domain, env, proposal, item)
}

fn assert_file_holds_gates(proposal: Option<u64>) {
    let stored = gates_value(Box::new([repository_gates(CI_REPOSITORY, b"old.yml")]));
    for (stored, refused_read) in [(None, false), (Some(stored), true)] {
        let (mut domain, env) = gates_root(Some(gates_revision(true, refused_read)), stored);
        let value = gates_value(Box::new([repository_gates(CI_REPOSITORY, b"new.yml")]));
        let judged = judge_gates_value(&mut domain, &env, value, proposal);
        assert_eq!(judged, connector::Judged::Refuse { why: FILE_HOLDS_GATES.into() });
    }
}

#[test]
fn applying_gates_cannot_add_or_change_a_file_held_entry() {
    assert_file_holds_gates(None);
}

#[test]
fn accepting_gates_cannot_add_or_change_a_file_held_entry() {
    assert_file_holds_gates(Some(PROPOSAL));
}

#[test]
fn applying_gates_can_keep_or_remove_a_file_held_entry() {
    let held = repository_gates(CI_REPOSITORY, b"old.yml");
    let stored = gates_value(Box::new([held.clone(), repository_gates(SETTINGS_REPOSITORY, b"old.yml")]));
    let other = repository_gates(SETTINGS_REPOSITORY, b"new.yml");
    for value in [gates_value(Box::new([other.clone(), held])), gates_value(Box::new([other]))] {
        let (mut domain, env) = gates_root(Some(gates_revision(true, false)), Some(stored.clone()));
        let judged = judge_gates_value(&mut domain, &env, value, None);
        let connector::Judged::Accept { .. } = judged else { panic!("{judged:?}") };
    }
}

#[test]
fn removing_or_resetting_kind_five_is_good_with_a_file() {
    let stored = gates_value(Box::new([repository_gates(CI_REPOSITORY, b"old.yml")]));
    let (mut domain, env) = gates_root(Some(gates_revision(true, false)), Some(stored));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    // Batch the edits so the root judges them both instead of forwarding a remove-only ask.
    let items = Box::new([application::Edit::Remove, application::Edit::Reset].map(gates_item));
    judge(&mut domain, &env, &mut decision, None, items);
    let accepted = connector::Judged::Accept { size: 0, charters: Box::default() };
    assert_eq!(answer(&mut domain).as_ref(), &[accepted.clone(), accepted]);
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
}

#[test]
fn applying_gates_can_change_entries_without_a_last_good_file() {
    let value = gates_value(Box::new([repository_gates(CI_REPOSITORY, b"new.yml")]));
    for revision in [None, Some(gates_revision(false, false)), Some(gates_revision(false, true))] {
        let (mut domain, env) = gates_root(revision, None);
        let judged = judge_gates_value(&mut domain, &env, value.clone(), None);
        let connector::Judged::Accept { .. } = judged else { panic!("{judged:?}") };
    }
}

const FILE_HOLDS_LANDING: &[u8] =
    b"a project's landing is in .temper/landing.toml at 0123456789ab: change it by a landing";

fn landing_kinds_root(revision: Option<forge::DotTemperRevision>) -> (Domain, Env<RootLimits>) {
    let (mut domain, env) = gates_root(None, None);
    seed_landing_kinds(&mut domain.forge, &env.with(env.limits.forge), revision);
    forge::step(
        &mut domain.forge,
        &env.with(env.limits.forge),
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut Queue::uncapped(),
    );
    (domain, env)
}

#[test]
fn applying_or_accepting_cannot_change_file_held_landing() {
    let (mut domain, env) = landing_kinds_root(Some(landing_file_revision(CI_REPOSITORY)));
    for proposal in [None, Some(PROPOSAL)] {
        for value in changed_landing_kinds() {
            assert_eq!(
                judge_setting_value(&mut domain, &env, value, proposal),
                connector::Judged::Refuse { why: FILE_HOLDS_LANDING.into() },
            );
        }
    }
}

#[test]
fn applying_landing_kinds_can_keep_the_standing_values() {
    let (mut domain, env) = landing_kinds_root(Some(landing_file_revision(CI_REPOSITORY)));
    for value in [project_rule_value(PROJECT_RULE, false), landing_item(stored_queue())] {
        assert_eq!(judge_setting_value(&mut domain, &env, value, None), connector::Judged::Same);
    }
    let stock = project_rule_value(RULE, true);
    assert_eq!(
        judge_setting_value(&mut domain, &env, stock, None),
        connector::Judged::Accept { size: RULE_BYTES, charters: Box::default() },
    );
}

#[test]
fn removing_or_resetting_landing_kinds_is_good_with_a_file() {
    let (mut domain, env) = landing_kinds_root(Some(landing_file_revision(CI_REPOSITORY)));
    for (kind, number) in [(PROJECT_RULES, PROJECT_RULE), (KIND_LANDING, LANDING_NUMBER)] {
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        // A batch with a reset goes through the root instead of the remove-only fast path.
        let items = Box::new([application::Edit::Remove, application::Edit::Reset].map(|edit| application::Item {
            kind,
            scope: PROJECT,
            number,
            edit,
        }));
        judge(&mut domain, &env, &mut decision, None, items);
        let accepted = connector::Judged::Accept { size: 0, charters: Box::default() };
        assert_eq!(answer(&mut domain).as_ref(), &[accepted.clone(), accepted]);
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
}

#[test]
fn applying_landing_can_change_fields_the_file_leaves_out() {
    let (mut domain, env) = landing_kinds_root(Some(landing_file_revision(CI_REPOSITORY)));
    // The file leaves out combine and the two caps, but only combine still belongs to kind 4.
    for (landing, refusal) in [
        (settings::ProjectLanding { combine_main: forge::LandingCombine::Squash, ..stored_queue() }, None),
        (settings::ProjectLanding { combine_other: forge::LandingCombine::Merge, ..stored_queue() }, None),
        (
            settings::ProjectLanding { hook_timeout_max_seconds: 1_800, ..stored_queue() },
            Some(
                b"hook_timeout_max_seconds: moved to the deployment's limit forge.hook_timeout_max_ms (temper-limits)"
                    .as_slice(),
            ),
        ),
        (
            settings::ProjectLanding { live_copies_per_person: 8, ..stored_queue() },
            Some(
                b"live_copies_per_person: moved to the deployment's limit forge.live_copies_per_person (temper-limits)"
                    .as_slice(),
            ),
        ),
    ] {
        let value = landing_item(landing);
        let expected = match refusal {
            Some(why) => connector::Judged::Refuse { why: why.into() },
            None => connector::Judged::Accept { size: value.value.size, charters: Box::default() },
        };
        assert_eq!(judge_setting_value(&mut domain, &env, value, None), expected);
    }
}

#[test]
fn landing_changes_are_allowed_without_the_current_homes_file() {
    let without_file = forge::DotTemperRevision { files: Box::default(), ..landing_file_revision(CI_REPOSITORY) };
    for revision in [None, Some(without_file), Some(landing_file_revision(SETTINGS_REPOSITORY))] {
        let (mut domain, env) = landing_kinds_root(revision);
        for proposal in [None, Some(PROPOSAL)] {
            for value in changed_landing_kinds() {
                let size = value.value.size;
                assert_eq!(
                    judge_setting_value(&mut domain, &env, value, proposal),
                    connector::Judged::Accept { size, charters: Box::default() },
                );
            }
        }
    }
}

#[test]
fn restoring_landing_kinds_is_not_refused_by_the_file() {
    const REPLACING_REVISION: u64 = 3;
    let (mut domain, env) = landing_kinds_root(Some(landing_file_revision(CI_REPOSITORY)));
    let changed = changed_landing_kinds();
    let items = changed.each_ref().map(|value| {
        restored(value.kind, value.scope, value.number, application::RestoredEdit::Set { revision: REPLACING_REVISION })
    });
    let expected =
        changed.each_ref().map(|value| connector::Judged::Accept { size: value.value.size, charters: Box::default() });
    for value in changed {
        let row = landing_kind_row(value, settings::SettingSlot::Replaced(REPLACING_REVISION));
        restore_forge_setting_row(&mut domain, &env, row);
    }
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    restore_proposal(&mut domain, &env, &mut decision, RESTORE_OWNER, Box::new(items));
    assert_eq!(restored_answer(&mut domain, RESTORE_OWNER).as_ref(), &expected);
    committed_writes(&mut domain, &env, decision);
}

fn repairs_setting() -> settings::ProjectLanding {
    settings::ProjectLanding {
        wait: temper_engine_domain_forge_change::Wait::Landed,
        repairs: Some(settings::RepairSettings { goals: 2, attempts: 2, deadline_ms: 86_400_000 }),
        ..settings::ProjectLanding::default()
    }
}

fn start_with_landing(landing: Option<settings::ProjectLanding>, spec: u32) -> (Domain, Env<RootLimits>) {
    let mut limits = resume_fixture::limits();
    limits.tasks.spec_bytes = spec;
    limits.journal.transcript_bytes = limits.journal.transcript_bytes.max(65_536);
    limits.loads.transcript_bytes = limits.loads.transcript_bytes.max(65_536);
    limits.loads.bytes = limits.loads.bytes.max(65_536);
    limits.loads.reply_bytes = limits.loads.reply_bytes.max(limits.loads.bytes);
    let mut config = resume_fixture::config(7);
    config.core.kinds = Box::new([jig_domain_core::settings::Kind {
        number: 4,
        scope: jig_domain_core::settings::KindScope::Project,
        connector: config.core.connectors[0],
        value_bytes: 4_096,
        per_scope: 1,
        charters: 0,
    }]);
    config.kinds_stock = Box::default();
    let mut domain = Domain::new(config, &limits).unwrap();
    let env = Env { now: skein_lib::Time::ZERO, wall: Wall::EPOCH, limits };
    let mut store = resume_fixture::StartStore::new();
    if let Some(landing) = landing {
        store.keep(stored_landing(landing));
    }
    crate::step(&mut domain, &env, crate::Event::Restart { pending: false });
    store.run(&mut domain, &env, false);
    assert!(domain.ready());
    assert_eq!(domain.start_stop(), None, "incomplete repairs never stop a start");
    (domain, env)
}
fn stored_landing(landing: settings::ProjectLanding) -> Record {
    let value = settings::SizedValue {
        size: settings::landing_record(&landing)
            .measure(&temper_client_protocol_wire::v1::CEILINGS)
            .expect("within ceilings"),
        value: settings::Value::Landing(landing),
    };
    Record::Forge {
        row: Box::new(forge::Stored::Setting(settings::SettingRow {
            key: settings::SettingKey { kind: 4, scope: PROJECT, number: 1, slot: settings::SettingSlot::Change },
            edit: settings::Edit::Set(value),
        })),
    }
}
fn keep_landing(domain: &mut Domain, env: &Env<RootLimits>, landing: settings::ProjectLanding) {
    let value = settings::SizedValue {
        size: settings::landing_record(&landing)
            .measure(&temper_client_protocol_wire::v1::CEILINGS)
            .expect("within ceilings"),
        value: settings::Value::Landing(landing),
    };
    domain.forge.keep_settings(
        &crate::translate::environment_forge(env),
        2,
        None,
        &[settings::Asked { kind: 4, scope: PROJECT, number: 1, edit: settings::Edit::Set(value) }],
        &mut Queue::uncapped(),
    );
}
#[test]
fn a_start_takes_repairs_unless_the_specification_room_is_short() {
    for spec in [8_191, 8_192] {
        let landing = repairs_setting();
        let (domain, _) = start_with_landing(Some(landing.clone()), spec);
        if spec < 8_192 {
            assert_eq!(
                domain.forge.project_repairs(PROJECT).unwrap_err().as_ref(),
                b"repairs are off in project 1: tasks.spec_bytes"
            );
        } else {
            let held = domain.forge.project_repairs(PROJECT).unwrap();
            assert_eq!((held.goals, held.attempts, held.deadline_ms), (2, 2, 86_400_000));
        }
        assert_eq!(domain.forge.landing_settings(PROJECT), Some(&landing), "taken setting is kept even when off");
    }
    let (domain, _) = start_with_landing(None, 8_192);
    assert_eq!(domain.forge.project_repairs(PROJECT).unwrap_err().as_ref(), b"repairs are off in project 1");
}
fn start_for_sign_off(store: &mut resume_fixture::StartStore, env: &Env<RootLimits>) -> Domain {
    let mut domain = Domain::new(resume_fixture::config(7), &env.limits).unwrap();
    crate::step(&mut domain, env, crate::Event::Restart { pending: false });
    store.run(&mut domain, env, false);
    assert!(domain.ready());
    domain
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture checks that the swapped roster has no owners")]
fn temper_dir_sign_off_is_taken_at_once_without_a_forge_link() {
    let (mut store, env) = resume::restored_start_store();
    let forge = 1;
    let repo = forge::Repository { project: PROJECT, home: false, ..owned_repository(forge) };
    store.keep(Record::Forge { row: Box::new(forge::Stored::Repository(repo)) });

    let on = settings::ProjectLanding::default();
    let off = settings::ProjectLanding { temper_dir_sign_off: false, ..on.clone() };
    store.keep(stored_landing(off.clone()));
    let mut domain = start_for_sign_off(&mut store, &env);
    assert!(!domain.forge.temper_dir_sign_off_in_force(PROJECT));
    keep_landing(&mut domain, &env, on.clone());
    assert!(domain.forge.landing_settings(PROJECT).unwrap().temper_dir_sign_off);
    assert!(domain.forge.temper_dir_sign_off_in_force(PROJECT));

    store.keep(stored_landing(on));
    let mut restarted = start_for_sign_off(&mut store, &env);
    assert!(restarted.forge.landing_settings(PROJECT).unwrap().temper_dir_sign_off);
    assert!(restarted.forge.temper_dir_sign_off_in_force(PROJECT));
    keep_landing(&mut restarted, &env, off);
    assert!(!restarted.forge.landing_settings(PROJECT).unwrap().temper_dir_sign_off);
    assert!(!restarted.forge.temper_dir_sign_off_in_force(PROJECT));
    keep_landing(&mut restarted, &env, settings::ProjectLanding::default());

    let (mut unlinked, _) = reader_in(None, PROJECT);
    ::core::mem::swap(
        &mut test_access::core_mut(&mut restarted.engine).people,
        &mut test_access::core_mut(&mut unlinked.engine).people,
    );
    let roster = test_access::project_roster(&restarted.engine, PROJECT);
    assert!(!roster.members.iter().any(|member| member.role == jig_domain_people::Role::Owner));
    assert!(restarted.forge.temper_dir_sign_off_in_force(PROJECT), "a live signer gap does not change sign-off");
    store.keep(stored_landing(settings::ProjectLanding { temper_dir_sign_off: false, ..Default::default() }));
    let restarted = start_for_sign_off(&mut store, &env);
    assert!(!restarted.forge.temper_dir_sign_off_in_force(PROJECT));
}
#[test]
fn accepted_repair_settings_take_effect_in_the_running_engine() {
    for spec in [8_191, 8_192] {
        let (mut domain, env) = start_with_landing(None, spec);
        let landing = repairs_setting();
        let connector::Judged::Accept { .. } =
            judge_landing_value(&mut domain, &env, 4, PROJECT, settings::Value::Landing(landing.clone()))
        else {
            panic!("whole repairs accepted")
        };
        keep_landing(&mut domain, &env, landing);
        if spec < 8_192 {
            assert_eq!(
                domain.forge.project_repairs(PROJECT).unwrap_err().as_ref(),
                b"repairs are off in project 1: tasks.spec_bytes"
            );
        } else {
            assert_eq!(domain.forge.project_repairs(PROJECT).unwrap().goals, 2);
        }
        keep_landing(&mut domain, &env, settings::ProjectLanding::default());
        assert_eq!(domain.forge.project_repairs(PROJECT).unwrap_err().as_ref(), b"repairs are off in project 1");
    }
}
