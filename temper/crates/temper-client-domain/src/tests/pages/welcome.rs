use crate::ChatsFilter;
use crate::tests::{fixtures as f, playground};
use crate::{
    Action, Address, Domain, Event, Place, Request, Step, forge,
    pages::{self, Act, welcome::FirstRun},
};
use jig_client::{Down, Link, Readout, Told, Up, contract as c};
use jig_domain_contract::ops::party::NAME_BYTES;
use skein_lib::{List, Queue, Secret, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};

mod waits;

pub(super) fn event(root: &mut Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::step(root, &f::env(&f::limits()), event, &mut out);
    out
}
pub(super) fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    event(root, Event::Client { event: jig_client::Event::Up { up } })
}
pub(super) fn go(root: &mut Domain, step: Step) -> Queue<Request> {
    event(root, Event::Went { place: Place::Address(Address::Welcome { step }) })
}
pub(super) fn deliver(root: &mut Domain, watch: Token, delivery: c::Delivery) -> Queue<Request> {
    up(root, Up::Watched { watch, event: c::WatchEvent::Delivered(delivery) })
}
fn answer(root: &mut Domain, present: bool) {
    crate::tests::deployment::answer(root, true, true);
    playground_answer(root, present);
}
fn playground_answer(root: &mut Domain, present: bool) {
    let mut out = Queue::with_capacity(1);
    forge::playground::told(
        &mut root.forge,
        &Told::Link { link: Link::Offline },
        skein_lib::Time::ZERO,
        f::limits().forge,
        &mut out,
    );
    forge::playground::told(
        &mut root.forge,
        &Told::Link { link: Link::Live },
        skein_lib::Time::ZERO,
        f::limits().forge,
        &mut out,
    );
    let Some(forge::Request::Client { asked: jig_client::Event::Read { handle, .. } }) = out.pop() else {
        panic!("playground read")
    };
    let page = if present {
        let mut parts = wire::decode_playground_answer(&playground::answer(b"Change the title"), &w::CEILINGS).unwrap();
        parts.state = w::PlaygroundState::Starting;
        Readout::Family { family: wire::FORGE, record: Some(wire::playground_answer(&parts)) }
    } else {
        Readout::Family { family: wire::FORGE, record: None }
    };
    crate::route::told(root, &f::env(&f::limits()), Told::Page { handle, page }, &mut Queue::uncapped());
}
fn me_frame(owner: bool) -> Box<c::Me> {
    let c::WatchEvent::Delivered(c::Delivery::Me(mut frame)) = f::frame(f::PARTY) else { panic!("me") };
    frame.projects = List::with_capacity(1);
    frame
        .projects
        .push(c::MeProject {
            left_out: 0,
            members: 0,
            defaults: List::with_capacity(0),
            public: None,
            project: f::PROJECT,
            name: jig_client::contract::DocumentText::complete(
                jig_client::contract::Text::new(b"Project-1".as_slice().into(), 64).expect("project name"),
            ),
            role: c::HeldRole::Member,
            pool: None,
            templates: List::with_capacity(0),
            creating: None,
            models: List::with_capacity(0),
        })
        .unwrap();
    frame.providers = List::with_capacity(1);
    frame
        .providers
        .push(c::ProviderOffer {
            provider: 17,
            name: c::DocumentText::complete(c::Text::new(b"openai".as_slice().into(), 32).unwrap()),
            key_bytes: 256,
            sign_in: true,
            signed_in_plan: true,
            key: true,
            programs: List::with_capacity(0),
            programs_cut: false,
            none: false,
            manage_usage: None,
        })
        .unwrap();
    frame.deployment_role = Some(if owner { c::HeldRole::Owner } else { c::HeldRole::Member });
    frame
}
fn opened(owner: bool, step: Step) -> (Domain, Token, Token, Option<Token>) {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let me = f::start(&mut root, List::with_capacity(0));
    let frame = me_frame(owner);
    let mut out = deliver(&mut root, me, c::Delivery::Me(frame));
    let accounts = f::accounts_watch(&out);
    go(&mut root, step);
    let mut forges = None;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
        } = request
            && subject == forge::forges::watch(&f::limits().forge).unwrap()
        {
            forges = Some(watch);
        }
    }
    (root, me, accounts, forges)
}
fn rows(root: &mut Domain, watch: Token, number: u16) -> Queue<Request> {
    forge_rows(root, watch, Some(number), true)
}
pub(super) fn forge_rows(root: &mut Domain, watch: Token, number: Option<u16>, adopted: bool) -> Queue<Request> {
    let mut forges = List::with_capacity(1);
    if let Some(number) = number {
        forges
            .push(w::ForgeRow {
                installation_revision: 0,
                catching_up: None,
                starts_with: w::StartsWith::Repository,
                makings: List::with_capacity(0),
                host: b"git.example:3000".as_slice().into(),
                number,
                kind: w::Kind::Forgejo,
                mode: if number == wire::FORGE { w::Mode::Fake } else { w::Mode::Connected },
                connection: w::Connection::Connected(w::Connected { id: 42, login: b"bot".as_slice().into() }),
                offer: w::Offer::NotOffered,
                first: Some(w::FirstRepository {
                    org: b"work".as_slice().into(),
                    repository: b"hello".as_slice().into(),
                    state: w::FirstState::Made(w::Made { id: 1 }),
                    label: Box::new([]),
                    playground: false,
                    sample: false,
                }),
                installations: List::with_capacity(0),
                ended: None,
                app: None,
                web: None,
                repositories: {
                    let mut repositories = List::with_capacity(1);
                    if adopted {
                        repositories
                            .push(w::Adoption {
                                owner: b"work".as_slice().into(),
                                name: b"hello".as_slice().into(),
                                project: f::PROJECT,
                                landing: Some(b"main".as_slice().into()),
                            })
                            .unwrap();
                    }
                    repositories
                },
                owned: None,
                admin: false,
                read_only: false,
                ended_stop: None,
            })
            .unwrap();
    }
    up(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::forges(&w::Forges {
                    playground_revision: 0,
                    forges,
                    full: List::with_capacity(0),
                    linked: false,
                }),
            },
            digest: [0; 32],
        },
    )
}
fn account(root: &mut Domain, watch: Token, provider: u32, usable: bool) -> Queue<Request> {
    deliver(root, watch, c::Delivery::Accounts(Box::new(playground::accounts(Some(provider), usable, false))))
}
fn moved(mut out: Queue<Request>, replace: bool) -> bool {
    while let Some(request) = out.pop() {
        if request == (Request::Show { address: Address::Chats { filter: ChatsFilter::All }, replace }) {
            return true;
        }
    }
    false
}
fn decided(root: &Domain) -> bool {
    root.pages().welcome().unwrap().decided
}
fn shown(mut out: Queue<Request>) -> Option<(Address, bool)> {
    let mut shown = None;
    while let Some(request) = out.pop() {
        if let Request::Show { address, replace } = request {
            assert!(shown.is_none(), "one address change");
            shown = Some((address, replace));
        }
    }
    shown
}
#[test]
fn no_welcome_moves_each_step_on_to_the_inbox() {
    for step in [Step::Welcome, Step::WelcomeAsked, Step::Forge { forge: None }, Step::Model { way: None }, Step::Ready]
    {
        let (mut root, _, _, _) = opened(true, step);
        crate::tests::deployment::answer(&mut root, false, false);
        let Some((address, _)) = shown(go(&mut root, step)) else { panic!("{step:?} moves on") };
        assert_eq!(address, Address::Inbox { filter: crate::address::Filter::ALL });
        assert!(!decided(&root), "the store is not judged");
    }
}
#[test]
fn no_welcome_replaces_the_address() {
    let (mut root, _, _, _) = opened(true, Step::Welcome);
    crate::tests::deployment::answer(&mut root, false, false);
    assert_eq!(
        shown(go(&mut root, Step::Welcome)),
        Some((Address::Inbox { filter: crate::address::Filter::ALL }, true))
    );
}
#[test]
fn a_welcome_waits_for_the_read() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    playground_answer(&mut root, false);
    account(&mut root, accounts, 18, true);
    let out = rows(&mut root, forges.unwrap(), 3);
    assert_eq!(shown(out), None);
    assert!(!decided(&root));
    crate::tests::deployment::answer(&mut root, true, true);
    assert!(decided(&root));
}
#[test]
fn no_welcome_offers_no_playground() {
    let (mut root, _, _, _) = opened(true, Step::Welcome);
    crate::tests::deployment::answer(&mut root, false, false);
    assert_eq!(pages::welcome::playground_offered(&root), Some(false));
}
#[test]
fn an_empty_store_offers_the_playground_and_set_up() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    answer(&mut root, false);
    account(&mut root, accounts, 18, false);
    let out = forge_rows(&mut root, forges.unwrap(), None, false);
    assert_eq!(pages::welcome::decision(&root), Some(FirstRun::Empty));
    assert_eq!(pages::welcome::playground_offered(&root), Some(true));
    assert!(!moved(out, true));
    assert!(decided(&root));
}
#[test]
fn a_connected_forge_without_a_project_opens_ready() {
    let (mut root, me, accounts, forges) = opened(true, Step::Welcome);
    answer(&mut root, false);
    account(&mut root, accounts, 18, true);
    let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
    frame.projects = List::with_capacity(0);
    deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
    let mut out = forge_rows(&mut root, forges.unwrap(), Some(3), false);
    let step = Step::Ready;
    assert_eq!(pages::welcome::decision(&root), Some(FirstRun::Unfinished { step }));
    assert_eq!(out.pop(), Some(Request::Show { address: Address::Welcome { step }, replace: true }));
}
#[test]
fn a_whole_store_moves_on_to_chats() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    answer(&mut root, false);
    account(&mut root, accounts, 18, true);
    assert!(moved(rows(&mut root, forges.unwrap(), 3), true));
    assert_eq!(pages::welcome::decision(&root), Some(FirstRun::Whole));
}
#[test]
fn a_real_account_alone_keeps_the_playground_offered() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    answer(&mut root, false);
    account(&mut root, accounts, 18, true);
    forge_rows(&mut root, forges.unwrap(), None, false);
    assert_eq!(pages::welcome::decision(&root), Some(FirstRun::Unfinished { step: Step::Forge { forge: None } }));
    assert_eq!(pages::welcome::playground_offered(&root), Some(true));
}
#[test]
fn a_kept_real_forge_never_offers_the_playground() {
    for adopted in [false, true] {
        let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
        answer(&mut root, false);
        account(&mut root, accounts, 18, false);
        forge_rows(&mut root, forges.unwrap(), Some(3), adopted);
        assert_eq!(pages::welcome::playground_offered(&root), Some(false));
        assert!(shown(event(&mut root, Event::Act { action: Action::Pages(Act::Playground) })).is_none());
    }
}
#[test]
fn a_connected_forge_without_a_model_opens_model() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    answer(&mut root, false);
    account(&mut root, accounts, 18, false);
    let mut out = rows(&mut root, forges.unwrap(), 3);
    let step = Step::Model { way: None };
    assert_eq!(pages::welcome::decision(&root), Some(FirstRun::Unfinished { step }));
    assert_eq!(out.pop(), Some(Request::Show { address: Address::Welcome { step }, replace: true }));
}
#[test]
fn the_playgrounds_rows_do_not_make_a_store_whole() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    answer(&mut root, true);
    account(&mut root, accounts, 17, true);
    rows(&mut root, forges.unwrap(), wire::FORGE);
    assert_eq!(pages::welcome::decision(&root), Some(FirstRun::Empty));
    assert_eq!(pages::welcome::playground_offered(&root), Some(true));
}
#[test]
fn the_welcome_waits_for_its_facts() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    account(&mut root, accounts, 18, true);
    rows(&mut root, forges.unwrap(), 3);
    assert_eq!(pages::welcome::decision(&root), None);
    assert!(!decided(&root));
    answer(&mut root, false);
    let mut out = Queue::uncapped();
    crate::fire(&mut root, &f::env(&f::limits()), &mut out);
    assert!(decided(&root));
    assert!(moved(out, true));
}
#[test]
fn a_refused_forges_watch_counts_as_no_forge() {
    for end in [c::WatchEnd::NotAllowed, c::WatchEnd::NotServed, c::WatchEnd::SubjectEnded] {
        let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
        answer(&mut root, false);
        account(&mut root, accounts, 18, false);
        up(&mut root, Up::WatchEnded { watch: forges.unwrap(), end });
        assert_eq!(pages::welcome::decision(&root), Some(FirstRun::Empty));
        assert!(decided(&root));
    }
}
#[test]
fn an_ended_accounts_watch_counts_as_no_account() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    answer(&mut root, false);
    rows(&mut root, forges.unwrap(), 3);
    up(&mut root, Up::WatchEnded { watch: accounts, end: c::WatchEnd::NotAllowed });
    assert_eq!(pages::welcome::decision(&root), Some(FirstRun::Unfinished { step: Step::Model { way: None } }));
}
#[test]
fn a_later_step_never_moves_on() {
    for step in [Step::Forge { forge: None }, Step::Model { way: None }, Step::Ready] {
        let (mut root, _, accounts, forges) = opened(true, step);
        answer(&mut root, false);
        account(&mut root, accounts, 18, true);
        assert!(!moved(rows(&mut root, forges.unwrap(), 3), true));
        assert!(!decided(&root));
    }
}
fn choose_playground(root: &mut Domain, act: Act, show: Option<(Address, bool)>) {
    let out = event(root, Event::Act { action: Action::Pages(act) });
    let mut started = false;
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Send { request, .. } } } =
            request
        {
            let jig_client::Ask::Family { scope: c::Scope::Deployment, record } = request else {
                panic!("a playground start is a deployment forge command");
            };
            assert_eq!(
                wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request,
                w::Request::StartPlayground
            );
            assert!(!started, "only one start is sent");
            started = true;
        }
    }
    assert!(started);
    assert_eq!(shown(out), show);
}

