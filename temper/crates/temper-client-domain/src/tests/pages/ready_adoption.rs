//! Ready's guarded adoption and Home's recovery (temper/docs/design/client/pages/welcome.md, 1.3).
use super::welcome::{
    default_answer, deliver, event, go, made_name, name_default, press_default, ready_default, ready_without_first,
    shown_name,
};
use crate::tests::fixtures as f;
use crate::{
    Action, Address, Domain, Event, Request, forge,
    pages::{self, Act, welcome::AdoptionEnded},
};
use jig_client::{Down, Told, contract as c};
use skein_lib::{List, Queue};
use temper_client_protocol_wire::{self as wire, v1 as w};
const PROJECT: u32 = 77;
fn made() -> jig_client::Outcome {
    jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
        c::DocumentOutcome::ProjectMade { project: PROJECT },
    ))))
}
fn home_moves(out: &Queue<Request>) -> u32 {
    let mut count = 0_u32;
    for request in out {
        if *request == (Request::Show { address: Address::Home { project: PROJECT }, replace: false }) {
            count = count.checked_add(1).unwrap();
        }
    }
    count
}
fn sends(mut out: Queue<Request>) -> List<(skein_lib::RequestKey, jig_client::Ask)> {
    let mut sent = List::with_capacity(wire::FIRST_COPIES);
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Send { key, request, .. } },
        } = request
        {
            sent.push((key, request)).unwrap();
        }
    }
    sent
}
fn project_answer(root: &mut Domain, outcome: jig_client::Outcome) -> Queue<Request> {
    let out = default_answer(root, outcome);
    follow(root, out)
}
fn follow(root: &mut Domain, mut out: Queue<Request>) -> Queue<Request> {
    let mut kept = Queue::uncapped();
    while let Some(request) = out.pop() {
        if let Request::Show { address, .. } = &request {
            event(root, Event::Went { place: crate::Place::Address(address.clone()) });
        }
        kept.push(request);
    }
    kept
}
fn made_project(root: &mut Domain, me_watch: skein_lib::Token) -> Queue<Request> {
    let mut me = pages::accounts::current_me(root.client()).unwrap().clone();
    let offered = pages::welcome::offered(root.pages().welcome_first(), root.pages().welcome_copies());
    let name = root.pages().default_project().asked(&offered);
    me.projects = List::from_boxed(Box::new([me.projects.get(0).unwrap().clone(), f::project(PROJECT, name)]));
    deliver(root, me_watch, c::Delivery::Me(Box::new(me)));
    project_answer(root, made())
}
fn began() -> Domain {
    let (mut root, me) = ready_default();
    press_default(&mut root);
    made_project(&mut root, me);
    root
}
fn tell(root: &mut Domain, project: u32, outcome: jig_client::Outcome) -> Queue<Request> {
    let key = root.pages().adopting(project).unwrap().out.unwrap();
    let mut out = Queue::uncapped();
    crate::route::told(root, &f::env(&f::limits()), Told::Answered { key, outcome }, &mut out);
    follow(root, out)
}
fn refused(reason: w::ForgeReason) -> jig_client::Outcome {
    let answer = w::Answer { outcome: w::Outcome::ForgeRefused(w::ForgeRefused { reason }) };
    jig_client::Outcome::Answered(jig_client::Answered::Family(jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: wire::answer(&answer),
    }))
}
fn again(root: &mut Domain) -> List<(skein_lib::RequestKey, jig_client::Ask)> {
    sends(event(root, Event::Act { action: Action::Pages(Act::AdoptFirst) }))
}
#[test]
fn ready_sends_make_then_adopts_first_and_waits_for_the_answer() {
    let (mut root, me) = ready_default();
    let make = sends(press_default(&mut root));
    assert_eq!(make.len(), 1);
    let jig_client::Ask::Jig(ask) = &make.get(0).unwrap().1 else { panic!("MakeProject first") };
    assert_eq!(
        ask.as_ref(),
        &c::Ask::MakeProject { name: c::Text::new(b"hello".as_slice().into(), 64).unwrap(), policy: 1 }
    );
    assert!(root.pages().adopting(PROJECT).is_none());
    let out = project_answer(&mut root, made());
    assert_eq!(home_moves(&out), 0);
    assert!(sends(out).is_empty(), "a made project does not establish membership");
    assert!(press_default(&mut root).is_empty());
    let member = numbered_member(&root);
    let out = deliver(&mut root, me, c::Delivery::Me(member));
    assert_eq!(home_moves(&out), 0);
    let send = sends(out);
    assert_eq!(root.pages().address(), &Address::Welcome { step: crate::Step::Ready });
    assert_eq!(send.len(), 1);
    let expected = w::AdoptFirst {
        project: PROJECT,
        forge: 3,
        owner: b"work".as_slice().into(),
        name: b"hello".as_slice().into(),
        source: w::FirstSource::Made,
    };
    let [(_, jig_client::Ask::Family { scope: c::Scope::Project(PROJECT), record })] = send.as_slice() else {
        panic!("one project-scoped first-home request")
    };
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    let decoded = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap();
    assert_eq!(decoded.request, w::Request::AdoptFirst(expected));
    assert_ne!(make.get(0).unwrap().0, send.get(0).unwrap().0);
    assert!(sends(press_default(&mut root)).is_empty());
    let adopting = root.pages().adopting(PROJECT).unwrap();
    assert_eq!(adopting.project, PROJECT);
    assert_eq!(adopting.first, root.pages().welcome_first().unwrap().clone());
    assert!(adopting.out.is_some());
    assert_eq!(adopting.ended, None);
}
#[test]
fn ready_waits_for_membership_and_does_not_substitute_a_new_first_repository() {
    let (mut root, me, watch) = super::welcome::ready_default_with_forges();
    press_default(&mut root);
    // The name and target were fixed while work/hello was offered. The
    // later copy intent isn't part of this submission.
    publish(&mut root, watch, copy_row(COPY_FORGE, w::Mode::Owned, ADDRESSES, None));
    assert!(sends(project_answer(&mut root, made())).is_empty(), "no repository write before membership");
    assert_eq!(root.pages().address(), &Address::Welcome { step: crate::Step::Ready });
    assert!(press_default(&mut root).is_empty());
    let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
    frame.projects = List::from_boxed(Box::new([f::project(PROJECT, b"hello")]));
    let out = deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
    assert_eq!(home_moves(&out), 1);
    assert!(sends(out).is_empty(), "the now-ineligible target isn't replaced by copies");
}

