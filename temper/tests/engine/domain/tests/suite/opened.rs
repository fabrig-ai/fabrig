//! A person's opening is their own Create batch, not the deployment's
//! (temper/docs/design/domain/forge/change/opened.md, 2 and 3).
use jig_domain_authority as authority;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as root;
use temper_engine_domain::ways::work::WorkFrom;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{direct::Driver, fixtures, forge_stand::ForgeStand, store::Store, walking};

const NO_TASKS: [&tasks::TaskRecord; 0] = [];

fn config() -> root::Config {
    let mut config = walking::config(71);
    let charter = config.core.defaults.charters[0].clone();
    let mut review = charter.clone();
    review.number = 4;
    config.core.defaults.charters = Box::new([charter, review]);
    temper_engine_domain_world::starting::scripted_goal_settings(&mut config, 128);
    let mut ceiling = config.core.defaults.rules.ceiling.clone();
    ceiling.delegation = authority::Delegation {
        kinds: Box::new([
            authority::Executor::Charter(1),
            authority::Executor::Charter(4),
            authority::Executor::Procedure(2),
            authority::Executor::Role(1),
            authority::Executor::Job(forge::MERGE_KIND),
        ]),
        tasks: 30,
        depth: 4,
    };
    ceiling.grants = [1, 2, 3, 4, 10, 11, 12, 17]
        .into_iter()
        .map(|kind| authority::Grant {
            connector: 0,
            kind,
            pattern: authority::Pattern {
                segments: Box::new([b"forge".as_slice().into()]),
                last: authority::Last::Open(Box::new([])),
            },
        })
        .collect();
    config.core.defaults.rules.ceiling = ceiling.clone();
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling = ceiling.clone();
    ceiling.budget.spend = 500;
    policy.roles[0].authority = ceiling;
    config
}
fn limits() -> root::Limits {
    let mut limits = fixtures::forge_limits();
    limits.tasks.charters = 4;
    limits.tasks.tree_tasks = 20;
    limits.tasks.depth = 4;
    limits.tasks.parameters = 8;
    limits.tasks.spec_bytes = 512;
    limits.tasks.authority_grants = 16;
    limits.tasks.authority_segments = 8;
    limits.tasks.authority_bytes = 4096;
    limits.tasks.executor_kinds = 5;
    limits.people.spec_bytes = 512;
    limits.people.amendment_bytes = 8192;
    limits.authority.grants = 16;
    limits.authority.executors = 5;
    limits.authority.segments = 8;
    limits.documents.grants = 16;
    limits.documents.executors = 5;
    limits.notes.scopes = 19;
    limits.journal.transcript_bytes = 65_536;
    limits.journal.run_bytes = 16_384;
    assert!(root::valid(&limits), "opening fixture limits");
    limits
}
fn setup(configurations: [root::Config; 2], limits: &root::Limits, repositories: u32) -> Driver {
    setup_landing(configurations, limits, repositories, b"main")
}
fn setup_landing(configurations: [root::Config; 2], limits: &root::Limits, repositories: u32, base: &[u8]) -> Driver {
    setup_files(configurations, limits, repositories, base, &[], false)
}
fn setup_files(
    configurations: [root::Config; 2],
    limits: &root::Limits,
    repositories: u32,
    base: &[u8],
    files: &[(&[u8], &[u8])],
    budgets_on: bool,
) -> Driver {
    let mut driver = Driver::configured(Store::with_limits(limits), configurations, limits);
    if budgets_on {
        driver = driver.with_budgets_on();
    }
    let seeded: Vec<_> = files.iter().map(|&(path, text)| (2, path, text)).collect();
    driver.forge =
        Some(ForgeStand::with_checks_and_files(&[(b"org", b"repo", 2), (b"org", b"other", 3)], &[], &seeded));
    if base != b"main" {
        driver.forge.as_mut().expect("fixture forge").push_branch(2, base);
    }
    driver.connect_forges();
    driver.settle();
    driver.sign_in();
    driver.settle();
    for number in 0..repositories {
        let mut adoption = fixtures::adoption(1);
        adoption.landing = base.into();
        if number == 1 {
            adoption.name = b"other".as_slice().into();
            adoption.home = false;
        }
        application(
            &mut driver,
            root::Application::Forge(forge::Ask::Adopt(adoption)),
            u8::try_from(90 + number).expect("opening fixture"),
        );
        assert!(matches!(answer(&driver), root::ApplicationAnswer::Adopt(forge::ApplicationOutcome::Adopted(_))));
    }
    driver
}
fn application(driver: &mut Driver, request: root::Application, key: u8) {
    driver
        .delivered
        .retain(|delivery| matches!(delivery, root::Delivery::WebReply { reply: people::Reply::SignedIn { .. }, .. }));
    // The root must use the opening's project, not the caller's envelope.
    let scope = if matches!(request, root::Application::StartWork(_)) {
        people::ApplicationScope::Own
    } else {
        people::ApplicationScope::Project(1)
    };
    driver.send(root::Event::Party(root::PartyInput::Application {
        scope,
        reply_to: ReplyTo::new(Token::new(u64::from(key))),
        sign_in: driver.session(),
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request,
    }));
    driver.settle();
}
fn answer(driver: &Driver) -> root::ApplicationAnswer {
    driver
        .delivered
        .iter()
        .find_map(|delivery| {
            if let root::Delivery::Application { outcome: Some(outcome), .. } = delivery {
                Some(outcome.clone())
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("application answer: {:?}", driver.delivered))
}
fn call() -> root::StartWork {
    let mut call = temper_engine_domain_world::starting::call(None);
    call.words = b"Fix the docs".as_slice().into();
    call.values.budget = Some(tasks::TemplateBudget::Amount(500));
    call.from = Some(WorkFrom { branch: b"docs/x".as_slice().into(), at: None });
    call
}
fn start(driver: &mut Driver, call: root::StartWork, key: u8) {
    application(driver, root::Application::StartWork(Box::new(call)), key);
}
// Assert on admission's saved row, independently of taking starting and archiving it.
fn task_rows(driver: &Driver) -> Vec<&tasks::TaskRecord> {
    let mut created = std::collections::BTreeMap::new();
    for transaction in &driver.transactions {
        for write in transaction {
            if let root::Write::Save(root::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
                write
            {
                created.entry(row.number).or_insert(row.as_ref());
            }
        }
    }
    created.into_values().collect()
}
fn open(driver: &mut Driver, call: root::StartWork) -> u64 {
    start(driver, call, 101);
    let root::ApplicationAnswer::Work(forge::WorkOutcome::Started { task, way, .. }) = answer(driver) else {
        panic!("start: {:?}", answer(driver))
    };
    assert_eq!(way.as_ref(), b"land");
    task
}

#[test]
fn a_persons_branch_start_makes_one_change_with_the_ways_authority() {
    let mut driver = setup([config(), config()], &limits(), 1);
    let task = open(&mut driver, call());
    let rows = task_rows(&driver);
    let [row] = rows.as_slice() else { panic!("one change: {rows:?}") };
    assert_eq!(row.number, task);
    assert_eq!(row.requester, tasks::Party::Person(1));
    assert!(matches!(row.funder, tasks::Funder::Pool { project: 1, person: 1, .. }));
    assert_eq!(row.authority.budget.spend, 500);
    assert_eq!(row.executor(), tasks::Executor::Procedure { connector: 0, code: 2 });
    assert_eq!(
        row.authority.delegation.kinds.as_ref(),
        &[
            tasks::AuthorityExecutor::Charter(1),
            tasks::AuthorityExecutor::Charter(4),
            tasks::AuthorityExecutor::Procedure(2),
            tasks::AuthorityExecutor::Role(1),
            tasks::AuthorityExecutor::Job(forge::MERGE_KIND),
        ]
    );
    assert_eq!(row.authority.delegation.tasks, driver.env.limits.tasks.tree_tasks - 1);
    assert_eq!(row.authority.delegation.depth, 3);
    assert_eq!(row.authority.notes, tasks::Scopes(0));
    assert!(row.authority.note_resources.is_empty());
    assert_eq!(row.spec.words.as_ref(), b"Fix the docs");
    let [repository, base, title, policy, source] = row.spec.parameters.as_ref() else {
        panic!("handed parameters: {:?}", row.spec.parameters)
    };
    assert_eq!(*repository, tasks::Parameter::Resource { name: 1, connector: 0, resource: forge::tag(1, 2) });
    assert_eq!(*base, tasks::Parameter::Bytes { name: 2, value: b"main".as_slice().into() });
    assert_eq!(*title, tasks::Parameter::Bytes { name: 10, value: b"Fix the docs".as_slice().into() });
    assert_eq!(*source, tasks::Parameter::Bytes { name: 19, value: b"docs/x".as_slice().into() });
    let tasks::Parameter::Bytes { name: forge::WAY_CHANGE, value } = policy else { panic!("kept policy") };
    let resolved = temper_protocol_temper_dir::read_change(value).expect("resolved land recipe");
    assert!(resolved.landing.ci && resolved.landing.up_to_date);
    assert_eq!((row.work, row.recipe.as_deref()), (task, Some(b"land".as_slice())));
    assert_eq!(row.authority.grants.len(), 8);
    for grant in &row.authority.grants {
        assert_eq!(grant.connector, 0);
        assert_eq!(grant.pattern.segments[0].as_ref(), b"forge");
    }
}

#[test]
fn a_named_head_body_landing_and_as_allowed_survive_the_expansion() {
    for width in [40, 64] {
        let mut driver = setup_landing([config(), config()], &limits(), 1, b"release");
        let mut request = call();
        request.repository =
            Some(forge::DraftRepository { owner: b"org".as_slice().into(), name: b"repo".as_slice().into() });
        request.from.as_mut().unwrap().at = Some(vec![b'a'; width].into_boxed_slice());
        request.words = b"Fix the docs\n\nKeep the examples.".as_slice().into();
        request.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: None });
        let task = open(&mut driver, request);
        let rows = task_rows(&driver);
        let row = rows.iter().find(|row| row.number == task).expect("opening fixture");
        assert_eq!(row.authority.budget.spend, 500);
        assert_eq!(row.spec.words.as_ref(), b"Fix the docs\n\nKeep the examples.");
        assert!(row.spec.parameters.contains(&tasks::Parameter::Bytes {
            name: 19,
            value: format!("docs/x:{}", "a".repeat(width)).into_bytes().into_boxed_slice()
        }));
        assert!(
            row.spec.parameters.contains(&tasks::Parameter::Bytes { name: 2, value: b"release".as_slice().into() })
        );
    }
}

fn gated_config() -> root::Config {
    let mut config = config();
    config.kinds_stock = root::landing_stock(
        &[root::LandingRule {
            connector: 0,
            kind: 6,
            pattern: authority::Pattern {
                segments: Box::new([
                    b"forge".as_slice().into(),
                    b"forge.example".as_slice().into(),
                    b"org".as_slice().into(),
                    b"repo".as_slice().into(),
                    b"branch".as_slice().into(),
                ]),
                last: authority::Last::Exact(b"main".as_slice().into()),
            },
            enforce: true,
            ci: false,
            up_to_date: false,
            pull_request: true,
            gates: Box::new([]),
            approvals: Box::new([root::Approval { role: 1, people: 1, freshness: root::Freshness::Exact }]),
            sets: Box::new([]),
        }],
        &skein_lib::Map::with_capacity(0),
        1,
        4,
    );
    config
}

#[test]
fn a_covering_person_gate_and_configured_question_route_are_kept() {
    use temper_protocol_temper_dir::{Questions, read_change};
    const RECIPE: &[u8] = b".temper/ways/land.toml";
    const GOOD: &[u8] = b"headline = 'Land'\nstart = 'land'\ntakes = ['diff']\n[tasks.land]\nexecutor = 'change'\ninto = 'base'\nproducer = 'handed'\ngates = []\n";
    for into in [b"main".as_slice(), b"release"] {
        let mut driver = setup_files(
            [gated_config(), gated_config()],
            &limits(),
            1,
            into,
            &[(b".temper/ways.toml", b"offer = ['land']\n"), (RECIPE, GOOD)],
            false,
        );
        let good = driver.root.project_temper_revision(1).expect("authored land recipe").clone();
        assert!(good.method && good.refused.is_none());
        let bad = [GOOD, b"questions = 'none'\n"].concat();
        refuse_recipe(&mut driver, into, RECIPE, &bad, &good);
        let task = open(&mut driver, call());
        let rows = task_rows(&driver);
        let row = rows.iter().find(|row| row.number == task).expect("opening fixture");
        let text = row
            .spec
            .parameters
            .iter()
            .find_map(|parameter| match parameter {
                tasks::Parameter::Bytes { name: forge::WAY_CHANGE, value } => Some(value),
                _ => None,
            })
            .expect("resolved change policy");
        let resolved = read_change(text).expect("resolved land recipe");
        assert_eq!(resolved.questions, Questions::Up);
        let panel = driver
            .root
            .forge()
            .panel(task, people::ApplicationScope::Project(1), driver.env.wall, &driver.env.limits.forge)
            .expect("change panel");
        assert_eq!(panel.approvals.iter().any(|approval| approval.role == 1), into == b"main");
        assert!(!row.spec.parameters.iter().any(|parameter| matches!(
            parameter,
            tasks::Parameter::Bytes { name: 3 | 4 | 11, .. } | tasks::Parameter::Number { name: 11, .. }
        )));
    }
    // The kept format, unlike a newly authored recipe, still accepts `none`.
    let kept = b"into = 'base'\nquestions = 'none'\ngates = []\nrules = []\nhanded = true\n[landing]\nci = false\nup_to_date = false\napprovals = []\n";
    assert_eq!(read_change(kept).expect("kept change text").questions, Questions::None);
}

fn refuse_recipe(driver: &mut Driver, branch: &[u8], path: &[u8], candidate: &[u8], good: &forge::DotTemperRevision) {
    use skein_forge::api;
    let tip = driver.forge.as_mut().expect("adopted home").advance_file(2, branch, path, candidate);
    driver.send(root::Event::Forge(Box::new(forge::Event::Hint {
        hint: api::Hint {
            repository: api::Repository { forge: 1, repository: 2 },
            change: api::Change::Branch(branch.into()),
            key: None,
        },
    })));
    driver.settle();
    for _ in 0..200 {
        if driver.root.project_temper_revision(1).and_then(|row| row.refused.as_ref()).is_some() {
            break;
        }
        let at = driver.env.now.saturating_add(driver.env.limits.forge.client.hinted);
        driver.fire_at(skein_lib::Duration::from_nanos(at.as_nanos()));
        driver.settle();
    }
    let row = driver.root.project_temper_revision(1).expect("the good home remains");
    let refusal = row.refused.as_ref().expect("candidate was judged and refused");
    assert_eq!(refusal.commit, Some(tip));
    assert_eq!(refusal.words.as_ref(), b".temper/ways/land.toml:9: `questions`: questions always go up");
    assert_eq!((row.number, row.commit, &row.files), (good.number, good.commit, &good.files));
}

#[test]
fn repository_and_source_resolution_refuse_without_making_any_task() {
    for (count, why) in [
        (0, "project project-1 has no repository a change lands into"),
        (2, "project project-1 has several repositories, org/repo, org/other: name one with --repository"),
    ] {
        let mut driver = setup([config(), config()], &limits(), count);
        start(&mut driver, call(), 101);
        assert_work_refusal(&driver, why.as_bytes());
        assert_eq!(task_rows(&driver), NO_TASKS);
    }
    let mut roomy = limits();
    roomy.forge.applications = 6;
    roomy.people.requests = 6;
    let mut driver = setup([config(), config()], &roomy, 1);
    let mut request = call();
    request.repository =
        Some(forge::DraftRepository { owner: b"elsewhere".as_slice().into(), name: b"repo".as_slice().into() });
    start(&mut driver, request, 101);
    assert_work_refusal(&driver, b"elsewhere/repo is not a repository of project project-1");
    let bound = driver.env.limits.forge.name_bytes;
    let long = "x".repeat(usize::try_from(bound).unwrap() + 1);
    for (key, branch, why) in [
        (102, long.as_bytes(), format!("{long} is past the forge's {bound}-byte name bound")),
        (103, b"temper/7/p7".as_slice(), "temper/7/p7 is a copy ref and cannot be used as a change source".into()),
        (104, b"temper/7/o7".as_slice(), "temper/7/o7 is a copy ref and cannot be used as a change source".into()),
    ] {
        let mut request = call();
        request.from.as_mut().unwrap().branch = branch.into();
        start(&mut driver, request, key);
        assert_work_refusal(&driver, why.as_bytes());
        assert_eq!(task_rows(&driver), NO_TASKS);
    }
}

fn assert_work_refusal(driver: &Driver, why: &[u8]) {
    assert_eq!(answer(driver), root::ApplicationAnswer::Work(forge::WorkOutcome::Refused { words: why.into() }));
}

#[test]
fn opening_refusals_keep_the_cores_authority_facts_and_make_nothing() {
    for case in [0, 1, 4, 5, 6] {
        let mut configurations = [config(), config()];
        for configuration in &mut configurations {
            let role = &mut configuration.core.seed_projects[0].policy.policy.roles[0].authority;
            match case {
                0 => {
                    role.delegation.kinds = role
                        .delegation
                        .kinds
                        .iter()
                        .copied()
                        .filter(|kind| *kind != authority::Executor::Procedure(2))
                        .collect();
                }
                1 => role.budget.spend = 1,
                6 => role.budget.spend = 0,
                _ => {}
            }
        }
        let mut limits = limits();
        let mut request = call();
        let lacking = match case {
            0 => people::Lack::TaskKind { executor: Some(people::TaskExecutor::Procedure { connector: 0, code: 2 }) },
            1 => {
                request.values.budget = Some(tasks::TemplateBudget::Amount(2));
                people::Lack::Budget { needs: 2, left: 1 }
            }
            4 => {
                request.values.budget = Some(tasks::TemplateBudget::Amount(501));
                people::Lack::Budget { needs: 501, left: 500 }
            }
            5 => {
                limits.tasks.parameters = 3;
                people::Lack::Reference
            }
            6 => {
                request.values.budget = Some(tasks::TemplateBudget::Amount(2));
                people::Lack::Budget { needs: 2, left: 0 }
            }
            _ => unreachable!(),
        };
        let mut driver = setup_files(configurations, &limits, 1, b"main", &[], true);
        start(&mut driver, request, 101);
        let root::ApplicationAnswer::Adopt(forge::ApplicationOutcome::CoreRefused(refused)) = answer(&driver) else {
            panic!("core refusal, case {case}: {:?}", answer(&driver))
        };
        if case == 5 {
            assert_eq!(refused, people::Refusal::Limit { which: people::LimitKind::Spec });
        } else if let people::Refusal::Authority { lacking: actual, .. } = refused {
            assert_eq!(actual, lacking, "case {case}");
        } else {
            panic!("authority facts: {refused:?}");
        }
        assert_eq!(task_rows(&driver), NO_TASKS, "case {case}");
    }
}

#[test]
fn a_branch_start_with_no_room_below_it_does_not_widen_the_roles_tasks_or_depth() {
    // The branch has no producer. Admission need not reserve a repair or review,
    // but no later delegate may spend authority the role did not have.
    for (tasks, depth, expected) in [(1, 4, (0, 3)), (20, 1, (19, 0))] {
        let mut configurations = [config(), config()];
        for configuration in &mut configurations {
            let role = &mut configuration.core.seed_projects[0].policy.policy.roles[0].authority;
            role.delegation.tasks = tasks;
            role.delegation.depth = depth;
        }
        let mut driver = setup(configurations, &limits(), 1);
        let task = open(&mut driver, call());
        let rows = task_rows(&driver);
        let [row] = rows.as_slice() else { panic!("one handed root") };
        assert_eq!(row.number, task);
        assert_eq!((row.authority.delegation.tasks, row.authority.delegation.depth), expected);
    }
}

#[test]
fn an_opening_resent_after_its_answer_made_room_is_unknown_and_makes_nothing() {
    let mut limits = limits();
    limits.forge.applications = 3;
    limits.people.requests = 5; // The adoption, the open and three answers displacing it.
    assert!(limits.forge.applications > limits.forge.adoptions);
    let mut driver = setup([config(), config()], &limits, 1);
    let task = open(&mut driver, call());
    assert_eq!(task_rows(&driver).len(), 1);
    for key in 102..=104 {
        let mut request = call();
        request.from.as_mut().unwrap().branch = b"temper/7/o7".as_slice().into();
        start(&mut driver, request, key);
        assert_work_refusal(&driver, b"temper/7/o7 is a copy ref and cannot be used as a change source");
    }
    assert!(!driver.store.rows.values().any(|row| matches!(row, root::Record::Forge { row } if matches!(row.as_ref(), forge::Stored::Application { outcome: forge::ApplicationOutcome::Work(forge::WorkOutcome::Started { task: held, .. }), .. } if *held == task))));
    let before = task_rows(&driver).len();
    start(&mut driver, call(), 101);
    // The world exposes the root's absent outcome; the service encodes it Unknown.
    assert!(
        driver.delivered.iter().any(|delivery| matches!(delivery, root::Delivery::Application { outcome: None, .. })),
        "unknown answer: {:?}",
        driver.delivered
    );
    assert_eq!(task_rows(&driver).len(), before);
}

#[test]
fn an_opening_replays_its_durable_answer_before_and_after_restart() {
    let mut driver = setup([config(), config()], &limits(), 1);
    let task = open(&mut driver, call());
    assert_eq!(open(&mut driver, call()), task);
    assert_eq!(task_rows(&driver).len(), 1);
    assert!(driver.store.rows.values().any(|row| matches!(row, root::Record::Forge { row } if matches!(row.as_ref(), forge::Stored::Application { outcome: forge::ApplicationOutcome::Work(forge::WorkOutcome::Started { task: held, .. }), .. } if *held == task))));
    driver.reopen(config());
    driver.settle();
    driver.sign_in();
    driver.settle();
    assert_eq!(open(&mut driver, call()), task);
    assert_eq!(task_rows(&driver).len(), 1);
}