#[test]
fn try_the_playground_sends_one_start_and_stays_on_either_welcome_address() {
    for step in [Step::Welcome, Step::WelcomeAsked] {
        let (mut root, _, _, forges) = opened(true, step);
        assert!(shown(event(&mut root, Event::Act { action: Action::Pages(Act::Playground) })).is_none());
        answer(&mut root, false);
        forge_rows(&mut root, forges.unwrap(), None, false);
        choose_playground(&mut root, Act::Playground, None);
        assert!(root.forge().playground_starting());
    }
}
#[test]
fn the_chosen_playground_opens_home_after_running_and_membership() {
    const OTHER: u32 = f::PROJECT + 1;
    let wait = Address::Welcome { step: Step::WelcomeAsked };
    let no_project = Address::Chats { filter: ChatsFilter::All };
    for (step, outside, replace, running_first) in [
        (Step::Welcome, None, false, true),
        (Step::WelcomeAsked, None, false, false),
        (Step::Forge { forge: None }, None, true, true),
        (Step::Model { way: None }, None, true, false),
        (Step::Welcome, Some(no_project), true, false),
    ] {
        let (mut root, me, _, forges) = opened(true, step);
        answer(&mut root, false);
        forge_rows(&mut root, forges.unwrap(), None, false);
        let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
        let playground = frame.projects.get(0).unwrap().clone();
        let mut other = playground.clone();
        other.project = OTHER;
        frame.projects =
            if outside.is_some() { List::with_capacity(0) } else { List::from_boxed(Box::new([other.clone()])) };
        deliver(&mut root, me, c::Delivery::Me(Box::new(frame.clone())));
        if let Some(address) = outside {
            event(&mut root, Event::Went { place: Place::Address(address) });
            assert!(pages::welcome::no_project(&root));
        }
        choose_playground(&mut root, Act::Playground, replace.then_some((wait.clone(), false)));
        if replace {
            assert_eq!(shown(go(&mut root, Step::WelcomeAsked)), None);
        }
        frame.projects = List::from_boxed(Box::new([other, playground]));
        let member = c::Delivery::Me(Box::new(frame));
        let running = || playground::page_with_state(w::PlaygroundState::Running);
        let (before, arrived) = if running_first {
            let before = playground::deliver_playground_read(&mut root, running());
            (before, deliver(&mut root, me, member))
        } else {
            let before = deliver(&mut root, me, member);
            let starting = playground::deliver_playground_read(
                &mut root,
                playground::page_with_state(w::PlaygroundState::Starting),
            );
            assert!(shown(starting).is_none(), "membership and Starting do not open Home");
            (before, playground::deliver_playground_read(&mut root, running()))
        };
        assert_eq!(shown(before), None);
        assert_eq!(shown(arrived), Some((Address::Home { project: f::PROJECT }, replace)));
        assert_eq!(root.pages().project(), Some(f::PROJECT));
        assert!(shown(playground::deliver_playground_read(&mut root, running())).is_none());
        event(&mut root, Event::Act { action: Action::Pages(Act::Project { project: OTHER }) });
        assert_eq!(root.pages().project(), Some(OTHER));
    }
}
#[test]
fn retry_playground_requires_a_failure_and_retries_in_place() {
    let (mut root, _, _, forges) = opened(true, Step::WelcomeAsked);
    answer(&mut root, false);
    forge_rows(&mut root, forges.unwrap(), None, false);
    event(&mut root, Event::Act { action: Action::Pages(Act::RetryPlayground) });
    assert!(!root.forge().playground_starting());
    event(&mut root, Event::Act { action: Action::Pages(Act::Playground) });
    let first = root.forge().playground_request().unwrap();
    crate::route::told(
        &mut root,
        &f::env(&f::limits()),
        Told::Answered {
            key: jig_client::Key { asker: crate::owner::Owner::Forge.asker(), number: first.raw() },
            outcome: jig_client::Outcome::Answered(jig_client::Answered::Family(jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::answer(&w::Answer {
                    outcome: w::Outcome::StartFailed(w::StartFailed { why: w::StartFailure::Account }),
                }),
            })),
        },
        &mut Queue::uncapped(),
    );
    assert!(root.forge().playground_failure().is_some());
    choose_playground(&mut root, Act::RetryPlayground, None);
    assert!(root.forge().playground_starting());
    assert!(root.forge().playground_failure().is_none());
    assert_ne!(root.forge().playground_request().unwrap(), first);
}
#[test]
fn the_model_step_sends_the_accounts_acts() {
    use pages::connect_model::Act as A;
    let (mut root, _, _, _) = opened(false, Step::Model { way: None });
    go(&mut root, Step::Model { way: Some(crate::ModelWay { source: None, provider: 17, kind: crate::WayKind::Key }) });
    event(&mut root, Event::AccountKey { value: Secret::new(b"private-test-key".as_slice().into()) });
    let mut out =
        event(&mut root, Event::Act { action: Action::Pages(Act::ConnectModel(A::Submit { name: [1; 16] })) });
    let mut sent = false;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Send { value: Some(value), .. } },
        } = request
        {
            assert_eq!(value.expose(), b"private-test-key");
            sent = true;
        }
    }
    assert!(sent);
    assert!(!root.pages().connect_model().unwrap().request.has_key());
}
#[test]
fn leaving_the_welcome_keeps_the_sessions_forges() {
    let (mut root, _, _, forges) = opened(true, Step::Welcome);
    let watch = forges.unwrap();
    up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    let mut out = event(&mut root, Event::Went { place: Place::Address(Address::Chats { filter: ChatsFilter::All }) });
    let mut closed = false;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch: closing } },
        } = request
        {
            closed |= closing == watch;
        }
    }
    assert!(!closed);
    assert!(root.pages().welcome().is_none());
}
#[test]
fn losing_the_owner_role_keeps_the_sessions_watch() {
    let (mut root, me, _, forges) = opened(true, Step::Welcome);
    let watch = forges.unwrap();
    up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    let c::WatchEvent::Delivered(frame) = f::frame(f::PARTY) else { panic!("frame") };
    let mut out = deliver(&mut root, me, frame);
    let mut closed = false;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch: closing } },
        } = request
        {
            closed |= closing == watch;
        }
    }
    assert!(!closed);
}
#[test]
fn an_invalid_forges_document_counts_as_no_forge() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    answer(&mut root, true);
    account(&mut root, accounts, 18, true);
    assert!(!moved(
        up(
            &mut root,
            Up::FamilyDelivered {
                watch: forges.unwrap(),
                record: jig_client::Family {
                    family: wire::FORGE,
                    version: wire::CLIENT_VERSION,
                    bytes: Box::new([255])
                },
                digest: [0; 32],
            }
        ),
        true
    ));
    assert!(decided(&root));
    let forge::forges::State::Ended = root.forges() else { panic!("invalid rows end the watch") };
}