#[test]
fn no_first_repository_sends_no_adoption() {
    let (mut root, me) = ready_without_first();
    assert!(root.pages().welcome_first().is_none());
    press_default(&mut root);
    assert!(sends(made_project(&mut root, me)).is_empty());
    assert_eq!(root.pages().address(), &Address::Home { project: PROJECT });
    assert!(root.pages().adopting(PROJECT).is_none());
    assert!(again(&mut root).is_empty());
}
#[test]
fn double_press_and_replayed_project_answer_send_only_one_adoption() {
    let (mut root, me) = ready_default();
    press_default(&mut root);
    let key = root.pages().default_project().making.unwrap();
    assert!(sends(press_default(&mut root)).is_empty());
    assert_eq!(sends(made_project(&mut root, me)).len(), 1);
    let adopting = root.pages().adopting(PROJECT).unwrap().out;
    let mut out = Queue::uncapped();
    crate::route::told(&mut root, &f::env(&f::limits()), Told::Answered { key, outcome: made() }, &mut out);
    assert!(sends(out).is_empty());
    assert!(again(&mut root).is_empty());
    assert_eq!(root.pages().adopting(PROJECT).unwrap().out, adopting);
}
#[test]
fn adopted_opens_home_once_before_the_watch_catches_up() {
    let mut root = began();
    let key = root.pages().adopting(PROJECT).unwrap().out.unwrap();
    let adopted = jig_client::Outcome::Answered(jig_client::Answered::Family(f::adopted_bytes()));
    let out = tell(&mut root, PROJECT, adopted.clone());
    assert_eq!(home_moves(&out), 1);
    assert_eq!(root.pages().address(), &Address::Home { project: PROJECT });
    assert_eq!(
        pages::home::repository(&root, PROJECT),
        pages::home::Repository::In { owner: b"work".as_slice().into(), name: b"hello".as_slice().into() }
    );
    assert!(again(&mut root).is_empty());
    let mut out = Queue::uncapped();
    crate::route::told(&mut root, &f::env(&f::limits()), Told::Answered { key, outcome: adopted }, &mut out);
    assert_eq!(home_moves(&out), 0);
}
#[test]
fn a_forge_watch_cannot_end_ready_but_the_deadline_can() {
    let (mut root, me, watch) = super::welcome::ready_default_with_forges();
    press_default(&mut root);
    let out = made_project(&mut root, me);
    let (attempt, _) = sent_attempt(&out);
    let key = root.pages().adopting(PROJECT).unwrap().out.unwrap();
    let ready = Address::Welcome { step: crate::Step::Ready };
    assert_eq!(root.pages().address(), &ready);

    let mut row = copy_row(COPY_FORGE, w::Mode::Owned, &[], Some(PROJECT));
    row.starts_with = w::StartsWith::Nothing;
    assert_eq!(home_moves(&publish(&mut root, watch, row)), 0, "even a repository row is not a request answer");
    assert_eq!(root.pages().address(), &ready);
    assert!(root.pages().default_project().busy());
    let limits = f::limits();
    let most = limits.client.domain.requests.most;
    let mut env = f::env(&limits);
    env.now = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_nanos(most.as_nanos() - 1));
    let mut out = Queue::uncapped();
    crate::route::told(&mut root, &env, Told::Pending { key }, &mut out);
    crate::fire(&mut root, &env, &mut out);
    assert_eq!(home_moves(&out), 0);
    env.now = skein_lib::Time::ZERO.saturating_add(most);
    crate::fire(&mut root, &env, &mut out);
    assert_eq!(home_moves(&out), 1);
    follow(&mut root, out);
    assert_eq!(root.pages().adopting(PROJECT).unwrap().out, Some(key));
    assert!(root.client().pending(key).is_some());
    assert!(again(&mut root).is_empty());

    let result = f::adopted_bytes();
    let mut out = Queue::uncapped();
    crate::step(
        &mut root,
        &env,
        Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    answer: Some(jig_client::Answered::Family(result)),
                    why: None,
                },
            },
        },
        &mut out,
    );
    assert_eq!(home_moves(&out), 0, "the late terminal belongs to Home, not navigation");
    assert!(root.pages().adopting(PROJECT).is_none(), "the forge row already supplies the repository fact");
    assert!(root.client().pending(key).is_none());
}

