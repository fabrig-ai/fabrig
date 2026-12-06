//! The root's person reads, including handoffs and delivery (domain/agent/ask-temper.md, 1).

use jig_domain_core::engine::host::Assemble;
use jig_domain_core::test_access;
use jig_domain_core::{
    documents as d,
    reads::{Answer, Read, Why},
};
use skein_lib::{List, Token};
use temper_engine_step_kit::see::question_page;

fn chat(requester: jig_domain_tasks::Party) -> (crate::Domain, skein_lib::Env<crate::Limits>, crate::CallKey) {
    use jig_domain_core::Record as CoreRecord;
    use jig_domain_people as people;
    use jig_domain_tasks as tasks;
    let (domain, env, number) = super::live_task(None, tasks::Executor::Procedure { connector: 0, code: 1 });
    let mut row = test_access::core(&domain.engine).tasks.task(number).unwrap().clone();
    row.requester = requester;
    let ledger = *test_access::core(&domain.engine).tasks.funding(row.funder).unwrap();
    let parent = if let tasks::Party::Task(number) = requester {
        let mut parent = row.clone();
        parent.number = number;
        parent.root = number;
        parent.requester = tasks::Party::Deployment { project: 1 };
        parent.delegates = Box::new([row.number]);
        parent.made = 2;
        row.root = number;
        row.depth = 1;
        Some(parent)
    } else {
        None
    };
    let mut records = List::uncapped();
    for record in [
        crate::Record::Core(CoreRecord::Tasks(tasks::Stored::Live(Box::new(row)))),
        crate::Record::Core(CoreRecord::Tasks(tasks::Stored::Ledger(ledger))),
        crate::Record::Core(CoreRecord::People(people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
                login: b"reader".as_slice().into(),
                name: b"Reader".as_slice().into(),
            },
        })),
        crate::Record::Core(CoreRecord::People(people::Stored::Person {
            number: 2,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: b"other".as_slice().into() },
                login: b"other".as_slice().into(),
                name: Box::new([]),
            },
        })),
        crate::Record::Core(CoreRecord::People(people::Stored::Roles {
            project: 1,
            holdings: Box::new([
                people::Holding { person: 1, role: people::Role::Owner },
                people::Holding { person: 2, role: people::Role::Observer },
            ]),
        })),
    ] {
        records.push(record).unwrap();
    }
    if let Some(parent) = parent {
        records.push(crate::Record::Core(CoreRecord::Tasks(tasks::Stored::Live(Box::new(parent))))).unwrap();
    }
    let (mut domain, env) =
        super::resume_fixture::root_with_records(super::resume_fixture::config(7), &env.limits, records.as_slice());
    let key = crate::CallKey { task: number, attempt: 1, completion: 2, position: 3 };
    let mut flight = crate::route::host_route::Flight::new(
        key,
        b"read".as_slice().into(),
        b"see".as_slice().into(),
        crate::route::host_route::FlightRender::Plain,
    );
    flight.project = Some(1);
    flight.requester = Some(requester);
    domain.host_calls.begin_render(Token::new(90), flight).unwrap();
    (domain, env, key)
}

fn take_read(domain: &mut crate::Domain, key: crate::CallKey) -> Read {
    let Some(crate::Work::Engine(jig_domain_core::Event::Hosting(jig_domain_core::engine::host::Hosting::Read {
        reader:
            jig_domain_core::reads::Reader::Run { to, key: actual, standing: jig_domain_core::reads::Standing::Requester },
        read,
    }))) = domain.work.pop()
    else {
        panic!("the flight asks one read as the requester");
    };
    assert_eq!(to, skein_lib::ReplyTo::new(Token::new(90)));
    assert_eq!(actual, key);
    assert!(domain.work.is_empty());
    read
}

fn person_now(
    domain: &mut crate::Domain,
    env: &skein_lib::Env<crate::Limits>,
    decision: &mut crate::Decision,
    key: crate::CallKey,
    answer: Answer,
) {
    let mut out = skein_lib::Queue::uncapped();
    out.push(jig_domain_core::Request::Now(jig_domain_core::engine::Peer::Hosting(Assemble::Read {
        kind: jig_domain_core::reads::RunReadKind::Requester,
        to: skein_lib::ReplyTo::new(Token::new(90)),
        key,
        answer: Box::new(answer),
        settings: None,
    })));
    crate::tests::route_requests_for_test(domain, env, decision, out);
}

