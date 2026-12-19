//! Gather the core and forge facts before deriving any words.

use super::*;
use crate::tests::resume_fixture;
use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_domain_people::{self as people, TemplateExecutor};
use skein_lib::{Env, List, Queue, Token};
use temper_engine_domain_forge::settings;
use temper_engine_step_kit::temper_dir::{METHOD_COMMIT, file_rows_fixture, repository, restore_home};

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

#[test]
fn the_ways_document_shows_stored_and_taken_repository_files() {
    let (mut domain, env) = file_root();
    let [taken, another, not_taken, refused] =
        file_rows_fixture(&mut domain.forge, &env.with(env.limits.forge), PROJECT);
    let panel = read_ways(&mut domain, &env, PROJECT, READER).expect("ways panel");
    let [first, second, third, fourth] = panel.files.as_ref() else { panic!("expected four files: {:?}", panel.files) };
    let first_revision = forge::ChecksRevision { number: taken.number, commit: taken.commit.unwrap() };
    let second_revision = forge::ChecksRevision { number: another.number, commit: another.commit.unwrap() };
    assert_eq!((first.forge, first.repository), (taken.repository.forge, taken.repository.repository));
    assert!(first.name.ends_with(b"/taken"));
    assert_eq!(first.stored, ways::FileState::Held(first_revision));
    assert_eq!(first.taken, Some(first_revision));
    assert_eq!(second.repository, another.repository.repository);
    assert_eq!(second.stored, ways::FileState::Held(second_revision));
    assert_eq!(second.taken, Some(second_revision));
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

#[test]
fn a_home_the_forge_will_not_show_offers_no_ways_though_its_person_may_change_them() {
    for unread in [false, true] {
        let (mut domain, env) = file_root();
        domain.forge.restore_begin(env.wall);
        let home = repository(PROJECT, true, 1, b"home");
        let provider = home.provider;
        restore_home(&mut domain.forge, &env.with(env.limits.forge), home, None);
        let (number, commit, refused) = if unread {
            let refusal =
                forge::DotTemperRefusal { commit: Some([1; 32]), observed: 1, words: b"forbidden".as_slice().into() };
            (0, None, Some(refusal))
        } else {
            (1, Some([1; 32]), None)
        };
        let revision = forge::DotTemperRevision {
            project: PROJECT,
            home: provider,
            number,
            commit,
            method: false,
            delivery_hook: false,
            files: Box::new([]),
            roles: Box::default(),
            observed: 1,
            refused,
        };
        let forge_env = env.with(env.limits.forge);
        let restore = forge::Event::Restore { record: forge::Stored::DotTemperRevision(revision) };
        forge::step(&mut domain.forge, &forge_env, restore, &mut Queue::uncapped());
        let restored = forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic };
        forge::step(&mut domain.forge, &forge_env, restored, &mut Queue::uncapped());
        let panel = read_ways(&mut domain, &env, PROJECT, READER).expect("ways panel");
        assert_eq!(panel.offered.is_empty(), unread, "the stock's ways are offered once the home is read");
        assert!(panel.may_change, "its person may change the ways");
        assert!(panel.own.repository.is_some(), "the page names the home repository");
    }
}

