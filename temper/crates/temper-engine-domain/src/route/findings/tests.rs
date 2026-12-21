//! Task holders and charter standing at the synchronous root seam.

#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "test assertions format handles and inspect queued news"
)]
use super::*;
use crate::tests::{funded_task, plain_task_batch};
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
fn triage_finding(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    by: Filer,
    call: forge::TriageFinding,
) -> forge::TriageFindingAnswer {
    let roster = roster(domain, env, call.project);
    let mut tasks = List::uncapped();
    for &task in &named_for(domain, call.project, &call.act) {
        let core = test_access::core(&domain.engine);
        tasks
            .push(NamedTask {
                task,
                context: core.tasks.run_context(task),
                handed_down: core.handed_down(task),
                live_conversation_requester: None,
            })
            .unwrap();
    }
    let caller = match by {
        Filer::Task(task) => test_access::core(&domain.engine).tasks.task_context(task),
        Filer::Party(_) => None,
    };
    super::triage_finding(domain, env, decision, by, call, roster.as_ref(), tasks.as_slice(), caller.as_deref())
}

fn hand_finding(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    by: Filer,
    call: forge::HandFinding,
) -> forge::HandFindingAnswer {
    let roster = roster(domain, env, call.project);
    super::hand_finding(domain, env, decision, by, call, roster.as_ref())
}

fn stands(domain: &Domain, project: u32, owner: &AreaOwner) -> Option<Holder> {
    super::stands(domain, project, owner, None)
}

fn holder(domain: &Domain, project: u32, area: Option<&[u8]>) -> Holder {
    super::holder(domain, project, area, None)
}

fn subscribed(domain: &Domain, task: u64, number: u64) -> bool {
    test_access::core(&domain.engine)
        .tasks
        .task(task)
        .unwrap()
        .subscriptions
        .iter()
        .any(|subscription| subscription.number == number)
}

fn add(domain: &mut Domain, env: &Env<Limits>, number: u64, charter: u32, label: u32, source: &tasks::TaskRecord) {
    let source = source.clone();
    let mut out = Queue::uncapped();
    let mut new = funded_task(number, 1, tasks::Executor::Agent { charter }, source.authority);
    new.label = label;
    new.spec = source.spec;
    new.contract = source.contract;
    new.funder = source.funder;
    new.tracked = source.tracked;
    tasks::step(
        &mut test_access::core_mut(&mut domain.engine).tasks,
        &env.with(env.limits.tasks),
        plain_task_batch(
            ReplyTo::new(Token::new(1000_u64.checked_add(number).expect("fixture token"))),
            tasks::Party::Deployment { project: 1 },
            Box::new([new]),
        ),
        &mut out,
    );
    assert!(test_access::core(&domain.engine).tasks.task(number).is_some(), "{out:?}");
    if label == 3 {
        let current = domain.forge.standing_task(1, charter);
        if current.is_none() || current.unwrap() > number {
            domain.forge.charter_holder_notice(1, charter, label, Some(number));
        }
    }
}
fn setting_facts(domain: &Domain) -> Facts {
    let mut facts = Facts::rules_only(0, test_access::core(&domain.engine).authority.rules().clone());
    let mut tasks = List::uncapped();
    for entry in &test_access::core(&domain.engine).tasks.view_tasks() {
        let row = test_access::core(&domain.engine).tasks.task(entry.number).unwrap();
        tasks
            .push(jig_domain_contract::settings::Task {
                number: row.number,
                project: row.project,
                requester: row.requester,
                label: row.label,
                phase: row.phase.clone(),
                executor: row.executor(),
            })
            .unwrap();
    }
    facts.tasks = tasks.into_boxed();
    facts.projects = Box::new([jig_domain_contract::settings::Project {
        number: 1,
        name: None,
        open: true,
        template_overrides: Box::new([]),
        staged_template_overrides: None,
        charter_set: None,
        older_charter_sets: Box::new([]),
    }]);
    facts
}
fn setting(domain: &mut Domain, env: &Env<Limits>, kind: u32, value: forge::settings::Value) {
    let facts = setting_facts(domain);
    domain.forge.keep_settings(
        &super::super::environment_forge(env),
        1,
        None,
        &[forge::settings::Asked {
            kind,
            scope: 1,
            number: 1,
            edit: forge::settings::Edit::Set(forge::settings::SizedValue { value, size: 1 }),
        }],
        &mut Queue::uncapped(),
    );
    keep_areas(domain, &facts);
}
fn set_area(domain: &mut Domain, env: &Env<Limits>, owner: AreaOwner) {
    setting(
        domain,
        env,
        14,
        forge::settings::Value::ProjectAreas(forge::settings::ProjectAreas {
            areas: Box::new([forge::settings::Area {
                name: b"tests".as_slice().into(),
                words: b"test suite".as_slice().into(),
                owner,
            }]),
        }),
    );
}
fn set_triager(domain: &mut Domain, env: &Env<Limits>, owner: AreaOwner) {
    setting(domain, env, 15, forge::settings::Value::ProjectTriager(forge::settings::ProjectTriager { owner }));
}
fn task_event(domain: &mut Domain, env: &Env<Limits>, event: tasks::Event) {
    if let tasks::Event::Cancel { operation, .. } = &event {
        let _removed = domain.area_tasks.remove(&operation.task);
    }
    tasks::step(
        &mut test_access::core_mut(&mut domain.engine).tasks,
        &env.with(env.limits.tasks),
        event,
        &mut Queue::uncapped(),
    );
}
#[test]
#[expect(clippy::too_many_lines, reason = "one scenario checks ownership, unchanged facts and no news in every state")]
fn blame_checks_ownership_without_news_and_repair_checks_settings_first_in_any_state() {
    use super::super::people;
    use forge::findings::{BlameAct, BlameMove, BlameStrength, FindingBlame, FindingSignature, RepairAct};
    for state in [
        forge::FindingState::New,
        forge::FindingState::Routed,
        forge::FindingState::Backlog,
        forge::FindingState::Dropped,
        forge::FindingState::Claimed,
    ] {
        let (mut domain, env, task) = triager();
        crate::tests::restore_people(
            &mut domain,
            &env,
            [
                people::Stored::Person {
                    number: 1,
                    identity: people::Identity {
                        key: forge::user_key(1, 7),
                        login: Box::default(),
                        name: Box::default(),
                    },
                },
                people::Stored::Roles {
                    project: 1,
                    holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
                },
            ],
            None,
        );
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let filing = forge::VerdictFiling {
            project: 1,
            kind: forge::FindingKind::Red,
            severity: forge::Severity::High,
            title: b"Red".as_slice().into(),
            body: b"its evidence".as_slice().into(),
            follow: None,
            signature: FindingSignature {
                repository: skein_forge::api::Repository { forge: 1, repository: 2 },
                source: b"browser".as_slice().into(),
                ids: Box::new([b"test a::t x".as_slice().into()]),
                first: Box::default(),
                many: false,
            },
            blame: Some(FindingBlame { strength: BlameStrength::Unblamed, landings: Box::new([]), moved: None }),
        };
        assert_eq!(
            file_verdict(&mut domain, &env, &mut decision, task, filing, None),
            forge::FileFindingAnswer::Filed { number: 1 }
        );
        let mut expected = domain.forge.finding(1, 1).unwrap().clone();
        expected.state = state;
        expected.goal = Some(task);
        domain.forge.commit_finding(
            &env.limits.forge,
            forge::FindingWrite { row: expected.clone(), erase: None },
            &mut Queue::uncapped(),
        );
        // A claimed finding settles its holding as it is kept.
        expected = domain.forge.finding(1, 1).unwrap().clone();
        let blame = forge::Triage::Blame(BlameAct { landing: None, why: b"unrelated landing".as_slice().into() });
        let repair = forge::Triage::Repair(RepairAct {
            answered: None,
            way: None,
            more: Box::new([5]),
            words: b"fix".as_slice().into(),
        });
        assert_eq!(
            triage_finding(
                &mut domain,
                &env,
                &mut decision,
                Filer::Task(u64::MAX),
                forge::TriageFinding { project: 1, number: 1, act: blame.clone() }
            ),
            forge::TriageFindingAnswer::Refused(FindingRefusal::NotYours(Holder::Task(task)))
        );
        assert_eq!(domain.forge.finding(1, 1), Some(&expected));
        assert_eq!(
            triage_finding(
                &mut domain,
                &env,
                &mut decision,
                Filer::Task(u64::MAX),
                forge::TriageFinding { project: 1, number: 1, act: repair.clone() }
            ),
            forge::TriageFindingAnswer::Refused(FindingRefusal::Words(
                b"repairs are off in project 1".as_slice().into()
            ))
        );
        for by in [Filer::Task(task), Filer::Party(1)] {
            assert_eq!(test_access::core(&domain.engine).people.role(1, 1), Some(people::Role::Owner));
            let news = queued_news(&domain, task).len();
            assert_eq!(
                triage_finding(
                    &mut domain,
                    &env,
                    &mut decision,
                    by,
                    forge::TriageFinding { project: 1, number: 1, act: blame.clone() }
                ),
                forge::TriageFindingAnswer::Triaged
            );
            expected.blame = Some(FindingBlame {
                strength: BlameStrength::Moved,
                landings: Box::new([]),
                moved: Some(BlameMove { by, why: b"unrelated landing".as_slice().into() }),
            });
            assert_eq!(domain.forge.finding(1, 1), Some(&expected));
            assert_eq!(holder(&domain, 1, None), Holder::Task(task));
            assert_eq!(queued_news(&domain, task).len(), news, "moving blame routes nothing");
            let answer = triage_finding(
                &mut domain,
                &env,
                &mut decision,
                by,
                forge::TriageFinding { project: 1, number: 1, act: repair.clone() },
            );
            assert_eq!(
                answer,
                forge::TriageFindingAnswer::Refused(FindingRefusal::Words(
                    b"repairs are off in project 1".as_slice().into()
                ))
            );
            assert_eq!(domain.forge.finding(1, 1), Some(&expected));
        }
    }
}

