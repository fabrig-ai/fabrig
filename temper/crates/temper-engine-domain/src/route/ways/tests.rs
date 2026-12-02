//! Gather the core and forge facts before deriving any words (temper/docs/design/domain/forge/change/branch-path.md).

use super::*;
use crate::tests::resume_fixture;
use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_domain_people::{self as people, TemplateExecutor};
use skein_lib::{Env, List, Queue, Token};
use temper_engine_domain_forge::settings;

const PROJECT: u32 = 1;
const READER: u64 = 1;
const COORDINATOR: u32 = 1;

fn read_ways(domain: &mut Domain, env: &Env<Limits>, project: u32, party: u64) -> Option<ways::WaysDocument> {
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let answer = read_document(domain, env, &mut decision, project, party);
    crate::tests::accept_test_decision(domain, &env.limits.journal, decision, false);
    answer
}

fn read_inputs(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    party: u64,
    items: &[ways::Item],
    repository: Option<&forge::Repository>,
    branch: Option<&[u8]>,
) -> ways::Inputs {
    let kind = test_access::core(&domain.engine).people.kind(party).unwrap();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let facts = page_reads::project(domain, env, &mut decision, party, project).unwrap();
    let answer = inputs(domain, project, &facts, kind, items, repository, branch);
    crate::tests::accept_test_decision(domain, &env.limits.journal, decision, false);
    answer
}

fn fixture() -> (Domain, Env<Limits>) {
    roster_fixture(false)
}

fn roster_fixture(service: bool) -> (Domain, Env<Limits>) {
    let mut config = resume_fixture::config(7);
    let model = config.core.settings.models.first_mut().unwrap();
    model.efforts = Box::new([b"low".as_slice().into(), b"high".as_slice().into()]);
    model.effort = Some(b"low".as_slice().into());
    let charter = config.core.defaults.charters.first_mut().unwrap();
    charter.policy.model.efforts = model.efforts.clone();
    charter.policy.model.effort = Some(b"high".as_slice().into());
    let policy = &mut config.core.seed_projects.first_mut().unwrap().policy.policy;
    let mut member = policy.roles.first().unwrap().clone();
    member.number = people::Role::Member.number();
    policy.roles = Box::new([member, policy.roles.first().unwrap().clone()]);
    config.core.defaults.templates = Box::new([goal_template()]);
    let mut later = config.core.defaults.templates[0].clone();
    later.number = 6;
    later.executor = TemplateExecutor::Chosen;
    config.core.defaults.templates = Box::new([later, config.core.defaults.templates[0].clone()]);
    let mut records = List::uncapped();
    records
        .push(crate::Record::Core(core::Record::People(people::Stored::Person {
            number: READER,
            identity: people::Identity { key: forge::user_key(1, 7), login: Box::new([]), name: Box::new([]) },
        })))
        .unwrap();
    let mut holdings = List::uncapped();
    holdings
        .push(people::Holding {
            person: READER,
            role: if service { people::Role::Owner } else { people::Role::Member },
        })
        .unwrap();
    if service {
        records
            .push(crate::Record::Core(core::Record::People(people::Stored::Person {
                number: 2,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 1, subject: b"service".as_slice().into() },
                    login: Box::new([]),
                    name: Box::new([]),
                },
            })))
            .unwrap();
        holdings.push(people::Holding { person: 2, role: people::Role::Owner }).unwrap();
    }
    records
        .push(crate::Record::Core(core::Record::People(people::Stored::Roles {
            project: PROJECT,
            holdings: holdings.into_boxed(),
        })))
        .unwrap();
    let mut limits = resume_fixture::limits();
    limits.documents.roles = 2;
    limits.authority.roles = 2; // Owner and member.
    resume_fixture::root_with_records(config, &limits, records.as_slice())
}

fn goal_template() -> core::Template {
    core::Template {
        name: None,
        number: 4,
        shown: b"goal".as_slice().into(),
        executor: TemplateExecutor::Charter(COORDINATOR),
        contract: jig_domain_tasks::Contract::Report { words: 32 },
        shallower: 0,
        budget: people::TemplateBudget::AsAllowed { cap: None },
        deadline: people::TemplateDeadline::None,
        tracked: Some(1),
        flags: jig_domain_tasks::Flags::PLAIN,
        label: 0,
        grace: None,
        llm: None,
        resources: Box::new([people::Symbol { connector: 0, symbol: super::super::forge_route::GOAL_BRANCH_SYMBOL }]),
    }
}

#[test]
fn start_skips_requester_ended_templates_even_when_lowest_or_configured() {
    let mut config = resume_fixture::config(7);
    let goal = goal_template();
    let mut milestone = goal.clone();
    milestone.number = 1;
    milestone.flags.ended_by = jig_domain_tasks::EndedBy::Requester;
    milestone.executor = TemplateExecutor::Chosen;
    config.core.defaults.templates = Box::new([milestone, goal]);
    let (domain, _) = resume_fixture::root_with_config_and_limits(config, &resume_fixture::limits());
    for (way, expected) in
        [(0, ways::Start::Goal { charter: COORDINATOR, design: false, close_out: false }), (1, ways::Start::Chat)]
    {
        let items = [ways::Item {
            kind: 7,
            scope: PROJECT,
            number: 1,
            edit: ways::Edit::Set(settings::Value::Ways(settings::ProjectWays {
                drafts: true,
                goals: true,
                changes: true,
                way,
            })),
        }];
        assert_eq!(
            project_ways::start(
                &test_access::core(&domain.engine).project_templates(PROJECT),
                &domain.forge,
                domain.config.forge_connector,
                PROJECT,
                &items
            ),
            expected
        );
    }
}