fn strip_forges(root: &mut Domain, watch: Token, connection: Option<w::Connection>) {
    let mut forges = List::with_capacity(1);
    if let Some(connection) = connection {
        forges
            .push(w::ForgeRow {
                installation_revision: 0,
                catching_up: None,
                starts_with: w::StartsWith::Repository,
                makings: List::with_capacity(0),
                host: b"git.example:3000".as_slice().into(),
                number: 3,
                kind: w::Kind::Forgejo,
                mode: w::Mode::Owned,
                connection,
                offer: w::Offer::Offered,
                first: None,
                installations: List::with_capacity(0),
                ended: None,
                app: None,
                web: None,
                repositories: List::with_capacity(0),
                owned: None,
                admin: false,
                read_only: false,
                ended_stop: None,
            })
            .unwrap();
    }
    up(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::forges(&w::Forges {
                    playground_revision: 0,
                    forges,
                    full: List::with_capacity(0),
                    linked: false,
                }),
            },
            digest: [0; 32],
        },
    );
}
#[test]
fn the_setup_strip_shows_while_there_is_no_demo_and_the_first_run_is_not_over() {
    use pages::welcome;
    let (mut root, _, accounts, forges) = opened(true, Step::Model { way: None });
    event(&mut root, Event::Went { place: Place::Address(Address::Chats { filter: ChatsFilter::All }) });
    assert!(welcome::setup(&root).is_none());
    account(&mut root, accounts, 18, false);
    strip_forges(&mut root, forges.unwrap(), None);
    assert!(welcome::setup(&root).is_none());
    answer(&mut root, false);
    assert!(welcome::setup(&root).is_some());
    answer(&mut root, true);
    assert!(welcome::setup(&root).is_some());
}
#[test]
fn the_strip_names_what_is_missing_and_a_non_owner_misses_the_model_alone() {
    use pages::welcome;
    for owner in [false, true] {
        let (mut root, _, accounts, forges) = opened(owner, Step::Model { way: None });
        answer(&mut root, false);
        account(&mut root, accounts, 18, false);
        strip_forges(&mut root, forges.unwrap(), None);
        let setup = welcome::setup(&root).unwrap();
        assert_eq!(setup.forge, owner);
        assert!(setup.model);
        account(&mut root, accounts, 18, true);
        if owner {
            let setup = welcome::setup(&root).unwrap();
            assert!(setup.forge);
            assert!(!setup.model);
        } else {
            assert_eq!(welcome::setup(&root), None, "a usable model makes a non-owner's store whole: no strip");
        }
    }
}
#[test]
fn continue_setting_up_goes_to_the_first_step_not_done() {
    use pages::welcome;
    let (mut root, _, accounts, forges) = opened(true, Step::Model { way: None });
    let watch = forges.unwrap();
    answer(&mut root, false);
    account(&mut root, accounts, 18, false);
    strip_forges(&mut root, watch, None);
    assert_eq!(welcome::setup(&root).unwrap().step, Step::Forge { forge: None });
    strip_forges(&mut root, watch, Some(w::Connection::Connecting));
    assert_eq!(welcome::setup(&root).unwrap().step, Step::Model { way: None });
    account(&mut root, accounts, 18, true);
    assert_eq!(welcome::setup(&root).unwrap().step, Step::Ready);
    strip_forges(
        &mut root,
        watch,
        Some(w::Connection::Connected(w::Connected { id: 42, login: b"temper".as_slice().into() })),
    );
    assert_eq!(welcome::decision(&root), Some(FirstRun::Whole));
    rows(&mut root, watch, 3);
    assert!(welcome::setup(&root).is_none());
    account(&mut root, accounts, 18, false);
    let setup = welcome::setup(&root).unwrap();
    assert!(!setup.forge);
    assert!(setup.model);
    assert_eq!(setup.step, Step::Model { way: None });
}

