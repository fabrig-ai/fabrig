//! Views by address, the roles view, `read_ways` and the marks of committed records, over the step fixtures.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "the tables print views as text to name a row that differs"
)]
use super::*;

fn words_of(path: &ways::Path) -> String {
    path.stops.iter().map(|stop| String::from_utf8_lossy(&stop.words).into_owned()).collect::<Vec<_>>().join(", ")
}

fn card_of(card: &ways::Card) -> String {
    let facts: Vec<_> = card
        .facts
        .iter()
        .map(|fact| format!("{}: {}", String::from_utf8_lossy(&fact.label), String::from_utf8_lossy(&fact.value)))
        .collect();
    format!("{} · {} [{}]", String::from_utf8_lossy(&card.name), String::from_utf8_lossy(&card.who), facts.join("; "))
}

/// A view as its words, for a table of addresses.
fn shown(view: ways::View) -> String {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    match view {
        ways::View::Way(way) => format!("way {} ({}) on {}", text(&way.name), text(&way.line), text(&way.path.branch)),
        ways::View::Path(path) => {
            format!(
                "path {} {}: {}",
                path.repository.as_deref().map_or_else(String::new, text),
                text(&path.branch),
                words_of(&path)
            )
        }
        ways::View::Proposal { before, after } => format!("proposal {} -> {}", words_of(&before), words_of(&after)),
        ways::View::Charter { charter, card } => format!("charter {charter}: {}", card_of(&card)),
        ways::View::Rule { kind, number, card } => format!("rule {kind}/{number}: {}", card_of(&card)),
        ways::View::Roles(roles) => {
            roles.iter().map(|(number, card)| format!("{number}: {}", card_of(card))).collect::<Vec<_>>().join(" | ")
        }
        ways::View::NotDrawn(words) => format!("not drawn: {}", text(&words)),
    }
}

const UNKNOWN_VIEW: &str = "views: way NAME [tN] · path OWNER/NAME [BRANCH] · proposal tN/K · charter N · rule K/N.";

#[test]
fn views_draw_paths_charters_roles_and_rules_by_address_and_refuse_the_rest_in_one_line() {
    let (mut domain, env) = way_view_fixture(Some(PROJECT_WAYS));
    let own = "you ask, produce, merge";
    let charter = "an agent [Models: scripted; Can: read the code and the forge; change and push its branch; run commands; start sub-agents; never merge; Wakes: at once on words, results, failures and questions; Asked to: Complete the task within its authority.]";
    let revision = "isn't drawn yet; views draw the newest settings, revision 1.";
    let rows = [
        // The stock rules cover the branch main (and branches beginning temper), not the repository's trunk or another.
        ("path org/home".to_owned(), format!("path org/home trunk: {own}, trunk")),
        ("path org/home other".to_owned(), format!("path org/home other: {own}, other")),
        (
            "path org/home main".to_owned(),
            "path org/home main: you ask, produce, check, repair, check, conflict, resolve, merge, main".to_owned(),
        ),
        ("path org/home @revision 1".to_owned(), format!("path org/home trunk: {own}, trunk")),
        ("path org/home @revision 2".to_owned(), format!("not drawn: revision 2 {revision}")),
        ("path org/missing".to_owned(), "not drawn: no repository org/missing in this project.".to_owned()),
        ("charter 1".to_owned(), format!("charter 1: produce · {charter}")),
        ("charter 99".to_owned(), "not drawn: no charter 99.".to_owned()),
        (
            "rule 2/1".to_owned(),
            "rule 2/1: the project's rule 1 · a landing rule · holds a merge until it is met [Covers: the branch main; Asks: CI, up to date]".to_owned(),
        ),
        ("rule 1/1".to_owned(), "not drawn: no rule 1/1.".to_owned()),
        ("rule 3/1".to_owned(), format!("not drawn: no view rule 3/1; {UNKNOWN_VIEW}")),
        ("rule 2/0".to_owned(), format!("not drawn: no view rule 2/0; {UNKNOWN_VIEW}")),
        ("rule 2/1 @revision 2".to_owned(), format!("not drawn: no view rule 2/1 @revision 2; {UNKNOWN_VIEW}")),
        ("path malformed".to_owned(), format!("not drawn: no view path malformed; {UNKNOWN_VIEW}")),
        ("way You approve".to_owned(), format!("not drawn: no view way You approve; {UNKNOWN_VIEW}")),
        ("way ship".to_owned(), "way ship (Hand in a change.) on trunk".to_owned()),
        ("proposal p99/1".to_owned(), "not drawn: no proposal p99/1.".to_owned()),
    ];
    for (address, expected) in rows {
        assert_eq!(shown(read_way_view(&mut domain, &env, address.as_bytes())), expected, "{address}");
    }
    let roles = shown(read_way_view(&mut domain, &env, b"roles"));
    assert!(roles.starts_with("1: Coding agent · For each change: Complete the task within its authority."), "{roles}");
}