fn sent_attempt(out: &Queue<Request>) -> (skein_lib::Token, skein_lib::RequestKey) {
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Send { attempt, key, .. } },
        } = request
        {
            return (*attempt, *key);
        }
    }
    panic!("the keyed attempt was sent");
}

fn kept_record(out: &Queue<Request>, key: skein_lib::RequestKey) -> skein_lib::RequestRecord<jig_client::Held> {
    let mut kept = None;
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Save { record } } } =
            request
            && record.key == key
            && record.first_sent.is_some()
        {
            kept = Some(record.clone());
        }
    }
    kept.expect("the jig request table kept the sent request")
}

fn numbered_member(root: &Domain) -> Box<c::Me> {
    let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
    frame.projects = List::from_boxed(Box::new([f::project(PROJECT, b"hello")]));
    Box::new(frame)
}

fn watch_opened(out: &Queue<Request>) -> skein_lib::Token {
    let forges = forge::forges::watch(&f::limits().forge).unwrap();
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, holds: None } },
        } = request
            && subject == &forges
        {
            return *watch;
        }
    }
    panic!("a fresh forge listing was opened");
}

#[test]
fn cold_replay_uses_the_kept_payload_and_key_without_inventing_a_handoff() {
    let (mut root, me) = ready_default();
    let create = press_default(&mut root);
    let (_, create_key) = sent_attempt(&create);
    let adoption = made_project(&mut root, me);
    let (_, adopt_key) = sent_attempt(&adoption);
    for (out, engine_key) in [(&create, create_key), (&adoption, adopt_key)] {
        let kept = kept_record(out, engine_key);
        let original = kept.request.request.clone();
        let was_adopting = engine_key == adopt_key;
        let mut cold = crate::unlinked(&f::limits(), f::SEED + 1);
        let at = if was_adopting {
            Address::Home { project: PROJECT }
        } else {
            Address::Welcome { step: crate::Step::Ready }
        };
        let me = f::start_at(&mut cold, List::from_boxed(Box::new([kept])), at);
        let replay = deliver(&mut cold, me, c::Delivery::Me(numbered_member(&root)));
        let watch = watch_opened(&replay);
        let (attempt, _) = sent_attempt(&replay);
        assert_eq!(sends(replay).as_slice(), &[(engine_key, original)], "restart draws no key for replay");
        if was_adopting {
            let pages::home::Repository::Adopting(first) = pages::home::repository(&cold, PROJECT) else {
                panic!("the kept target presents before the forge listing")
            };
            assert_eq!(first.name.as_ref(), b"hello");
            assert!(again(&mut cold).is_empty());
        } else {
            super::welcome::forge_rows(&mut cold, watch, Some(COPY_FORGE), false);
            let out = super::welcome::up(
                &mut cold,
                jig_client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    answer: Some(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                        c::DocumentOutcome::ProjectMade { project: PROJECT },
                    )))),
                    why: None,
                },
            );
            assert_eq!(home_moves(&out), 1);
            assert!(sends(follow(&mut cold, out)).is_empty(), "the project request never kept a repository handoff");
            assert!(cold.pages().adopting(PROJECT).is_none());
        }
        // An explicitly new Home attempt is not replay, even across a restart.
        super::welcome::forge_rows(&mut cold, watch, Some(COPY_FORGE), false);
        if was_adopting {
            let jig_client::Outcome::Answered(answer) = refused(w::ForgeReason::NoAccess) else {
                panic!("fixture answer")
            };
            super::welcome::up(
                &mut cold,
                jig_client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    answer: Some(answer),
                    why: None,
                },
            );
        }
        let send = again(&mut cold);
        assert_eq!(send.len(), 1);
        assert_ne!(send.get(0).unwrap().0, adopt_key);
        assert_ne!(send.get(0).unwrap().0, create_key);
    }
}

#[test]
fn an_unknown_checks_a_new_listing_before_a_new_attempt() {
    for committed in [false, true] {
        let mut root = began();
        let out = tell(&mut root, PROJECT, jig_client::Outcome::Unknown);
        let watch = watch_opened(&out);
        assert!(again(&mut root).is_empty(), "held rows are not fresh enough");
        let pages::home::Repository::FirstEnded { recovery: pages::home::Recovery::Checking, refused: None, .. } =
            pages::home::repository(&root, PROJECT)
        else {
            panic!("unknown waits for the fresh listing")
        };
        if committed {
            let mut row = copy_row(COPY_FORGE, w::Mode::Owned, &[], Some(PROJECT));
            row.starts_with = w::StartsWith::Nothing;
            publish(&mut root, watch, row);
            let pages::home::Repository::In { .. } = pages::home::repository(&root, PROJECT) else {
                panic!("the fresh listing found a repository")
            };
        } else {
            super::welcome::forge_rows(&mut root, watch, Some(COPY_FORGE), false);
            let pages::home::Repository::FirstEnded { recovery: pages::home::Recovery::First, refused: None, .. } =
                pages::home::repository(&root, PROJECT)
            else {
                panic!("verified emptiness re-enables adoption")
            };
        }
        assert_eq!(again(&mut root).len(), u32::from(!committed));
    }
}