#[test]
fn only_the_holder_or_a_project_owner_changes_proof_and_it_moves_nothing_else() {
    use super::super::people;
    let (mut domain, env, task) = triager();
    crate::tests::restore_people(
        &mut domain,
        &env,
        [
            people::Stored::Person {
                number: 1,
                identity: people::Identity { key: forge::user_key(1, 7), login: Box::default(), name: Box::default() },
            },
            people::Stored::Roles {
                project: 1,
                holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
            },
        ],
        None,
    );
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let filing = forge::FileFinding {
        project: 1,
        kind: forge::FindingKind::Qa,
        severity: forge::Severity::High,
        area: None,
        title: b"Broken test".as_slice().into(),
        body: b"Try a fresh start".as_slice().into(),
        proof: None,
        proof_why: None,
    };
    assert_eq!(
        file_finding(&mut domain, &env, &mut decision, Filer::Party(1), filing),
        forge::FileFindingAnswer::Filed { number: 1 }
    );
    let proof = |why: &str| forge::TriageFinding {
        project: 1,
        number: 1,
        act: forge::Triage::Proof(forge::ProofAct { proof: forge::FindingProof::Person, why: why.as_bytes().into() }),
    };
    let before = domain.forge.finding(1, 1).unwrap().clone();
    assert_eq!(
        triage_finding(&mut domain, &env, &mut decision, Filer::Task(u64::MAX), proof("not mine")),
        forge::TriageFindingAnswer::Refused(FindingRefusal::NotYours(Holder::Task(task)))
    );
    assert_eq!(domain.forge.finding(1, 1), Some(&before), "a refused change writes nothing");
    let news = queued_news(&domain, task).len();
    for (by, why) in [(Filer::Task(task), "the holder's eye"), (Filer::Party(1), "the owner's eye")] {
        assert_eq!(
            triage_finding(&mut domain, &env, &mut decision, by, proof(why)),
            forge::TriageFindingAnswer::Triaged
        );
        let kept = forge::ProofChoice { proof: forge::FindingProof::Person, why: Some(why.as_bytes().into()) };
        let expected = forge::Finding { proof: Some(kept), ..before.clone() };
        assert_eq!(domain.forge.finding(1, 1), Some(&expected), "{by:?}");
        assert_eq!(holder(&domain, 1, None), Holder::Task(task), "the finding stays with its holder");
        assert_eq!(queued_news(&domain, task).len(), news, "a change of proof routes nothing");
    }
}

fn name_own_charter(domain: &mut Domain, env: &Env<Limits>, name: &[u8], key: u8) {
    use jig_domain_core::settings as s;
    use jig_domain_people::{Outcome, Reply};
    let mut charter = test_access::core(&domain.engine).charter(1).unwrap().clone();
    charter.number = 33;
    charter.name = Some(name.into());
    let against = test_access::core(&domain.engine).settings.current().newest();
    assert_eq!(
        crate::tests::room_checks::settled(domain, env, {
            let change = Box::new(s::Change {
                against,
                items: Box::new([s::Item {
                    setting: s::Setting::Charter(33),
                    edit: s::Edit::Set(s::Value::Charter(Box::new(charter))),
                }]),
                running: s::Running::Stays,
            });
            crate::PartyInput::Act {
                act: Box::new(jig_domain_contract::ops::Act::one(
                    jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(1)),
                        sign_in: 1,
                        key: [key; 16],
                    },
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    jig_domain_contract::ops::Op::ChangeSettings {
                        against: change.against,
                        digest: [key; 32],
                        projects: jig_domain_core::settings::application::projects(&change.items),
                    },
                )),
                carrying: Some(jig_domain_core::Carrying::Settings(change)),
                models: Box::new([]),
                kinds: Box::default(),
            }
        }),
        Reply::Outcome(Outcome::SettingsChanged { revision: against.checked_add(1).unwrap() })
    );
    // This fixture has no declared settings kind to receive a revision notice.
    let facts = crate::tests::settings_facts(domain);
    domain.work_settings.revision(&facts);
}

#[test]
fn an_area_falls_back_when_its_own_charter_is_renamed() {
    let (source, source_env, source_task) = crate::tests::live_task(None, tasks::Executor::Agent { charter: 1 });
    let template = test_access::core(&source.engine).tasks.task(source_task).unwrap();
    let mut limits = source_env.limits;
    limits.tasks.charters = 33;
    limits.tasks.tasks = 2;
    limits.tasks.project_tasks = 2;
    let (mut domain, env) = crate::tests::room_checks::owner_root_with_limits(&limits);
    name_own_charter(&mut domain, &env, b"x", 1);
    task_event(
        &mut domain,
        &env,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(2)), project: 1, period: 1, budget: 100 },
    );
    add(&mut domain, &env, 33, 33, 3, template);
    let named = AreaOwner::CharterNamed(b"x".as_slice().into());
    set_area(&mut domain, &env, named.clone());
    set_triager(&mut domain, &env, named.clone());
    assert_eq!(stands(&domain, 1, &named), Some(Holder::Task(33)));
    assert_eq!(holder(&domain, 1, Some(b"tests")), Holder::Task(33));
    assert_eq!(holder(&domain, 1, None), Holder::Task(33));
    set_triager(&mut domain, &env, AreaOwner::Role(1));
    name_own_charter(&mut domain, &env, b"renamed", 2);
    assert_eq!(stands(&domain, 1, &AreaOwner::Charter(33)), Some(Holder::Task(33)));
    assert_eq!(stands(&domain, 1, &named), None);
    assert_eq!(holder(&domain, 1, Some(b"tests")), Holder::Role(1));
    set_triager(&mut domain, &env, named);
    assert_eq!(holder(&domain, 1, Some(b"tests")), Holder::Role(0));
}