#[test]
fn a_view_is_unknown_to_a_person_with_no_role_in_the_project() {
    const STRANGER: u64 = 9;
    let (mut domain, env) = way_view_fixture(Some(PROJECT_WAYS));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    view::read_as(
        &mut domain,
        &env,
        &mut decision,
        skein_lib::ReplyTo::new(Token::new(72)),
        PROJECT,
        b"way ship".as_slice().into(),
        0,
        copy_ways::Reader { party: STRANGER, kind: Kind::Person },
    );
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, false);
    let mut released = Queue::uncapped();
    crate::resume(&mut domain.journal, &mut released);
    let Some(crate::JournalOutput::Deliver(crate::Delivery::Read { answer, .. })) = released.pop() else {
        panic!("a refusal, not a view")
    };
    assert_eq!(answer, jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Unknown));
}

const STANDING_CHARTERS: u32 = 20;

/// A deployment of `STANDING_CHARTERS` configured charters, one reader and the stock chat, coding and status roles.
fn standing_fixture() -> (Domain, Env<Limits>) {
    let mut config = resume_fixture::config(7);
    let mut limits = resume_fixture::limits();
    limits.tasks.charters = STANDING_CHARTERS;
    limits.documents.executors = STANDING_CHARTERS;
    limits.authority.executors = STANDING_CHARTERS;
    limits.tasks.executor_kinds = STANDING_CHARTERS;
    let exemplar = config.core.defaults.charters[0].clone();
    config.core.defaults.charters = (1..=STANDING_CHARTERS)
        .map(|number| {
            let mut charter = exemplar.clone();
            charter.number = number;
            charter.policy.instructions = b"Keep this project's work in order. Read its records.".as_slice().into();
            charter
        })
        .collect();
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
    resume_fixture::root_with_records(config, &limits, &records)
}

/// The project's roles view: each card's charter number and name.
fn role_cards(domain: &mut Domain, env: &Env<Limits>) -> Vec<(u32, String, String)> {
    let ways::View::Roles(roles) = read_way_view(domain, env, b"roles") else { panic!("the roles view") };
    roles
        .iter()
        .map(|(number, card)| {
            (*number, String::from_utf8_lossy(&card.name).into_owned(), String::from_utf8_lossy(&card.who).into_owned())
        })
        .collect()
}

#[test]
fn roles_append_a_card_for_each_charter_with_a_live_standing_task_and_not_for_a_follow() {
    use temper_engine_domain_forge::settings::{
        Asked, Edit, Follow, FollowCheck, FollowOwner, FollowSource, FollowStart, FollowTarget, SizedValue, Value,
    };
    let (mut domain, env) = standing_fixture();
    let numbers = |cards: &[(u32, String, String)]| cards.iter().map(|(number, ..)| *number).collect::<Vec<_>>();
    let initial = role_cards(&mut domain, &env);
    assert_eq!(numbers(&initial), [1, 9], "the stock chat and status roles are there without a standing task");
    // A follow is a setting of the project, not a role of its own: only a live standing task makes a card.
    let follow = Follow {
        source: FollowSource {
            repository: skein_forge::api::Repository { forge: 1, repository: 3 },
            branch: b"main".as_slice().into(),
            paths: Box::new([]),
        },
        target: FollowTarget {
            repository: skein_forge::api::Repository { forge: 1, repository: 2 },
            branch: b"main".as_slice().into(),
        },
        owner: FollowOwner::Person(1),
        start: FollowStart::Owner,
        way: None,
        check: FollowCheck {
            workflow: b"tests.yml".as_slice().into(),
            artifact: b"results".as_slice().into(),
            format: temper_engine_domain_forge_tiers::Format::Lines,
        },
    };
    domain.forge.keep_settings(
        &env.with(env.limits.forge),
        2,
        None,
        &[Asked {
            kind: 12,
            scope: PROJECT,
            number: 1,
            edit: Edit::Set(SizedValue { size: 64, value: Value::Follow(follow) }),
        }],
        &mut Queue::uncapped(),
    );
    assert_eq!(role_cards(&mut domain, &env), initial);
    // Task numbers run against charter numbers: cards follow the charters, one for a charter however it was started.
    for (charter, task) in [(14, 3), (13, 4), (15, 5)] {
        domain.forge.remember_standing_task(PROJECT, charter, Some(task));
    }
    let cards = role_cards(&mut domain, &env);
    assert_eq!(numbers(&cards), [1, 9, 13, 14, 15]);
    assert_eq!(cards[2].1, "Standing role");
    assert_eq!(cards[2].2, "For each standing role: Keep this project's work in order.");
    domain.forge.remember_standing_task(PROJECT, 13, None);
    assert_eq!(numbers(&role_cards(&mut domain, &env)), [1, 9, 14, 15], "an ended role leaves its card");
}

