//! The root's typed settings routes.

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
use temper_engine_step_kit::project_kinds::{CI_REPOSITORY, PROJECT, RULE, RULE_BYTES, home_revision, rule};

const EDITED_RULE: u32 = RULE + 1;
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

fn deployment_rule(edit: application::Edit) -> application::Item {
    application::Item { kind: 1, scope: 0, number: EDITED_RULE, edit }
}

fn values(value: settings::SizedValue) -> Box<[KindValue]> {
    Box::new([KindValue { kind: 1, scope: 0, number: EDITED_RULE, value }])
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

fn keep_deployment_rule(domain: &mut Domain, env: &Env<RootLimits>) -> Decision {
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
            items: Box::new([deployment_rule(application::Edit::Set(Box::default()))]),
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
        let row = settings::Asked { kind: 23, scope: PROJECT, number: 1, edit: settings::Edit::Set(value) };
        keep_fixture_settings(&mut domain, &env.with(env.limits.forge), 2, &[row]);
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
            key: settings::SettingKey { kind: 1, scope: 0, number: EDITED_RULE, slot },
            edit,
        })),
    })
}

#[test]
fn a_judge_ask_is_answered_in_the_same_step() {
    let (mut domain, env) = root();
    domain.kinds = values(rule(false));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(&mut domain, &env, &mut decision, None, Box::new([deployment_rule(application::Edit::Set(Box::default()))]));
    assert_eq!(
        answer(&mut domain).as_ref(),
        &[connector::Judged::Accept { size: RULE_BYTES, charters: Box::default() }]
    );
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    assert!(domain.kinds.is_empty(), "typed values end with the decision");
}

#[test]
fn run_confinement_judges_current_project_facts_only_for_a_changed_list() {
    const KIND: u32 = 24;
    const OTHER: u32 = 42;
    let (mut domain, env) = root();
    let forge_env = crate::translate::environment_forge(&env);
    let kept = settings::SizedValue { value: settings::Value::RunConfinement([PROJECT, OTHER].into()), size: 12 };
    let kept = settings::Asked { kind: KIND, scope: 0, number: 1, edit: settings::Edit::Set(kept) };
    domain.forge.keep_settings(&forge_env, 2, None, &[kept], &mut Queue::uncapped());

    let mut closed = facts(&domain);
    let project = closed.projects.first_mut().expect("fixture project");
    assert_eq!(project.number, PROJECT);
    project.open = false;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    for (projects, size, expected) in [
        ([OTHER, PROJECT].as_slice(), 12, connector::Judged::Same),
        (
            [PROJECT].as_slice(),
            8,
            connector::Judged::Refuse { why: b"run-confinement: project 1 is unknown or closed".as_slice().into() },
        ),
        (
            [OTHER].as_slice(),
            8,
            connector::Judged::Refuse { why: b"run-confinement: project 42 is unknown or closed".as_slice().into() },
        ),
    ] {
        let value = settings::SizedValue { value: settings::Value::RunConfinement(projects.into()), size };
        domain.kinds = Box::new([KindValue { kind: KIND, scope: 0, number: 1, value }]);
        let items = Box::new([application::Item {
            kind: KIND,
            scope: 0,
            number: 1,
            edit: application::Edit::Set(Box::default()),
        }]);
        ask(
            &mut domain,
            &env,
            &mut decision,
            jig_domain_contract::settings::Ask::Judge {
                owner: OWNER,
                revision: 3,
                proposal: None,
                items,
                facts: closed.clone(),
            },
        );
        assert_eq!(answer(&mut domain).as_ref(), &[expected]);
    }
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    assert_eq!(domain.forge.run_confinement(), &[PROJECT, OTHER]);
}

#[test]
fn run_confinement_restore_keeps_an_equal_historical_list_for_review() {
    const KIND: u32 = 24;
    const RETIRED_PROJECT: u32 = 42;
    let (mut domain, env) = root();
    let forge_env = crate::translate::environment_forge(&env);
    let historical = settings::SizedValue { value: settings::Value::RunConfinement([RETIRED_PROJECT].into()), size: 8 };
    let empty = settings::SizedValue { value: settings::Value::RunConfinement([].into()), size: 4 };
    let old = settings::Asked { kind: KIND, scope: 0, number: 1, edit: settings::Edit::Set(historical.clone()) };
    let other = settings::Asked { edit: settings::Edit::Set(empty), ..old.clone() };
    for (revision, row) in [(2, old.clone()), (3, other), (4, old)] {
        domain.forge.keep_settings(&forge_env, revision, None, &[row], &mut Queue::uncapped());
    }

    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    restore_proposal(
        &mut domain,
        &env,
        &mut decision,
        RESTORE_OWNER,
        Box::new([restored(KIND, 0, 1, application::RestoredEdit::Set { revision: 3 })]),
    );
    assert_eq!(
        restored_answer(&mut domain, RESTORE_OWNER).as_ref(),
        &[connector::Judged::Accept { size: 8, charters: Box::default() }]
    );
    let key = settings::SettingKey { kind: KIND, scope: 0, number: 1, slot: settings::SettingSlot::Proposal(PROPOSAL) };
    assert_eq!(domain.forge.proposal_settings(PROPOSAL).as_ref(), &[(key, settings::Edit::Set(historical))]);
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
}