fn repository(home: bool, number: u32, name: &[u8]) -> forge::Repository {
    let mut repository = crate::tests::owned_repository(1);
    repository.project = PROJECT;
    repository.home = home;
    repository.provider.repository = number;
    repository.name = name.into();
    repository.prefix = Box::new([]);
    repository.landing = b"trunk".as_slice().into();
    repository.settings.default_branch = repository.landing.clone();
    repository.settings.squash = false;
    repository.workflows = [b"checks.yml".as_slice(), b"ci.yml", b"fuzzy.yml"].map(Box::from).into();
    repository.checks = Box::new([3]);
    repository
}

pub(crate) fn file_root() -> (Domain, Env<Limits>) {
    let mut limits = resume_fixture::limits();
    limits.forge.repositories = 4;
    limits.forge.client.repositories = 4;
    let records = [
        crate::Record::Core(core::Record::People(people::Stored::Person {
            number: READER,
            identity: people::Identity { key: forge::user_key(1, 7), login: Box::new([]), name: Box::new([]) },
        })),
        crate::Record::Core(core::Record::People(people::Stored::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: READER, role: people::Role::Owner }]),
        })),
    ];
    resume_fixture::root_with_records(resume_fixture::config(7), &limits, &records)
}

/// The four repositories have a taken file, a newly saved file, no file,
/// and a taken file followed by a refusal, respectively.
pub(crate) fn file_rows_fixture(domain: &mut Domain, env: &Env<Limits>) -> [forge::RepositoryRevision; 4] {
    let forge_env = env.with(env.limits.forge);
    let mut out = Queue::uncapped();
    domain.forge.restore_begin(env.wall);
    let rows = [(1, b"taken".as_slice()), (2, b"waiting"), (3, b"absent"), (4, b"refused")].map(|(number, name)| {
        let repo = repository(false, number, name);
        let key = repo.provider;
        forge::step(
            &mut domain.forge,
            &forge_env,
            forge::Event::Restore { record: forge::Stored::Repository(repo) },
            &mut out,
        );
        forge::RepositoryRevision {
            repository: key,
            project: PROJECT,
            number: u64::from(number),
            commit: Some([u8::try_from(number).unwrap(); 32]),
            files: if number == 3 {
                Box::default()
            } else {
                Box::new([forge::DotTemperFile {
                    path: b".temper/ci.toml".as_slice().into(),
                    bytes: b"format = 1\n".as_slice().into(),
                }])
            },
            observed: u64::from(number),
            refused: None,
        }
    });
    let keep = |forge: &mut forge::Domain, row: &forge::RepositoryRevision, out: &mut Queue<forge::Request>| {
        forge::step(
            forge,
            &forge_env,
            forge::Event::Restore { record: forge::Stored::RepositoryRevision(row.clone()) },
            out,
        );
    };
    let [taken, waiting, absent, mut refused] = rows;
    for row in [&taken, &absent, &refused] {
        keep(&mut domain.forge, row, &mut out);
    }
    forge::step(
        &mut domain.forge,
        &forge_env,
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut out,
    );
    // Seed the last-saved rows without running the forge's reader in this route test.
    keep(&mut domain.forge, &waiting, &mut out);
    refused.refused =
        Some(forge::DotTemperRefusal { commit: Some([5; 32]), observed: 5, words: b"bad ci file".as_slice().into() });
    keep(&mut domain.forge, &refused, &mut out);
    [taken, waiting, absent, refused]
}

#[test]
fn the_ways_document_shows_stored_and_taken_repository_files() {
    let (mut domain, env) = file_root();
    let [taken, waiting, _, refused] = file_rows_fixture(&mut domain, &env);
    let panel = read_ways(&mut domain, &env, PROJECT, READER).expect("ways panel");
    let [first, second, third] = panel.files.as_ref() else { panic!("expected three files: {:?}", panel.files) };
    let first_revision = forge::ChecksRevision { number: taken.number, commit: taken.commit.unwrap() };
    let second_revision = forge::ChecksRevision { number: waiting.number, commit: waiting.commit.unwrap() };
    assert_eq!((first.forge, first.repository), (taken.repository.forge, taken.repository.repository));
    assert!(first.name.ends_with(b"/taken"));
    assert_eq!(first.stored, ways::FileState::Held(first_revision));
    assert_eq!(first.taken, Some(first_revision));
    assert_eq!(second.repository, waiting.repository.repository);
    assert_eq!(second.stored, ways::FileState::Held(second_revision));
    assert_eq!(second.taken, None);
    assert_eq!(third.repository, refused.repository.repository);
    assert_eq!(third.refused, refused.refused);
}

#[test]
fn saving_a_repository_revision_marks_its_ways() {
    let (mut domain, env) = file_root();
    let [_, waiting, _, _] = file_rows_fixture(&mut domain, &env);
    let mut out = Queue::uncapped();
    out.push(forge::Request::Save {
        record: forge::Stored::RepositoryRevision(waiting),
        read_afresh: None,
        release: None,
    });
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    super::super::forge_route::outputs(&mut domain, &env, &mut decision, &mut out);
    let Some(crate::Work::Connector(_, Up::Requests(requests::Up::Marked { subjects }))) = domain.work.pop() else {
        panic!("repository revision did not mark ways")
    };
    assert_eq!(subjects.as_slice(), &[Token::new(ways::subject(PROJECT))]);
}