#[test]
fn roles_have_room_for_every_configured_charter_not_just_sixteen_cards() {
    let (mut domain, env) = standing_fixture();
    for charter in 1..=STANDING_CHARTERS {
        domain.forge.remember_standing_task(PROJECT, charter, Some(u64::from(charter) + 10));
    }
    let mut numbers: Vec<_> = role_cards(&mut domain, &env).into_iter().map(|(number, ..)| number).collect();
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=STANDING_CHARTERS).collect::<Vec<_>>());
}

#[test]
fn a_home_without_ways_toml_offers_the_stock_catalogue_each_landing_on_the_own_branch() {
    let (mut domain, env) = way_view_fixture(Some(&[]));
    let panel = read_ways(&mut domain, &env, PROJECT, READER).expect("reader's ways document");
    let offered: Vec<_> = panel.offered.iter().map(|row| row.name.as_ref()).collect();
    assert_eq!(offered, [b"land".as_slice(), b"change", b"goal", b"milestone"]);
    for row in &panel.offered {
        let path = row.path.as_ref().expect("every stock way lands");
        assert_eq!(path.branch, panel.own.branch);
        assert_eq!(path.repository, panel.own.repository);
        assert!(!path.stops.is_empty());
        assert!(row.faults.is_empty());
    }
    // The gallery is drawn over the same project: one row per shipped entry, the stock goal on the own branch.
    assert_eq!(panel.gallery.len(), temper_protocol_ways::gallery().len());
    for (row, entry) in panel.gallery.iter().zip(temper_protocol_ways::gallery()) {
        assert_eq!(row.name.as_ref(), entry.name);
    }
    let goal = panel.gallery.iter().find(|row| row.name.as_ref() == b"goal").expect("stock goal in the gallery");
    let path = goal.path.as_ref().expect("stock goal path");
    assert_eq!((&path.repository, &path.branch), (&panel.own.repository, &panel.own.branch));
}

/// A run's `read_ways` call, as the engine answers it: the typed answer, from a task made under `file_root`'s
/// project and requested by `requester`, with `ancestor` as its requester task's own requester.
fn read_ways_call(
    requester: jig_domain_tasks::Party,
    ancestor: Option<jig_domain_tasks::Party>,
    read: crate::WaysRead,
) -> crate::WaysAnswer {
    use crate::route::host_route::{Flight, FlightRender};
    use jig_domain_contract::requests::Caller;
    const RIGHT: Token = Token::new(75);
    let (mut domain, env) = file_root();
    let mut authority = temper_engine_step_kit::assignment::held_assignment().run.authority;
    authority.tools = jig_domain_tasks::Tools(jig_domain_core::ToolFamilies::JIG.read.0);
    let task = crate::tests::make_task_with_budget(
        &mut domain,
        &env,
        None,
        jig_domain_tasks::Executor::Agent { charter: 1 },
        jig_domain_tasks::Party::Deployment { project: PROJECT },
        authority,
        1,
    );
    let mut context = test_access::core(&domain.engine).tasks.run_context(task).expect("the made task");
    let mut delegation = test_access::core(&domain.engine).tasks.delegation(task).expect("its delegation");
    delegation.project = PROJECT;
    delegation.requester = requester;
    if let Some(requester) = ancestor {
        let mut lineage = context.lineage.to_vec();
        lineage.push(jig_domain_contract::ops::AncestorContext {
            task: task.checked_add(1).expect("a lineage task number"),
            executor: jig_domain_tasks::Executor::Agent { charter: 1 },
            contract: jig_domain_tasks::Contract::Report { words: 32 },
            requester,
            work: None,
            flags: jig_domain_tasks::Flags::PLAIN,
        });
        context.lineage = lineage.into();
    }
    let caller = Caller {
        context,
        delegation,
        project_open: true,
        tools: jig_domain_tasks::Tools(0),
        tool_families: jig_domain_core::ToolFamilies::JIG,
        creating_offer: None,
        roster: jig_domain_contract::settings::Roster { scope: PROJECT, members: Box::new([]) },
        tail_priority: 0,
    };
    let key = crate::CallKey { task, attempt: 1, completion: 1, position: 0 };
    let flight = Flight::new(key, b"call".as_slice().into(), b"read_ways".as_slice().into(), FlightRender::Plain);
    domain.host_calls.begin_render(RIGHT, flight).expect("a render flight");
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    read_call(&mut domain, &env, &mut decision, skein_lib::ReplyTo::new(RIGHT), &caller, read, 0);
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, false);
    assert!(crate::commit(&mut domain.journal, &env.limits.journal).is_none(), "the ways read keeps no call record");
    let mut released = Queue::uncapped();
    crate::resume(&mut domain.journal, &mut released);
    let Some(crate::JournalOutput::Deliver(crate::Delivery::Host(delivery))) = released.pop() else {
        panic!("a host delivery")
    };
    let crate::HostDelivery::Ways { answer, .. } = *delivery else { panic!("a ways answer") };
    answer
}