#[test]
fn the_playground_forge_shows_while_the_forge_half_holds() {
    let (mut root, _, accounts, forges) = opened(true, Step::Model { way: None });
    let watch = forges.unwrap();
    playground::deliver_playground_read(
        &mut root,
        Readout::Family { family: wire::FORGE, record: Some(playground::answer(b"Change the title")) },
    );
    event(&mut root, Event::Act { action: Action::Pages(Act::Playground) });
    account(&mut root, accounts, 18, true);
    rows(&mut root, watch, wire::FORGE);
    assert_eq!(forge::listed::playground(root.forge()).unwrap().1.number, wire::FORGE);
    rows(&mut root, watch, 3);
    assert!(forge::listed::playground(root.forge()).is_none());
}

#[test]
fn without_a_playground_model_usable_reads_the_documents_usable() {
    for (document_usable, line_usable) in [(true, false), (false, true), (false, false), (true, true)] {
        let (mut root, _, accounts, _) = opened(false, Step::Model { way: None });
        answer(&mut root, false);
        let mut document = playground::accounts(Some(18), line_usable, false);
        document.usable = document_usable;
        deliver(&mut root, accounts, c::Delivery::Accounts(Box::new(document)));
        assert_eq!(pages::welcome::model_usable(&root), Some(document_usable));
    }
}

#[test]
fn with_a_playground_model_usable_reads_other_providers_lines() {
    for (provider, document_usable, line_usable, expected) in
        [(18, true, false, false), (18, false, true, true), (17, true, true, false)]
    {
        let (mut root, _, accounts, _) = opened(false, Step::Model { way: None });
        answer(&mut root, true);
        let mut document = playground::accounts(Some(provider), line_usable, false);
        document.usable = document_usable;
        deliver(&mut root, accounts, c::Delivery::Accounts(Box::new(document)));
        assert_eq!(pages::welcome::model_usable(&root), Some(expected));
    }
}