fn repositories(domain: &mut Domain, env: &Env<Limits>, home: bool) {
    domain.forge.restore_begin(env.wall);
    for repository in [repository(false, 1, b"first"), repository(home, 2, b"home")] {
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record: forge::Stored::Repository(repository) },
            &mut Queue::uncapped(),
        );
    }
    let provider = skein_forge::api::Repository { forge: 1, repository: if home { 2 } else { 1 } };
    assert!(domain.forge.project_landing(
        PROJECT,
        temper_engine_domain_forge_change::Way::Turn,
        Box::new([forge::RepositoryGates {
            repository: provider,
            gates: Box::new([temper_engine_domain_forge_landing::Gate {
                name: b"focused".as_slice().into(),
                workflow: b"checks.yml".as_slice().into(),
                ignored: Box::new([]),
                blocking: true,
                base: false,
                report: None,
            }]),
            tiers: Box::new([forge::Tier {
                name: b"fuzzy".as_slice().into(),
                workflow: b"fuzzy.yml".as_slice().into(),
                ignored: Box::new([]),
                artifact: b"result".as_slice().into(),
                format: temper_engine_domain_forge_tiers::Format::Junit,
                follows: forge::Follows::Goals,
                span: None,
                description: b"the slow suites".as_slice().into(),
            }]),
        }]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        forge::AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 1,
                suspects: temper_engine_domain_forge_tiers::Suspects::TellAll
            },
            bound: skein_lib::Duration::from_secs(60)
        }
    ));
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table checks the project inputs and the roles those inputs run")]
fn inputs_gather_the_repository_start_and_readers_roles() {
    // Kind 11 encodes two bools (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
    const GOAL_BYTES: u32 = 2;
    let both = settings::TemplateGoal { design: true, close_out: true };
    for (name, adopted, home, goal, way, (held, laid), expected_repository, expected_start) in [
        ("no repository", false, false, false, 0, (&[][..], false), None, ways::Start::Chat),
        ("first adopted", true, false, false, 0, (&[][..], false), Some(b"first".as_slice()), ways::Start::Chat),
        ("home", true, true, false, 0, (&[][..], false), Some(b"home".as_slice()), ways::Start::Chat),
        (
            "another template's",
            true,
            true,
            true,
            4,
            (&[1, 2][..], false),
            Some(b"home".as_slice()),
            ways::Start::Goal { charter: COORDINATOR, design: false, close_out: false },
        ),
        (
            "goal designs",
            true,
            true,
            true,
            4,
            (&[][..], true),
            Some(b"home".as_slice()),
            ways::Start::Goal { charter: COORDINATOR, design: true, close_out: true },
        ),
        (
            "goal held",
            true,
            true,
            true,
            4,
            (&[4][..], false),
            Some(b"home".as_slice()),
            ways::Start::Goal { charter: COORDINATOR, design: true, close_out: true },
        ),
        (
            "goal plans",
            true,
            true,
            true,
            4,
            (&[][..], false),
            Some(b"home".as_slice()),
            ways::Start::Goal { charter: COORDINATOR, design: false, close_out: false },
        ),
        (
            "default goal",
            false,
            false,
            true,
            0,
            (&[][..], false),
            None,
            ways::Start::Goal { charter: COORDINATOR, design: false, close_out: false },
        ),
        ("missing template", false, false, true, 9, (&[][..], false), None, ways::Start::Chat),
    ] {
        let (mut domain, env) = fixture();
        if adopted {
            repositories(&mut domain, &env, home);
        }
        for &number in held {
            domain.forge.keep_settings(
                &env.with(env.limits.forge),
                1,
                None,
                &[settings::Asked {
                    kind: 11,
                    scope: 0,
                    number,
                    edit: settings::Edit::Set(settings::SizedValue {
                        value: settings::Value::Goal(both),
                        size: GOAL_BYTES,
                    }),
                }],
                &mut Queue::uncapped(),
            );
        }
        let mut items = List::uncapped();
        items
            .push(ways::Item {
                kind: 7,
                scope: PROJECT,
                number: 1,
                edit: ways::Edit::Set(settings::Value::Ways(settings::ProjectWays {
                    drafts: true,
                    goals: goal,
                    changes: true,
                    way,
                })),
            })
            .unwrap();
        if laid {
            items
                .push(ways::Item { kind: 11, scope: 0, number: 4, edit: ways::Edit::Set(settings::Value::Goal(both)) })
                .unwrap();
        }
        let got = read_inputs(&mut domain, &env, PROJECT, READER, items.as_slice(), None, None);
        let repository = match &got.repository {
            Some(repository) => Some(repository.name.as_ref()),
            None => None,
        };
        assert_eq!(repository, expected_repository, "{name}");
        assert_eq!(got.branch.as_ref(), if adopted { b"trunk".as_slice() } else { b"main" }, "{name}");
        assert_eq!(got.start, expected_start, "{name}");
        let mut catch_up = false;
        let mut drawn_design = false;
        let mut drawn_close_out = false;
        for stop in &ways::derive(&got).stops {
            catch_up |= stop.step == ways::Step::CatchUp;
            drawn_design |= stop.words.as_ref() == b"design";
            drawn_close_out |= stop.words.as_ref() == b"close-out";
        }
        let (design, close_out, expected_catch_up) = match expected_start {
            ways::Start::Chat => (false, false, false),
            ways::Start::Goal { design, close_out, .. } => (design, close_out, true),
            ways::Start::Way(_) => unreachable!("the ways document draws no recorded way"),
        };
        assert_eq!(catch_up, expected_catch_up, "{name}");
        assert_eq!(drawn_design, design, "{name}");
        assert_eq!(drawn_close_out, close_out, "{name}");
        assert_eq!(
            got.roles.as_ref(),
            [
                ways::Role { number: 0, name: b"owner".as_slice().into(), yours: false, holders: 0 },
                ways::Role { number: 2, name: b"member".as_slice().into(), yours: true, holders: 1 }
            ],
            "{name}"
        );
        assert_eq!(got.agents.as_ref(), [ways::Agent { charter: 1, model: Some(b"scripted".as_slice().into()),
            effort: Some(b"high".as_slice().into()), usable: false,
            can: b"read the code and the forge; change and push its branch; run commands; start sub-agents; never merge".as_slice().into(),
            asked: b"Complete the task within its authority.".as_slice().into() }], "{name}");
        assert_eq!(
            got.by,
            if adopted {
                temper_engine_domain_forge_change::Way::Turn
            } else {
                temper_engine_domain_forge_change::Way::Queue
            }
        );
        if let Some(repository) = got.repository {
            assert_eq!(repository.host.as_ref(), b"forge.example", "{name}");
            assert_eq!(repository.owner.as_ref(), b"org", "{name}");
            assert!(repository.ci, "{name}");
            assert_eq!(repository.checks.as_ref(), [3], "{name}");
            assert_eq!(repository.workflows.as_ref(), [Box::from(b"ci.yml".as_slice())], "{name}");
            assert_eq!(repository.gates.as_ref(), [Box::from(b"focused".as_slice())], "{name}");
            assert_eq!(
                repository.tiers.as_ref(),
                [ways::Tier {
                    name: b"fuzzy".as_slice().into(),
                    follows: forge::Follows::Goals,
                    description: b"the slow suites".as_slice().into()
                }],
                "{name}"
            );
        }
    }
    // Each row varies a role source or the words the forge holds for it.
    for (goal, review, duplicate, missing, questions_up, drafting, words, names) in [
        (
            false,
            false,
            false,
            false,
            false,
            Some(TemplateExecutor::Charter(12)),
            RoleWords::Stock,
            &["Chat", "Ask temper", "Drafter", "Coding agent", "Status agent"][..],
        ),
        (
            false,
            true,
            false,
            false,
            false,
            None,
            RoleWords::Stock,
            &["Chat", "Ask temper", "Coding agent", "Reviewer", "Status agent"][..],
        ),
        (
            true,
            true,
            false,
            false,
            false,
            Some(TemplateExecutor::Charter(12)),
            RoleWords::Stock,
            &["Chat", "Ask temper", "Drafter", "Coordinator", "Coding agent", "Reviewer", "Status agent"][..],
        ),
        (
            false,
            true,
            true,
            false,
            false,
            None,
            RoleWords::Stock,
            &["Chat", "Ask temper", "Coding agent", "Status agent"][..],
        ),
        (false, false, false, true, false, None, RoleWords::Stock, &["Chat", "Coding agent"][..]),
        (
            false,
            false,
            false,
            false,
            true,
            Some(TemplateExecutor::Chosen),
            RoleWords::Stock,
            &["Chat", "Ask temper", "Coding agent", "Status agent"][..],
        ),
        (
            false,
            false,
            false,
            false,
            false,
            Some(TemplateExecutor::Charter(1)),
            RoleWords::Stock,
            &["Chat", "Ask temper", "Coding agent", "Status agent"][..],
        ),
        (
            false,
            false,
            false,
            false,
            false,
            None,
            RoleWords::Changed,
            &["Chat", "Ask temper", "Coding agent", "Status agent"][..],
        ),
        (
            false,
            false,
            false,
            false,
            false,
            None,
            RoleWords::Removed,
            &["Chat", "Ask temper", "Coding agent", "Status agent"][..],
        ),
    ] {
        let (mut domain, env) = roles_fixture(goal, review, duplicate, missing, questions_up, drafting, words);
        let mut expected = None;
        for address in [b"roles".as_slice(), b"ROLES", b"roles @revision 3", b"roles extra"] {
            let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
            view::read(
                &mut domain,
                &env,
                &mut decision,
                skein_lib::ReplyTo::new(Token::new(70)),
                1,
                PROJECT,
                address.into(),
            );
            crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, false);
            let mut released = Queue::uncapped();
            crate::resume(&mut domain.journal, &mut released);
            let Some(crate::JournalOutput::Deliver(crate::Delivery::ForgeRead {
                answer: crate::ForgeReadAnswer::View(view),
                ..
            })) = released.pop()
            else {
                panic!("view answer")
            };
            if address.starts_with(b"roles ") {
                let ways::View::NotDrawn(_) = view.as_ref() else { panic!("invalid roles address: {address:?}") };
                continue;
            }
            let ways::View::Roles(roles) = view.as_ref() else { panic!("roles answer") };
            assert_eq!(roles.len(), names.len(), "goal {goal}, review {review}");
            for ((number, card), name) in roles.iter().zip(names) {
                assert_eq!(card.name.as_ref(), name.as_bytes(), "goal {goal}, review {review}");
                let who = match card.name.as_ref() {
                    b"Chat" => "For each chat",
                    b"Ask temper" => "When you ask",
                    b"Drafter" => "When you start a draft",
                    b"Coordinator" => "For each goal",
                    b"Coding agent" | b"Reviewer" => "For each change",
                    b"Status agent" => "When you look at Home after landings or findings",
                    _ => panic!("unexpected role"),
                };
                let does = match *number {
                    1 => match words {
                        RoleWords::Stock => "talks with you and asks for the changes",
                        RoleWords::Changed => "talks about your project",
                        RoleWords::Removed => "Complete the task within its authority.",
                    },
                    3 => "Read only what the change needs.",
                    4 => "",
                    12 => "writes a draft with you, one question at a time, and starts nothing",
                    _ => "Complete the task within its authority.",
                };
                let expected_who = if does.is_empty() {
                    Box::from(who.as_bytes())
                } else {
                    skein_lib::bytes::concat(&[who.as_bytes(), b": ", does.as_bytes()])
                };
                assert_eq!(card.who.as_ref(), expected_who.as_ref(), "charter {number}");
                let can = match card.name.as_ref() {
                    b"Chat" => {
                        "read the code and the forge; change its copy; run commands; start sub-agents; never merge"
                    }
                    b"Ask temper" => "read temper's records and the forge; propose settings; never change anything",
                    b"Status agent" => "read the facts in its task; never merge",
                    _ => {
                        "read the code and the forge; change and push its branch; run commands; start sub-agents; never merge"
                    }
                };
                assert_eq!(card.facts.len(), 3);
                for (fact, label) in card.facts.iter().zip([b"Model".as_slice(), b"Can", b"Asked to"]) {
                    assert_eq!(fact.label.as_ref(), label);
                }
                assert_eq!(card.facts[1].value.as_ref(), can.as_bytes(), "charter {number}");
                assert!(skein_lib::bytes::find(&card.facts[0].value, b"no account runs it now").is_some());
                let asked = match *number {
                    3 => "“Read only what the change needs.”",
                    4 => "“”",
                    _ => "“Complete the task within its authority.”",
                };
                assert_eq!(card.facts[2].value.as_ref(), asked.as_bytes(), "charter {number}");
                let line = match *number {
                    3 => "Read only what the change needs.",
                    4 => "An agent does this part of the work.",
                    _ => "Complete the task within its authority.",
                };
                assert_eq!(card.line.as_deref(), Some(line.as_bytes()), "charter {number}");
            }
            if let Some(expected) = &expected {
                assert_eq!(view.as_ref(), expected);
            }
            expected = Some(view.as_ref().clone());
        }
    }
}