#[test]
#[expect(clippy::too_many_lines, reason = "one scenario covers both the party and task ownership paths")]
fn task_hand_news_and_charter_standing_use_the_same_decision() {
    let (source, source_env, source_task) = crate::tests::live_task(None, tasks::Executor::Agent { charter: 1 });
    let template = test_access::core(&source.engine).tasks.task(source_task).unwrap().clone();
    let mut limits = source_env.limits;
    limits.tasks.message_bytes = 128;
    limits.tasks.inbox_bytes = 512;
    limits.tasks.tasks = 4;
    limits.tasks.project_tasks = 4;
    limits.people.inbox_tasks = 8;
    limits.tasks.charters = 14;
    let mut config = crate::tests::resume_fixture::config(91);
    let mut charter = config.core.defaults.charters.first().unwrap().clone();
    charter.number = 14;
    charter.name = Some(b"triager".as_slice().into());
    config.core.defaults.charters = Box::new([config.core.defaults.charters.first().unwrap().clone(), charter]);
    let (mut domain, env) = crate::tests::resume_fixture::root_with_config_and_limits(config, &limits);
    // This fixture starts the engine apart from its settings connector.
    let mut facts = Facts::rules_only(0, test_access::core(&domain.engine).authority.rules().clone());
    let offered = test_access::core(&domain.engine).charter(14).unwrap().clone();
    facts.current.charters = Box::new([jig_domain_contract::settings::CharterFacts {
        made: offered.clone(),
        offered: Some(Box::new(offered)),
        overlay: None,
    }]);
    domain.work_settings.revision(&facts);
    let task = 40;
    task_event(
        &mut domain,
        &env,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(2)), project: 1, period: 1, budget: 100 },
    );
    add(&mut domain, &env, task, 1, 0, &template);
    add(&mut domain, &env, 52, 14, 3, &template);
    add(&mut domain, &env, 47, 14, 3, &template);
    assert_eq!(stands(&domain, 1, &AreaOwner::Charter(14)), Some(Holder::Task(47)));
    let named = AreaOwner::CharterNamed(b"triager".as_slice().into());
    assert_eq!(stands(&domain, 1, &named), Some(Holder::Task(47)));
    set_area(&mut domain, &env, named);
    assert_eq!(holder(&domain, 1, Some(b"tests")), Holder::Task(47));
    set_triager(&mut domain, &env, AreaOwner::Task(task));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let call = forge::FileFinding {
        project: 1,
        kind: forge::FindingKind::Qa,
        severity: forge::Severity::High,
        area: None,
        title: b"Broken test".as_slice().into(),
        body: b"reproduction".as_slice().into(),
        proof: None,
        proof_why: None,
    };
    assert_eq!(
        file_finding(&mut domain, &env, &mut decision, Filer::Party(1), call),
        forge::FileFindingAnswer::Filed { number: 1 }
    );
    let hand = forge::HandFinding {
        project: 1,
        number: 1,
        area: b"tests".as_slice().into(),
        why: b"your suite".as_slice().into(),
    };
    let why = hand_finding(&mut domain, &env, &mut decision, Filer::Task(47), hand.clone());
    assert_eq!(why, forge::HandFindingAnswer::Refused(FindingRefusal::NotYours(Holder::Task(task))));
    assert_eq!(
        FindingRefusal::NotYours(Holder::Task(task)).words(1, 1, b"").as_ref(),
        format!("finding 1/1 is not yours: its owner is task {task}").as_bytes()
    );
    assert_eq!(
        hand_finding(&mut domain, &env, &mut decision, Filer::Task(task), hand),
        forge::HandFindingAnswer::Handed
    );
    let subscription = domain.forge.topic_subscriber(47, &forge::Topic::Findings { project: 1 }).unwrap();
    assert!(
        test_access::core(&domain.engine)
            .tasks
            .task(47)
            .unwrap()
            .subscriptions
            .iter()
            .any(|row| row.number == subscription.number)
    );
    let news = queued_news(&domain, 47);
    let news = news.first().unwrap();
    assert_eq!(news.words, format!("Finding 1/1 is yours: Broken test\nqa, high, area tests\nHanded on by task {task}: your suite\nreproduction").as_bytes());
    assert_eq!(domain.forge.finding(1, 1).unwrap().why.as_deref(), Some(b"your suite".as_slice()));
    let findings = document(
        &domain,
        1,
        1,
        forge::FindingsFilter::Triage { state: Some(forge::FindingState::New), mine: false },
        None,
    );
    let handed = findings.rows.first().unwrap();
    assert_eq!(handed.hander, Some(Filer::Task(task)));
    assert_eq!(handed.why.as_deref(), Some(b"your suite".as_slice()));
    let detail = read(&domain, 1, 1, None).unwrap();
    assert_eq!(detail.row.hander, Some(Filer::Task(task)));
    assert_eq!(detail.row, *handed);
    assert_eq!(
        triage_finding(
            &mut domain,
            &env,
            &mut decision,
            Filer::Task(52),
            forge::TriageFinding { project: 1, number: 1, act: forge::Triage::Backlog }
        ),
        forge::TriageFindingAnswer::Refused(FindingRefusal::NotYours(Holder::Task(47)))
    );
    assert_eq!(forge::findings::cut_words("ééééé".as_bytes(), 8).as_ref(), "é[cut]".as_bytes());
    set_area(&mut domain, &env, AreaOwner::Task(40));
    set_triager(&mut domain, &env, AreaOwner::Charter(14));
    assert_eq!(holder(&domain, 1, Some(b"tests")), Holder::Task(40));
    task_event(
        &mut domain,
        &env,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(998)),
            by: tasks::Party::Deployment { project: 1 },
            operation: tasks::Cancel { task: 40, reason: b"ended".as_slice().into(), grace: None, message: None },
        },
    );
    assert_eq!(stands(&domain, 1, &AreaOwner::Task(40)), None);
    assert_eq!(holder(&domain, 1, Some(b"tests")), Holder::Task(47));
}
#[test]
fn a_finding_follows_the_told_charter_holder_when_the_notice_moves_it() {
    let (mut domain, env, first) = crate::tests::live_task(None, tasks::Executor::Agent { charter: 1 });
    let second = crate::tests::make_task(
        &mut domain,
        &env,
        None,
        tasks::Executor::Agent { charter: 1 },
        tasks::Party::Deployment { project: 1 },
    );
    set_triager(&mut domain, &env, AreaOwner::Charter(1));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    for (number, task) in [(1, first), (2, second)] {
        let connector = domain.config.forge_connector;
        super::super::asks::ask(
            &mut domain,
            &env,
            &mut decision,
            connector,
            jig_domain_contract::Ask::Effects(effects::Ask::CharterHolder {
                project: 1,
                charter: 1,
                label: 3,
                task: Some(task),
            }),
        );
        let result = file_red(&mut domain, &env, &mut decision);
        assert_eq!(result, forge::FileFindingAnswer::Filed { number });
        assert_eq!(read(&domain, 1, number, None).unwrap().row.holder, Holder::Task(task));
        assert_eq!(queued_news(&domain, task).len(), 1, "news reaches the holder named by this notice");
    }
}

fn triager() -> (Domain, Env<Limits>, u64) {
    let (mut domain, mut env, task) = crate::tests::live_task(None, tasks::Executor::Agent { charter: 1 });
    env.limits.tasks.inbox_bytes = 512;
    set_triager(&mut domain, &env, AreaOwner::Task(task));
    (domain, env, task)
}
fn fill_subscriptions(domain: &mut Domain, env: &Env<Limits>, task: u64) {
    for index in 1..=u64::from(env.limits.tasks.subscriptions) {
        let number = index.checked_add(1000).expect("fixture subscription");
        task_event(
            domain,
            env,
            tasks::Event::SubscribeTopic {
                reply_to: ReplyTo::new(Token::new(number)),
                task,
                subscription: tasks::Subscription {
                    number,
                    kind: tasks::SubscriptionKind::Topic { connector: 0, topic: number },
                },
            },
        );
    }
    assert_eq!(
        test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions.len(),
        skein_lib::usize_of(env.limits.tasks.subscriptions)
    );
}
fn file_red(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) -> forge::FileFindingAnswer {
    let call = forge::FileFinding {
        project: 1,
        kind: forge::FindingKind::Red,
        severity: forge::Severity::High,
        area: None,
        title: b"Red".as_slice().into(),
        body: Box::default(),
        proof: None,
        proof_why: None,
    };
    file_finding(domain, env, decision, Filer::Party(1), call)
}
struct QueuedNews<'a> {
    kind: tasks::MessageKind,
    words: &'a [u8],
}