#[test]
fn ordinary_refusals_keep_the_project_and_the_answer_for_home() {
    for (reason, expected) in [
        (w::ForgeReason::HomeHeld, forge::Reason::HomeHeld),
        (w::ForgeReason::AnotherProject, forge::Reason::AnotherProject),
    ] {
        let mut root = began();
        tell(&mut root, PROJECT, refused(reason));
        let adopting = root.pages().adopting(PROJECT).unwrap();
        assert_eq!(adopting.out, None);
        assert_eq!(adopting.ended, Some(AdoptionEnded::Refused(forge::Answer::ForgeRefused(expected))));
        assert_eq!(root.pages().address(), &Address::Home { project: PROJECT });
    }
}
#[test]
fn unanswered_adoption_keeps_the_project_and_its_unknown_ending() {
    let mut root = began();
    tell(&mut root, PROJECT, jig_client::Outcome::Unknown);
    let adopting = root.pages().adopting(PROJECT).unwrap();
    assert_eq!(adopting.out, None);
    assert_eq!(adopting.ended, Some(AdoptionEnded::Unknown));
    assert_eq!(root.pages().address(), &Address::Home { project: PROJECT });
}
#[test]
fn name_taken_uses_the_submitted_name_and_leaves_existing_repositories_untouched() {
    for held in [false, true] {
        let (mut root, me, watch) = super::welcome::ready_default_with_forges();
        let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
        frame.projects.get_mut(0).unwrap().name =
            c::DocumentText::complete(c::Text::new(b"Hello".as_slice().into(), 64).unwrap());
        let project = frame.projects.get(0).unwrap().project;
        deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
        press_default(&mut root);
        if held {
            // Make the live offer change to a copy after the name was submitted.
            publish(&mut root, watch, copy_row(COPY_FORGE, w::Mode::Owned, ADDRESSES, Some(project)));
        }
        let out = project_answer(
            &mut root,
            jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
                refusal: c::Refusal::NameTaken,
                at: None,
            })),
        );
        if held {
            assert!(sends(out).is_empty());
            assert_eq!(root.pages().address(), &Address::Home { project });
            assert!(root.pages().adopting(project).is_none());
        } else {
            assert_eq!(sends(out).len(), 1);
            assert_eq!(root.pages().address(), &Address::Welcome { step: crate::Step::Ready });
            assert_eq!(root.pages().adopting(project).unwrap().project, project);
            tell(&mut root, project, refused(w::ForgeReason::HomeHeld));
            assert_eq!(root.pages().address(), &Address::Home { project });
            assert_eq!(
                root.pages().adopting(project).unwrap().ended,
                Some(AdoptionEnded::Refused(forge::Answer::ForgeRefused(forge::Reason::HomeHeld)))
            );
        }
    }
}
#[test]
fn each_refused_retry_draws_a_fresh_key_and_only_one_request_at_a_time() {
    let (mut root, me) = ready_default();
    let project = sends(press_default(&mut root));
    let mut before = sends(made_project(&mut root, me)).get(0).unwrap().0;
    for _ in 0_u32..2 {
        let previous = root.pages().adopting(PROJECT).unwrap().out;
        tell(&mut root, PROJECT, refused(w::ForgeReason::HomeHeld));
        let send = again(&mut root);
        assert_eq!(send.len(), 1);
        let key = send.get(0).unwrap().0;
        assert_ne!(key, before);
        assert_ne!(key, project.get(0).unwrap().0);
        before = key;
        assert_ne!(root.pages().adopting(PROJECT).unwrap().out, previous);
        assert!(again(&mut root).is_empty());
    }
}

#[test]
fn switcher_creation_opens_home_once_membership_arrives() {
    use pages::switcher;
    let (mut root, me) = ready_default();
    event(&mut root, Event::Went { place: crate::Place::Address(Address::Chats { filter: crate::ChatsFilter::All }) });
    event(
        &mut root,
        Event::Act {
            action: Action::Pages(Act::Switcher(switcher::Act::NewWords { words: b"New".as_slice().into() })),
        },
    );
    assert_eq!(
        sends(event(&mut root, Event::Act { action: Action::Pages(Act::Switcher(switcher::Act::Create)) })).len(),
        1
    );
    let key = jig_client::Key { asker: crate::owner::Owner::Pages.asker(), number: root.pages.serial };
    let mut out = Queue::uncapped();
    crate::route::told(&mut root, &f::env(&f::limits()), Told::Answered { key, outcome: made() }, &mut out);
    assert!(out.is_empty(), "the switcher waits for membership");
    let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
    frame.projects.get_mut(0).unwrap().project = PROJECT;
    let out = deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
    let mut home = false;
    for request in &out {
        home |= *request == Request::Show { address: Address::Home { project: PROJECT }, replace: false };
    }
    assert!(home);
    assert!(root.pages().adopting(PROJECT).is_none(), "the switcher makes a project alone");
}