#[test]
fn committed_rules_and_item_overlays_feed_the_same_inputs() {
    use jig_domain_core::settings::application;
    const RULE_BYTES: u32 = 32;
    let (mut domain, env) = fixture();
    assert!(read_ways(&mut domain, &env, PROJECT, READER).unwrap().words.is_none());
    let rule = settings::LandingRule {
        sets: Box::new([]),
        pattern: forge::GatePattern {
            segments: Box::new([b"branch".as_slice().into()]),
            last: forge::GateLast::Open(Box::new([])),
        },
        enforce: true,
        ci: false,
        up_to_date: false,
        gates: Box::new([]),
        approvals: Box::new([]),
    };
    // The root passes typed items to the forge at this committing ask.
    domain.kinds = Box::new([crate::KindValue {
        kind: 2,
        scope: PROJECT,
        number: 1,
        value: settings::SizedValue { size: RULE_BYTES, value: settings::Value::Rule(rule.clone()) },
    }]);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    super::super::kinds::ask(
        &mut domain,
        &env,
        &mut decision,
        jig_domain_contract::settings::Ask::Keep {
            facts: Box::new(jig_domain_contract::settings::Facts::rules_only(
                1,
                resume_fixture::config(7).core.defaults.rules,
            )),
            revision: 2,
            proposal: None,
            items: Box::new([application::Item {
                kind: 2,
                scope: PROJECT,
                number: 1,
                edit: application::Edit::Set(Box::new([])),
            }]),
        },
    );
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, false);
    let got = read_inputs(&mut domain, &env, PROJECT, READER, &[], None, None);
    assert_eq!(got.rules.as_ref(), [settings::Held { scope: PROJECT, number: 1, rule: rule.clone() }]);
    let mut laid = rule.clone();
    laid.ci = true;
    let item =
        ways::Item { kind: 2, scope: PROJECT, number: 1, edit: ways::Edit::Set(settings::Value::Rule(laid.clone())) };
    let got = read_inputs(&mut domain, &env, PROJECT, READER, &[item], None, None);
    assert_eq!(got.rules.as_ref(), [settings::Held { scope: PROJECT, number: 1, rule: laid }]);
    let mut stock = rule;
    stock.up_to_date = true;
    domain.forge.give_settings_defaults(Box::new([settings::Stock {
        kind: 2,
        scope: 0,
        number: 1,
        value: settings::SizedValue { size: RULE_BYTES, value: settings::Value::Rule(stock.clone()) },
    }]));
    let item = ways::Item { kind: 2, scope: PROJECT, number: 1, edit: ways::Edit::Remove };
    let got = read_inputs(&mut domain, &env, PROJECT, READER, &[item], None, None);
    assert_eq!(got.rules.as_ref(), [settings::Held { scope: PROJECT, number: 1, rule: stock }]);
    let words = settings::ProjectWords {
        headline: b"An owner approves every change".as_slice().into(),
        lede: b"Agents make changes, then wait for an owner to approve them.".as_slice().into(),
    };
    domain.forge.keep_settings(
        &env.with(env.limits.forge),
        3,
        None,
        &[settings::Asked {
            kind: 10,
            scope: PROJECT,
            number: 1,
            edit: settings::Edit::Set(settings::SizedValue {
                size: 120,
                value: settings::Value::ProjectWords(words.clone()),
            }),
        }],
        &mut Queue::uncapped(),
    );
    assert_eq!(read_ways(&mut domain, &env, PROJECT, READER).unwrap().words, Some(words));
    assert!(read_ways(&mut domain, &env, PROJECT.checked_add(1).unwrap(), READER).is_none());
}