fn queued_news(domain: &Domain, task: u64) -> Box<[QueuedNews<'_>]> {
    domain
        .work
        .iter()
        .filter_map(|work| {
            if let Work::Connector(
                connector,
                Up::Topics(topics::Up::News { task: to, subscription, topic, class, each: true, words }),
            ) = work
            {
                assert_eq!(*connector, Connector(domain.config.forge_connector));
                assert_eq!(subscription, topic);
                return (*to == task).then_some(QueuedNews {
                    kind: tasks::MessageKind::News { subscription: *subscription, class: *class },
                    words,
                });
            }
            None
        })
        .collect()
}
#[test]
fn two_findings_filed_in_one_decision_wait_separately_for_their_holder() {
    let (mut domain, mut env, task) = triager();
    env.limits.tasks.inbox_messages = 8;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    let flake = forge::FileFinding {
        project: 1,
        kind: forge::FindingKind::Flake,
        severity: forge::Severity::Low,
        area: None,
        title: b"Flake".as_slice().into(),
        body: Box::default(),
        proof: None,
        proof_why: None,
    };
    assert_eq!(
        file_finding(&mut domain, &env, &mut decision, Filer::Party(1), flake),
        forge::FileFindingAnswer::Filed { number: 2 }
    );
    super::super::route_into(&mut domain, &env, &mut decision);

    let holder = test_access::core(&domain.engine).tasks.task(task).unwrap();
    let subscription = domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).unwrap().number;
    let [red, flake] = holder.connector_holdings() else { panic!("one holding per finding") };
    assert_eq!(
        (red.subject.as_ref(), red.line.as_ref()),
        (b"finding 1/1".as_slice(), b"red, high, no area: Red".as_slice())
    );
    assert_eq!(flake.subject.as_ref(), b"finding 1/2");
    assert!(red.entry.is_some() && flake.entry.is_some() && red.entry != flake.entry);
    let kind = tasks::MessageKind::News { subscription, class: tasks::NewsClass::Wakes };
    let mut news = holder.inbox.iter().filter(|word| word.kind == kind);
    assert_eq!(
        news.next().map(|word| word.words.as_ref()),
        Some(b"Finding 1/1 is yours: Red\nred, high, no area\n".as_slice())
    );
    assert_eq!(
        news.next().map(|word| word.words.as_ref()),
        Some(b"Finding 1/2 is yours: Flake\nflake, low, no area\n".as_slice())
    );
    assert!(news.next().is_none());
}
#[test]
fn a_holder_with_one_subscription_slot_left_takes_the_filing_and_news() {
    let (mut domain, mut env, task) = triager();
    env.limits.tasks.subscriptions = 1;
    fill_subscriptions(&mut domain, &env, task);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    assert_eq!(domain.forge.finding(1, 1).unwrap().state, forge::FindingState::New);
    let subscription = domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).unwrap();
    let subscriptions = &test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions;
    assert_eq!(subscriptions.len(), 2);
    assert!(subscriptions.iter().any(|row| row.number == subscription.number));
    let news = queued_news(&domain, task);
    assert_eq!(news.len(), 1);
    assert_eq!(news[0].words, b"Finding 1/1 is yours: Red\nred, high, no area\n");
    assert_eq!(
        news[0].kind,
        tasks::MessageKind::News { subscription: subscription.number, class: tasks::NewsClass::Wakes }
    );
}
#[test]
fn a_forge_subscription_refusal_keeps_the_filing_and_retries_at_the_next() {
    let (mut domain, mut env, task) = triager();
    let room = env.limits.forge.subscriptions;
    env.limits.forge.subscriptions = 0;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    assert_eq!(domain.forge.finding(1, 1).unwrap().state, forge::FindingState::New);
    assert!(domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).is_none());
    assert!(test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions.is_empty());
    assert_eq!(queued_news(&domain, task).len(), 0);
    env.limits.forge.subscriptions = room;
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 2 });
    let subscription = domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).unwrap();
    assert_eq!(test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions.len(), 1);
    assert!(subscribed(&domain, task, subscription.number));
    let news = queued_news(&domain, task);
    assert_eq!(news.len(), 1);
    assert!(news[0].words.starts_with(b"Finding 1/2 is yours: Red\n"));
}
#[test]
fn the_next_finding_restores_an_unsubscribed_holder_under_the_forge_number() {
    let (mut domain, env, task) = triager();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    let number = domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).unwrap().number;
    task_event(
        &mut domain,
        &env,
        tasks::Event::Unsubscribe { reply_to: ReplyTo::new(Token::new(88)), task, subscription: number },
    );
    assert!(test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions.is_empty());
    while domain.work.pop().is_some() {}
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 2 });
    assert_eq!(domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).unwrap().number, number);
    let subscriptions = &test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions;
    assert_eq!(subscriptions.len(), 1);
    assert_eq!(subscriptions[0].number, number);
    let news = queued_news(&domain, task);
    assert_eq!(news.len(), 1);
    assert_eq!(news[0].kind, tasks::MessageKind::News { subscription: number, class: tasks::NewsClass::Wakes });
    assert!(news[0].words.starts_with(b"Finding 1/2 is yours: Red\n"));
}
#[test]
fn a_cancelled_routed_red_returns_through_release_to_its_holder_with_back_news() {
    let (mut domain, mut env, source) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
    env.limits.tasks.inbox_bytes = 512;
    env.limits.tasks.message_bytes = 128;
    let template = test_access::core(&domain.engine).tasks.task(source).unwrap().clone();
    let goal = 40;
    add(&mut domain, &env, goal, 1, 2, &template);
    set_area(&mut domain, &env, AreaOwner::Task(source));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let mut write = domain
        .forge
        .prepare_verdict_filing(
            &env.limits.forge,
            env.wall,
            Filer::Task(source),
            &forge::VerdictFiling {
                project: 1,
                kind: forge::FindingKind::Red,
                severity: forge::Severity::High,
                title: b"Red".as_slice().into(),
                body: b"reproduce".as_slice().into(),
                signature: forge::FindingSignature {
                    repository: skein_forge::api::Repository { forge: 1, repository: 1 },
                    source: b"browser".as_slice().into(),
                    ids: Box::new([b"suite::fails".as_slice().into()]),
                    first: Box::new([]),
                    many: false,
                },
                blame: Some(forge::FindingBlame {
                    strength: forge::BlameStrength::Unblamed,
                    landings: Box::new([]),
                    moved: None,
                }),
                follow: None,
            },
        )
        .unwrap();
    let number = write.row.number;
    write.row.area = Some(b"tests".as_slice().into());
    domain.forge.commit_finding(&env.limits.forge, write, &mut Queue::uncapped());
    assert_eq!(
        triage_finding(
            &mut domain,
            &env,
            &mut decision,
            Filer::Task(source),
            forge::TriageFinding { project: 1, number, act: forge::Triage::Route(goal) }
        ),
        forge::TriageFindingAnswer::Triaged
    );
    while domain.work.pop().is_some() {}
    let connector = domain.config.forge_connector;
    super::super::asks::ask(
        &mut domain,
        &env,
        &mut decision,
        connector,
        jig_domain_contract::Ask::Effects(effects::Ask::Release {
            task: goal,
            root: goal,
            ending: tasks::Ending::Cancelled {
                by: tasks::Party::Deployment { project: 1 },
                at: env.wall,
                reason: b"stop".as_slice().into(),
                result: None,
            },
            entry: 80,
            saved: Box::new([]),
        }),
    );
    let finding = domain.forge.finding(1, number).unwrap();
    assert_eq!(finding.state, forge::FindingState::New);
    assert_eq!(finding.goal, None);
    assert_eq!(finding.hander, None);
    assert!(finding.repair.as_ref().unwrap().cancelled);
    assert_eq!(finding.repair.as_ref().unwrap().attempts, 0);
    let news = queued_news(&domain, source);
    assert_eq!(news.len(), 1);
    assert_eq!(
        news[0].words,
        b"Finding 1/1 is yours: Red\nred, high, area tests\nBack: task 40 was cancelled\nreproduce"
    );
}

#[test]
fn a_repair_deadline_sends_jigs_application_failure_and_a_closing_refusal_writes_nothing() {
    use jig_domain_contract::{Up, procedures};
    use jig_domain_core::{Record, Write};
    let (mut domain, env, task) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
    let context = test_access::core(&domain.engine).tasks.run_context(task).unwrap();
    let created = context.created_at;
    domain.forge.resource_claimed(
        jig_domain_contract::resources::Name { connector: 1, path: Box::new([Box::from(b"repair-branch".as_slice())]) },
        context,
    );
    let until = skein_lib::Wall::from_nanos(created.as_nanos().checked_add(7_200_000_000_000).unwrap());
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let mut out = Queue::uncapped();
    out.push(forge::Request::FailRepair { project: 1, task, until });
    forge_route::outputs(&mut domain, &env, &mut decision, &mut out);
    let Some(Work::Connector(connector, up @ Up::Procedures(_))) = domain.work.pop() else {
        panic!("connector failure")
    };
    let Up::Procedures(procedures::Up::Control { by, control: procedures::Control::Fail(operation), .. }) = &up else {
        panic!("Fail control")
    };
    let by = *by;
    assert_eq!(connector.0, domain.config.forge_connector);
    assert_eq!(by, tasks::Party::Deployment { project: 1 });
    assert_eq!(operation.task, task);
    assert_eq!(operation.reason.as_ref(), b"past its repair deadline of 2 hours");
    let reason = operation.reason.clone();
    let out = crate::engine::step(&mut domain.engine, &env, jig_domain_core::Event::Connector(connector, up));
    let mut written = 0_u32;
    for request in &out {
        if let jig_domain_core::Request::Write(Write::Save(Record::Tasks(_))) = request {
            written += 1;
        }
    }
    assert!(written > 0);
    let mut refused = Queue::uncapped();
    tasks::step(
        &mut test_access::core_mut(&mut domain.engine).tasks,
        &env.with(env.limits.tasks),
        tasks::Event::Fail { reply_to: ReplyTo::new(Token::new(902)), by, operation: tasks::Fail { task, reason } },
        &mut refused,
    );
    let mut saves = 0_u32;
    let mut refusals = 0_u32;
    for request in &refused {
        if let tasks::Request::Save { .. } = request {
            saves += 1;
        }
        if let tasks::Request::Refused { .. } = request {
            refusals += 1;
        }
    }
    assert_eq!(saves, 0);
    assert_eq!(refusals, 1);
}

