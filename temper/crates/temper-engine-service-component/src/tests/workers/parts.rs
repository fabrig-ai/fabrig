//! Workspace and terminal parts through both services' production routes.
use super::fixtures;
use jig_domain_host as host;
use skein_lib::{Time, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_worker_domain::wire as worker;
use temper_worker_service::worker_route;

fn assigned(assignment: engine::Assignment) -> (host::Assignment, Box<[jig_protocol_worker_wire::Part]>) {
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let event = crate::assignment::down(
        fixtures::fit_assignment(assignment, Box::new([]), &settings),
        &fixtures::forge_table(&fixtures::forges()),
        &encoding,
        fixtures::assignment_limits(&settings),
        &fixtures::values_with_identity(1, b"forge-token-1234"),
        Token::new(8),
        Time::ZERO,
    )
    .expect("assignment encodes");
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment }, parts, .. } = event
    else {
        panic!("assignment down");
    };
    (assignment, parts)
}

#[test]
fn a_writable_copy_reaches_the_workers_shared_workspace_with_both_leases() {
    const COPY: &[u8] = b"temper/7/p7";
    const OFFER: &[u8] = b"temper/7/o7";
    const COPY_HEAD: [u8; 32] = [2; 32];
    const OFFER_HEAD: [u8; 32] = [3; 32];
    const ONTO: [u8; 32] = [4; 32];
    let mut repo = fixtures::repository(7, b"acme", b"home");
    repo.start = engine::ForgeStart::Replay { branch: COPY.into(), from: OFFER_HEAD, onto: ONTO };
    repo.push = Some(COPY.into());
    repo.save = Some(COPY.into());
    repo.expected = None;
    repo.landing = None;
    repo.copy = Some(Box::new(forge::workspace::CopyCheckout {
        copy_head: COPY_HEAD,
        offer: OFFER.into(),
        offer_head: OFFER_HEAD,
        due: Some(forge::CopyDue::Replay { from: OFFER_HEAD, onto: ONTO }),
    }));
    let mut run = fixtures::assignment_with(repo);
    run.run.policy.resume = false;
    let (assignment, parts) = assigned(run);
    let workspace = worker_route::items(&assignment, &parts, &fixtures::wire_limits()).expect("worker reads Items");
    let [repo] = workspace.repositories.as_ref() else { panic!("one copy") };
    assert!(repo.copy && repo.admit);
    assert_eq!(repo.save.as_deref(), Some(COPY));
    assert_eq!(repo.qualified.as_deref(), Some("acme/home"));
    assert_eq!(repo.start, worker::Start::Replay { branch: COPY.into(), from: OFFER_HEAD, onto: ONTO });
    let worker::Access::Writable { push, expected, offer, .. } = &repo.access else { panic!("writable copy") };
    assert_eq!(push.as_ref(), COPY);
    assert_eq!(*expected, Some(COPY_HEAD));
    assert_eq!(*offer, Some(worker::Target { branch: OFFER.into(), expected: Some(OFFER_HEAD) }));
}

#[test]
fn an_empty_run_workspace_sends_only_the_mode_when_confined() {
    for confined in [false, true] {
        let mut run = fixtures::assignment_with(fixtures::repository(7, b"acme", b"home"));
        run.workspace = engine::ForgeWorkspace::default();
        run.confined = confined;
        let (assignment, parts) = assigned(run);
        assert_eq!(assignment.assignment.workspace.is_some(), confined);
        assert_eq!(parts.len(), usize::from(confined));
        let workspace = worker_route::items(&assignment, &parts, &fixtures::wire_limits()).expect("worker reads mode");
        assert_eq!(workspace.confined, confined);
        assert!(workspace.repositories.is_empty() && workspace.documents.is_none() && workspace.files.is_none());
    }
}

#[test]
fn a_documents_only_saved_part_preserves_the_engines_prior_saved_tags() {
    const DOCUMENT_HEAD: [u8; 32] = [8; 32];
    const SAVED: Token = Token::new(7);
    let up = fixtures::answer(host::Ending::Parked { work: host::Work { left: None, saved: Some(SAVED) } });
    let host::LinkUp::Answer { answer, .. } = &up else { panic!("run answer") };
    let limits = fixtures::wire_limits();
    for (documents, expected) in [
        (None, engine::Parts { saved: Some(Box::new([])), ..engine::Parts::none() }),
        (
            Some(Box::new(worker::Landing::Landed { commit: DOCUMENT_HEAD })),
            engine::Parts {
                documents: Some(Box::new(forge::CopyLanding::Landed { commit: DOCUMENT_HEAD })),
                ..engine::Parts::none()
            },
        ),
    ] {
        let report = worker::Work {
            landed: Box::new([]),
            // Neither report has repository rows. Only the bare empty save clears the old tags.
            saved: if documents.is_none() { Some(Box::new([])) } else { None },
            documents,
            replayed: Box::new([]),
            unhanded: Box::new([]),
            unhanded_more: 0,
        };
        let encoded = worker_route::answer_parts(answer, &report, None);
        let [part] = encoded.as_ref() else { panic!("one Saved part") };
        assert_eq!(part.token, SAVED);
        let reduced = crate::workers::parts(&up, &encoded, &limits).expect("engine reads the worker's Saved part");
        assert_eq!(reduced, expected);
    }
}