#[test]
fn run_confinement_restore_judges_a_differing_historical_list_against_current_projects() {
    const KIND: u32 = 24;
    const RETIRED_PROJECT: u32 = 42;
    let (mut domain, env) = root();
    let forge_env = crate::translate::environment_forge(&env);
    let list =
        |projects: &[u32], size| settings::SizedValue { value: settings::Value::RunConfinement(projects.into()), size };
    let at = |value| settings::Asked { kind: KIND, scope: 0, number: 1, edit: settings::Edit::Set(value) };
    // Revision 3 replaced a list naming a project the deployment no longer has.
    for (revision, value) in [(2, list(&[PROJECT, RETIRED_PROJECT], 12)), (3, list(&[PROJECT], 8))] {
        domain.forge.keep_settings(&forge_env, revision, None, &[at(value)], &mut Queue::uncapped());
    }
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    restore_proposal(
        &mut domain,
        &env,
        &mut decision,
        RESTORE_OWNER,
        Box::new([restored(KIND, 0, 1, application::RestoredEdit::Set { revision: 3 })]),
    );
    assert_eq!(
        restored_answer(&mut domain, RESTORE_OWNER).as_ref(),
        &[connector::Judged::Refuse { why: b"run-confinement: project 42 is unknown or closed".as_slice().into() }]
    );
    assert!(domain.forge.proposal_settings(PROPOSAL).is_empty(), "a refused restore keeps no proposal row");
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
}

#[test]
fn a_run_confinement_read_names_the_projects_no_longer_open() {
    use jig_domain_people::{ApplicationScope, Role};
    const KIND: u32 = 24;
    const CLOSED: u32 = 42;
    let (mut domain, env) = reader(Some(Role::Owner));
    let list = |projects: &[u32]| settings::SizedValue {
        value: settings::Value::RunConfinement(projects.into()),
        size: 4 + 4 * u32::try_from(projects.len()).unwrap(),
    };
    domain.forge.give_settings_defaults(Box::new([settings::Stock {
        kind: KIND,
        scope: 0,
        number: 1,
        value: list(&[]),
    }]));
    let query = crate::ForgeRead::Setting { kind: KIND, scope: 0, number: 1 };
    let read = |domain: &mut Domain| {
        let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Setting { value, revision, inactive, .. }, .. } =
            read_forge(domain, &env, READ_SIGN_IN, ApplicationScope::Deployment, query.clone())
        else {
            panic!("a setting answer")
        };
        let value = match value {
            Some(value) => Some(value.value),
            None => None,
        };
        (value, revision, inactive)
    };
    assert_eq!(read(&mut domain), (Some(settings::Value::RunConfinement([].into())), None, Box::default()));
    let set = settings::Asked { kind: KIND, scope: 0, number: 1, edit: settings::Edit::Set(list(&[CLOSED, PROJECT])) };
    keep_fixture_settings(&mut domain, &crate::translate::environment_forge(&env), 2, &[set]);
    assert_eq!(
        read(&mut domain),
        (Some(settings::Value::RunConfinement([PROJECT, CLOSED].into())), None, Box::from([CLOSED])),
        "the list keeps the closed number, and the answer names it"
    );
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
    let roles = env.limits.authority.roles;
    let role_label = format!("role {roles}");
    assert_eq!(test_access::core(&domain.engine).charter_named(b"nobody"), None);
    for (owner, owner_bytes, refused) in [
        (AreaOwner::CharterNamed(b"Triager".as_slice().into()), 1 + 4 + 7, Some("charter Triager")),
        (AreaOwner::Charter(65), 1 + 4, Some("charter 65")),
        (AreaOwner::CharterNamed(b"nobody".as_slice().into()), 1 + 4 + 6, None),
        (AreaOwner::Charter(64), 1 + 4, None),
        (AreaOwner::Task(u64::MAX), 1 + 8, Some("task 18446744073709551615")),
        (AreaOwner::Party(u64::MAX), 1 + 8, Some("party 18446744073709551615")),
        (AreaOwner::Role(roles), 1 + 4, Some(role_label.as_str())),
        (AreaOwner::Charter(0), 1 + 4, Some("charter 0")),
        (AreaOwner::Role(0), 1 + 4, None),
        (AreaOwner::Charter(33), 1 + 4, None),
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
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "the table assembles its expected words independently"
)]
fn an_area_owner_is_judged_a_person_of_the_project_or_one_of_its_live_tasks() {
    use jig_domain_people::Role;
    use jig_domain_tasks as tasks;
    use settings::{Area, AreaOwner, ProjectAreas};
    let (source, _, task) = live_task(None, tasks::Executor::Agent { charter: 1 });
    let standing = test_access::core(&source.engine).tasks.task(task).unwrap().clone();
    // The owner, whether the project holds them, and the refusal: its person is number 1; its task is 52.
    for (owner, task_made, refused) in [
        (AreaOwner::Party(1), false, None),
        (AreaOwner::Party(2), false, Some("party 2")),
        (AreaOwner::Task(52), true, None),
        (AreaOwner::Task(52), false, Some("task 52")),
        (AreaOwner::Task(53), true, Some("task 53")),
    ] {
        let (mut domain, env) = reader_in(Some(Role::Member), PROJECT);
        if task_made {
            make_follow_owner_task(&mut domain, &env, PROJECT, 3, &standing);
        }
        let area = Area { name: b"tests".as_slice().into(), words: b"C tests".as_slice().into(), owner: owner.clone() };
        let value = settings::Value::ProjectAreas(ProjectAreas { areas: Box::new([area]) });
        domain.kinds = Box::new([KindValue {
            kind: 14,
            scope: PROJECT,
            number: 1,
            value: settings::SizedValue { value, size: 64 },
        }]);
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let item =
            application::Item { kind: 14, scope: PROJECT, number: 1, edit: application::Edit::Set(Box::default()) };
        judge(&mut domain, &env, &mut decision, None, Box::new([item]));
        let judged = answer(&mut domain);
        match (refused, judged.as_ref()) {
            (None, [connector::Judged::Accept { .. }]) => {}
            (Some(owner), [connector::Judged::Refuse { why }]) => {
                assert_eq!(String::from_utf8_lossy(why), format!("area tests: owner {owner} is not of the project"));
            }
            (expected, judged) => panic!("{owner:?}: expected {expected:?}, judged {judged:?}"),
        }
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
}

#[test]
fn a_set_of_areas_a_triager_or_agents_without_a_value_that_decodes_is_refused_by_name() {
    for (kind, scope, words) in [
        (14, PROJECT, "areas: value does not decode"),
        (15, PROJECT, "triager: value does not decode"),
        (21, 0, "agents: value does not decode"),
    ] {
        let (mut domain, env) = root();
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let edit = application::Edit::Set(Box::new([255]));
        judge(&mut domain, &env, &mut decision, None, Box::new([application::Item { kind, scope, number: 1, edit }]));
        assert_eq!(answer(&mut domain).as_ref(), &[connector::Judged::Refuse { why: words.as_bytes().into() }]);
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
}

#[test]
fn a_set_without_its_typed_value_is_refused_as_another_kind() {
    let (mut domain, env) = root();
    // None of kind, scope and number can substitute for another item's value.
    domain.kinds = Box::new([
        KindValue { kind: 1, scope: PROJECT, number: RULE, value: rule(false) },
        KindValue { kind: 1, scope: PROJECT + 1, number: EDITED_RULE, value: rule(false) },
        KindValue { kind: 1, scope: 0, number: EDITED_RULE + 1, value: rule(false) },
    ]);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(
        &mut domain,
        &env,
        &mut decision,
        None,
        Box::new([deployment_rule(application::Edit::Set(b"opaque bytes".as_slice().into()))]),
    );
    assert_eq!(answer(&mut domain).as_ref(), &[connector::Judged::Refuse { why: settings::Refusal::Value.words() }]);
}

#[test]
fn a_keep_ask_writes_the_forges_rows() {
    let (mut domain, env) = root();
    let decision = keep_deployment_rule(&mut domain, &env);
    let writes = committed_writes(&mut domain, &env, decision);
    assert!(writes.contains(&saved(settings::SettingSlot::Change, settings::Edit::Set(rule(false)))));
    assert_eq!(domain.forge.setting(1, 0, EDITED_RULE), Some(&rule(false)));
    assert!(domain.kinds.is_empty());
}

#[test]
fn a_proposal_is_kept_judged_from_its_kept_values_and_dropped() {
    let (mut domain, env) = root();
    domain.kinds = values(rule(false));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    // Set, Remove and Reset stay in the connector's item order.
    let items = Box::new([
        deployment_rule(application::Edit::Set(Box::default())),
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
        kind: 1,
        scope: 0,
        number: EDITED_RULE,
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
            items: Box::new([deployment_rule(application::Edit::Set(Box::default()))]),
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
        kind: 1,
        scope: 0,
        number: EDITED_RULE,
        slot: settings::SettingSlot::Proposal(WITHDRAWN_PROPOSAL),
    })))));
    assert!(domain.forge.proposal_settings(WITHDRAWN_PROPOSAL).is_empty());
    assert_eq!(domain.forge.setting(1, 0, EDITED_RULE), Some(&rule(false)));
}

