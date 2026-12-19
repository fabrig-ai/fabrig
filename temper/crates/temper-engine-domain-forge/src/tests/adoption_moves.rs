//! Adoption and capability rules that once ran against the fake forge.
use super::*;
use skein_forge::api;

fn permission(permission: api::Permission) -> api::Answer {
    api::Answer::Permission(api::UserPermission { user: 1, login: Box::new([]), permission })
}

/// Whether the call reads what `name` says.
fn reads(op: &api::Op, name: &str) -> bool {
    match name {
        "permission" => matches!(op, api::Op::Read(api::Read::Permission { .. })),
        "branches" => matches!(op, api::Op::Read(api::Read::Branches { .. })),
        "settings" => matches!(op, api::Op::Read(api::Read::Settings)),
        "protection" => matches!(op, api::Op::Read(api::Read::Protection { .. })),
        "collaborators" => matches!(op, api::Op::Read(api::Read::Collaborators { page: 1 })),
        _ => false,
    }
}

fn saved_repository(requests: &[Request]) -> bool {
    for request in requests {
        if let Request::Save { record: Stored::Repository(_), .. } = request {
            return true;
        }
    }
    false
}

fn calls_made(requests: &[Request]) -> bool {
    for request in requests {
        if let Request::Call { .. } = request {
            return true;
        }
    }
    false
}

#[test]
fn an_existing_repository_is_adopted_after_its_permission_and_collaborators_are_read() {
    let mut d = domain();
    let request = Token::new(4);
    fixtures::begin_adoption(&mut d, request, fixtures::adoption());
    let human = api::Collaborator { user: 42, permission: api::Permission::Admin };
    let answers = [
        ("permission", Ok(permission(api::Permission::Write))),
        ("branches", Ok(api::Answer::Branches(Box::new([])))),
        ("settings", Ok(api::Answer::Settings(adopted().settings))),
        ("protection", Ok(api::Answer::Protection(None))),
        ("collaborators", Ok(api::Answer::Collaborators { collaborators: Box::new([human.clone()]), more: false })),
    ];
    let mut requests = Box::default();
    for (expected, answer) in answers {
        let (call, op) = fixtures::next_call(&mut d);
        assert!(reads(&op, expected), "the adoption's reads come in order: {expected} before {op:?}");
        requests = fixtures::answer(&mut d, call, answer);
    }
    let [.., Request::Adopted { reply_to, result: Ok(value) }] = requests.as_ref() else {
        panic!("adopted: {requests:?}")
    };
    assert_eq!(*reply_to, request);
    assert_eq!(value.repository.project, 5);
    assert_eq!(value.collaborators.as_ref(), core::slice::from_ref(&human));
    assert_eq!(d.repository(REPO), Some(&value.repository));
    assert!(saved_repository(&requests), "the adopted repository is kept");
}

fn context_domain() -> Domain {
    let mut d = fixtures::adopted_domain();
    d.repositories.get_mut(&REPO).expect("adopted repository").role = Role::Context;
    d
}

fn status_entry(number: u64, task: u64) -> skein_forge_client::Entry {
    skein_forge_client::Entry {
        effect: skein_forge_client::Effect {
            write: api::Write::Status {
                commit: fixtures::HEAD,
                context: Box::from(&b"build"[..]),
                check: api::Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            },
            condition: skein_forge_client::Condition::None,
        },
        ..refusals::entry(number)
    }
    .for_task(task)
}

trait ForTask {
    fn for_task(self, task: u64) -> Self;
}

impl ForTask for skein_forge_client::Entry {
    fn for_task(mut self, task: u64) -> Self {
        self.task = task;
        self
    }
}

#[test]
fn a_context_repository_cannot_receive_a_write() {
    let mut d = context_domain();
    let refused = outputs(&mut d, Event::Enqueue { entry: status_entry(1, 9) });
    assert!(refused.contains(&Request::Refused { task: 9 }), "{refused:?}");
    assert!(!d.entries.contains_key(&1), "a refused write is never kept");
    outputs(&mut d, Event::Committed { entry: 1 });
    assert!(!calls_made(&ready(&mut d)), "a context repository gets no provider call");
}

#[test]
fn a_permission_refusal_rereads_capabilities_and_narrows_later_writes() {
    let mut d = fixtures::adopted_domain();
    outputs(&mut d, Event::Enqueue { entry: status_entry(1, 9) });
    outputs(&mut d, Event::Committed { entry: 1 });
    // The client searches for the write's earlier making before sending it.
    fixtures::answer_next(
        &mut d,
        Ok(api::Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }),
    );
    let (call, op) = fixtures::next_call(&mut d);
    assert!(matches!(op, api::Op::Write(api::Write::Status { .. })), "{op:?}");
    let failed = fixtures::answer(&mut d, call, Err(api::Error::Forbidden));
    let mut told = false;
    for request in &failed {
        if let Request::Outcome { outcome: skein_forge_client::Outcome::Failed(api::Error::Forbidden), .. } = request {
            told = true;
        }
    }
    assert!(told, "{failed:?}");
    // The refusal first drops every kind, then rereads permission, settings and protection.
    assert!(!d.repository(REPO).expect("repository").kinds.read);
    for (expected, answer) in [
        ("permission", Ok(permission(api::Permission::Read))),
        ("settings", Ok(api::Answer::Settings(adopted().settings))),
        ("protection", Ok(api::Answer::Protection(None))),
    ] {
        let (call, op) = fixtures::next_call(&mut d);
        assert!(reads(&op, expected), "a capability refresh reads {expected}: {op:?}");
        fixtures::answer(&mut d, call, answer);
    }
    let kinds = d.repository(REPO).expect("repository").kinds;
    assert!(kinds.read);
    assert!(!kinds.issue && !kinds.push && !kinds.land);
    // The refresh itself goes on to reread the workflows: those calls are its own.
    ready(&mut d);
    let refused = outputs(&mut d, Event::Enqueue { entry: status_entry(2, 9) });
    assert!(refused.contains(&Request::Refused { task: 9 }), "{refused:?}");
    assert!(!calls_made(&ready(&mut d)), "later writes are refused before any provider call");
}