#[test]
fn routing_to_a_goal_with_one_subscription_slot_left_writes_and_tells_it() {
    let (mut domain, mut env, source) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
    env.limits.tasks.subscriptions = 1;
    env.limits.tasks.inbox_bytes = 512;
    env.limits.tasks.inbox_messages = 4;
    let template = test_access::core(&domain.engine).tasks.task(source).unwrap().clone();
    let goal = 40;
    add(&mut domain, &env, goal, 1, 2, &template);
    set_triager(&mut domain, &env, AreaOwner::Task(source));
    fill_subscriptions(&mut domain, &env, goal);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    assert_eq!(
        triage_finding(
            &mut domain,
            &env,
            &mut decision,
            Filer::Task(source),
            forge::TriageFinding { project: 1, number: 1, act: forge::Triage::Route(goal) },
        ),
        forge::TriageFindingAnswer::Triaged
    );
    let row = domain.forge.finding(1, 1).unwrap();
    assert_eq!(row.state, forge::FindingState::Routed);
    assert_eq!(row.goal, Some(goal));
    let number = domain.forge.topic_subscriber(goal, &forge::Topic::Findings { project: 1 }).unwrap().number;
    assert_eq!(test_access::core(&domain.engine).tasks.task(goal).unwrap().subscriptions.len(), 2);
    assert!(subscribed(&domain, goal, number));
    let news = queued_news(&domain, goal);
    assert_eq!(news.len(), 1);
    assert!(news[0].words.starts_with(b"Finding 1/1 for you: Red\n"));
}

#[test]
fn routing_to_a_chat_is_refused_and_the_finding_stays_the_triagers() {
    let (mut domain, env, source) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
    let template = test_access::core(&domain.engine).tasks.task(source).unwrap().clone();
    let chat = 40;
    add(&mut domain, &env, chat, 1, 1, &template);
    set_triager(&mut domain, &env, AreaOwner::Task(source));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    let before = domain.forge.finding(1, 1).unwrap().clone();
    assert_eq!(
        triage_finding(
            &mut domain,
            &env,
            &mut decision,
            Filer::Task(source),
            forge::TriageFinding { project: 1, number: 1, act: forge::Triage::Route(chat) },
        ),
        forge::TriageFindingAnswer::Refused(FindingRefusal::NoGoal)
    );
    assert_eq!(domain.forge.finding(1, 1), Some(&before), "the refused finding stays as it was");
    assert!(queued_news(&domain, chat).is_empty(), "the chat is told nothing");
}

#[test]
fn a_triager_with_no_person_and_no_culprit_cannot_make_a_question() {
    let (mut domain, env, task) = triager();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let forge::FileFindingAnswer::Filed { number } = file_red(&mut domain, &env, &mut decision) else {
        panic!("new finding")
    };
    let before = domain.forge.finding(1, number).unwrap().clone();
    let work = domain.work.len();
    let answer = triage_finding(
        &mut domain,
        &env,
        &mut decision,
        Filer::Task(task),
        forge::TriageFinding {
            project: 1,
            number,
            act: forge::Triage::Escalate(forge::EscalateAct {
                more: Box::new([]),
                question: b"Repair it?".as_slice().into(),
                context: Box::new([]),
                choices: Box::new([b"Repair".as_slice().into(), b"Backlog".as_slice().into()]),
                noun: b"red".as_slice().into(),
                phrase: Box::new([]),
                repair: Some(0),
                because: forge::Because::Decision,
            }),
        },
    );
    assert_eq!(
        answer,
        forge::TriageFindingAnswer::Refused(FindingRefusal::Words(
            format!("task {task} has no person to ask").into_bytes().into()
        ))
    );
    assert_eq!(domain.forge.finding(1, number), Some(&before));
    assert_eq!(domain.work.len(), work);
}

#[test]
fn a_full_jig_holding_table_blocks_the_next_finding_and_both_move_at_the_holders_end() {
    let (mut domain, mut env, task) = triager();
    let fallback = crate::tests::make_task(
        &mut domain,
        &env,
        None,
        tasks::Executor::Agent { charter: 1 },
        tasks::Party::Deployment { project: 1 },
    );
    set_area(&mut domain, &env, AreaOwner::Task(task));
    set_triager(&mut domain, &env, AreaOwner::Task(fallback));
    env.limits.tasks.inbox_messages = 1;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    for number in [1, 2] {
        let call = forge::FileFinding {
            project: 1,
            kind: forge::FindingKind::Red,
            severity: forge::Severity::High,
            area: Some(b"tests".as_slice().into()),
            title: b"Red".as_slice().into(),
            body: Box::default(),
            proof: None,
            proof_why: None,
        };
        assert_eq!(
            file_finding(&mut domain, &env, &mut decision, Filer::Party(1), call),
            forge::FileFindingAnswer::Filed { number }
        );
    }
    super::super::route_into(&mut domain, &env, &mut decision);
    let first = domain.forge.finding(1, 1).unwrap().holding.as_ref().unwrap();
    let second = domain.forge.finding(1, 2).unwrap().holding.as_ref().unwrap();
    assert_eq!((first.holder, &first.state), (Some(task), &forge::HoldingState::Delivered));
    assert_eq!(second, &forge::FindingHolding { state: forge::HoldingState::Blocked, ..first.clone() });
    let holder = test_access::core(&domain.engine).tasks.task(task).unwrap();
    let [held] = holder.connector_holdings() else { panic!("one admitted holding") };
    assert_eq!(held.subject.as_ref(), b"finding 1/1");
    assert!(held.entry.is_some());

    env.limits.tasks.inbox_messages = 2;
    let output = crate::tests::drive_task(
        &mut domain,
        &env,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(700)),
            by: tasks::Party::Deployment { project: 1 },
            operation: tasks::Cancel { task, reason: b"holder ends".as_slice().into(), grace: None, message: None },
        },
    );
    super::super::route_engine_requests(&mut domain, &env, &mut decision, output);
    super::super::route_into(&mut domain, &env, &mut decision);
    assert!(test_access::core(&domain.engine).tasks.task(task).is_none());
    assert_eq!(test_access::core(&domain.engine).tasks.task(fallback).unwrap().connector_holdings().len(), 2);
    for number in [1, 2] {
        let kept = domain.forge.finding(1, number).unwrap().holding.as_ref().unwrap();
        assert_eq!((kept.holder, kept.generation, &kept.state), (Some(fallback), 2, &forge::HoldingState::Delivered));
    }
}