const COPY_FORGE: u16 = 3;
const ADDRESSES: &[&[u8]] =
    &[b"https://github.com/acme/widget", b"https://source.invalid/team/tool", b"https://github.com/other/library"];
fn copy_row(number: u16, mode: w::Mode, addresses: &[&[u8]], project: Option<u32>) -> w::ForgeRow {
    let row = crate::tests::forges::wire_connection_row(
        number,
        w::Kind::Forgejo,
        mode,
        w::Connection::Connected(w::Connected { id: 42, login: b"temper".as_slice().into() }),
        w::Offer::NotOffered,
        None,
    );
    let mut parts = row;
    let mut copies = List::with_capacity(wire::FIRST_COPIES);
    for address in addresses {
        copies.push((*address).into()).unwrap();
    }
    parts.starts_with = w::StartsWith::Copies(w::CopyAddresses { addresses: copies });
    parts.repositories.clear();
    if let Some(project) = project {
        parts
            .repositories
            .push(w::Adoption {
                project,
                owner: b"work".as_slice().into(),
                name: b"existing".as_slice().into(),
                landing: Some(b"main".as_slice().into()),
            })
            .unwrap();
    }
    parts
}
fn publish(root: &mut Domain, watch: skein_lib::Token, row: w::ForgeRow) -> Queue<Request> {
    publish_at(root, watch, row, skein_lib::Time::ZERO)
}
fn publish_at(root: &mut Domain, watch: skein_lib::Token, row: w::ForgeRow, now: skein_lib::Time) -> Queue<Request> {
    let up = jig_client::Up::FamilyDelivered {
        watch,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::forges(&w::Forges {
                playground_revision: 0,
                forges: List::from_boxed(Box::new([row])),
                full: List::with_capacity(0),
                linked: false,
            }),
        },
        digest: [0; 32],
    };
    let limits = f::limits();
    let mut env = f::env(&limits);
    env.now = now;
    let mut out = Queue::uncapped();
    crate::step(root, &env, Event::Client { event: jig_client::Event::Up { up } }, &mut out);
    out
}
fn ready_copies(addresses: &[&[u8]], home: Option<u32>) -> (Domain, skein_lib::Token) {
    let (mut root, me, watch) = super::welcome::ready_default_with_forges();
    publish(&mut root, watch, copy_row(COPY_FORGE, w::Mode::Owned, addresses, home));
    (root, me)
}
type Expected<'a> = (&'a [u8], &'a [u8], &'a [u8], &'a [u8]);
fn assert_copies(
    sent: &List<(skein_lib::RequestKey, jig_client::Ask)>,
    project: u32,
    home: bool,
    expected: &[Expected<'_>],
) {
    assert_eq!(sent.len(), u32::try_from(expected.len()).unwrap(), "all copies sent without waiting for answers");
    for ((key, ask), (key_name, org, name, address)) in sent.iter().zip(expected) {
        assert_eq!(*key, crate::key::named(crate::key::TOOLS, &crate::key::Name::new(key_name).unwrap()));
        let jig_client::Ask::Family { scope, record } = ask else { panic!("copy is a family request") };
        assert_eq!(*scope, c::Scope::Project(project));
        let request = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap();
        let w::Request::MakeRepository(request) = &request.request else { panic!("only MakeRepository, no adoption") };
        assert_eq!(request.forge, COPY_FORGE);
        assert_eq!(request.org.as_ref(), *org);
        assert_eq!(request.name.as_ref(), *name);
        let w::MakeFrom::Copy(copy) = &request.from else { panic!("a public copy") };
        assert_eq!(copy.address.as_ref(), *address);
        assert_eq!(request.into.as_ref().unwrap().project, project);
        assert_eq!(request.into.as_ref().unwrap().home, home && *key_name == b"welcome-copy-1");
    }
}
const EXPECTED: &[Expected<'_>] = &[
    (b"welcome-copy-1", b"acme", b"widget", b"https://github.com/acme/widget"),
    (b"welcome-copy-2", b"team", b"tool", b"https://source.invalid/team/tool"),
    (b"welcome-copy-3", b"other", b"library", b"https://github.com/other/library"),
];
#[test]
fn ready_makes_project_then_sends_every_copy_at_once() {
    for (addresses, expected) in [(&ADDRESSES[..1], &EXPECTED[..1]), (ADDRESSES, EXPECTED)] {
        let (mut root, me) = ready_copies(addresses, None);
        let sent = sends(press_default(&mut root));
        let [(_, jig_client::Ask::Jig(ask))] = sent.as_slice() else { panic!("MakeProject alone first") };
        assert_eq!(
            ask.as_ref(),
            &c::Ask::MakeProject { name: c::Text::new(b"widget".as_slice().into(), 64).unwrap(), policy: 1 }
        );
        let serial = root.pages.serial;
        let sent = sends(made_project(&mut root, me));
        assert_copies(&sent, PROJECT, true, expected);
        assert_eq!(root.pages.serial, serial + u64::try_from(addresses.len()).unwrap());
        assert_eq!(root.pages().address(), &Address::Home { project: PROJECT });
        assert!(root.pages().welcome_first().is_none());
        assert!(root.pages().adopting(PROJECT).is_none());
        let serial = root.pages.serial;
        assert!(again(&mut root).is_empty());
        assert_eq!(root.pages.serial, serial, "an adoption retry asks no copies");
    }
}
#[test]
fn taken_name_only_copies_into_an_empty_project() {
    for has_home in [false, true] {
        let held = if has_home { Some(f::PROJECT) } else { None };
        let (mut root, me) = ready_copies(ADDRESSES, held);
        let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
        frame.projects.get_mut(0).unwrap().name =
            c::DocumentText::complete(c::Text::new(b"widget".as_slice().into(), 64).unwrap());
        deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
        press_default(&mut root);
        let sent = sends(project_answer(
            &mut root,
            jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
                refusal: c::Refusal::NameTaken,
                at: None,
            })),
        ));
        if has_home {
            assert!(sent.is_empty(), "the existing repository is left unchanged");
        } else {
            assert_copies(&sent, f::PROJECT, true, EXPECTED);
        }
        assert_eq!(root.pages().address(), &Address::Home { project: f::PROJECT });
        assert!(root.pages().adopting(PROJECT).is_none());
    }
}
#[test]
fn unreadable_kept_address_is_omitted_preserving_other_places() {
    let (mut root, me) = ready_copies(&[b"not an address", ADDRESSES[1]], None);
    press_default(&mut root);
    let sent = sends(made_project(&mut root, me));
    assert_copies(&sent, PROJECT, true, &EXPECTED[1..2]);
}
#[test]
fn copies_choose_lowest_real_forge_and_offer_its_first_name() {
    let mut rows = List::with_capacity(4);
    for row in [
        copy_row(1, w::Mode::Fake, &[ADDRESSES[1]], None),
        copy_row(2, w::Mode::Owned, &[ADDRESSES[1]], None),
        copy_row(COPY_FORGE, w::Mode::Owned, ADDRESSES, None),
        copy_row(9, w::Mode::Owned, &[ADDRESSES[1]], None),
    ] {
        rows.push(row).unwrap();
    }
    let record = jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: wire::forges(&w::Forges {
            playground_revision: 0,
            forges: rows,
            full: List::with_capacity(0),
            linked: false,
        }),
    };
    let mut rows = forge::forges::rows(&record, &f::limits().forge).unwrap();
    rows.reverse();
    let rows = forge::forges::State::Rows(rows);
    let copies = forge::making::copies(&rows, Some(2)).unwrap();
    assert_eq!(copies.forge, COPY_FORGE);
    assert_eq!(copies.addresses.len(), ADDRESSES.len());
    for (address, expected) in copies.addresses.iter().zip(ADDRESSES) {
        assert_eq!(address.as_ref(), *expected);
    }
    assert_eq!(pages::welcome::offered(None, Some(&copies)).as_ref(), b"widget");
    let first = pages::welcome::First {
        forge: COPY_FORGE,
        owner: b"work".as_slice().into(),
        name: b"hello".as_slice().into(),
        source: pages::welcome::FirstSource::Made,
    };
    assert_eq!(pages::welcome::offered(Some(&first), Some(&copies)).as_ref(), b"hello");
}