fn delivered(
    domain: &mut crate::Domain,
    env: &skein_lib::Env<crate::Limits>,
    mut decision: crate::Decision,
    line: &[u8],
    expected_page: Option<crate::SeePage>,
) -> crate::SeeAnswer {
    let mut out = skein_lib::Queue::uncapped();
    crate::route::route_into(domain, env, &mut decision);
    crate::domain::close(domain, env, decision, &mut out);
    crate::release(domain, env, &mut out);
    crate::release(domain, env, &mut out);
    let mut delivered = None;
    for _ in 0..out.len() {
        let request = out.pop().unwrap();
        if let crate::Request::Worker(crate::WorkerRequest::Deliver(crate::Delivery::Host(host))) = request {
            let crate::HostDelivery::See { to, line: actual, from, page, answer } = *host else {
                panic!("see delivery")
            };
            assert_eq!(to, skein_lib::ReplyTo::new(Token::new(90)));
            assert_eq!(actual.as_ref(), line);
            assert_eq!(from, 17);
            assert_eq!(page, expected_page);
            assert!(delivered.is_none(), "one terminal delivery");
            delivered = Some(*answer);
        }
    }
    delivered.expect("one terminal delivery")
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table checks the flight's core and application handoffs through delivery"
)]
fn person_flights_route_core_and_forge_answers_with_names_and_refusals() {
    use crate::{SeeAnswer, SeeName, SeeNames, SeeNotRead, SeePerson, SeeRead};
    use jig_domain_tasks::Party;
    use skein_lib::{Queue, ReplyTo};
    for (line, requester, why) in [
        ("me", Party::Task(9), Some(Why::Unknown)),
        ("me", Party::Deployment { project: 1 }, Some(Why::Unknown)),
        ("me", Party::Person(1), Some(Why::Unknown)),
        ("project", Party::Person(1), Some(Why::Busy)),
        ("me", Party::Person(1), None),
        ("inbox", Party::Person(1), None),
        ("changes", Party::Person(1), None),
        ("change 99", Party::Person(1), None),
    ] {
        let (mut domain, env, key) = chat(requester);
        let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
        crate::route::see::call(
            &mut domain,
            &env,
            &mut decision,
            ReplyTo::new(Token::new(90)),
            line.as_bytes().into(),
            17,
            None,
        );
        let read = take_read(&mut domain, key);
        if let Some(why) = why {
            person_now(&mut domain, &env, &mut decision, key, Answer::None(why));
            assert!(domain.work.is_empty(), "a refused first read stops");
            assert_eq!(
                delivered(&mut domain, &env, decision, line.as_bytes(), None),
                SeeAnswer::NotRead(if why == Why::Busy {
                    SeeNotRead::Busy
                } else {
                    match requester {
                        Party::Task(_) | Party::Deployment { .. } => SeeNotRead::NoPerson,
                        Party::Person(_) => SeeNotRead::Unknown,
                    }
                })
            );
            continue;
        }
        let expected = if line == "me" {
            assert_eq!(read, Read::Project { project: 1 });
            let mut document = d::make(
                test_access::core(&domain.engine),
                &crate::limits::core_limits(&env.limits),
                1,
                &d::Subject::Project { project: 1 },
                &d::Window { rows: 0, after: None },
                env.wall,
            )
            .unwrap();
            let d::Document::Project(project) = &mut document else { panic!("project document") };
            project.name.bytes = b"Project from read".as_slice().into();
            let project = Answer::Document(Box::new(document));
            person_now(&mut domain, &env, &mut decision, key, project.clone());
            assert_eq!(
                take_read(&mut domain, key),
                Read::Inbox {
                    group: jig_domain_core::reads::Group::Needs,
                    filter: jig_domain_core::reads::Filter { project: Some(1), goal: None },
                    from: None,
                }
            );
            person_now(&mut domain, &env, &mut decision, key, Answer::None(Why::Busy));
            SeeAnswer::Person(Box::new(SeePerson {
                read: SeeRead::Me { person: 1, project, needs: Answer::None(Why::Busy), words: Box::new([]) },
                names: SeeNames {
                    project: SeeName { number: 1, name: b"Project from read".as_slice().into() },
                    people: Box::new([
                        SeeName { number: 1, name: b"Reader".as_slice().into() },
                        SeeName { number: 2, name: b"other".as_slice().into() },
                    ]),
                    charters: Box::new([SeeName { number: 1, name: Box::new([]) }]),
                },
            }))
        } else if line == "inbox" {
            use crate::SeeWords;
            assert_eq!(
                read,
                Read::Inbox {
                    group: jig_domain_core::reads::Group::Needs,
                    filter: jig_domain_core::reads::Filter { project: Some(1), goal: None },
                    from: None,
                }
            );
            let needs = question_page();
            person_now(&mut domain, &env, &mut decision, key, needs.clone());
            for (task, message) in [(41, 9), (42, 3)] {
                assert_eq!(take_read(&mut domain, key), Read::Question { task, message });
                person_now(&mut domain, &env, &mut decision, key, Answer::None(Why::Unknown));
            }
            SeeAnswer::Person(Box::new(SeePerson {
                read: SeeRead::Inbox {
                    needs,
                    words: Box::new([
                        SeeWords { task: 41, message: 9, words: Answer::None(Why::Unknown) },
                        SeeWords { task: 42, message: 3, words: Answer::None(Why::Unknown) },
                    ]),
                },
                names: SeeNames {
                    project: SeeName { number: 1, name: b"project-1".as_slice().into() },
                    people: Box::new([
                        SeeName { number: 1, name: b"Reader".as_slice().into() },
                        SeeName { number: 2, name: b"other".as_slice().into() },
                    ]),
                    charters: Box::new([SeeName { number: 1, name: Box::new([]) }]),
                },
            }))
        } else {
            let Read::Application { scope, connector, read, window } = read else { panic!("application read") };
            let expected_document = domain.forge.document(read.raw(), scope, 1, env.wall, &env.limits.forge);
            let mut requests = Queue::uncapped();
            requests.push(jig_domain_core::Request::Ask(
                jig_domain_contract::Connector(connector),
                jig_domain_contract::Ask::Parts(jig_domain_contract::parts::Ask::Read {
                    reply: ReplyTo::new(Token::new(90)),
                    scope,
                    read,
                    party: 1,
                    window,
                }),
            ));
            crate::tests::route_requests_for_test(&mut domain, &env, &mut decision, requests);
            if line == "change 99" {
                assert!(expected_document.is_none());
                SeeAnswer::NotRead(SeeNotRead::Unknown)
            } else {
                let Read::Application { read, .. } = take_read(&mut domain, key) else {
                    panic!("second application read")
                };
                assert_eq!(read, Token::new(temper_engine_domain_forge::landings_subject(1, false)));
                person_now(&mut domain, &env, &mut decision, key, Answer::None(Why::Busy));
                SeeAnswer::Person(Box::new(SeePerson {
                    read: SeeRead::Changes {
                        changes: match expected_document {
                            Some(document) => Some(Box::new(document)),
                            None => None,
                        },
                        landings: None,
                    },
                    names: SeeNames {
                        project: SeeName { number: 1, name: b"project-1".as_slice().into() },
                        people: Box::new([
                            SeeName { number: 1, name: b"Reader".as_slice().into() },
                            SeeName { number: 2, name: b"other".as_slice().into() },
                        ]),
                        charters: Box::new([SeeName { number: 1, name: Box::new([]) }]),
                    },
                }))
            }
        };
        assert_eq!(delivered(&mut domain, &env, decision, line.as_bytes(), None), expected, "{line}");
        assert!(domain.work.is_empty(), "the final read makes no further work");
    }
}