#[test]
fn an_agent_uses_the_first_held_model_or_its_first_fallback() {
    for (order, offer, expected) in [
        (&[][..], &[][..], (None, false)),
        (&[0, 1][..], &[1][..], (Some(1), true)),
        (&[1, 0][..], &[0, 1][..], (Some(1), true)),
        (&[0, 1][..], &[][..], (Some(0), false)),
        (&[0, 1][..], &[2][..], (Some(0), false)),
    ] {
        let mut offered = List::uncapped();
        for &model in offer {
            offered.push(core::documents::Offered { model, accounts: List::uncapped() }).unwrap();
        }
        assert_eq!(project_ways::select(order, offered.as_slice()), expected, "{order:?}: {offer:?}");
    }
}

#[derive(Clone, Copy)]
enum RoleWords {
    Stock,
    Changed,
    Removed,
}

#[expect(
    clippy::fn_params_excessive_bools,
    clippy::too_many_lines,
    reason = "the view table keeps its independent role sources, instructions and held words in one fixture"
)]
fn roles_fixture(
    goal: bool,
    review: bool,
    duplicate: bool,
    missing: bool,
    questions_up: bool,
    drafting: Option<TemplateExecutor>,
    words: RoleWords,
) -> (Domain, Env<Limits>) {
    let mut config = resume_fixture::config(7);
    let mut limits = resume_fixture::limits();
    limits.tasks.charters = 16;
    limits.templates = 6;
    let mut charters = List::uncapped();
    for number in 1..=12 {
        if missing && (number == 8 || number == 9) {
            continue;
        }
        let mut charter = config.core.defaults.charters[0].clone();
        charter.number = number;
        if number == 3 {
            charter.policy.instructions = b"Read only what the change needs. Then make the change.".as_slice().into();
        } else if number == 4 {
            charter.policy.instructions = b"  \n ".as_slice().into();
        }
        if number == 8 || number == 9 {
            charter.policy.inspect = false;
            charter.policy.modify = false;
            charter.policy.shell = false;
            charter.policy.agents = false;
            charter.policy.tools.0 = if number == 8 { jig_domain_core::ToolFamilies::JIG.settings } else { 0 };
        }
        charters.push(charter).unwrap();
    }
    config.core.defaults.charters = charters.into_boxed();
    let mut template = goal_template();
    let mut templates = List::uncapped();
    for (number, charter) in [(1, 1), (4, 5), (5, 8)] {
        let mut row = template.clone();
        row.number = number;
        row.executor = TemplateExecutor::Charter(charter);
        if number == 1 {
            row.resources = Box::new([people::Symbol {
                connector: *config.core.connectors.first().unwrap(),
                symbol: forge::COPY_SYMBOL,
            }]);
        }
        templates.push(row).unwrap();
    }
    if let Some(executor) = drafting {
        template.number = 6;
        template.executor = executor;
        templates.push(template).unwrap();
    }
    config.core.defaults.templates = templates.into_boxed();
    let records = [
        crate::Record::Core(core::Record::People(people::Stored::Person {
            number: READER,
            identity: people::Identity { key: forge::user_key(1, 7), login: Box::new([]), name: Box::new([]) },
        })),
        crate::Record::Core(core::Record::People(people::Stored::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: READER, role: people::Role::Owner }]),
        })),
    ];
    let (mut domain, env) = resume_fixture::root_with_records(config, &limits, &records);
    let mut defaults = List::uncapped();
    for (kind, number, value) in [
        (3, 1, settings::Value::Charter(3)),
        (3, 2, settings::Value::Charter(if duplicate { 3 } else { 4 })),
        (7, 1, settings::Value::Ways(settings::ProjectWays { drafts: goal, goals: goal, changes: true, way: 4 })),
        (
            6,
            1,
            settings::Value::Questions(if questions_up {
                temper_engine_domain_forge_change::Route::Up
            } else {
                temper_engine_domain_forge_change::Route::None
            }),
        ),
    ] {
        defaults
            .push(settings::Stock {
                kind,
                scope: if kind == 3 { 0 } else { PROJECT },
                number,
                value: settings::SizedValue { size: 32, value },
            })
            .unwrap();
    }
    if review {
        defaults
            .push(settings::Stock {
                kind: 2,
                scope: 0,
                number: 1,
                value: settings::SizedValue {
                    size: 32,
                    value: settings::Value::Rule(settings::LandingRule {
                        sets: Box::new([]),
                        pattern: forge::GatePattern {
                            segments: Box::new([b"branch".as_slice().into()]),
                            last: forge::GateLast::Open(Box::new([])),
                        },
                        enforce: true,
                        ci: false,
                        up_to_date: false,
                        gates: Box::new([settings::RuleGate {
                            number: 2,
                            blocking: true,
                            freshness: forge::JudgeFreshness::Clean,
                        }]),
                        approvals: Box::new([]),
                    }),
                },
            })
            .unwrap();
    }
    for (number, line) in [
        (1, b"talks with you and asks for the changes".as_slice()),
        (12, b"writes a draft with you, one question at a time, and starts nothing"),
    ] {
        defaults
            .push(settings::Stock {
                kind: 9,
                scope: 0,
                number,
                value: settings::SizedValue { size: 128, value: settings::Value::CharterWords(line.into()) },
            })
            .unwrap();
    }
    domain.forge.give_settings_defaults(defaults.into_boxed());
    let edit = match words {
        RoleWords::Stock => None,
        RoleWords::Changed => Some(settings::Edit::Set(settings::SizedValue {
            size: 128,
            value: settings::Value::CharterWords(b"talks about your project".as_slice().into()),
        })),
        RoleWords::Removed => Some(settings::Edit::Remove),
    };
    if let Some(edit) = edit {
        domain.forge.keep_settings(
            &env.with(env.limits.forge),
            1,
            None,
            &[settings::Asked { kind: 9, scope: 0, number: 1, edit }],
            &mut Queue::uncapped(),
        );
    }
    people::step(
        &mut test_access::core_mut(&mut domain.engine).people,
        &env.with(env.limits.people),
        people::Event::SignedIn {
            until: None,
            reply_to: skein_lib::ReplyTo::new(Token::new(69)),
            person: 1,
            sign_in: 1,
            identity: people::Identity { key: forge::user_key(1, 7), login: Box::new([]), name: Box::new([]) },
            kind: Kind::Person,
            held: None,
        },
        &mut Queue::uncapped(),
    );
    (domain, env)
}