const INSTALLATION: u64 = 471;
const GH: u16 = 2;
const REPOSITORY: u64 = 4_294_967_303;
fn github_row(revision: u64, installation: u64) -> w::ForgeRow {
    let mut row = crate::tests::forges::wire_connection_row(
        GH,
        w::Kind::Github,
        w::Mode::Connected,
        w::Connection::Connected(w::Connected { id: 21, login: b"app[bot]".as_slice().into() }),
        w::Offer::NotOffered,
        None,
    );
    row.installation_revision = revision;
    row.installations = List::from_boxed(Box::new([w::Installation {
        id: installation,
        account: Some(w::Account { id: 41, login: b"acme".as_slice().into() }),
        suspended: false,
        stray: false,
    }]));
    row
}
fn discovery(out: Queue<Request>, installation: u64) {
    let sent = sends(out);
    let Some((_, jig_client::Ask::Family { scope: c::Scope::Deployment, record })) = sent.get(0) else {
        panic!("one deployment discovery: {sent:?}")
    };
    assert_eq!(sent.len(), 1);
    assert_eq!(
        wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request,
        w::Request::WelcomeRepository(w::WelcomeRepository { forge: GH, installation })
    );
}
fn ready_github() -> (Domain, skein_lib::Token, skein_lib::Token, jig_client::Key) {
    ready_github_at(skein_lib::Time::ZERO)
}
fn ready_github_at(now: skein_lib::Time) -> (Domain, skein_lib::Token, skein_lib::Token, jig_client::Key) {
    let (mut root, me, watch) = super::welcome::ready_default_with_forges();
    discovery(publish_at(&mut root, watch, github_row(1, INSTALLATION), now), INSTALLATION);
    let key = jig_client::Key { asker: crate::owner::Owner::Welcome.asker(), number: root.pages.serial };
    (root, me, watch, key)
}
fn proof(root: &mut Domain, key: jig_client::Key, forge: u16, installation: u64, have: bool) -> Queue<Request> {
    let outcome = w::Outcome::WelcomeRepository(w::WelcomeReached {
        forge,
        installation,
        row: if have {
            Some(w::Reached {
                id: REPOSITORY,
                owner: w::Account { id: 41, login: b"acme".as_slice().into() },
                name: b"widget".as_slice().into(),
                private: true,
            })
        } else {
            None
        },
    });
    let outcome = jig_client::Outcome::Answered(jig_client::Answered::Family(jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: wire::answer(&w::Answer { outcome }),
    }));
    let env = f::env(&f::limits());
    let mut out = Queue::uncapped();
    crate::route::told(root, &env, Told::Answered { key, outcome }, &mut out);
    crate::route::playground_progress(root, &env, &mut out);
    out
}
fn github_deadline() -> skein_lib::Time {
    skein_lib::Time::ZERO.saturating_add(f::limits().client.domain.requests.most)
}