#[test]
fn stale_holding_notices_do_not_change_a_handoff_or_reopen_a_settle() {
    let (mut domain, env, task) = triager();
    set_area(&mut domain, &env, AreaOwner::Task(task));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    super::super::route_into(&mut domain, &env, &mut decision);
    let first = test_access::core(&domain.engine).tasks.task(task).unwrap().connector_holdings()[0].entry;
    let hand = forge::HandFinding {
        project: 1,
        number: 1,
        area: b"tests".as_slice().into(),
        why: b"check this".as_slice().into(),
    };
    assert_eq!(
        hand_finding(&mut domain, &env, &mut decision, Filer::Task(task), hand),
        forge::HandFindingAnswer::Handed
    );
    let topic_ups: Box<[_]> = domain
        .work
        .iter()
        .filter_map(|work| if let Work::Connector(_, Up::Topics(up)) = work { Some(up) } else { None })
        .collect();
    let [
        topics::Up::Settle { task: old, generation: 1, subject: a },
        topics::Up::Hold { task: new, generation: 2, subject: b, line, wakes: true },
        topics::Up::News { .. },
    ] = topic_ups.as_ref()
    else {
        panic!("retire before starting the new generation and sending news: {topic_ups:?}")
    };
    assert_eq!((*old, *new), (task, task));
    assert_eq!(a.as_ref(), b"finding 1/1");
    assert_eq!(a, b);
    assert_eq!(line.as_ref(), b"red, high, area tests: Red");
    super::super::route_into(&mut domain, &env, &mut decision);
    let holder = test_access::core(&domain.engine).tasks.task(task).unwrap();
    let [held] = holder.connector_holdings() else { panic!("only the new generation") };
    assert_ne!(held.entry, first);
    assert_eq!(held.generation, 2);
    let received = topics::HoldingNews::Heard { attempt: 1, at: env.wall };
    let connector = domain.config.forge_connector;
    for (holder, generation, news) in
        [(task, 1, received.clone()), (task, 1, topics::HoldingNews::Ended), (task + 1, 2, received.clone())]
    {
        super::super::asks::ask(
            &mut domain,
            &env,
            &mut decision,
            connector,
            jig_domain_contract::Ask::Topics(topics::Ask::Holding {
                holder,
                subject: b"finding 1/1".as_slice().into(),
                generation,
                news,
            }),
        );
        assert_eq!(domain.forge.finding(1, 1).unwrap().holding.as_ref().unwrap().state, forge::HoldingState::Delivered);
    }
    assert_eq!(
        triage_finding(
            &mut domain,
            &env,
            &mut decision,
            Filer::Task(task),
            forge::TriageFinding { project: 1, number: 1, act: forge::Triage::Backlog }
        ),
        forge::TriageFindingAnswer::Triaged
    );
    super::super::route_into(&mut domain, &env, &mut decision);
    super::super::asks::ask(
        &mut domain,
        &env,
        &mut decision,
        connector,
        jig_domain_contract::Ask::Topics(topics::Ask::Holding {
            holder: task,
            subject: b"finding 1/1".as_slice().into(),
            generation: 2,
            news: received,
        }),
    );
    let kept = domain.forge.finding(1, 1).unwrap().holding.as_ref().unwrap();
    assert_eq!((kept.holder, kept.generation, &kept.state, kept.due), (None, 2, &forge::HoldingState::Settled, None));
    assert_eq!(test_access::core(&domain.engine).tasks.task(task).unwrap().connector_holdings(), []);
}

#[test]
fn a_blocked_hold_is_retried_in_place_even_after_another_refusal() {
    const PACE: u64 = 30 * 60 * 1_000_000_000;
    let (mut domain, mut env, task) = triager();
    env.limits.tasks.inbox_messages = 1;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    for number in [1, 2] {
        assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number });
    }
    super::super::route_into(&mut domain, &env, &mut decision);
    let holding = |domain: &Domain| domain.forge.finding(1, 2).unwrap().holding.clone().unwrap();
    let blocked = holding(&domain);
    assert_eq!((blocked.holder, blocked.generation, &blocked.state), (Some(task), 1, &forge::HoldingState::Blocked));

    env.wall = blocked.due.unwrap();
    backstop::pass(&mut domain, &env, &mut decision, &[forge::HoldingOwner::Finding { project: 1, number: 2 }]);
    let offers: Box<[_]> = domain
        .work
        .iter()
        .filter_map(|work| {
            if let Work::Connector(_, Up::Topics(topics::Up::Hold { task, subject, generation, .. })) = work {
                Some((*task, subject.as_ref(), *generation))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(offers.as_ref(), [(task, b"finding 1/2".as_slice(), 1)]);
    super::super::route_into(&mut domain, &env, &mut decision);
    let again = holding(&domain);
    assert_eq!(again.due, Some(skein_lib::Wall::from_nanos(env.wall.as_nanos() + PACE)));
    assert_eq!((&again.state, again.generation, again.since), (&forge::HoldingState::Blocked, 1, blocked.since));

    env.limits.tasks.inbox_messages = 2;
    env.wall = again.due.unwrap();
    backstop::pass(&mut domain, &env, &mut decision, &[forge::HoldingOwner::Finding { project: 1, number: 2 }]);
    super::super::route_into(&mut domain, &env, &mut decision);
    let delivered = holding(&domain);
    assert_eq!(delivered.due, Some(skein_lib::Wall::from_nanos(env.wall.as_nanos() + PACE)));
    assert_eq!(
        (&delivered.state, delivered.generation, delivered.since),
        (&forge::HoldingState::Delivered, 1, blocked.since)
    );
    let live = test_access::core(&domain.engine).tasks.task(task).unwrap();
    assert!(
        live.connector_holdings()
            .iter()
            .any(|kept| kept.subject.as_ref() == b"finding 1/2" && kept.generation == 1 && kept.entry.is_some())
    );
}

const BACKSTOP_PACE: u64 = 30 * 60 * 1_000_000_000;

/// The backstop's merged signals queued for the task, in order: the words of each.
fn signals(domain: &Domain, task: u64) -> Box<[Box<[u8]>]> {
    domain
        .work
        .iter()
        .filter_map(|work| {
            if let Work::Connector(_, Up::Topics(topics::Up::News { task: to, each: false, words, .. })) = work {
                return (*to == task).then(|| words.clone());
            }
            None
        })
        .collect()
}

fn holding_of(domain: &Domain, number: u32) -> forge::FindingHolding {
    domain.forge.finding(1, number).unwrap().holding.clone().unwrap()
}

fn later(env: &mut Env<Limits>, by: u64) {
    env.wall = skein_lib::Wall::from_nanos(env.wall.as_nanos().saturating_add(by));
}

#[test]
fn each_finding_keeps_its_own_due_and_a_pass_moves_only_the_findings_it_is_given() {
    let (mut domain, mut env, task) = triager();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    later(&mut env, 600 * 1_000_000_000);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 2 });
    super::super::route_into(&mut domain, &env, &mut decision);
    let (first, second) = (holding_of(&domain, 1).due.unwrap(), holding_of(&domain, 2).due.unwrap());
    assert_eq!(second.as_nanos() - first.as_nanos(), 600 * 1_000_000_000, "each is due its pace after its own start");

    env.wall = first;
    backstop::pass(&mut domain, &env, &mut decision, &[forge::HoldingOwner::Finding { project: 1, number: 1 }]);
    assert_eq!(*signals(&domain, task), [b"You hold 1 finding not heard yet: finding 1/1.".as_slice().into()]);
    super::super::route_into(&mut domain, &env, &mut decision);
    assert_eq!(holding_of(&domain, 1).due, Some(skein_lib::Wall::from_nanos(first.as_nanos() + BACKSTOP_PACE)));
    assert_eq!(holding_of(&domain, 2).due, Some(second), "the other is left as it was");

    env.wall = second;
    backstop::pass(&mut domain, &env, &mut decision, &[forge::HoldingOwner::Finding { project: 1, number: 2 }]);
    assert_eq!(*signals(&domain, task), [b"You hold 1 finding not heard yet: finding 1/2.".as_slice().into()]);
    super::super::route_into(&mut domain, &env, &mut decision);
    assert_eq!(holding_of(&domain, 2).due, Some(skein_lib::Wall::from_nanos(second.as_nanos() + BACKSTOP_PACE)));
}

#[test]
fn a_holding_unheard_for_six_hours_is_raised_and_its_due_ends_instead_of_a_signal() {
    let (mut domain, mut env, task) = triager();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    super::super::route_into(&mut domain, &env, &mut decision);
    let started = holding_of(&domain, 1);
    let page = [forge::HoldingOwner::Finding { project: 1, number: 1 }];
    let end = skein_lib::Wall::from_nanos(started.since.as_nanos() + forge::findings::HOLDING_RAISE_AFTER);

    env.wall = skein_lib::Wall::from_nanos(end.as_nanos() - 1);
    backstop::pass(&mut domain, &env, &mut decision, &page);
    assert_eq!(signals(&domain, task).len(), 1, "a pass just before the six hours still signals");
    assert!(!holding_of(&domain, 1).raised);
    super::super::route_into(&mut domain, &env, &mut decision);

    env.wall = holding_of(&domain, 1).due.unwrap();
    backstop::pass(&mut domain, &env, &mut decision, &page);
    let raised = holding_of(&domain, 1);
    assert_eq!((raised.raised, raised.due, &raised.state), (true, None, &forge::HoldingState::Delivered));
    assert!(signals(&domain, task).is_empty(), "the raise signals nothing");

    super::super::route_into(&mut domain, &env, &mut decision);
    later(&mut env, BACKSTOP_PACE);
    backstop::pass(&mut domain, &env, &mut decision, &page);
    assert_eq!(holding_of(&domain, 1), raised, "a raised holding has no due to pass again");
    assert!(signals(&domain, task).is_empty(), "nothing is signalled after the raise");
}