#[test]
fn an_ended_goal_page_keeps_its_query_and_reports_a_gone_page() {
    use crate::{SeeAnswer, SeeGroup, SeeNotRead, SeePage};
    use jig_domain_core::reads::{Cursor, Scope};
    use skein_lib::ReplyTo;
    let (mut domain, env, key) = chat(jig_domain_tasks::Party::Person(1));
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let query = d::TaskQuery {
        project: Some(1),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: Some(d::PhaseClass::Ended),
        executor: None,
        tracked: Some(true),
        work_roots: false,
        order: d::QueryOrder::Ended,
        parts: List::uncapped(),
    };
    let line = b"goals ended";
    let cursor = Cursor::Store { scope: Scope::Tasks { query: query.clone() }, after: None };
    let page = SeePage { group: SeeGroup::Ended, cursor: cursor.clone() };
    crate::route::see::call(
        &mut domain,
        &env,
        &mut decision,
        ReplyTo::new(Token::new(90)),
        line.as_slice().into(),
        17,
        Some(page.clone()),
    );
    assert_eq!(take_read(&mut domain, key), Read::Tasks { query, live: None, ended: Some(cursor) });
    person_now(&mut domain, &env, &mut decision, key, Answer::None(Why::Unknown));
    assert!(domain.work.is_empty(), "a gone page does not read notes or names");
    assert_eq!(delivered(&mut domain, &env, decision, line, Some(page)), SeeAnswer::NotRead(SeeNotRead::PageGone));
}