#[test]
fn the_playground_deployment_watch_follows_the_pages_need_for_a_model() {
    let (mut root, me, accounts, forges) = opened(true, Step::Model { way: None });
    event(&mut root, Event::Went { place: Place::Address(Address::Changes { project: f::PROJECT }) });
    account(&mut root, accounts, 18, false);
    let mut out = playground::deliver_playground_read(
        &mut root,
        Readout::Family { family: wire::FORGE, record: Some(playground::answer(b"Change the title")) },
    );
    assert!(playground::deployment_watch(&mut out).is_none(), "Work draws no deployment model facts");
    let mut out = event(&mut root, Event::Went { place: Place::Address(Address::Welcome { step: Step::Ready }) });
    let watch = playground::deployment_watch(&mut out).expect("Ready judges a usable model");
    up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    playground::deliver_deployment(&mut root, watch, playground::deployment(&[playground::OTHER_ACCOUNT]));
    assert!(forge::model::owner_deployment(root.forge(), root.client()).is_some());
    let mut out = event(&mut root, Event::Went { place: Place::Address(Address::Changes { project: f::PROJECT }) });
    let mut closed = false;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch: closing } },
        } = request
        {
            closed |= closing == watch;
        }
    }
    assert!(closed, "leaving the model reader drops its deployment watch");
    assert!(forge::model::owner_deployment(root.forge(), root.client()).is_none());

    // Without a project the outside screen, not Work's frame, draws the setup destination.
    rows(&mut root, forges.expect("session forges"), 3);
    let mut frame = root.pages().me(root.client()).unwrap().clone();
    frame.projects.clear();
    let mut out = deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
    assert!(root.pages().project().is_none());
    assert!(
        playground::deployment_watch(&mut out).is_some(),
        "the no-project setup link judges its destination's model"
    );
}

#[test]
fn ready_and_the_strip_count_an_owners_deployment_model() {
    let (mut root, _, accounts, _) = opened(true, Step::Model { way: None });
    account(&mut root, accounts, 18, false);
    let mut out = playground::deliver_playground_read(
        &mut root,
        Readout::Family { family: wire::FORGE, record: Some(playground::answer(b"Change the title")) },
    );
    let watch = playground::deployment_watch(&mut out).expect("owner start opens the deployment watch");
    let mut out = playground::deliver_deployment(
        &mut root,
        watch,
        playground::deployment(&[playground::PLAYGROUND_ACCOUNT, playground::OTHER_ACCOUNT]),
    );
    assert!(playground::removed(&mut out).is_empty(), "removal waits for the running read");
    assert_eq!(pages::welcome::model_usable(&root), Some(true));

    let mut out = playground::deliver_playground_read(
        &mut root,
        Readout::Family { family: wire::FORGE, record: Some(playground::answer(b"Change the title")) },
    );
    assert!(playground::removed(&mut out).is_empty());
    assert_eq!(pages::welcome::model_usable(&root), Some(true), "the watch keeps the model after removal");
    playground::deliver_deployment(&mut root, watch, playground::deployment(&[playground::OTHER_ACCOUNT]));
    assert_eq!(pages::welcome::model_usable(&root), Some(true), "removed playground account changes nothing");

    let (mut member, _, accounts, _) = opened(false, Step::Model { way: None });
    answer(&mut member, true);
    account(&mut member, accounts, 18, false);
    assert_eq!(pages::welcome::model_usable(&member), Some(false));
}

pub(super) fn ready_default() -> (Domain, Token) {
    let (root, me, _) = ready_default_with_forges();
    (root, me)
}
pub(super) fn ready_default_with_forges() -> (Domain, Token, Token) {
    let (mut root, me, accounts, forges) = opened(true, Step::Ready);
    answer(&mut root, false);
    account(&mut root, accounts, 18, true);
    let forges = forges.unwrap();
    forge_rows(&mut root, forges, Some(3), false);
    (root, me, forges)
}
pub(super) fn press_default(root: &mut Domain) -> Queue<Request> {
    event(root, Event::Act { action: Action::Pages(Act::MakeDefault) })
}
pub(super) fn default_answer(root: &mut Domain, outcome: jig_client::Outcome) -> Queue<Request> {
    let key = root.pages().default_project().making.expect("pending first project");
    let mut out = Queue::uncapped();
    crate::route::told(root, &f::env(&f::limits()), Told::Answered { key, outcome }, &mut out);
    out
}
#[test]
fn ready_makes_default_once_per_press_with_a_drawn_key() {
    let (mut root, _) = ready_default();
    let mut out = press_default(&mut root);
    let key = root.pages().default_project().making.unwrap();
    assert_eq!(key.asker, crate::owner::Owner::Welcome.asker());
    let mut sends = 0_u32;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Send { request, key: name, .. } },
        } = request
        {
            assert_eq!(
                request,
                jig_client::Ask::Jig(Box::new(c::Ask::MakeProject {
                    name: c::Text::new(b"hello".as_slice().into(), 64).unwrap(),
                    policy: 1,
                }))
            );
            assert_ne!(
                name,
                crate::key::named(crate::key::TOOLS, &crate::key::Name::new(b"welcome-default-1").unwrap())
            );
            sends += 1;
        }
    }
    assert_eq!(sends, 1);
    assert!(press_default(&mut root).is_empty());
    go(&mut root, Step::Model { way: None });
    go(&mut root, Step::Ready);
    assert!(press_default(&mut root).is_empty());
    assert_eq!(root.pages().default_project().making, Some(key));
}
#[test]
fn default_without_a_target_waits_for_membership_then_opens_home_once() {
    let (mut root, me) = ready_without_first();
    press_default(&mut root);
    let home = Address::Home { project: 77 };
    assert!(
        !home_moved(
            default_answer(
                &mut root,
                jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                    c::DocumentOutcome::ProjectMade { project: 77 }
                )),))
            ),
            false
        ),
        "no project path before me lists it"
    );
    assert_eq!(root.pages().default_project().project, Some(77));
    assert!(press_default(&mut root).is_empty(), "waiting for me does not send another MakeProject");
    let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
    frame.projects = List::from_boxed(Box::new([f::project(77, b"hello")]));
    assert!(home_moved(deliver(&mut root, me, c::Delivery::Me(Box::new(frame.clone()))), false));
    event(&mut root, Event::Went { place: Place::Address(home.clone()) });
    assert_eq!(root.pages().address(), &home);
    assert_eq!(root.pages().project(), Some(77));
    assert_eq!(root.pages().default_project().project, None);
    assert!(!home_moved(deliver(&mut root, me, c::Delivery::Me(Box::new(frame))), false));
}