#[test]
fn draft_first_requires_the_closer_and_close_job_in_both_delegations() {
    use jig_domain_authority::{self as authority, Executor};
    let required =
        Box::new([Executor::Charter(5), Executor::Procedure(6), Executor::Role(0), Executor::Job(3), Executor::Job(4)]);
    let mut config = resume_fixture::config(7);
    config.core.defaults.rules.ceiling.delegation.kinds = required.clone();
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.kinds = required.clone();
    policy.roles[0].authority.delegation.kinds = required.clone();
    let mut limits = resume_fixture::limits();
    // Draft first's delegation occupies five executor places in each limit.
    limits.authority.executors = 5;
    // Draft first's delegation occupies five executor places in each limit.
    limits.tasks.executor_kinds = 5;
    let (mut domain, _) = resume_fixture::root_with_config_and_limits(config, &limits);
    let complete = test_access::core(&domain.engine).authority.policy(PROJECT).unwrap().clone();
    assert!(!project_ways::lacks_delegation(test_access::core(&domain.engine).authority.policy(PROJECT).unwrap()));
    for missing in [Executor::Procedure(6), Executor::Job(4)] {
        for ceiling in [true, false] {
            let mut policy = complete.clone();
            let mut kept = List::with_capacity(u32::try_from(required.len()).unwrap());
            for executor in required.as_slice() {
                if *executor != missing {
                    kept.push(*executor).unwrap();
                }
            }
            policy.roles[0].authority.delegation.kinds = kept.into_boxed();
            if ceiling {
                policy.ceiling.delegation.kinds.clone_from(&policy.roles[0].authority.delegation.kinds);
            }
            let mut out = Queue::uncapped();
            authority::step(
                &mut test_access::core_mut(&mut domain.engine).authority,
                authority::Event::Policy { project: PROJECT, policy },
                &mut out,
            );
            assert!(
                project_ways::lacks_delegation(test_access::core(&domain.engine).authority.policy(PROJECT).unwrap()),
                "{missing:?}, ceiling {ceiling}"
            );
        }
    }
}