pub(crate) const BAD_METHOD: &[(&[u8], &[u8])] = &[(b".temper/ways.toml", b"offer = ['missing']\n")];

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
    let [_, waiting, _, _] = file_rows_fixture(&mut domain.forge, &env.with(env.limits.forge), PROJECT);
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
    for repository in [repository(PROJECT, false, 1, b"first"), repository(PROJECT, home, 2, b"home")] {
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
                results: None,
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

pub(crate) fn way_view_fixture(files: Option<&[(&[u8], &[u8])]>) -> (Domain, Env<Limits>) {
    let (mut domain, env) = file_root();
    domain.forge.restore_begin(env.wall);
    restore_home(&mut domain.forge, &env.with(env.limits.forge), repository(PROJECT, true, 1, b"home"), files);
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
    for (review, duplicate, missing, stored_questions, words, names) in [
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
        let (mut domain, env) = roles_fixture(review, duplicate, missing, stored_questions, words);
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
                "review {review}, duplicate {duplicate}, missing {missing}, stored_questions {stored_questions}"
            );
            for ((number, card), name) in roles.iter().zip(names) {
                assert_eq!(
                    card.name.as_ref(),
                    name.as_bytes(),
                    "review {review}, duplicate {duplicate}, missing {missing}, stored_questions {stored_questions}"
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

const LIGHT_RULE_FILE: &[u8] = b"[[rules]]\npattern = { segments = ['branch'], last = 'open', value = '' }\nenforce = true\nci = false\nup_to_date = false\n";

fn take_landing_file(domain: &mut Domain, env: &Env<Limits>, body: &[u8]) {
    use temper_engine_step_kit::project_kinds::home_revision;
    domain.forge.restore_begin(env.wall);
    let mut home = repository(PROJECT, true, 2, b"home");
    home.landing = b"main".as_slice().into();
    let mut revision =
        home_revision(forge::ChecksRevision { number: 1, commit: [18; 32] }, b".temper/landing.toml", body);
    revision.method = false;
    revision.home = home.provider;
    revision.project = PROJECT;
    let clock = env.with(env.limits.forge);
    let mut out = Queue::uncapped();
    for record in [forge::Stored::Repository(home), forge::Stored::DotTemperRevision(revision)] {
        forge::step(&mut domain.forge, &clock, forge::Event::Restore { record }, &mut out);
    }
    forge::step(
        &mut domain.forge,
        &clock,
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut out,
    );
}

#[test]
fn a_home_rule_feeds_inputs_without_a_settings_overlay() {
    let (mut domain, env) = fixture();
    take_landing_file(&mut domain, &env, LIGHT_RULE_FILE);
    let got = read_inputs(&mut domain, &env, PROJECT, READER, &[], None, None);
    let [held] = got.rules.as_ref() else { panic!("one project rule: {:?}", got.rules) };
    assert_eq!((held.scope, held.number), (PROJECT, 1));
    assert!(held.rule.enforce && !held.rule.ci && !held.rule.up_to_date);
    let mut other = held.rule.clone();
    other.ci = true;
    for edit in [ways::Edit::Set(settings::Value::Rule(other)), ways::Edit::Remove] {
        let item = ways::Item { kind: 2, scope: PROJECT, number: 1, edit };
        assert_eq!(read_inputs(&mut domain, &env, PROJECT, READER, &[item], None, None).rules, got.rules);
    }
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
    stored_questions: bool,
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
    for (kind, number, value) in
        [(3, 1, settings::Value::Charter(3)), (3, 2, settings::Value::Charter(if duplicate { 3 } else { 4 }))]
    {
        defaults
            .push(settings::Stock { kind, scope: 0, number, value: settings::SizedValue { size: 32, value } })
            .unwrap();
    }
    if stored_questions {
        defaults
            .push(settings::Stock {
                kind: 6,
                scope: PROJECT,
                number: 1,
                value: settings::SizedValue { size: 1, value: settings::Value::Questions },
            })
            .unwrap();
    }
    defaults
        .push(settings::Stock {
            kind: 9,
            scope: 0,
            number: 1,
            value: settings::SizedValue {
                size: 32,
                value: settings::Value::CharterWords(b"talks with you and asks for the changes".as_slice().into()),
            },
        })
        .expect("stock chat words");
    let gates =
        if review { b"gates = [{ number = 2, blocking = true, freshness = 'clean' }]\n".as_slice() } else { b"" };
    let body = skein_lib::bytes::concat(&[LIGHT_RULE_FILE, gates]);
    take_landing_file(&mut domain, &env, &body);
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
        pull_request: true,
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
    take_landing_file(&mut domain, &env, b"[[rules]]\npattern = { segments = ['branch'], last = 'exact', value = 'main' }\nenforce = true\nci = false\nup_to_date = false\napprovals = [{ role = 0, people = 1, freshness = 'clean' }]\n");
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

mod views;

const STRANGER: u64 = 2;
const HOST_READ: Token = Token::new(73);
const COPY_BASE: [u8; 32] = [5; 32];

/// A live chat requested by `requester`, with a copy where `copy` is set, in a project whose home tree is read
/// where `home` is set.
fn chat_of(requester: jig_domain_tasks::Party, copy: bool, home: bool) -> (Domain, Env<Limits>, u64) {
    let (mut domain, env) = way_view_fixture(home.then_some(&[]));
    let person = |number, subject| people::Stored::Person {
        number,
        identity: people::Identity { key: forge::user_key(1, subject), login: Box::new([]), name: Box::new([]) },
    };
    let owner = people::Stored::Roles {
        project: PROJECT,
        holdings: Box::new([people::Holding { person: READER, role: people::Role::Owner }]),
    };
    crate::tests::restore_people(&mut domain, &env, [person(READER, 7), person(STRANGER, 8), owner], None);
    let task = crate::tests::projection_settled::make_task(
        &mut domain,
        &env,
        None,
        jig_domain_tasks::Executor::Agent { charter: 1 },
        requester,
    );
    if copy {
        let repository = repository(PROJECT, true, 1, b"home");
        let tag = forge::tag(repository.provider.forge, repository.provider.repository);
        let record = forge::Stored::Copy(Box::new(forge::CopyRecord::new(task, tag, COPY_BASE)));
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record },
            &mut Queue::uncapped(),
        );
    }
    (domain, env, task)
}

/// What a chat's run is told when it reads `what` of its copy, and whether the root asked the forge anything.
fn run_reads(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    read: crate::WaysRead,
) -> (Option<crate::WaysAnswer>, bool) {
    let key = crate::CallKey { task, attempt: 1, completion: 1, position: 0 };
    let flight = crate::route::host_route::Flight::new(
        key,
        b"call".as_slice().into(),
        b"read_ways".as_slice().into(),
        crate::route::host_route::FlightRender::Plain,
    );
    domain.host_calls.begin_render(HOST_READ, flight).expect("one render flight");
    let caller = requests::Caller {
        context: test_access::core(&domain.engine).tasks.run_context(task).unwrap(),
        delegation: test_access::core(&domain.engine).tasks.delegation(task).unwrap(),
        project_open: true,
        tools: jig_domain_tasks::Tools(0),
        tool_families: jig_domain_core::ToolFamilies::JIG,
        creating_offer: None,
        roster: jig_domain_contract::settings::Roster { scope: 1, members: Box::new([]) },
        tail_priority: 0,
    };
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    read_call(domain, env, &mut decision, skein_lib::ReplyTo::new(HOST_READ), &caller, read, 1);
    let forge_asked = !domain.work.is_empty() || !domain.task_forge_reading.is_empty();
    crate::tests::accept_test_decision(domain, &env.limits.journal, decision, false);
    if let Some(crate::JournalOutput::Commit { number, .. }) = crate::commit(&mut domain.journal, &env.limits.journal) {
        crate::committed(&mut domain.journal, number);
    }
    let mut released = Queue::uncapped();
    let mut answer = None;
    for _ in 0_u32..8 {
        crate::resume(&mut domain.journal, &mut released);
        while let Some(output) = released.pop() {
            let delivery = match output {
                crate::JournalOutput::Deliver(delivery)
                | crate::JournalOutput::Now(crate::Request::Worker(crate::WorkerRequest::Deliver(delivery))) => {
                    Some(delivery)
                }
                crate::JournalOutput::Now(_) | crate::JournalOutput::Commit { .. } | crate::JournalOutput::Stop => None,
            };
            if let Some(crate::Delivery::Host(delivery)) = delivery
                && let crate::HostDelivery::Ways { answer: ways, .. } = *delivery
            {
                answer = Some(ways);
            }
        }
    }
    (answer, forge_asked)
}

#[test]
fn a_run_reads_its_copy_only_with_a_copy_a_read_home_and_a_person_who_can_read_the_project() {
    use jig_domain_tasks::Party;
    for (rule, requester, copy, home, words) in [
        ("no copy", Party::Person(READER), false, true, NO_COPY),
        ("an unread home", Party::Person(READER), true, false, b".temper/: the home's tree isn't read yet".as_slice()),
        ("no person served", Party::Deployment { project: PROJECT }, true, true, NO_READER),
        ("a person without a role", Party::Person(STRANGER), true, true, NO_READER),
    ] {
        let (mut domain, env, task) = chat_of(requester, copy, home);
        let (answer, forge_asked) = run_reads(&mut domain, &env, task, crate::WaysRead::Copy);
        assert_eq!(answer, Some(crate::WaysAnswer::Refused(words.into())), "{rule}");
        assert!(!forge_asked, "{rule}: the refusal makes no forge read");
    }
    // A person who can read the project lets the read go on to the forge.
    let (mut domain, env, task) = chat_of(Party::Person(READER), true, true);
    let (answer, forge_asked) = run_reads(&mut domain, &env, task, crate::WaysRead::Copy);
    assert_eq!((answer, forge_asked), (None, true));
}