#[test]
fn default_name_taken_opens_only_the_persons_default() {
    for own_default in [false, true] {
        let (mut root, me) = ready_default();
        if own_default {
            let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
            frame.projects.get_mut(0).unwrap().name =
                c::DocumentText::complete(c::Text::new(b"Hello".as_slice().into(), 64).unwrap());
            deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
        }
        press_default(&mut root);
        let out = default_answer(
            &mut root,
            jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
                refusal: c::Refusal::NameTaken,
                at: None,
            })),
        );
        assert!(!home_moved(out, false));
        assert_eq!(root.pages().adopting(f::PROJECT).is_some(), own_default);
        assert_eq!(
            root.pages().default_project().ended,
            if own_default { None } else { Some(pages::welcome::Ended::Refused(c::Refusal::NameTaken)) }
        );
    }
}
pub(super) fn name_default(root: &mut Domain, words: &[u8]) -> Queue<Request> {
    event(root, Event::Act { action: Action::Pages(Act::DefaultName { words: words.into() }) })
}
pub(super) fn made_name(out: &mut Queue<Request>) -> Option<Box<[u8]>> {
    let mut name = None;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Send { request: jig_client::Ask::Jig(ask), .. } },
        } = request
            && let c::Ask::MakeProject { name: made, policy: 1 } = *ask
        {
            name = Some(made.into_bytes());
        }
    }
    name
}
#[test]
fn ready_makes_the_first_project_as_named() {
    let (mut root, me) = ready_default();
    assert_eq!(
        root.pages()
            .default_project()
            .shown(&pages::welcome::offered(root.pages().welcome_first(), root.pages().welcome_copies())),
        b"hello"
    );
    assert!(name_default(&mut root, b"  Shop ").is_empty());
    let mut out = press_default(&mut root);
    assert_eq!(made_name(&mut out).as_deref(), Some(b"Shop".as_slice()));
    // While it is out, the name stays as asked.
    name_default(&mut root, b"Other");
    assert_eq!(
        root.pages()
            .default_project()
            .asked(&pages::welcome::offered(root.pages().welcome_first(), root.pages().welcome_copies())),
        b"Shop"
    );
    // Taken, it opens the person's project of that name.
    let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
    frame.projects.get_mut(0).unwrap().name =
        c::DocumentText::complete(c::Text::new(b"Shop".as_slice().into(), 64).unwrap());
    deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
    let out = default_answer(
        &mut root,
        jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
            refusal: c::Refusal::NameTaken,
            at: None,
        })),
    );
    assert!(!home_moved(out, false));
    assert!(root.pages().adopting(f::PROJECT).is_some());
    assert_eq!(root.pages().default_project().ended, None);
}
#[test]
fn ready_asks_for_a_name_before_making_anything() {
    let (mut root, _) = ready_default();
    name_default(&mut root, b"   ");
    assert!(made_name(&mut press_default(&mut root)).is_none());
    assert!(root.pages().default_project().unnamed);
    assert_eq!(root.pages().default_project().making, None);
    name_default(&mut root, b"S");
    assert!(!root.pages().default_project().unnamed);
    // jig's name bound holds the field: a longer name leaves it as it was.
    name_default(&mut root, &[b'x'; NAME_BYTES + 1]);
    assert_eq!(
        root.pages()
            .default_project()
            .shown(&pages::welcome::offered(root.pages().welcome_first(), root.pages().welcome_copies())),
        b"S"
    );
    assert_eq!(made_name(&mut press_default(&mut root)).as_deref(), Some(b"S".as_slice()));
}
#[test]
fn default_refused_or_unknown_offers_a_new_attempt_without_sending_anything() {
    for outcome in [
        jig_client::Outcome::Unknown,
        jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
            refusal: c::Refusal::Provider,
            at: None,
        })),
    ] {
        let (mut root, _) = ready_default();
        press_default(&mut root);
        let key = root.pages().default_project().making.unwrap();
        assert!(default_answer(&mut root, outcome).is_empty());
        assert!(root.pages().default_project().ended.is_some());
        assert!(root.pages().default_project().making.is_none());
        press_default(&mut root);
        assert_ne!(root.pages().default_project().making, Some(key));
        assert!(root.pages().default_project().ended.is_none());
    }
}
#[test]
fn default_is_refused_until_both_forge_and_model_are_done() {
    let (mut root, _, accounts, forges) = opened(true, Step::Ready);
    answer(&mut root, false);
    account(&mut root, accounts, 18, true);
    forge_rows(&mut root, forges.unwrap(), None, false);
    assert!(press_default(&mut root).is_empty());
    account(&mut root, accounts, 18, false);
    rows(&mut root, forges.unwrap(), 3);
    assert!(press_default(&mut root).is_empty());
}

