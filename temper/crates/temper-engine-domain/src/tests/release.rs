//! Project release answers cross the journal barrier
//! (jig/docs/design/domain/people/acts.md, 2; temper/docs/design/domain/forge/adoption-connection.md, 1).
use super::*;
use jig_domain_contract::{Ask, Connector, Up, lifecycle, requests};
use temper_engine_domain_forge as forge;

#[test]
fn release_answers_project_released_after_its_commit() {
    let (mut domain, env) = resume_fixture::root();
    let connector = domain.config.forge_connector;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let mut requests = Queue::uncapped();
    requests.push(jig_domain_core::Request::Ask {
        connector,
        ask: jig_domain_core::Ask::Connector(Ask::Lifecycle(lifecycle::Ask::ReleaseProject { project: 1 })),
    });
    crate::route::route_core_requests(&mut domain, &env, &mut decision, requests);
    let Some(crate::Work::Forge(forge::Event::Ask(Ask::Lifecycle(lifecycle::Ask::ReleaseProject { project: 1 })))) =
        domain.work.pop()
    else {
        panic!("release reaches the forge");
    };
    let mut child = Queue::uncapped();
    let repository = skein_forge::api::Repository { forge: 1, repository: 2 };
    child.push(forge::Request::Erase { key: forge::Key::Repository(repository) });
    child.push(forge::Request::Up(Up::Lifecycle(lifecycle::Up::Released { project: 1 })));
    crate::route::forge_route::outputs(&mut domain, &env, &mut decision, &mut child);
    // Ways invalidation may ask for a document whose delivery shares this barrier.
    while let Some(work) = domain.work.pop() {
        let crate::Work::Connector(Connector(owner), Up::Requests(requests::Up::Marked { subjects })) = work else {
            panic!("only the ways mark may reach the core before commit");
        };
        assert_eq!(owner, connector);
        assert_eq!(subjects.as_slice(), [Token::new(crate::ways::subject(1))]);
    }
    accept_routed(&mut domain.journal, &mut domain.engine.core_mut().counters, &env.limits.journal, decision, true)
        .unwrap();
    let Some(Output::Commit { number, writes }) = crate::decision::commit(&mut domain.journal, &env.limits.journal)
    else {
        panic!("release erasures commit");
    };
    assert!(writes.contains(&Write::Erase(Key::Forge(forge::Key::Repository(repository)))));
    let mut out = Queue::uncapped();
    release_ready(&mut domain.journal, &mut out);
    assert!(out.is_empty(), "release waits for durability");
    mark_committed(&mut domain.journal, number);
    release_ready(&mut domain.journal, &mut out);
    let Some(Output::Deliver(delivery)) = out.pop() else {
        panic!("committed release answers");
    };
    assert_eq!(delivery, Delivery::ProjectReleased { connector, project: 1 });
    let crate::Request::ToChild(released) = crate::boundary::delivery_output(delivery) else {
        panic!("release returns to the core");
    };
    crate::try_step(&mut domain, &env, crate::Event::Released(released)).unwrap();
}