#[test]
fn a_restore_ask_reaches_the_forge_and_its_answer_reaches_the_core() {
    let (mut domain, env) = root();
    let forge_env = crate::translate::environment_forge(&env);
    let previous = [
        settings::Asked { kind: 1, scope: 0, number: EDITED_RULE, edit: settings::Edit::Set(rule(false)) },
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
            restored(1, 0, EDITED_RULE + 1, application::RestoredEdit::Set { revision: 3 }),
            restored(1, 0, EDITED_RULE, application::RestoredEdit::Set { revision: 3 }),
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
    assert_eq!(domain.forge.setting(1, 0, EDITED_RULE), Some(&rule(true)));
    assert_eq!(domain.forge.charters(), forge::ForgeCharters { change: 2, review: 4 });
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    judge(
        &mut domain,
        &env,
        &mut decision,
        Some(PROPOSAL),
        Box::new([deployment_rule(application::Edit::Set(Box::default()))]),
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
        let row = settings::Asked { kind: 1, scope: 0, number: EDITED_RULE, edit: settings::Edit::Set(value) };
        keep_fixture_settings(&mut domain, &forge_env, revision, &[row]);
    }
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    ask(&mut domain, &env, &mut decision, jig_domain_contract::settings::Ask::ForgetReplaced { before: 3 });
    let writes = committed_writes(&mut domain, &env, decision);
    let setting_key =
        settings::SettingKey { kind: 1, scope: 0, number: EDITED_RULE, slot: settings::SettingSlot::Replaced(2) };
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
            restored(1, 0, EDITED_RULE, application::RestoredEdit::Set { revision: 2 }),
            restored(1, 0, EDITED_RULE, application::RestoredEdit::Set { revision: 3 }),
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
    assert_eq!(domain.forge.setting(1, 0, EDITED_RULE), Some(&rule(true)));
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

fn assert_forge_restore_ends(domain: &mut Domain) {
    let Some(Work::Connector(
        jig_domain_contract::Connector(0),
        jig_domain_contract::Up::Lifecycle(jig_domain_contract::lifecycle::Up::Done {
            stage: forge::RestartStage::Restored,
        }),
    )) = domain.work.pop()
    else {
        panic!("the forge restore completes after its defaults");
    };
}

#[test]
fn a_start_gives_the_forge_its_defaults() {
    use jig_domain_core::start::Phase;
    let (mut domain, env) = at_connector_restore(true);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    for (kind, value) in [(1, rule(true)), (3, charter(2))] {
        restore_forge(
            &mut domain,
            &crate::translate::environment_forge(&env),
            forge::Stored::Setting(settings::SettingRow {
                key: settings::SettingKey { kind, scope: 0, number: 1, slot: settings::SettingSlot::Default },
                edit: settings::Edit::Set(value),
            }),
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
    assert_forge_restore_ends(&mut domain);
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
    assert_forge_restore_ends(&mut domain);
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
        pull_request: true,
        gates: Box::new([crate::Gate { number: 1, blocking: true, freshness: crate::Freshness::Clean }]),
        approvals: Box::new([crate::Approval { role: 0, people: 1, freshness: crate::Freshness::Exact }]),
    }]);
    config.kinds_stock = crate::landing_stock(deployment.as_slice(), &skein_lib::Map::with_capacity(0), 1, 4);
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
            pull_request: true,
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
    assert!(domain.forge.landing_rules(PROJECT).ends_with(&settings::Held::stock_project(PROJECT)));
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
fn enqueue_forge_read(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    sign_in: u64,
    scope: jig_domain_people::ApplicationScope,
    query: crate::ForgeRead,
) {
    crate::try_step(
        domain,
        env,
        crate::Event::Party(crate::PartyInput::ForgeRead { reply: READ_REPLY, sign_in, scope, query }),
    )
    .unwrap();
}

fn read_delivery(delivery: Delivery) -> crate::Request {
    crate::Request::Party(crate::PartyRequest::Deliver(delivery))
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
    enqueue_forge_read(domain, env, sign_in, scope, query);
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
fn task_read_refused(why: jig_domain_core::reads::Why) -> Delivery {
    Delivery::Read { reply: READ_REPLY, answer: jig_domain_core::reads::Answer::None(why) }
}

fn plain_setting_answer(value: Option<Box<settings::SizedValue>>, revision: Option<u32>) -> Delivery {
    Delivery::ForgeRead {
        reply: READ_REPLY,
        answer: crate::ForgeReadAnswer::Setting {
            areas_from: None,
            combine_from: None,
            stock: None,
            inactive: Box::default(),
            files: Box::default(),
            value,
            revision,
        },
    }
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
                plain_setting_answer(expected, None)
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
            plain_setting_answer(None, None)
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
        let row =
            settings::Asked { kind: 13, scope: PROJECT, number: 1, edit: settings::Edit::Set(dependency_setting()) };
        keep_fixture_settings(&mut domain, &crate::translate::environment_forge(&env), u64::from(revision), &[row]);
        let record = s::Revision {
            head: test_access::core(&domain.engine).settings.current().newest_head().clone(),
            items: Box::new([]),
            applications: if has_value {
                Box::from([a::RevisionRecorded {
                    kind: 13,
                    scope: PROJECT,
                    number: 1,
                    edit: a::SizedEdit::Set { size: 4 },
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
                crate::ForgeRead::RevisionSetting { kind: 13, scope: PROJECT, number: 1, revision },
                Some(&record),
            ),
            plain_setting_answer(if has_value { Some(Box::new(dependency_setting())) } else { None }, Some(revision))
        );
    }
}

#[test]
fn a_setting_answer_names_the_same_revision_as_its_committed_inventory() {
    use jig_domain_core::settings::{self as s, Kind, KindScope};
    use jig_domain_people::{self as people, ApplicationScope};
    let mut config = resume_fixture::config(7);
    config.core.kinds = Box::new([
        Kind { number: 1, scope: KindScope::Deployment, connector: 0, value_bytes: 4096, per_scope: 1, charters: 0 },
        Kind { number: 9, scope: KindScope::Deployment, connector: 0, value_bytes: 4096, per_scope: 1, charters: 0 },
    ]);
    config.kinds_stock = Box::new([settings::Stock { kind: 1, scope: 0, number: 1, value: rule(true) }]);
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
    let setting = s::Setting::Application { kind: 1, scope: 0, number: 1 };
    let query = crate::ForgeRead::Setting { kind: 1, scope: 0, number: 1 };
    let read = |domain: &mut Domain, expected, revision| {
        let inventory = jig_domain_core::documents::settings_inventory(test_access::core(&domain.engine));
        let mut found = None;
        for line in &inventory.settings {
            if line.setting == setting {
                found = Some(line);
            }
        }
        assert_eq!(found.expect("deployment rule inventory line").last, revision);
        assert_eq!(
            read_forge(domain, &env, sign_in, ApplicationScope::Deployment, query.clone()),
            plain_setting_answer(expected, revision)
        );
        domain.reclaim();
    };
    read(&mut domain, Some(Box::new(rule(true))), None);
    let changed = rule(false);
    for (key, kind, edit, expected, revision) in [
        (1, 1, settings::Edit::Set(changed.clone()), Some(Box::new(changed.clone())), Some(2)),
        (
            2,
            9,
            settings::Edit::Set(settings::SizedValue {
                size: 5,
                value: settings::Value::CharterWords(b"guide".as_slice().into()),
            }),
            Some(Box::new(changed)),
            Some(2),
        ),
        (3, 1, settings::Edit::Remove, None, Some(4)),
        (4, 1, settings::Edit::Reset, Some(Box::new(rule(true))), None),
    ] {
        let core_edit = match &edit {
            settings::Edit::Set(_) => s::Edit::Set(s::Value::Application(Box::new([]))),
            settings::Edit::Remove => s::Edit::Removed,
            settings::Edit::Reset => s::Edit::Reset,
        };
        let kinds = match edit {
            settings::Edit::Set(value) => Box::from([KindValue { kind, scope: 0, number: 1, value }]),
            settings::Edit::Remove | settings::Edit::Reset => Box::from([]),
        };
        let against = test_access::core(&domain.engine).settings.current().newest();
        assert_eq!(
            room_checks::settled(&mut domain, &env, {
                let change = Box::new(s::Change {
                    against,
                    items: Box::new([s::Item {
                        setting: s::Setting::Application { kind, scope: 0, number: 1 },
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
        settings::Asked { kind: 1, scope: 0, number: EDITED_RULE, edit: settings::Edit::Set(rule(false)) },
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
        (1, 0, Owned, true, true, true, false, true, true, true),
        (1, 0, Connected, true, true, true, false, true, true, false),
        (1, 0, Owned, false, true, true, false, true, true, false),
        (1, 0, Owned, true, false, true, false, true, true, false),
        (1, 0, Owned, true, true, false, false, true, true, false),
        (1, 0, Owned, true, true, true, false, false, true, false),
        (1, 0, Owned, true, true, true, false, true, false, false),
        (2, PROJECT, Owned, true, true, true, true, true, true, false),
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
        restore_fixture_forge(&mut domain, &env, forge::Stored::Repository(repository));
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
        assert_eq!(items.len(), usize::from(kind == 1));
        assert_eq!(
            owned_approval, expected,
            "kind {kind}, scope {scope}, mode {mode:?}, enforce {enforce}, approval {approval}, covers {covers}, set {set}, writable {writable}"
        );
    }
}

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the table assembles its expected words independently"
)]
fn a_call_is_refused_an_approval_the_known_forge_people_of_its_project_cannot_give() {
    use forge::Mode::{Fake, Owned};
    use jig_domain_contract::settings::{Member, PartyKind, Roster};
    let person = |number: u64, user: Option<u64>| Member {
        number,
        kind: PartyKind::Person,
        role: jig_domain_people::Role::Owner,
        identity: match user {
            Some(user) => temper_engine_domain_forge::user_key(1, user),
            None => jig_domain_core_vocabulary::people::IdentityKey { provider: 1, subject: Box::new([3]) },
        },
    };
    let owned = |required: u32, eligible: u32| {
        format!(
            "project 1 role 0 on forge forge.example requires {required} distinct known forge people; currently {eligible} eligible. Before accepting, add the person as a collaborator on the forge, give that role the permission in this project's policy if needed and adopt the repository again; then propose afresh against the newest revision, or remove the approval requirement."
        )
    };
    let fake = "project 1: the playground's forge has no accounts, so no one can approve there. Name a branch pattern or a project that leaves its repository out, or remove the approval requirement.";
    // Mode, the repository's project, the people asked of, the approvals required, and the call's refusal.
    for (case, mode, project, members, required, expected) in [
        ("one known person is short of two", Owned, 1, vec![person(1, Some(7))], 2, Some(owned(2, 1))),
        ("one known person is enough", Owned, 1, vec![person(1, Some(7))], 1, None),
        ("a person the forge does not know is none", Owned, 1, vec![person(1, None)], 1, Some(owned(1, 0))),
        ("nobody to ask of", Owned, 1, vec![], 1, Some(owned(1, 0))),
        ("the playground has no accounts to approve", Fake, 1, vec![person(1, Some(7))], 1, Some(fake.to_owned())),
        ("another project's repository is judged at acceptance", Owned, 2, vec![person(1, None)], 1, None),
    ] {
        let mut config = resume_fixture::config(7);
        config.forges.first_mut().unwrap().mode = mode;
        let (mut domain, env) = resume_fixture::root_with_config(config);
        let mut repository = owned_repository(1);
        repository.project = project;
        repository.prefix = Box::new([]);
        domain.forge.restore_begin(env.wall);
        restore_fixture_forge(&mut domain, &env, forge::Stored::Repository(repository));
        let mut value = rule(false);
        let settings::Value::Rule(rule) = &mut value.value else { panic!("landing rule") };
        rule.pattern.segments = Box::new([Box::from(b"forge".as_slice())]);
        rule.approvals =
            Box::new([settings::RuleApproval { role: 0, people: required, freshness: forge::JudgeFreshness::Exact }]);
        let kinds = [KindValue { kind: 1, scope: 0, number: RULE, value }];
        let roster = Roster { scope: 1, members: members.into() };
        let refused = temper_engine_domain_settings::kinds::call_approval_refusal(&domain.forge, &roster, &kinds);
        assert_eq!(refused.as_deref().map(String::from_utf8_lossy).as_deref(), expected.as_deref(), "{case}");
    }
}

#[test]
#[expect(clippy::disallowed_types, reason = "the refusal's words are read as text")]
fn acceptance_judges_a_deployment_approval_for_every_project_it_reaches() {
    let mut config = resume_fixture::config(7);
    config.forges.first_mut().unwrap().mode = forge::Mode::Owned;
    let (mut domain, env) = resume_fixture::root_with_config(config);
    let mut repository = owned_repository(1);
    repository.project = 2;
    repository.prefix = Box::new([]);
    domain.forge.restore_begin(env.wall);
    restore_fixture_forge(&mut domain, &env, forge::Stored::Repository(repository));
    let mut value = rule(false);
    let settings::Value::Rule(rule) = &mut value.value else { panic!("landing rule") };
    rule.pattern.segments = Box::new([Box::from(b"forge".as_slice())]);
    rule.approvals = Box::new([settings::RuleApproval { role: 2, people: 1, freshness: forge::JudgeFreshness::Exact }]);
    domain.kinds = values(value);
    let mut facts = facts(&domain);
    // A project of its own, with no member to count: its own people are known only to the judge.
    facts.projects = Box::new([jig_domain_contract::settings::Project {
        number: 2,
        name: None,
        open: true,
        template_overrides: Box::default(),
        staged_template_overrides: None,
        charter_set: None,
        older_charter_sets: Box::new([]),
    }]);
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
                kind: 1,
                scope: 0,
                number: EDITED_RULE,
                edit: application::Edit::Set(Box::default()),
            }]),
            facts,
        },
    );
    let judged = answer(&mut domain);
    let [connector::Judged::Refuse { why }] = judged.as_ref() else { panic!("a refused rule") };
    let why = String::from_utf8_lossy(why);
    assert!(
        why.starts_with(
            "project 2 role 2 on forge forge.example requires 1 distinct known forge people; currently 0 eligible"
        ),
        "{why}"
    );
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
}

#[test]
fn forge_reads_refuse_the_same_missing_membership_and_sign_in_as_settings() {
    use jig_domain_core::reads::Why;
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
            assert_eq!(read_forge(&mut domain, &env, sign_in, scope, query.clone()), task_read_refused(why));
        }
    }
}

#[test]
fn a_milestone_read_is_refused_without_a_role_a_sign_in_or_the_scope_of_its_project() {
    use jig_domain_core::reads::Why;
    use jig_domain_people::{ApplicationScope, Role};
    let milestone = |project| crate::ForgeRead::Milestone { project, task: 999 };
    // A member of the project reads no task of it that is not there as none; every other row is refused.
    let none = Delivery::ForgeRead { reply: READ_REPLY, answer: crate::ForgeReadAnswer::Milestone(None) };
    for (role, sign_in, scope, project, expected) in [
        (Some(Role::Observer), READ_SIGN_IN, ApplicationScope::Project(PROJECT), PROJECT, none),
        // A person with no role in the project reads no milestone of it.
        (None, READ_SIGN_IN, ApplicationScope::Project(PROJECT), PROJECT, task_read_refused(Why::Unknown)),
        (None, READ_SIGN_IN, ApplicationScope::Deployment, PROJECT, task_read_refused(Why::Unknown)),
        (
            Some(Role::Owner),
            READ_SIGN_IN + 1,
            ApplicationScope::Project(PROJECT),
            PROJECT,
            task_read_refused(Why::SignedOut),
        ),
        // The milestone's project is the scope's.
        (
            Some(Role::Owner),
            READ_SIGN_IN,
            ApplicationScope::Project(PROJECT),
            PROJECT + 1,
            task_read_refused(Why::Unknown),
        ),
        (Some(Role::Owner), READ_SIGN_IN, ApplicationScope::Own, PROJECT, task_read_refused(Why::Unknown)),
    ] {
        let (mut domain, env) = reader_in(role, PROJECT);
        assert_eq!(read_forge(&mut domain, &env, sign_in, scope, milestone(project)), expected, "{role:?} {scope:?}");
    }
}

#[test]
fn forge_reads_wait_for_the_preceding_settings_commit() {
    use jig_domain_people::{ApplicationScope, Role};
    let (mut domain, env) = reader(Some(Role::Observer));
    let decision = keep_deployment_rule(&mut domain, &env);
    let mut out = Queue::uncapped();
    crate::domain::close(&mut domain, &env, decision, &mut out);
    crate::domain::send_commit(&mut domain, &mut out);
    let Some(crate::Request::Store(crate::StoreRequest::Commit { number, .. })) = out.pop() else {
        panic!("the settings change waits for its commit")
    };
    let query = crate::ForgeRead::Setting { kind: 1, scope: 0, number: EDITED_RULE };
    enqueue_forge_read(&mut domain, &env, READ_SIGN_IN, ApplicationScope::Deployment, query);
    crate::release(&mut domain, &env, &mut out);
    assert!(out.is_empty(), "a read cannot escape before the settings commit");
    crate::try_step(&mut domain, &env, crate::Event::Store(crate::StoreInput::Committed { number, fill: 0 })).unwrap();
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(out.pop(), Some(read_delivery(plain_setting_answer(Some(Box::new(rule(false))), None))));
    assert!(out.is_empty());
}

fn dependency_setting() -> settings::SizedValue {
    settings::SizedValue { size: 4, value: settings::Value::Dependency(settings::Dependency { project: 2 }) }
}

fn keep_fixture_settings(domain: &mut Domain, env: &Env<forge::Limits>, revision: u64, items: &[settings::Asked]) {
    domain.forge.keep_settings(env, revision, None, items, &mut Queue::uncapped());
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
    use jig_domain_core::reads::Why;
    use jig_domain_people::{ApplicationScope, DEPLOYMENT, Role};
    for kind in [12, 13, 14, 15, 23] {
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
            let row = settings::Asked { kind, scope: query_scope, number: 1, edit: settings::Edit::Set(value.clone()) };
            keep_fixture_settings(&mut domain, &crate::translate::environment_forge(&env), 2, &[row]);
            for (query, read_value, revision) in [
                (crate::ForgeRead::Setting { kind, scope: query_scope, number: 1 }, Some(Box::new(value)), None),
                (crate::ForgeRead::RevisionSetting { kind, scope: query_scope, number: 1, revision: 1 }, None, None),
            ] {
                let answer = read_forge(&mut domain, &env, READ_SIGN_IN, scope, query);
                let expected =
                    if good { plain_setting_answer(read_value, revision) } else { task_read_refused(Why::Unknown) };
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
            task_read_refused(Why::Unknown)
        );
    }
}

#[test]
fn only_the_owner_reads_the_program_environment() {
    use jig_domain_core::reads::Why;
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
            task_read_refused(why)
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
        restore_fixture_forge(&mut domain, &env, forge::Stored::Repository(repository));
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
            "readonly" => restore_fixture_forge(
                &mut domain,
                &env,
                forge::Stored::Repository(follow_repository(12, forge::Role::Owned, false)),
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
                let row = settings::Asked { kind: 12, scope: 2, number: 1, edit: settings::Edit::Set(kept) };
                keep_fixture_settings(&mut domain, &env.with(env.limits.forge), 2, &[row]);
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
        restore_fixture_forge(&mut domain, &env, forge::Stored::Repository(source));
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
        let row = settings::Asked { kind: 12, scope: 2, number: 1, edit: settings::Edit::Set(value.clone()) };
        keep_fixture_settings(&mut reader, &read_env.with(read_env.limits.forge), 2, &[row]);
        let read = read_forge(
            &mut reader,
            &read_env,
            READ_SIGN_IN,
            ApplicationScope::Project(2),
            crate::ForgeRead::Setting { kind: 12, scope: 2, number: 1 },
        );
        if role.is_some() {
            assert_eq!(read, plain_setting_answer(Some(Box::new(value)), None));
        } else {
            assert_eq!(read, task_read_refused(jig_domain_core::reads::Why::Unknown));
        }
    }
}

#[test]
fn restoring_a_retired_setting_names_it_and_keeps_current_settings() {
    for (kind, scope, number, words) in [
        (6, 2, 1, b"questions always go up".as_slice()),
        (3, 0, 3, b"forge-charter 3: retired stored setting".as_slice()),
    ] {
        let (mut domain, env) = root();
        domain.forge.restore_begin(env.wall);
        let key = settings::SettingKey { kind, scope, number, slot: settings::SettingSlot::Replaced(2) };
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        restore_forge(&mut domain, &crate::translate::environment_forge(&env), forge::Stored::RefusedSetting(key));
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
        (PROJECT, 1, PROJECT, "dependency 1: project 1 cannot depend on itself"),
        (PROJECT, 1, 99, "dependency 1: project 99 is not a project of this deployment"),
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

fn home_root() -> (Domain, Env<RootLimits>) {
    let (mut domain, env) = root();
    domain.forge.restore_begin(env.wall);
    let home = forge::Repository {
        project: PROJECT,
        home: true,
        provider: CI_REPOSITORY,
        ..owned_repository(CI_REPOSITORY.forge)
    };
    restore_fixture_forge(&mut domain, &env, forge::Stored::Repository(home));
    (domain, env)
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
    restore_fixture_forge(domain, env, forge::Stored::DotTemperRevision(row));
    forge_event(
        domain,
        &env.with(env.limits.forge),
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
    );
}

fn restore_fixture_forge(domain: &mut Domain, env: &Env<RootLimits>, record: forge::Stored) {
    restore_forge(domain, &env.with(env.limits.forge), record);
}

fn restore_forge(domain: &mut Domain, env: &Env<forge::Limits>, record: forge::Stored) {
    forge_event(domain, env, forge::Event::Restore { record });
}

fn forge_event(domain: &mut Domain, env: &Env<forge::Limits>, event: forge::Event) {
    forge::step(&mut domain.forge, env, event, &mut Queue::uncapped());
}

const COMBINE_REVISION: forge::ChecksRevision = forge::ChecksRevision { number: 3, commit: [0xab; 32] };
#[test]
fn only_current_project_areas_show_the_home_file() {
    use jig_domain_people::{ApplicationScope, Role};
    const KIND: u32 = 14;
    const AREAS_REVISION: forge::ChecksRevision = forge::ChecksRevision { number: 4, commit: [0xcd; 32] };
    let (mut domain, env) = ready_reader(
        home_root(),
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
        (crate::ForgeRead::Setting { kind: 15, scope: PROJECT, number: 1 }, None),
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
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "the table assembles its expected words independently"
)]
fn a_file_held_kind_14_accepts_only_real_owner_edits_or_unchanged_entries() {
    use jig_domain_people::Role;
    use settings::{Area, AreaOwner, ProjectAreas};
    const AREAS_REVISION: forge::ChecksRevision = forge::ChecksRevision { number: 4, commit: [0xcd; 32] };
    let (mut domain, env) = ready_reader(
        home_root(),
        Some(Role::Owner),
        PROJECT,
        jig_domain_people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
    );
    setting_home_revision(
        &mut domain,
        &env,
        AREAS_REVISION,
        b".temper/areas.toml",
        b"[[areas]]\nname = 'tests'\nwords = 'The test suite'\n",
    );
    let entry =
        |name: &str, words: &str, owner| Area { name: name.as_bytes().into(), words: words.as_bytes().into(), owner };
    let stale = entry("stale", "Stale words", AreaOwner::Role(0));
    // A kept entry the file no longer holds still stands unchanged.
    restore_fixture_forge(
        &mut domain,
        &env,
        forge::Stored::Setting(settings::SettingRow {
            key: settings::SettingKey { kind: 14, scope: PROJECT, number: 1, slot: settings::SettingSlot::Change },
            edit: settings::Edit::Set(settings::SizedValue {
                value: settings::Value::ProjectAreas(ProjectAreas { areas: Box::new([stale.clone()]) }),
                size: 64,
            }),
        }),
    );
    let owned = entry("tests", "The test suite", AreaOwner::Party(1));
    let foreign = entry("ci", "CI", AreaOwner::Role(0));
    let wrong_words = entry("tests", "Wrong words", AreaOwner::Party(1));
    let stale_edit = entry("stale", "Stale words", AreaOwner::Party(1));
    // The entries saved, and the first one the file and the kept owners cannot account for.
    for (entries, refused) in [
        (vec![stale.clone(), owned.clone()], None),
        (vec![owned.clone()], None),
        (vec![stale.clone(), foreign.clone(), wrong_words.clone()], Some("ci")),
        (vec![wrong_words, foreign], Some("tests")),
        (vec![owned, stale_edit], Some("stale")),
    ] {
        domain.kinds = Box::new([KindValue {
            kind: 14,
            scope: PROJECT,
            number: 1,
            value: settings::SizedValue {
                value: settings::Value::ProjectAreas(ProjectAreas { areas: entries.clone().into_boxed_slice() }),
                size: 64,
            },
        }]);
        while domain.work.pop().is_some() {}
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let mut facts = facts(&domain);
        for project in &mut facts.projects {
            project.name = Some("Fixture".into());
        }
        let item =
            application::Item { kind: 14, scope: PROJECT, number: 1, edit: application::Edit::Set(Box::default()) };
        ask(
            &mut domain,
            &env,
            &mut decision,
            jig_domain_contract::settings::Ask::Judge {
                facts,
                owner: OWNER,
                revision: 2,
                proposal: None,
                items: Box::new([item]),
            },
        );
        let judged = answer(&mut domain);
        match (refused, judged.as_ref()) {
            (None, [connector::Judged::Accept { .. }]) => {}
            (Some(name), [connector::Judged::Refuse { why }]) => {
                assert_eq!(
                    String::from_utf8_lossy(why),
                    format!(
                        "area `{name}`: Fixture's areas are in org/repo's .temper/areas.toml at cdcdcdcdcdcd: change them by a landing; an entry here sets the owner of an area the file holds, with its words"
                    )
                );
            }
            (expected, judged) => panic!("{entries:?}: expected {expected:?}, judged {judged:?}"),
        }
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
    // A reset asks for no owner entry at all.
    while domain.work.pop().is_some() {}
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let item = application::Item { kind: 14, scope: PROJECT, number: 1, edit: application::Edit::Reset };
    judge(&mut domain, &env, &mut decision, None, Box::new([item]));
    let [connector::Judged::Accept { .. }] = answer(&mut domain).as_ref() else { panic!("a reset is accepted") };
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
}

#[test]
fn only_current_project_areas_reads_carry_stock() {
    use jig_domain_people::{ApplicationScope, Role};
    let (mut domain, env) = ready_reader(
        home_root(),
        Some(Role::Owner),
        jig_domain_people::DEPLOYMENT,
        jig_domain_people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
    );
    let revision = COMBINE_REVISION;
    setting_home_revision(&mut domain, &env, revision, b".temper/ways.toml", b"offer = ['missing']\n");
    let forge::InForce::Stock(cause) = domain.forge.temper_in_force(PROJECT) else { panic!("faulting method") };
    let words = cause.words.clone();
    let answer = read_forge(
        &mut domain,
        &env,
        READ_SIGN_IN,
        ApplicationScope::Deployment,
        crate::ForgeRead::Setting { kind: 14, scope: PROJECT, number: 1 },
    );
    let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Setting { stock: Some(stock), .. }, .. } = answer else {
        panic!("project areas read: {answer:?}")
    };
    assert_eq!((stock.commit, &stock.words), (Some(revision.commit), &words));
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
        let body = b"[landing]\nwait = 'landed'\nrepairs = { repair_goals = 2, repair_attempts = 2, repair_deadline_ms = 86400000 }\n";
        assert_eq!(temper_protocol_temper_dir::read_landing_file(body).unwrap().landing, landing);
        let home = forge::Repository {
            project: PROJECT,
            home: true,
            provider: CI_REPOSITORY,
            ..owned_repository(CI_REPOSITORY.forge)
        };
        store.keep(Record::Forge { row: Box::new(forge::Stored::Repository(home)) });
        store.keep(Record::Forge {
            row: Box::new(forge::Stored::DotTemperRevision(home_revision(
                COMBINE_REVISION,
                b".temper/landing.toml",
                body,
            ))),
        });
    }
    crate::step(&mut domain, &env, crate::Event::Restart { pending: false });
    store.run(&mut domain, &env, false);
    assert!(domain.ready());
    assert_eq!(domain.start_stop(), None, "incomplete repairs never stop a start");
    (domain, env)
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