#[test]
fn ready_offers_the_first_repository_name_within_jigs_bound() {
    const LONG_REPOSITORY_BYTES: usize = 40;
    let at_bound = [b'A'; NAME_BYTES];
    let over_bound = [b'a'; LONG_REPOSITORY_BYTES];
    let cut = [b'a'; NAME_BYTES];
    for (name, expected) in [
        (b"hello".as_slice(), b"hello".as_slice()),
        (b".github".as_slice(), b"github".as_slice()),
        ("éa".as_bytes(), b"a".as_slice()),
        (b"".as_slice(), b"my-project".as_slice()),
        (b"--".as_slice(), b"my-project".as_slice()),
        ("aéb".as_bytes(), b"my-project".as_slice()),
        (b"home".as_slice(), b"my-project".as_slice()),
        (b"Sign-In".as_slice(), b"my-project".as_slice()),
        (at_bound.as_slice(), at_bound.as_slice()),
        (over_bound.as_slice(), cut.as_slice()),
        (b"abcdefghijklmnopqrstuvwxyz12345-TAIL".as_slice(), b"abcdefghijklmnopqrstuvwxyz12345".as_slice()),
    ] {
        let first = pages::welcome::First {
            forge: 3,
            owner: b"work".as_slice().into(),
            name: name.into(),
            source: pages::welcome::FirstSource::Made,
        };
        assert_eq!(pages::welcome::offered(Some(&first), None).as_ref(), expected, "{name:?}");
    }
    assert_eq!(pages::welcome::offered(None, None).as_ref(), b"my-project");
}
pub(super) fn shown_name(root: &Domain) -> Box<[u8]> {
    root.pages().default_project().shown(&root.pages().welcome_offered()).into()
}
#[test]
fn ready_follows_first_repository_rows_until_the_person_writes() {
    let (mut root, _, _, forges) = opened(true, Step::Ready);
    assert_eq!(shown_name(&root).as_ref(), b"my-project");
    forge_rows(&mut root, forges.unwrap(), Some(3), false);
    assert_eq!(
        root.pages().welcome_first(),
        Some(&pages::welcome::First {
            forge: 3,
            owner: b"work".as_slice().into(),
            name: b"hello".as_slice().into(),
            source: pages::welcome::FirstSource::Made
        })
    );
    assert_eq!(shown_name(&root).as_ref(), b"hello");
    forge_rows(&mut root, forges.unwrap(), Some(3), true);
    assert_eq!(shown_name(&root).as_ref(), b"my-project");
}
#[test]
fn ready_keeps_written_and_emptied_names_across_new_rows() {
    for written in [b"Shop".as_slice(), b"".as_slice(), b"my-project".as_slice()] {
        let (mut root, _, _, forges) = opened(true, Step::Ready);
        name_default(&mut root, written);
        forge_rows(&mut root, forges.unwrap(), Some(3), false);
        assert_eq!(shown_name(&root).as_ref(), written);
        go(&mut root, Step::Model { way: None });
        go(&mut root, Step::Ready);
        assert_eq!(shown_name(&root).as_ref(), written);
    }
}
#[test]
fn the_welcome_decision_waits_for_the_deployment_read() {
    let (mut root, _, accounts, forges) = opened(true, Step::Welcome);
    playground_answer(&mut root, false);
    account(&mut root, accounts, 18, false);
    forge_rows(&mut root, forges.unwrap(), None, false);
    assert!(root.forge().playground_answered());
    assert_eq!(pages::welcome::decision(&root), None);
    assert!(!decided(&root));
    crate::tests::deployment::answer(&mut root, true, true);
    assert_eq!(pages::welcome::decision(&root), Some(FirstRun::Empty));
    assert!(decided(&root), "the deployment answer rebuilds the page");
}
#[test]
fn the_playground_offer_waits_for_the_deployment_and_requires_its_welcome() {
    let (mut root, _, _, forges) = opened(true, Step::Welcome);
    playground_answer(&mut root, false);
    forge_rows(&mut root, forges.unwrap(), None, false);
    assert_eq!(pages::welcome::playground_offered(&root), None);
    crate::tests::deployment::answer(&mut root, false, true);
    assert_eq!(pages::welcome::playground_offered(&root), Some(false));
    crate::tests::deployment::answer(&mut root, true, false);
    assert_eq!(pages::welcome::playground_offered(&root), Some(true), "the offer does not require an owned forge");
}

fn home_moved(mut out: Queue<Request>, replace: bool) -> bool {
    while let Some(request) = out.pop() {
        if let Request::Show { address: Address::Home { .. }, replace: replaced } = request {
            assert_eq!(replaced, replace);
            return true;
        }
    }
    false
}

pub(super) fn ready_without_first() -> (Domain, Token) {
    let (mut root, me, accounts, forges) = opened(true, Step::Ready);
    answer(&mut root, false);
    account(&mut root, accounts, 18, true);
    forge_rows(&mut root, forges.unwrap(), Some(3), true);
    (root, me)
}

#[test]
fn step_marks_tick_facts_and_keep_the_address_current() {
    // Each row gives the ticks for no facts, model alone, forge alone, and both.
    for (step, current, ticks) in [
        (
            Step::Welcome,
            0_u8,
            [
                [false, false, false, false],
                [false, false, true, false],
                [false, true, false, false],
                [false, true, true, false],
            ],
        ),
        (
            Step::Forge { forge: None },
            1,
            [
                [true, false, false, false],
                [true, false, true, false],
                [true, false, false, false],
                [true, false, true, false],
            ],
        ),
        (
            Step::Model { way: None },
            2,
            [
                [true, false, false, false],
                [true, false, false, false],
                [true, true, false, false],
                [true, true, false, false],
            ],
        ),
        (
            Step::Ready,
            3,
            [
                [true, false, false, false],
                [true, false, true, false],
                [true, true, false, false],
                [true, true, true, false],
            ],
        ),
    ] {
        for ((forge, model), expected) in
            [(false, false), (false, true), (true, false), (true, true)].into_iter().zip(ticks)
        {
            let marks = pages::welcome::step_marks(step, forge, model);
            assert_eq!(marks.map(|mark| mark.ticked), expected, "{step:?}, forge {forge}, model {model}");
            assert_eq!(marks.map(|mark| mark.current), [current == 0, current == 1, current == 2, current == 3]);
        }
    }
    for (step, equivalent) in [
        (Step::WelcomeAsked, Step::Welcome),
        (Step::Forge { forge: Some(crate::Choice::Owned) }, Step::Forge { forge: None }),
        (
            Step::Model { way: Some(crate::ModelWay { provider: 17, kind: crate::WayKind::Key, source: None }) },
            Step::Model { way: None },
        ),
    ] {
        assert_eq!(pages::welcome::step_marks(step, true, true), pages::welcome::step_marks(equivalent, true, true));
    }
}

#[test]
fn the_asked_welcome_stays_until_the_store_is_whole() {
    for (forge, model, whole) in [(false, false, false), (false, true, false), (true, false, false), (true, true, true)]
    {
        let (mut root, _, accounts, forges) = opened(true, Step::WelcomeAsked);
        answer(&mut root, false);
        account(&mut root, accounts, 18, model);
        let out = forge_rows(&mut root, forges.unwrap(), if forge { Some(3) } else { None }, false);
        assert_eq!(shown(out), if whole { Some((Address::Chats { filter: ChatsFilter::All }, true)) } else { None });
        assert!(decided(&root));
        assert_eq!(root.pages().address(), &Address::Welcome { step: Step::WelcomeAsked });
    }
}

