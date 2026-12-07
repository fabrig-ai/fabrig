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
        cadence: None,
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

pub(crate) fn repository(home: bool, number: u32, name: &[u8]) -> forge::Repository {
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

/// The four repositories have a taken file, a newly saved file, a file not
/// taken at this start, and a taken file followed by a refusal, respectively.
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
            files: Box::new([forge::DotTemperFile {
                path: b".temper/ci.toml".as_slice().into(),
                bytes: if number == 3 { b"format = 2\n" } else { b"format = 1\n" }.as_slice().into(),
            }]),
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
    let [taken, waiting, not_taken, mut refused] = rows;
    for row in [&taken, &not_taken, &refused] {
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
    [taken, waiting, not_taken, refused]
}

#[test]
fn the_ways_document_shows_stored_and_taken_repository_files() {
    let (mut domain, env) = file_root();
    let [taken, waiting, not_taken, refused] = file_rows_fixture(&mut domain, &env);
    let panel = read_ways(&mut domain, &env, PROJECT, READER).expect("ways panel");
    let [first, second, third, fourth] = panel.files.as_ref() else { panic!("expected four files: {:?}", panel.files) };
    let first_revision = forge::ChecksRevision { number: taken.number, commit: taken.commit.unwrap() };
    let second_revision = forge::ChecksRevision { number: waiting.number, commit: waiting.commit.unwrap() };
    assert_eq!((first.forge, first.repository), (taken.repository.forge, taken.repository.repository));
    assert!(first.name.ends_with(b"/taken"));
    assert_eq!(first.stored, ways::FileState::Held(first_revision));
    assert_eq!(first.taken, Some(first_revision));
    assert_eq!(second.repository, waiting.repository.repository);
    assert_eq!(second.stored, ways::FileState::Held(second_revision));
    assert_eq!(second.taken, None);
    assert_eq!(third.repository, not_taken.repository.repository);
    let rejected = forge::ChecksRevision { number: not_taken.number, commit: not_taken.commit.unwrap() };
    assert_eq!(third.stored, ways::FileState::Held(rejected));
    assert!(third.taken.is_none() && third.refused.is_none());
    let fault = third.not_taken.as_ref().expect("the start refused the CI file");
    assert_eq!(fault.commit, Some(rejected.commit));
    assert!(fault.words.starts_with(b".temper/ci.toml:"), "{fault:?}");
    assert_eq!(fourth.repository, refused.repository.repository);
    assert_eq!(fourth.refused, refused.refused);
    for row in [first, second, fourth] {
        assert!(row.not_taken.is_none());
    }
}

pub(crate) const BAD_METHOD: &[(&[u8], &[u8])] = &[(b".temper/ways.toml", b"offer = ['missing']\n")];
pub(crate) const METHOD_COMMIT: skein_forge::api::Commit = [0xab; 32];

#[test]
fn the_ways_document_names_the_fault_only_while_stock_runs() {
    for files in [Some(BAD_METHOD), Some(PROJECT_WAYS), None] {
        let (mut domain, env) = way_view_fixture(files);
        let panel = read_ways(&mut domain, &env, PROJECT, READER).expect("ways panel");
        if files == Some(BAD_METHOD) {
            let forge::InForce::Stock(cause) = domain.forge.temper_in_force(PROJECT) else { panic!("faulting method") };
            let notice = panel.stock.expect("stock notice on the ways panel");
            assert_eq!(notice.commit, Some(METHOD_COMMIT));
            assert!(!cause.words.is_empty());
            assert_eq!(notice.words, cause.words);
            assert!(!panel.own_ways);
        } else {
            assert!(panel.stock.is_none(), "{files:?}");
        }
    }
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

const WAY_CATALOGUE: &[u8] = b".temper/ways.toml";
const WAY_LINE: &[u8] = b"Hand in a change.";
const LANDING_WAY: &[u8] = b"headline = 'Land it'\nline = 'Hand in a change.'\nstart = 'land'\ntakes = ['diff']\n[tasks.land]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\n";
const QUIET_WAY: &[u8] = b"headline = 'Land it'\nstart = 'land'\ntakes = ['diff']\n[tasks.land]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\n";
const PERSON_WAY: &[u8] = b"headline = 'Decide it'\nstart = 'decide'\n[tasks.decide]\nexecutor = 'person'\n";
const PROJECT_WAYS: &[(&[u8], &[u8])] = &[
    (WAY_CATALOGUE, b"offer = ['ship', 'quiet', 'decide']\n"),
    (b".temper/ways/ship.toml", LANDING_WAY),
    (b".temper/ways/quiet.toml", QUIET_WAY),
    (b".temper/ways/decide.toml", PERSON_WAY),
];

pub(crate) fn restore_home(
    domain: &mut Domain,
    env: &Env<Limits>,
    home: forge::Repository,
    files: Option<&[(&[u8], &[u8])]>,
) {
    const REVISION: u64 = 3;
    let project = home.project;
    let provider = home.provider;
    let forge_env = env.with(env.limits.forge);
    forge::step(
        &mut domain.forge,
        &forge_env,
        forge::Event::Restore { record: forge::Stored::Repository(home) },
        &mut Queue::uncapped(),
    );
    if let Some(files) = files {
        let mut stored = List::uncapped();
        for (path, bytes) in files {
            stored.push(forge::DotTemperFile { path: (*path).into(), bytes: (*bytes).into() }).expect("fixture file");
        }
        let row = forge::DotTemperRevision {
            project,
            home: provider,
            number: REVISION,
            commit: Some(METHOD_COMMIT),
            method: true,
            delivery_hook: false,
            files: stored.into_boxed(),
            observed: REVISION,
            refused: None,
        };
        forge::step(
            &mut domain.forge,
            &forge_env,
            forge::Event::Restore { record: forge::Stored::DotTemperRevision(row) },
            &mut Queue::uncapped(),
        );
    }
}

pub(crate) fn way_view_fixture(files: Option<&[(&[u8], &[u8])]>) -> (Domain, Env<Limits>) {
    let (mut domain, env) = file_root();
    domain.forge.restore_begin(env.wall);
    restore_home(&mut domain, &env, repository(true, 1, b"home"), files);
    if files.is_some() {
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
            &mut Queue::uncapped(),
        );
    }
    (domain, env)
}

fn read_way_view(domain: &mut Domain, env: &Env<Limits>, address: &[u8]) -> ways::View {
    const REPLY: Token = Token::new(71);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    view::read_as(
        domain,
        env,
        &mut decision,
        skein_lib::ReplyTo::new(REPLY),
        PROJECT,
        address.into(),
        0,
        copy_ways::Reader { party: READER, kind: Kind::Person },
    );
    crate::tests::accept_test_decision(domain, &env.limits.journal, decision, false);
    let mut released = Queue::uncapped();
    crate::resume(&mut domain.journal, &mut released);
    let Some(crate::JournalOutput::Deliver(crate::Delivery::ForgeRead {
        answer: crate::ForgeReadAnswer::View(view),
        ..
    })) = released.pop()
    else {
        panic!("way view answer")
    };
    *view
}

#[test]
fn a_current_way_draws_the_readers_offered_path() {
    const STOCK_LINE: &[u8] = b"Describe a change. One agent writes it, another reviews it, and temper lands it.";
    for (files, address, name, line) in [
        (PROJECT_WAYS, b"way ship".as_slice(), b"ship".as_slice(), WAY_LINE),
        (PROJECT_WAYS, b"way quiet", b"quiet", b""),
        (&[][..], b"way change", b"change", STOCK_LINE),
    ] {
        let (mut domain, env) = way_view_fixture(Some(files));
        let panel = read_ways(&mut domain, &env, PROJECT, READER).expect("reader's ways document");
        let mut offered_path = None;
        for row in &panel.offered {
            if row.name.as_ref() == name {
                offered_path = row.path.as_ref();
                break;
            }
        }
        let ways::View::Way(view) = read_way_view(&mut domain, &env, address) else {
            panic!("expected a drawn way: {address:?}")
        };
        assert_eq!((view.name.as_ref(), view.line.as_ref(), view.current), (name, line, true));
        assert_eq!(Some(&view.path), offered_path);
    }
}

#[test]
fn a_way_not_drawn_says_why_in_one_line() {
    for (files, address, words) in [
        (Some(PROJECT_WAYS), b"way change".as_slice(), b"project-1 offers no way change".as_slice()),
        (None, b"way change", b".temper/: the home's tree isn't read yet"),
        (Some(PROJECT_WAYS), b"way decide", b"way decide lands nothing; it has no path"),
        (Some(PROJECT_WAYS), b"way ship t0", "no view way ship t0; views: way NAME [tN] · path OWNER/NAME [BRANCH] · proposal tN/K · charter N · rule K/N.".as_bytes()),
    ] {
        let (mut domain, env) = way_view_fixture(files);
        // This step fixture has no declared settings kind to receive a revision notice.
        let mut settings = crate::tests::settings_facts(&domain);
        for project in &mut settings.projects {
            project.name = Some("project-1".into());
        }
        domain.work_settings.revision(&settings);
        assert_eq!(read_way_view(&mut domain, &env, address), ways::View::NotDrawn(words.into()));
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table checks the project inputs and the roles those inputs run")]
fn inputs_gather_the_repository_and_readers_roles_for_the_own_path() {
    for (name, adopted, home, expected_repository) in [
        ("no repository", false, false, None),
        ("first adopted", true, false, Some(b"first".as_slice())),
        ("home", true, true, Some(b"home".as_slice())),
    ] {
        let (mut domain, env) = fixture();
        if adopted {
            repositories(&mut domain, &env, home);
        }
        let got = read_inputs(&mut domain, &env, PROJECT, READER, &[], None, None);
        let repository = match &got.repository {
            Some(repository) => Some(repository.name.as_ref()),
            None => None,
        };
        assert_eq!(repository, expected_repository, "{name}");
        assert_eq!(got.branch.as_ref(), if adopted { b"trunk".as_slice() } else { b"main" }, "{name}");
        assert_eq!(got.start, ways::Start::Chat, "{name}");
        let mut catch_up = false;
        let mut drawn_design = false;
        let mut drawn_close_out = false;
        for stop in &ways::derive(&got).stops {
            catch_up |= stop.step == ways::Step::CatchUp;
            drawn_design |= stop.words.as_ref() == b"design";
            drawn_close_out |= stop.words.as_ref() == b"close-out";
        }
        assert!(!catch_up && !drawn_design && !drawn_close_out, "{name}");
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
    for (review, duplicate, missing, questions_up, words, names) in [
        (false, false, false, false, RoleWords::Stock, &["Chat", "Ask temper", "Coding agent", "Status agent"][..]),
        (
            true,
            false,
            false,
            false,
            RoleWords::Stock,
            &["Chat", "Ask temper", "Coding agent", "Reviewer", "Status agent"][..],
        ),
        (true, true, false, false, RoleWords::Stock, &["Chat", "Ask temper", "Coding agent", "Status agent"][..]),
        (false, false, true, false, RoleWords::Stock, &["Chat", "Coding agent"][..]),
        (false, false, false, true, RoleWords::Stock, &["Chat", "Ask temper", "Coding agent", "Status agent"][..]),
        (false, false, false, false, RoleWords::Changed, &["Chat", "Ask temper", "Coding agent", "Status agent"][..]),
        (false, false, false, false, RoleWords::Removed, &["Chat", "Ask temper", "Coding agent", "Status agent"][..]),
    ] {
        let (mut domain, env) = roles_fixture(review, duplicate, missing, questions_up, words);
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
            assert_eq!(
                roles.len(),
                names.len(),
                "review {review}, duplicate {duplicate}, missing {missing}, questions_up {questions_up}"
            );
            for ((number, card), name) in roles.iter().zip(names) {
                assert_eq!(
                    card.name.as_ref(),
                    name.as_bytes(),
                    "review {review}, duplicate {duplicate}, missing {missing}, questions_up {questions_up}"
                );
                let who = match card.name.as_ref() {
                    b"Chat" => "For each chat",
                    b"Ask temper" => "When you ask",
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
    review: bool,
    duplicate: bool,
    missing: bool,
    questions_up: bool,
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
    let template = goal_template();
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
    defaults
        .push(settings::Stock {
            kind: 9,
            scope: 0,
            number: 1,
            value: settings::SizedValue {
                size: 128,
                value: settings::Value::CharterWords(b"talks with you and asks for the changes".as_slice().into()),
            },
        })
        .unwrap();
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
fn legacy_sets_do_not_condition_the_document_or_rule_card() {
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
    assert!(got.sets.is_empty());
    assert_eq!(got.roles.first().unwrap().holders, 1, "a service holds none");
    assert!(got.roles.first().unwrap().yours);
    assert!(
        !read_inputs(&mut domain, &env, PROJECT, 2, &[], None, None).roles.first().unwrap().yours,
        "a service cannot sign"
    );
    let doc = read_ways(&mut domain, &env, PROJECT, READER).unwrap();
    assert!(doc.rules.rows.is_empty(), "the rule is not a condition by path");
    let mut found = false;
    for stop in &doc.own.stops {
        if stop.step == ways::Step::Approve {
            found = true;
            assert_eq!((stop.words.as_ref(), stop.over.as_ref()), (b"you approve".as_slice(), b"".as_slice()));
        }
    }
    assert!(found);
    for edit in [ways::Edit::Set(settings::Value::Classes(Classes::default())), ways::Edit::Remove] {
        let item = ways::Item { kind: 8, scope: PROJECT, number: 1, edit };
        assert!(
            read_inputs(&mut domain, &env, PROJECT, READER, &[item], None, None).sets.is_empty(),
            "a classes edit cannot condition a setting's rule"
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
    assert_eq!(card.facts.first().unwrap().value.as_ref(), b"the branch main");
    assert_eq!(card.facts.last().unwrap().value.as_ref(), b"you approve");
}

#[test]
fn a_charter_card_keeps_the_withdrawn_configured_models_shown_name() {
    use jig_domain_core::settings::{CatalogueModel, Changed, ModelSource, Setting, Value};
    let (mut domain, env) = roles_fixture(false, false, false, false, RoleWords::Stock);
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