#[test]
fn path_sets_and_people_word_the_document_and_rule_card() {
    use temper_protocol_reaches::{Classes, PathSet};
    let (mut domain, env) = roster_fixture(true);
    let classes = Classes {
        items: Box::new([]),
        sets: Box::new([PathSet {
            number: 1,
            name: b"protocol core".as_slice().into(),
            patterns: [b"protocol/**".as_slice(), b"src/wire.rs"].map(Box::from).into(),
        }]),
    };
    let rule = settings::LandingRule {
        sets: Box::new([1]),
        pattern: forge::GatePattern {
            segments: Box::new([b"branch".as_slice().into()]),
            last: forge::GateLast::Exact(b"main".as_slice().into()),
        },
        enforce: true,
        ci: false,
        up_to_date: false,
        gates: Box::new([]),
        approvals: Box::new([settings::RuleApproval { role: 0, people: 1, freshness: forge::JudgeFreshness::Clean }]),
    };
    domain.forge.give_settings_defaults(
        [(2, settings::Value::Rule(rule)), (8, settings::Value::Classes(classes.clone()))]
            .map(|(kind, value)| settings::Stock {
                kind,
                scope: if kind == 2 { 0 } else { PROJECT },
                number: 1,
                value: settings::SizedValue { size: 64, value },
            })
            .into(),
    );
    let got = read_inputs(&mut domain, &env, PROJECT, READER, &[], None, None);
    assert_eq!(got.sets, classes.sets);
    assert_eq!(got.roles.first().unwrap().holders, 1, "a service holds none");
    assert!(got.roles.first().unwrap().yours);
    assert!(
        !read_inputs(&mut domain, &env, PROJECT, 2, &[], None, None).roles.first().unwrap().yours,
        "a service cannot sign"
    );
    let doc = read_ways(&mut domain, &env, PROJECT, READER).unwrap();
    assert_eq!(doc.rules.rows.len(), 1);
    assert_eq!(doc.rules.rows.first().unwrap().sign_off.as_ref(), b"you");
    let mut found = false;
    for stop in &doc.own.stops {
        if stop.step == ways::Step::Approve {
            found = true;
            assert_eq!((stop.words.as_ref(), stop.over.as_ref()), (b"you".as_slice(), b"if protocol core".as_slice()));
        }
    }
    assert!(found);
    for edit in [ways::Edit::Set(settings::Value::Classes(Classes::default())), ways::Edit::Remove] {
        let item = ways::Item { kind: 8, scope: PROJECT, number: 1, edit };
        assert!(
            read_inputs(&mut domain, &env, PROJECT, READER, &[item], None, None).sets.is_empty(),
            "classes items lay over the project's sets"
        );
    }
    people::step(
        &mut test_access::core_mut(&mut domain.engine).people,
        &env.with(env.limits.people),
        people::Event::SignedIn {
            until: None,
            reply_to: skein_lib::ReplyTo::new(Token::new(69)),
            person: READER,
            sign_in: 1,
            identity: people::Identity { key: forge::user_key(1, 7), login: Box::new([]), name: Box::new([]) },
            kind: Kind::Person,
            held: None,
        },
        &mut Queue::uncapped(),
    );
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    view::read(
        &mut domain,
        &env,
        &mut decision,
        skein_lib::ReplyTo::new(Token::new(70)),
        1,
        PROJECT,
        b"rule 2/1".as_slice().into(),
    );
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, false);
    let mut released = Queue::uncapped();
    crate::resume(&mut domain.journal, &mut released);
    let Some(crate::JournalOutput::Deliver(crate::Delivery::ForgeRead {
        answer: crate::ForgeReadAnswer::View(view),
        ..
    })) = released.pop()
    else {
        panic!("rule answer")
    };
    let ways::View::Rule { card, .. } = view.as_ref() else { panic!("rule card") };
    assert_eq!(card.facts.first().unwrap().value.as_ref(), b"the branch main, where a change touches protocol core");
    assert_eq!(card.facts.last().unwrap().value.as_ref(), b"you approve");
}