/// A holder whose subscription table is already full of other topics.
fn holder_without_subscription_room() -> (Domain, Env<Limits>, u64) {
    let (mut domain, mut env, task) = triager();
    env.limits.tasks.subscriptions = 1;
    fill_subscriptions(&mut domain, &env, task);
    // The one slot beyond the bound is for the findings topic: fill it too.
    task_event(
        &mut domain,
        &env,
        tasks::Event::SubscribeTopic {
            reply_to: ReplyTo::new(Token::new(2000)),
            task,
            subscription: tasks::Subscription {
                number: 2000,
                kind: tasks::SubscriptionKind::Timer { at: skein_lib::Wall::from_nanos(u64::MAX), period: None },
            },
        },
    );
    assert_eq!(test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions.len(), 2);
    (domain, env, task)
}

#[test]
fn a_holder_with_no_subscription_room_keeps_a_filing_unheard_and_holds_it_for_its_next_run() {
    let (mut domain, env, task) = holder_without_subscription_room();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    super::super::route_into(&mut domain, &env, &mut decision);
    assert_eq!(domain.forge.finding(1, 1).unwrap().state, forge::FindingState::New);
    assert_eq!(holder(&domain, 1, None), Holder::Task(task));
    assert!(domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).is_none());
    assert_eq!(test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions.len(), 2);
    assert_eq!(queued_news(&domain, task).len(), 0);
    let kept = domain.forge.finding(1, 1).unwrap().holding.as_ref().unwrap();
    assert_eq!((kept.holder, kept.generation, &kept.state), (Some(task), 1, &forge::HoldingState::Delivered));
    let held = test_access::core(&domain.engine).tasks.task(task).unwrap().connector_holdings();
    assert!(
        held.iter().any(|row| row.subject.as_ref() == b"finding 1/1" && row.entry.is_some()),
        "offered to the next run"
    );
}

#[test]
fn a_backstop_signal_takes_no_subscription_room_the_holder_lacks() {
    let (mut domain, mut env, task) = holder_without_subscription_room();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    super::super::route_into(&mut domain, &env, &mut decision);
    let first = holding_of(&domain, 1).due.unwrap();
    env.wall = first;
    backstop::pass(&mut domain, &env, &mut decision, &[forge::HoldingOwner::Finding { project: 1, number: 1 }]);
    super::super::route_into(&mut domain, &env, &mut decision);
    let kept = holding_of(&domain, 1);
    assert_eq!(kept.due, Some(skein_lib::Wall::from_nanos(first.as_nanos() + BACKSTOP_PACE)));
    assert_eq!(kept.state, forge::HoldingState::Delivered);
    assert!(signals(&domain, task).is_empty(), "no signal without a subscription to carry it");
    assert!(domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).is_none());
    assert_eq!(test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions.len(), 2);
}

#[test]
fn a_party_hand_to_a_holder_with_one_subscription_slot_left_takes_the_hand_and_its_news() {
    use super::super::people;
    let (mut domain, mut env, task) = triager();
    env.limits.tasks.message_bytes = 128;
    env.limits.tasks.subscriptions = 1;
    fill_subscriptions(&mut domain, &env, task);
    crate::tests::restore_people(
        &mut domain,
        &env,
        [
            people::Stored::Person {
                number: 1,
                identity: people::Identity { key: forge::user_key(1, 7), login: Box::default(), name: Box::default() },
            },
            people::Stored::Roles {
                project: 1,
                holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
            },
        ],
        None,
    );
    set_area(&mut domain, &env, AreaOwner::Task(task));
    set_triager(&mut domain, &env, AreaOwner::Party(1));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    assert_eq!(queued_news(&domain, task).len(), 0, "the triager is a person");
    let hand = forge::HandFinding {
        project: 1,
        number: 1,
        area: b"tests".as_slice().into(),
        why: b"your suite".as_slice().into(),
    };
    assert_eq!(hand_finding(&mut domain, &env, &mut decision, Filer::Party(1), hand), forge::HandFindingAnswer::Handed);
    assert_eq!(domain.forge.finding(1, 1).unwrap().state, forge::FindingState::New);
    assert_eq!(holder(&domain, 1, Some(b"tests")), Holder::Task(task));
    let subscription = domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).unwrap();
    let subscriptions = &test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions;
    assert_eq!(subscriptions.len(), 2);
    assert!(subscriptions.iter().any(|row| row.number == subscription.number));
    let news = queued_news(&domain, task);
    let [heard] = news.as_ref() else { panic!("one piece of news") };
    assert_eq!(
        heard.words,
        b"Finding 1/1 is yours: Red\nred, high, area tests\nHanded on by party 1: your suite\n".as_slice()
    );
    assert_eq!(
        heard.kind,
        tasks::MessageKind::News { subscription: subscription.number, class: tasks::NewsClass::Wakes }
    );
}

#[test]
fn a_backstop_signals_only_the_findings_the_run_was_not_offered_and_has_not_heard() {
    let heard = forge::HoldingState::Heard { attempt: 3, at: skein_lib::Wall::from_nanos(7) };
    let delivered = forge::HoldingState::Delivered;
    let red = b"finding 1/1".as_slice();
    let flake = b"finding 1/2".as_slice();
    // (the red's state, the flake's state, what the backstop signals)
    for (first, second, signalled) in [
        (&heard, &heard, &[][..]),
        (&heard, &delivered, &[b"You hold 1 finding not heard yet: finding 1/2.".as_slice()][..]),
        (&delivered, &heard, &[b"You hold 1 finding not heard yet: finding 1/1.".as_slice()][..]),
        (&delivered, &delivered, &[b"You hold 2 findings not heard yet: finding 1/1, finding 1/2.".as_slice()][..]),
    ] {
        let (mut domain, mut env, task) = triager();
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
        let call = forge::FileFinding {
            project: 1,
            kind: forge::FindingKind::Flake,
            severity: forge::Severity::Low,
            area: None,
            title: b"Flake".as_slice().into(),
            body: Box::default(),
            proof: None,
            proof_why: None,
        };
        assert_eq!(
            file_finding(&mut domain, &env, &mut decision, Filer::Party(1), call),
            forge::FileFindingAnswer::Filed { number: 2 }
        );
        super::super::route_into(&mut domain, &env, &mut decision);
        for (number, state) in [(1, first), (2, second)] {
            let mut holding = holding_of(&domain, number);
            if *state != forge::HoldingState::Delivered {
                holding.state = state.clone();
                holding.due = None;
            }
            domain.forge.keep_finding_holding(&env.limits.forge, 1, number, holding, &mut Queue::uncapped());
        }
        env.wall = skein_lib::Wall::from_nanos(env.wall.as_nanos() + BACKSTOP_PACE);
        let page = [
            forge::HoldingOwner::Finding { project: 1, number: 1 },
            forge::HoldingOwner::Finding { project: 1, number: 2 },
        ];
        backstop::pass(&mut domain, &env, &mut decision, &page);
        let signalled: Box<[Box<[u8]>]> = signalled.iter().map(|words| Box::from(*words)).collect();
        assert_eq!(signals(&domain, task), signalled, "{first:?} red, {second:?} flake");
        for (number, subject, state) in [(1, red, first), (2, flake, second)] {
            let kept = holding_of(&domain, number);
            assert_eq!(&kept.state, state, "{}", core::str::from_utf8(subject).unwrap());
            assert_eq!(kept.due.is_some(), *state == forge::HoldingState::Delivered);
        }
    }
}

fn area_item(owner: AreaOwner) -> forge::settings::Asked {
    let value = forge::settings::Value::ProjectAreas(forge::settings::ProjectAreas {
        areas: Box::new([forge::settings::Area {
            name: b"tests".as_slice().into(),
            words: b"test suite".as_slice().into(),
            owner,
        }]),
    });
    forge::settings::Asked {
        kind: 14,
        scope: 1,
        number: 1,
        edit: forge::settings::Edit::Set(forge::settings::SizedValue { value, size: 1 }),
    }
}

fn triager_item(owner: AreaOwner) -> forge::settings::Asked {
    let value = forge::settings::Value::ProjectTriager(forge::settings::ProjectTriager { owner });
    forge::settings::Asked {
        kind: 15,
        scope: 1,
        number: 1,
        edit: forge::settings::Edit::Set(forge::settings::SizedValue { value, size: 1 }),
    }
}