#[test]
fn read_ways_reads_the_ways_for_the_person_a_run_serves_and_refuses_when_none_is_served() {
    use jig_domain_tasks::Party;
    for (requester, ancestor, served) in [
        (Party::Person(READER), None, true),
        // A goal's delegate is requested by the goal, whose requester is the person.
        (Party::Task(7), Some(Party::Person(READER)), true),
        (Party::Task(7), Some(Party::Task(8)), false),
        (Party::Deployment { project: PROJECT }, None, false),
    ] {
        let answer = read_ways_call(requester, ancestor, crate::WaysRead::Ways);
        match answer {
            crate::WaysAnswer::Ways(document) => {
                assert!(served, "{requester:?}");
                assert_eq!(document.project, PROJECT);
                assert!(document.own.stops.iter().any(|stop| stop.words.as_ref() == b"you ask"));
            }
            crate::WaysAnswer::Refused(words) => {
                assert!(!served, "{requester:?}");
                assert_eq!(words.as_ref(), b"read_ways: no person this run serves can read the project's ways");
            }
            other @ (crate::WaysAnswer::Copy { .. } | crate::WaysAnswer::Take(_)) => panic!("{requester:?}: {other:?}"),
        }
    }
}

#[test]
fn read_ways_copy_refuses_a_run_that_holds_no_copy() {
    let answer = read_ways_call(jig_domain_tasks::Party::Person(READER), None, crate::WaysRead::Copy);
    let crate::WaysAnswer::Refused(words) = answer else { panic!("a refusal: {answer:?}") };
    assert_eq!(words.as_ref(), b"read_ways: this task holds no copy");
}

#[test]
fn a_committed_settings_revision_marks_each_drawn_ways_and_a_roles_change_marks_its_projects() {
    use jig_domain_core::settings::Revision;
    let (mut domain, _env) = file_root();
    domain.ways_drawn.insert(PROJECT).expect("one drawn project");
    domain.ways_drawn.insert(PROJECT + 1).expect("another drawn project");
    let marked = |domain: &mut Domain| {
        let Some(crate::Work::Connector(_, Up::Requests(requests::Up::Marked { subjects }))) = domain.work.pop() else {
            panic!("the record marked no ways")
        };
        assert!(domain.work.is_empty(), "one mark for one record");
        subjects.as_slice().to_vec()
    };
    let subject = |project: u32| Token::new(ways::subject(project));
    // A settings revision changes every project's path: the document of each project drawn is marked.
    let head = test_access::core(&domain.engine).settings.current().newest_head().clone();
    let revision = Revision { head, items: Box::new([]), applications: Box::new([]) };
    saved(
        &mut domain,
        &core::Record::Core(core::CoreRecord::Settings(core::settings::Record::Revision { history: false, revision })),
    );
    let mut subjects = marked(&mut domain);
    subjects.sort();
    assert_eq!(subjects, [subject(PROJECT), subject(PROJECT + 1)]);
    // A person's role changing in a project marks that project's ways alone; another drawn project is not marked.
    let roles = core::Record::People(people::Stored::Roles { project: PROJECT, holdings: Box::new([]) });
    saved(&mut domain, &roles);
    assert_eq!(marked(&mut domain), [subject(PROJECT)]);
}