#[test]
fn model_step_selects_each_welcome_shape_and_usable_wins_at_every_way() {
    use crate::{ModelWay, WayKind};
    use pages::{
        accounts::Way,
        connect_model::Act as A,
        welcome::{ModelStep as S, model_step},
    };
    let sign_in = Way::SignIn { provider: 17, plan: true };
    for (kind, started, finishing, ended, expected) in [
        (None, false, false, false, S::Choose),
        (Some(WayKind::Key), false, false, false, S::Key { way: Way::Key { provider: 17 } }),
        (Some(WayKind::Program), false, false, false, S::Program { way: Way::Program { provider: 17 } }),
        (Some(WayKind::SignIn), false, false, false, S::SignIn { way: sign_in }),
        (Some(WayKind::SignIn), true, false, false, S::Away { way: sign_in }),
        (Some(WayKind::SignIn), true, false, true, S::SignIn { way: sign_in }),
        (Some(WayKind::SignIn), true, true, false, S::Finishing { way: sign_in }),
    ] {
        let (mut root, me, accounts, _) = opened(false, Step::Model { way: None });
        let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
        frame.providers.get_mut(0).unwrap().programs = List::with_capacity(1);
        frame
            .providers
            .get_mut(0)
            .unwrap()
            .programs
            .push(c::Text::new(b"Claude Code".as_slice().into(), 32).unwrap())
            .unwrap();
        deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
        let step = Step::Model {
            way: match kind {
                Some(kind) => Some(ModelWay { provider: 17, kind, source: None }),
                None => None,
            },
        };
        go(&mut root, step);
        if started {
            let act = A::SignIn { name: [1; 16], way: sign_in };
            let mut out = event(&mut root, Event::Act { action: Action::Pages(Act::ConnectModel(act)) });
            let mut stored = event(&mut root, Event::Client { event: jig_client::Event::Stored });
            while let Some(request) = stored.pop() {
                out.push(request);
            }
            let attempt = model_attempt(&out);
            up(
                &mut root,
                Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    answer: Some(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                        c::DocumentOutcome::AccountSignInStarted {
                            source: 43,
                            address: b"https://accounts.example/sign-in".as_slice().into(),
                        },
                    )))),
                    why: None,
                },
            );
            if finishing {
                event(&mut root, Event::SignInAddress { value: Secret::new(b"fixture".as_slice().into()) });
                let out = event(
                    &mut root,
                    Event::Act { action: Action::Pages(Act::ConnectModel(A::Finish { name: [2; 16] })) },
                );
                let attempt = model_attempt(&out);
                up(
                    &mut root,
                    Up::Answer {
                        attempt,
                        envelope: skein_lib::RequestEnvelope::Final,
                        answer: Some(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                            c::DocumentOutcome::AccountFinishing { source: 43 },
                        )))),
                        why: None,
                    },
                );
            }
        }
        if ended {
            let mut document = playground::accounts(None, false, false);
            document.last_end = Some(c::AccountLastEnd {
                source: 43,
                end: c::AccountEnd::Failed { failure: c::AccountFailure::SignInAgain },
            });
            document.signing = List::with_capacity(1);
            document
                .signing
                .push(c::AccountSignIn { source: 43, provider: 17, holder: c::AccountHolder::Party(73) })
                .unwrap();
            deliver(&mut root, accounts, c::Delivery::Accounts(Box::new(document.clone())));
            document.signing.clear();
            deliver(&mut root, accounts, c::Delivery::Accounts(Box::new(document)));
        }
        assert_eq!(model_step(&root), Some(expected));
        account(&mut root, accounts, 17, true);
        assert_eq!(model_step(&root), Some(S::Usable), "usable at {step:?}");
    }
    let root = crate::unlinked(&f::limits(), f::SEED);
    assert_eq!(model_step(&root), None);
}

fn model_attempt(out: &Queue<Request>) -> Token {
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Send { attempt, .. } } } =
            request
        {
            return *attempt;
        }
    }
    panic!("Model request sent")
}

#[test]
fn ready_creates_while_the_declared_accounts_host_check_is_out() {
    let way = pages::accounts::Way::Program { provider: 17 };
    let step = Step::Model { way: Some(pages::connect_model::model_way(way)) };
    let (mut root, me, accounts, forges) = opened(true, step);
    answer(&mut root, false);
    let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
    let offer = frame.providers.get_mut(0).unwrap();
    offer.programs = List::with_capacity(1);
    offer.programs.push(c::Text::new(b"claude_code".as_slice().into(), 32).unwrap()).unwrap();
    deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
    account(&mut root, accounts, 17, false);
    forge_rows(&mut root, forges.unwrap(), Some(3), false);
    event(
        &mut root,
        Event::Act {
            action: Action::Pages(Act::ConnectModel(pages::connect_model::Act::SignedIn { name: [1; 16], way })),
        },
    );
    assert_eq!(pages::welcome::model_usable(&root), Some(false));
    assert_eq!(pages::welcome::model_counts(&root), Some(true));
    go(&mut root, Step::Ready);
    let mut making = false;
    for sent in &super::accounts::sends(press_default(&mut root)) {
        if let jig_client::Ask::Jig(ask) = &sent.2
            && let c::Ask::MakeProject { .. } = ask.as_ref()
        {
            making = true;
        }
    }
    assert!(making, "Ready creates while the check is out");
}

#[test]
fn signed_in_reads_linked_the_decision_and_me() {
    for (row, linked, facts, kept, model, project, expected) in [
        ("nothing in", None, false, false, false, false, false),
        ("linked alone", Some(true), false, false, false, false, true),
        ("empty store", Some(false), true, false, false, false, false),
        ("kept unconnected forge", Some(false), true, true, false, false, true),
        ("project alone", Some(false), false, false, false, true, true),
        ("restarted with model", Some(false), true, false, true, false, true),
        ("whole store", Some(false), true, true, true, true, true),
    ] {
        let (mut root, me, accounts, watch) = opened(true, Step::Welcome);
        let mut frame = pages::accounts::current_me(root.client()).unwrap().clone();
        if !project {
            frame.projects = List::with_capacity(0);
        }
        deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
        if facts {
            answer(&mut root, false);
            account(&mut root, accounts, 18, model);
        }
        if let Some(linked) = linked {
            let modes: &[w::Mode] = if kept { &[w::Mode::Connected] } else { &[] };
            let mut record = crate::tests::forges::forges_document(modes, linked);
            if project && kept && model {
                let mut parts = wire::decode_forges(&record.bytes, &w::CEILINGS).unwrap();
                let mut forge = parts.forges.get(0).unwrap().clone();
                forge.connection = w::Connection::Connected(w::Connected { id: 42, login: b"bot".as_slice().into() });
                *parts.forges.get_mut(0).unwrap() = forge;
                record.bytes = wire::forges(&parts);
            }
            up(&mut root, Up::FamilyDelivered { watch: watch.unwrap(), record, digest: [0; 32] });
        }
        if facts {
            let expected_decision = if kept && model && project {
                FirstRun::Whole
            } else if kept || model {
                FirstRun::Unfinished { step: Step::Forge { forge: None } }
            } else {
                FirstRun::Empty
            };
            assert_eq!(pages::welcome::decision(&root), Some(expected_decision), "{row}");
        } else {
            assert_eq!(pages::welcome::decision(&root), None, "{row}");
        }
        assert_eq!(pages::welcome::signed_in(&root), expected, "{row}");
    }
}