fn fire_at(root: &mut Domain, now: skein_lib::Time) {
    let limits = f::limits();
    let mut env = f::env(&limits);
    env.now = now;
    crate::fire(root, &env, &mut Queue::uncapped());
}

#[test]
fn model_discovers_github_once_before_ready() {
    let (mut root, _, watch) = super::welcome::ready_default_with_forges();
    go(&mut root, crate::Step::Model { way: None });
    discovery(publish(&mut root, watch, github_row(1, INSTALLATION)), INSTALLATION);
    assert!(sends(publish(&mut root, watch, github_row(1, INSTALLATION))).is_empty());
    let key = jig_client::Key { asker: crate::owner::Owner::Welcome.asker(), number: root.pages.serial };
    proof(&mut root, key, GH, INSTALLATION, true);
    assert!(sends(go(&mut root, crate::Step::Ready)).is_empty());
    assert_eq!(shown_name(&root).as_ref(), b"widget");
}

#[test]
fn ready_ignores_create_while_github_is_reading() {
    for (written, expected) in [(None, b"".as_slice()), (Some(b"mine".as_slice()), b"mine".as_slice())] {
        let (mut root, _, watch) = super::welcome::ready_default_with_forges();
        if let Some(written) = written {
            name_default(&mut root, written);
        }
        publish(&mut root, watch, github_row(1, INSTALLATION));
        assert_eq!(shown_name(&root).as_ref(), expected);
        assert!(press_default(&mut root).is_empty());
        assert!(!root.pages().default_project().unnamed);
    }
}

#[test]
fn github_wait_ends_at_the_longest_retry_span() {
    // A nonzero send time distinguishes a span from a fixed clock reading.
    const SEND: skein_lib::Time = skein_lib::Time::from_nanos(100);
    let (mut root, _, watch, key) = ready_github_at(SEND);
    let until = SEND.saturating_add(f::limits().client.domain.requests.most);
    let before = skein_lib::Time::from_nanos(until.as_nanos().checked_sub(1).unwrap());
    let limits = f::limits();
    let mut env = f::env(&limits);
    env.now = before;
    crate::route::told(&mut root, &env, Told::Pending { key }, &mut Queue::uncapped());
    assert_eq!(pages::next_deadline(root.pages()), Some(until));
    fire_at(&mut root, before);
    assert!(shown_name(&root).is_empty());
    let shown = pages::shown(root.pages());
    fire_at(&mut root, until);
    assert!(pages::shown(root.pages()) > shown, "the field redraws after the wait");
    assert_eq!(pages::next_deadline(root.pages()), None);
    assert!(root.client().pending(key).is_some(), "only the form timed out");
    assert_eq!(shown_name(&root).as_ref(), b"my-project");
    assert!(sends(publish_at(&mut root, watch, github_row(1, INSTALLATION), until)).is_empty());
    assert_eq!(made_name(&mut press_default(&mut root)).as_deref(), Some(b"my-project".as_slice()));
}

#[test]
fn late_github_proof_still_offers_an_untouched_name() {
    let (mut root, _, _, key) = ready_github();
    fire_at(&mut root, github_deadline());
    proof(&mut root, key, GH, INSTALLATION, true);
    assert_eq!(shown_name(&root).as_ref(), b"widget");
    assert_eq!(root.pages().welcome_first().unwrap().owner.as_ref(), b"acme");
}

#[test]
fn writing_past_the_bound_drops_late_github_proof() {
    let (mut root, me, _, key) = ready_github();
    fire_at(&mut root, github_deadline());
    name_default(&mut root, b"mine");
    proof(&mut root, key, GH, INSTALLATION, true);
    assert!(root.pages().welcome_first().is_none());
    assert_eq!(shown_name(&root).as_ref(), b"mine");
    assert_eq!(made_name(&mut press_default(&mut root)).as_deref(), Some(b"mine".as_slice()));
    let out = made_project(&mut root, me);
    assert_eq!(home_moves(&out), 1);
    assert!(sends(out).is_empty(), "no adoption write");
}