#[test]
fn a_charter_card_keeps_the_withdrawn_configured_models_shown_name() {
    use jig_domain_core::settings::{CatalogueModel, Changed, ModelSource, Setting, Value};
    let (mut domain, env) = roles_fixture(false, false, false, false, false, None, RoleWords::Stock);
    let core = test_access::core_mut(&mut domain.engine);
    let charter = core.charter(1).expect("chat charter");
    let model = charter.policy.model.clone();
    core.settings.test_set_models(Box::new([model.clone()]));
    let row = CatalogueModel {
        number: 1,
        model,
        shown: Some(b"Withdrawn chat model".as_slice().into()),
        description: None,
        picker: false,
        withdrawn: true,
        source: ModelSource::List,
        estimated: false,
        first_read: None,
    };
    core.settings
        .test_insert_change(Setting::Model(1), Changed { value: Some(Value::Model(Box::new(row))), revision: 1 });
    let reply = skein_lib::ReplyTo::new(Token::new(175));
    crate::try_step(
        &mut domain,
        &env,
        crate::Event::Party(crate::PartyInput::ForgeRead {
            reply,
            sign_in: 1,
            scope: people::ApplicationScope::Project(PROJECT),
            query: crate::ForgeRead::View { project: PROJECT, address: b"charter 1".as_slice().into() },
        }),
    )
    .unwrap();
    let mut answer = None;
    let outputs = crate::tests::documents::settle_documents(&mut domain, &env);
    for request in &outputs {
        if let crate::Request::Party(crate::PartyRequest::Deliver(crate::Delivery::ForgeRead { reply, answer: view })) =
            request
        {
            assert_eq!(reply, &skein_lib::ReplyTo::new(Token::new(175)));
            assert!(answer.replace(view).is_none());
        }
    }
    let Some(answer) = answer else { panic!("a root charter card: {outputs:?}") };
    let crate::ForgeReadAnswer::View(view) = answer else { panic!("a Ways view") };
    let ways::View::Charter { charter: 1, card } = view.as_ref() else { panic!("the requested charter card") };
    assert_eq!(card.line.as_deref(), Some(b"Complete the task within its authority.".as_slice()));
    assert_eq!(
        card.facts[1].value.as_ref(),
        b"read the code and the forge; change its copy; run commands; start sub-agents; never merge"
    );
    let model = card.facts.first().expect("model fact");
    assert_eq!(model.label.as_ref(), b"Models");
    assert!(model.value.starts_with(b"Withdrawn chat model"), "card model: {:?}", model.value);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let project = page_reads::project(&mut domain, &env, &mut decision, READER, PROJECT).unwrap();
    let agent = project_ways::agent(&project, 1, false).unwrap();
    assert_eq!((agent.model, agent.usable), (None, false), "a withdrawn model cannot be chosen");
}