#[test]
fn inbox_and_activity_pages_reach_only_their_own_requester_read() {
    use crate::{SeeAnswer, SeeGroup, SeeNotRead, SeePage};
    use jig_domain_core::reads::{Cursor, Filter, Group, Position, Scope};
    use skein_lib::ReplyTo;
    let needs = |project, group| Cursor::Live {
        scope: Scope::Inbox { group, filter: Filter { project: Some(project), goal: None } },
        after: d::Cursor::Inbox { at: None, task: 41, object: d::InboxObject::Question { message: 9 } },
        store_after: None,
    };
    let activity = |task| Cursor::Store {
        scope: Scope::Activity { task },
        after: Some(Position::Owner(jig_domain_core::Key::Tasks(jig_domain_tasks::Key::Activity {
            task,
            position: 13,
        }))),
    };
    let project_needs = needs(1, Group::Needs);
    let task_activity = activity(41);
    for (line, group, cursor, expected) in [
        (
            b"inbox".as_slice(),
            SeeGroup::Needs,
            project_needs.clone(),
            Some(Read::Inbox {
                group: Group::Needs,
                filter: Filter { project: Some(1), goal: None },
                from: Some(project_needs.clone()),
            }),
        ),
        (b"inbox", SeeGroup::Needs, needs(2, Group::Needs), None),
        (b"inbox", SeeGroup::Needs, needs(1, Group::Questions), None),
        (b"me", SeeGroup::Needs, project_needs, None),
        (
            b"task 41 activity",
            SeeGroup::Activity,
            task_activity.clone(),
            Some(Read::Activity { task: 41, before: Some(task_activity.clone()) }),
        ),
        (b"task 41 activity", SeeGroup::Activity, activity(42), None),
        (b"task 41 tree", SeeGroup::Activity, task_activity, None),
    ] {
        let (mut domain, env, key) = chat(jig_domain_tasks::Party::Person(1));
        let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
        let page = SeePage { group, cursor };
        crate::route::see::call(
            &mut domain,
            &env,
            &mut decision,
            ReplyTo::new(Token::new(90)),
            line.into(),
            17,
            Some(page.clone()),
        );
        let (page, answer) = if let Some(expected) = expected {
            assert_eq!(take_read(&mut domain, key), expected);
            person_now(&mut domain, &env, &mut decision, key, Answer::None(Why::Unknown));
            (Some(page), SeeAnswer::NotRead(SeeNotRead::PageGone))
        } else {
            (None, SeeAnswer::Unknown)
        };
        assert!(domain.work.is_empty(), "a refused page must not read further");
        assert_eq!(delivered(&mut domain, &env, decision, line, page), answer);
    }
}