#[test]
fn ready_submits_the_shown_github_proof_and_waits_for_the_kept_adoption() {
    let (mut root, me, watch, key) = ready_github();
    assert!(sends(publish(&mut root, watch, github_row(1, INSTALLATION))).is_empty());
    proof(&mut root, key, GH, INSTALLATION, true);
    let first = root.pages().welcome_first().expect("shown proof").clone();
    assert_eq!(first.name.as_ref(), b"widget");
    let sent = sends(press_default(&mut root));
    let Some((_, jig_client::Ask::Jig(ask))) = sent.get(0) else { panic!("MakeProject: {sent:?}") };
    assert_eq!(
        ask.as_ref(),
        &c::Ask::MakeProject { name: c::Text::new(b"widget".as_slice().into(), 64).unwrap(), policy: 1 }
    );
    let pending = project_answer(&mut root, made());
    assert_eq!(home_moves(&pending), 0);
    assert!(sends(pending).is_empty());
    let member = numbered_member(&root);
    let after_me = deliver(&mut root, me, c::Delivery::Me(member));
    assert_eq!(home_moves(&after_me), 0);
    let ask = sends(after_me);
    let Some((_, jig_client::Ask::Family { scope: c::Scope::Project(PROJECT), record })) = ask.get(0) else {
        panic!("guarded adoption: {ask:?}")
    };
    assert_eq!(ask.len(), 1);
    assert_eq!(
        wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request,
        w::Request::AdoptFirst(w::AdoptFirst {
            project: PROJECT,
            forge: GH,
            owner: first.owner,
            name: first.name,
            source: w::FirstSource::Selected(w::SelectedFirst { installation: INSTALLATION, repository: REPOSITORY }),
        })
    );
    assert_eq!(
        home_moves(&tell(
            &mut root,
            PROJECT,
            jig_client::Outcome::Answered(jig_client::Answered::Family(f::adopted_bytes()))
        )),
        1
    );
    assert_eq!(root.pages().address(), &Address::Home { project: PROJECT });
}

#[test]
fn missing_mismatched_and_late_proof_never_change_a_plain_create() {
    for (forge, installation, have, late) in [
        (GH, INSTALLATION, false, false),
        (GH, INSTALLATION, true, true),
        (GH + 1, INSTALLATION, true, false),
        (GH, INSTALLATION + 1, true, false),
    ] {
        let (mut root, me, watch, key) = ready_github();
        if late {
            fire_at(&mut root, github_deadline());
        } else {
            proof(&mut root, key, forge, installation, have);
            assert!(
                sends(publish(&mut root, watch, github_row(1, INSTALLATION))).is_empty(),
                "no discovery loop after no proof"
            );
        }
        assert!(root.pages().welcome_first().is_none());
        assert_eq!(sends(press_default(&mut root)).len(), 1, "Create sends one ask once discovery stops gating it");
        if late {
            assert!(sends(proof(&mut root, key, forge, installation, have)).is_empty());
            assert!(root.pages().welcome_first().is_none());
        }
        let out = made_project(&mut root, me);
        assert_eq!(home_moves(&out), 1);
        assert!(sends(out).is_empty(), "no adoption write");
    }
}

#[test]
fn a_changed_github_observation_invalidates_both_proof_and_its_in_flight_request() {
    for change in 0_u32..7 {
        let (mut root, me, watch, old) = ready_github();
        // Both grant changes and reconnects may reach the watch with the same account.
        proof(&mut root, old, GH, INSTALLATION, true);
        assert!(root.pages().welcome_first().is_some());
        press_default(&mut root);
        let mut row = github_row(2, if change == 4 { INSTALLATION + 1 } else { INSTALLATION });
        match change {
            0 | 4 => {}
            1 => row.installations.get_mut(0).unwrap().suspended = true,
            2 => {
                let other = github_row(2, INSTALLATION + 1).installations.get(0).unwrap().clone();
                row.installations = List::from_boxed(Box::new([row.installations.get(0).unwrap().clone(), other]));
            }
            3 => row.installations = List::with_capacity(0),
            5 => row.connection = w::Connection::NotConnected,
            6 => row.number = GH + 1,
            _ => unreachable!(),
        }
        assert!(sends(publish(&mut root, watch, row)).is_empty(), "no fresh proof during this submit");
        if change == 5 {
            assert!(
                sends(publish(&mut root, watch, github_row(1, INSTALLATION))).is_empty(),
                "reconnect during Create does not reuse the disconnected observation"
            );
        }
        let out = made_project(&mut root, me);
        assert_eq!(home_moves(&out), 1);
        assert!(sends(out).is_empty(), "the shown old proof cannot authorize a write");
    }
    let (mut root, _, watch, obsolete) = ready_github();
    discovery(publish(&mut root, watch, github_row(2, INSTALLATION)), INSTALLATION);
    proof(&mut root, obsolete, GH, INSTALLATION, true);
    assert!(root.pages().welcome_first().is_none(), "never take the old request's answer");
    let current = jig_client::Key { asker: obsolete.asker, number: root.pages.serial };
    assert_ne!(obsolete, current);
    proof(&mut root, current, GH, INSTALLATION, true);
    assert!(root.pages().welcome_first().is_some());
}