fn file_in(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, number: u32, area: Option<&[u8]>) {
    let call = forge::FileFinding {
        project: 1,
        kind: forge::FindingKind::Red,
        severity: forge::Severity::High,
        area: area.map(Into::into),
        title: b"Red".as_slice().into(),
        body: Box::default(),
        proof: None,
        proof_why: None,
    };
    assert_eq!(file_finding(domain, env, decision, Filer::Party(1), call), forge::FileFindingAnswer::Filed { number });
}

fn end_in(domain: &mut Domain, env: &Env<Limits>, number: u32, state: forge::FindingState) {
    let mut row = domain.forge.finding(1, number).unwrap().clone();
    row.state = state;
    domain.forge.commit_finding(&env.limits.forge, forge::FindingWrite { row, erase: None }, &mut Queue::uncapped());
}

#[test]
fn a_save_reads_the_open_findings_with_their_holders_before_and_after_so_only_changed_holders_move() {
    let (mut domain, env, task) = triager();
    set_area(&mut domain, &env, AreaOwner::Role(0));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let areas = [Some(b"tests".as_slice()), Some(b"tests".as_slice()), Some(b"tests".as_slice()), None];
    for (number, area) in (1..).zip(areas) {
        file_in(&mut domain, &env, &mut decision, number, area);
    }
    end_in(&mut domain, &env, 2, forge::FindingState::Backlog);
    end_in(&mut domain, &env, 3, forge::FindingState::Dropped);
    let asked = [area_item(AreaOwner::Task(task)), triager_item(AreaOwner::Task(task))];
    let before = settings_holders(&domain, &setting_facts(&domain), &asked);
    assert_eq!(
        before.as_slice(),
        [(1, 1, Holder::Role(0)), (1, 2, Holder::Role(0)), (1, 4, Holder::Task(task))],
        "a dropped finding is not read"
    );
    set_area(&mut domain, &env, AreaOwner::Task(task));
    let facts = setting_facts(&domain);
    let mut moved = List::uncapped();
    for &(project, number, old) in &before {
        let area = domain.forge.finding(project, number).unwrap().area.as_deref();
        if reporting::settings_holder(area_view(&domain), &facts, project, area) != old {
            moved.push(number).unwrap();
        }
    }
    assert_eq!(moved.as_slice(), [1, 2], "the finding in no area stays with the triager task");
}

#[test]
fn an_owner_change_groups_the_findings_each_new_task_holder_takes_and_leaves_people_and_roles_unwritten() {
    let (mut domain, env, task) = triager();
    let other = task + 1;
    // (the finding, the holder it moves to)
    let moves = [
        (1, Holder::Task(task)),
        (2, Holder::Party(1)),
        (3, Holder::Role(0)),
        (4, Holder::Task(other)),
        (5, Holder::Task(task)),
    ]
    .map(|(number, holder)| (1, number, holder));
    let groups = reporting::owners_moved(&mut domain.forge, &env.limits.forge, &moves, &mut Queue::uncapped());
    let mut told = groups.iter();
    for (project, holder, numbers) in [(1, task, [1, 5].as_slice()), (1, other, [4].as_slice())] {
        let (&(told_project, told_holder), told_numbers) = told.next().expect("one group a new task holder");
        assert_eq!((told_project, told_holder, told_numbers.as_slice()), (project, holder, numbers));
    }
    assert!(told.next().is_none(), "a person or a role is told by no news");
}

#[test]
fn each_save_tells_a_holder_on_its_one_findings_subscription_in_a_news_of_its_own() {
    let (mut domain, env, task) = triager();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    tell_owner(&mut domain, &env, &mut decision, 1, task, ownership_words(1, &[1, 2], 128));
    let subscription = domain.forge.topic_subscriber(task, &forge::Topic::Findings { project: 1 }).unwrap().number;
    tell_owner(&mut domain, &env, &mut decision, 1, task, ownership_words(1, &[3], 128));
    let news = queued_news(&domain, task);
    let kind = tasks::MessageKind::News { subscription, class: tasks::NewsClass::Wakes };
    let [first, second] = news.as_ref() else { panic!("one news for each save") };
    assert_eq!((&first.kind, first.words), (&kind, b"Findings on project 1 are yours now: 1, 2".as_slice()));
    assert_eq!((&second.kind, second.words), (&kind, b"Findings on project 1 are yours now: 3".as_slice()));
    assert_eq!(test_access::core(&domain.engine).tasks.task(task).unwrap().subscriptions.len(), 1);
}

#[test]
fn a_rejection_starts_the_owners_holding_with_the_reason_in_the_same_decision() {
    use forge::findings::{ClaimIntegration, FindingAsk, FindingClaim, HOLDING_RAISE_AFTER};
    const ASKED: u64 = 8;
    const CLAIM: u32 = 3;
    const WHY: &[u8] = b"The reset still fails";
    let (mut domain, env, task) = triager();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(file_red(&mut domain, &env, &mut decision), forge::FileFindingAnswer::Filed { number: 1 });
    let mut row = domain.forge.finding(1, 1).unwrap().clone();
    row.kind = forge::FindingKind::Feedback;
    row.state = forge::FindingState::Claimed;
    row.claims = CLAIM;
    row.holding = None;
    row.claim = Some(FindingClaim {
        number: CLAIM,
        change: 404,
        pull: None,
        repository: skein_forge::api::Repository { forge: 1, repository: 2 },
        branch: b"main".as_slice().into(),
        commits: Box::new([[0x12; 32]]),
        test: None,
        integrated: Some(ClaimIntegration { commit: [0x12; 32], at: env.wall }),
        sources: Box::new([]),
        missed: Box::new([]),
    });
    row.ask = Some(FindingAsk {
        claim: CLAIM,
        asked: Some(ASKED),
        since: env.wall,
        due: Some(skein_lib::Wall::from_nanos(env.wall.as_nanos() + HOLDING_RAISE_AFTER)),
        raised: false,
        why: None,
    });
    domain.forge.commit_finding(&env.limits.forge, forge::FindingWrite { row, erase: None }, &mut Queue::uncapped());
    let call = forge::AnswerFinding { project: 1, number: 1, claim: Some(CLAIM), accept: false, why: Some(WHY.into()) };
    assert_eq!(
        person::answer(&mut domain, &env, &mut decision, ASKED, call, None),
        forge::AnswerFindingAnswer::Answered
    );
    super::super::route_into(&mut domain, &env, &mut decision);
    let kept = domain.forge.finding(1, 1).unwrap();
    assert_eq!(
        (kept.state, &kept.claim, &kept.ask, kept.claims, kept.why.as_deref()),
        (forge::FindingState::New, &None, &None, CLAIM, Some(WHY))
    );
    let holding = kept.holding.as_ref().expect("the owner's new holding");
    assert_eq!(
        (holding.holder, holding.since, &holding.state),
        (Some(task), env.wall, &forge::HoldingState::Delivered)
    );
    let held = test_access::core(&domain.engine).tasks.task(task).unwrap().connector_holdings();
    assert!(held.iter().any(|row| row.subject.as_ref() == b"finding 1/1" && row.entry.is_some()));
}

#[test]
fn a_holding_that_returns_to_the_same_task_starts_at_the_next_generation() {
    const PROJECT: u32 = 1;
    const NUMBER: u32 = 1;
    let (mut domain, env, task) = triager();
    set_area(&mut domain, &env, AreaOwner::Task(task));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    file_in(&mut domain, &env, &mut decision, NUMBER, Some(b"tests"));
    super::super::route_into(&mut domain, &env, &mut decision);

    let subject = forge::findings::holding_subject(PROJECT, NUMBER);
    let task_generation = |domain: &Domain| {
        test_access::core(&domain.engine)
            .tasks
            .task(task)
            .unwrap()
            .connector_holdings()
            .iter()
            .find(|held| held.subject == subject)
            .map(|held| held.generation)
    };
    assert_eq!(task_generation(&domain), Some(1));
    for (recipient, generation, state) in
        [(None, 1, forge::HoldingState::Settled), (Some(task), 2, forge::HoldingState::Delivered)]
    {
        let mut out = Queue::uncapped();
        holdings::reassign(&mut domain, &env, (PROJECT, NUMBER), recipient, &mut out);
        forge_route::outputs(&mut domain, &env, &mut decision, &mut out);
        super::super::route_into(&mut domain, &env, &mut decision);

        let holding = domain.forge.finding(PROJECT, NUMBER).unwrap().holding.as_ref().unwrap();
        assert_eq!((holding.holder, holding.generation, &holding.state), (recipient, generation, &state));
        assert_eq!(task_generation(&domain), recipient.map(|_| generation));
    }
}
