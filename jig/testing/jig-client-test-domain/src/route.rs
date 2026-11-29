//! Exhaustive wrapping and synchronous hand-offs. The root never interprets
//! child answers or application documents (client/domain/root.md, section 5).
use crate::{
    Action, Address, Domain, Event, Fact, Limits, Place, Request, first,
    store::{Key, Record},
};
use skein_lib::{Env, List, Queue};

fn first_env(env: &Env<Limits>) -> Env<first::Limits> {
    env.with(env.limits.first)
}
pub(crate) fn jig(root: &mut Domain, env: &Env<Limits>, event: jig_client_view::Event, out: &mut Queue<Request>) {
    let mut child = Queue::uncapped();
    root.jig.step(env.now, env.wall, &root.client, event, &mut child);
    route_jig(root, env, &mut child, out);
}
pub(crate) fn first(root: &mut Domain, env: &Env<Limits>, event: first::Event, out: &mut Queue<Request>) {
    let mut child = Queue::uncapped();
    first::step(&mut root.first, &first_env(env), event, &mut child);
    route_first(root, env, &mut child, out);
}
pub(crate) fn event(root: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    match event {
        Event::Start { address, kept, offset: _ } => {
            let mut jig_kept = List::with_capacity(env.limits.client.domain.records);
            let mut bytes = List::with_capacity(env.limits.client.domain.requests.requests.saturating_add(1));
            let mut records = List::with_capacity(env.limits.client.domain.requests.requests);
            for record in kept.into_boxed() {
                match record {
                    Record::Jig(record) => {
                        if jig_kept.push(record).is_err() {
                            out.push(Request::Fact { fact: Fact::InvalidRecord });
                        }
                    }
                    Record::First(record) => first(root, env, first::Event::Restore { record }, out),
                    Record::Client(record) => {
                        bytes.push(record).expect("bounded client records");
                    }
                    Record::Unlinked(record) => {
                        records.push(record).expect("bounded unlinked records");
                    }
                }
            }
            let jig_address = match address {
                Address::Jig(address) => address,
                Address::First(_) => jig_client_view::address::Address::Inbox { project: None },
            };
            let mut child = Queue::uncapped();
            root.jig.step(
                env.now,
                env.wall,
                &root.client,
                jig_client_view::Event::Start {
                    place: jig_client_view::address::Place::Jig(jig_address),
                    records: jig_kept,
                    seed: root.salt,
                },
                &mut child,
            );
            let event = if root.unlinked {
                jig_client::Event::StartUnlinked { kept: records }
            } else {
                jig_client::Event::Start { kept: bytes }
            };
            client(root, env, event, out);
            route_jig(root, env, &mut child, out);
            told(root, env, jig_client::Told::Link { link: root.client.link().state }, out);
            match address {
                Address::Jig(_) => first(root, env, first::Event::Left, out),
                Address::First(address) => went(root, env, Place::Address(Address::First(address)), out),
            }
        }
        Event::Went { place } => went(root, env, place, out),
        Event::Act { action } => match action {
            Action::SignIn => out.push(Request::SignIn { provider: 1 }),
            Action::Jig(act) => jig(root, env, jig_client_view::Event::Act { action: act }, out),
            Action::First(act) => first(root, env, first::Event::Act { act }, out),
        },
        Event::Client { event } => client(root, env, event, out),
        Event::Jig(event) => jig(root, env, event, out),
        Event::First(event) => first(root, env, event, out),
        Event::SignedOut => client(root, env, jig_client::Event::Up { up: jig_client::Up::SignedOut }, out),
    }
}
fn went(root: &mut Domain, env: &Env<Limits>, place: Place, out: &mut Queue<Request>) {
    match place {
        Place::Address(Address::Jig(address)) => {
            first(root, env, first::Event::Left, out);
            jig(root, env, jig_client_view::Event::Went { place: jig_client_view::address::Place::Jig(address) }, out);
        }
        Place::Address(Address::First(address)) => {
            jig(root, env, jig_client_view::Event::Left, out);
            first(root, env, first::Event::Went { address }, out);
        }
        Place::Missing => {
            first(root, env, first::Event::Left, out);
            jig(root, env, jig_client_view::Event::Went { place: jig_client_view::address::Place::Missing }, out);
        }
    }
}
pub(crate) fn route_jig(
    root: &mut Domain,
    env: &Env<Limits>,
    child: &mut Queue<jig_client_view::Request>,
    out: &mut Queue<Request>,
) {
    for _ in 0..child.len() {
        let request = child.pop().expect("counted jig output");
        match request {
            jig_client_view::Request::Client { mut asked } => {
                if root.plain_result_tasks
                    && let jig_client::Event::Send { request: jig_client::Ask::Jig(ask), .. } = &mut asked
                    && let jig_client::contract::Ask::Create { tasks, .. } = ask.as_mut()
                {
                    for task in tasks.iter_mut() {
                        if task.flags.ended_by == jig_client::contract::EndedBy::Result {
                            task.flags.conversation = false;
                        }
                    }
                }
                client(root, env, asked, out);
            }
            jig_client_view::Request::Show { place, how } => match place {
                jig_client_view::address::Place::Jig(address) => out.push(Request::Show {
                    address: Address::Jig(address),
                    replace: how == jig_client_view::How::Replace,
                }),
                jig_client_view::address::Place::Elsewhere | jig_client_view::address::Place::Missing => {}
            },
            jig_client_view::Request::Save { records } => {
                for record in records.into_boxed() {
                    out.push(Request::Save { record: Record::Jig(record) });
                }
            }
            jig_client_view::Request::Erase { records } => {
                for key in records.into_boxed() {
                    out.push(Request::Erase { key: Key::Jig(key) });
                }
            }
            jig_client_view::Request::ShowPart { part, scope } => {
                crate::parts::show(root, env, part, scope, out);
            }
            jig_client_view::Request::PartsLeft => {
                first(root, env, first::Event::PartsLeft, out);
                root.second.left();
            }
        }
    }
}
pub(crate) fn route_first(
    root: &mut Domain,
    env: &Env<Limits>,
    child: &mut Queue<first::Request>,
    out: &mut Queue<Request>,
) {
    for _ in 0..child.len() {
        match child.pop().expect("counted first output") {
            first::Request::Client { asked } => client(root, env, asked, out),
            first::Request::Show { address } => {
                out.push(Request::Show { address: Address::First(address), replace: false });
            }
            first::Request::Save { record } => out.push(Request::Save { record: Record::First(record) }),
            first::Request::Send { request, ask, .. } => {
                crate::family::client::send(root, env, request, &ask, out);
            }
            first::Request::Out(first::Out::Fact { fact: first::Fact::SignedOut }) => {
                client(root, env, jig_client::Event::Up { up: jig_client::Up::SignedOut }, out);
            }
            first::Request::Out(value) => crate::family::client::asked(root, env, value, out),
            first::Request::Named { objects, sections } => {
                jig(root, env, jig_client_view::Event::Named { objects, sections }, out);
            }
        }
    }
}
pub(crate) fn client(root: &mut Domain, env: &Env<Limits>, event: jig_client::Event, out: &mut Queue<Request>) {
    let mut child = Queue::uncapped();
    let mut unlinked = Queue::uncapped();
    if root.unlinked {
        root.client.step_unlinked(env.now, env.wall, event, &mut unlinked);
        route_unlinked(root, env, &mut unlinked, out);
    } else {
        root.client.step(env.now, env.wall, event, &mut child);
        route_client(root, env, &mut child, out);
    }
}
pub(crate) fn route_client(
    root: &mut Domain,
    env: &Env<Limits>,
    child: &mut Queue<jig_client::Request>,
    out: &mut Queue<Request>,
) {
    while let Some(request) = child.pop() {
        match request {
            jig_client::Request::Told { told: value } => told(root, env, value, out),
            jig_client::Request::Save { records } => {
                for record in records.into_boxed() {
                    out.push(Request::Save { record: Record::Client(record) });
                }
            }
            jig_client::Request::Erase { records } => {
                for key in records.into_boxed() {
                    out.push(Request::Erase { key: Key::Client(key) });
                }
            }
            request @ (jig_client::Request::Exchange { .. }
            | jig_client::Request::OpenStream { .. }
            | jig_client::Request::CloseStream
            | jig_client::Request::AskedLink(_)
            | jig_client::Request::Approval(_)
            | jig_client::Request::Authorized(_)
            | jig_client::Request::ServiceCredential { .. }) => out.push(Request::Client { request }),
        }
    }
}
pub(crate) fn route_unlinked(
    root: &mut Domain,
    env: &Env<Limits>,
    child: &mut Queue<jig_client::UnlinkedRequest>,
    out: &mut Queue<Request>,
) {
    while let Some(request) = child.pop() {
        match request {
            jig_client::UnlinkedRequest::Told { told: value } => told(root, env, value, out),
            jig_client::UnlinkedRequest::Down { down: jig_client::Down::Save { record } } => {
                out.push(Request::Save { record: Record::Unlinked(record) });
            }
            jig_client::UnlinkedRequest::Down { down: jig_client::Down::Erase { key } } => {
                out.push(Request::Erase { key: Key::Unlinked(key) });
            }
            request @ (jig_client::UnlinkedRequest::Down { .. }
            | jig_client::UnlinkedRequest::ApprovalAct(_)
            | jig_client::UnlinkedRequest::AskedLink(_)
            | jig_client::UnlinkedRequest::Approval(_)
            | jig_client::UnlinkedRequest::Authorized(_)
            | jig_client::UnlinkedRequest::SignOut) => out.push(Request::Unlinked { request }),
        }
    }
}
pub(crate) fn told(root: &mut Domain, env: &Env<Limits>, told: jig_client::Told, out: &mut Queue<Request>) {
    use jig_client::Told;
    let asker = match &told {
        Told::Link { .. } => {
            first_me(root, env, &told, out);
            let mut child = Queue::uncapped();
            root.second.told(&root.client, &told, &mut child);
            while let Some(event) = child.pop() {
                client(root, env, event, out);
            }
            jig_client::Asker::JIG
        }
        Told::Dropped { .. } => jig_client::Asker::JIG,
        Told::Kept { key, .. } | Told::Pending { key } | Told::Answered { key, .. } => key.asker,
        Told::Changed { handle } | Told::Text { handle } | Told::Ended { handle, .. } | Told::Page { handle, .. } => {
            handle.asker
        }
    };
    match jig_client_view::Owner::of_asker(asker) {
        Some(jig_client_view::Owner::Jig) => {
            let mut child = Queue::uncapped();
            root.jig.step(env.now, env.wall, &root.client, jig_client_view::Event::Client { told }, &mut child);
            route_jig(root, env, &mut child, out);
        }
        Some(jig_client_view::Owner::Application { number }) => match crate::Connector::of(number) {
            Some(crate::Connector::First) if !first_me(root, env, &told, out) => {
                crate::family::client::told(root, env, told, out);
            }
            Some(crate::Connector::Second) => {
                let mut child = Queue::uncapped();
                root.second.told(&root.client, &told, &mut child);
                while let Some(event) = child.pop() {
                    client(root, env, event, out);
                }
            }
            Some(crate::Connector::First) | None => {}
        },
        None => {}
    }
}

fn first_me(root: &mut Domain, env: &Env<Limits>, told: &jig_client::Told, out: &mut Queue<Request>) -> bool {
    let mut child = Queue::uncapped();
    let consumed = first::me::told(&mut root.first, &env.with(env.limits.first), &root.client, told, &mut child);
    route_first(root, env, &mut child, out);
    consumed
}
