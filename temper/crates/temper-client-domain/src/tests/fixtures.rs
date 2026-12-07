pub mod acts;
use crate::{Address, Event, Limits, Request, forge};
use jig_client::contract::{self, Delivery, DocumentText, HeldRole, Me, MeParty, Needs, PartyKind, WatchEvent};
use skein_lib::{Duration, Env, List, Queue, RequestLimits, Time, Token, Wall};
pub const FORGE_ASKER: jig_client::Asker = jig_client::Asker(1);
pub const NOW: Wall = Wall::EPOCH;
pub const FORGE: u16 = temper_client_protocol_wire::number(temper_client_protocol_wire::Owner::Forge);
pub const PROJECT: u32 = 1;
pub const SEED: u64 = 11;
#[expect(clippy::arithmetic_side_effects, reason = "the request count is the nonzero constant declared here")]
pub fn limits() -> Limits {
    {
        let requests = RequestLimits {
            requests: 4,
            bytes: 262_144,
            out: 16,
            first: Duration::from_millis(10),
            most: Duration::from_millis(80),
            margin: Duration::from_secs(1),
        };
        let client = jig_client::Limits {
            domain: jig_client::DomainLimits {
                accounts: jig_client::AccountCounts { accounts: 16, sources: 8, sign_ins: 4 },
                owners: &[jig_client::Spoken {
                    family: temper_client_protocol_wire::FORGE,
                    version: temper_client_protocol_wire::CLIENT_VERSION,
                    layout: temper_client_protocol_wire::CLIENT_LAYOUT,
                }],
                requests,
                ask_bytes: requests.bytes / u64::from(requests.requests),
                // Page handles, stock ways, project needs and the goals fact, trials and a running trial task.
                handles: 24, // Four findings subjects and one live-goals menu.
                watches: 25, // Four findings subjects and one live-goals menu.
                turn_bytes: 65536,
                backoff: jig_client::Backoff { first: Duration::from_millis(10), most: Duration::from_millis(80) },
                authority: 12,
                heartbeat: Duration::from_millis(100),
                reads: 9, // The rail's project people read and eight page reads.
                parts: 8,
                delegates: 2,
                document_bytes: 65536,
                records: 2,
                kept: 4,
                projects: 2,
                text: 32,
                long_text: 32,
                turn_text: 32,
                rows: 2,
                fields: 4,
                segments: 9,
            },
            exchanges: 8,
        };

        Limits {
            forge: forge::Limits { field_bytes: 256, checks: 8 },
            client,
            launchpad: 0,
            row_uses: 8,
            window_bytes: None,
            opening: crate::limits::Opening::Weight,
            kept: crate::limits::KeptChats::NONE,
        }
    }
}
pub fn env(limits: &Limits) -> Env<Limits> {
    Env { now: Time::ZERO, wall: NOW, limits: *limits }
}
pub fn frame(party: u64) -> WatchEvent {
    WatchEvent::Delivered(Delivery::Me(Box::new(Me {
        charters: List::with_capacity(0),
        providers: List::with_capacity(0),
        providers_cut: false,
        key_bytes: 256,
        redirect_bytes: 256,
        words_bytes: 8192,
        sign_in_expires: Wall::from_nanos(86_400_000_000_000),
        budgets: contract::Budgets::On,
        party: MeParty {
            number: party,
            kind: PartyKind::Person,
            login: DocumentText::complete(contract::Text::new(Box::from(*b"fixture-login"), 32).expect("login fits")),
            name: DocumentText::complete(contract::Text::new(Box::from(*b"Pat"), 32).expect("name fits")),
        },
        projects: List::with_capacity(0),
        needs: Needs { questions: 0, proposals: 0, escalations: 0, person_tasks: 0, words: 0 },
        needs_total: 0,
        updates: contract::Count { value: 0, limited: false },
        results_seen: 0,
        cut: false,
        retention: Duration::from_secs(1000),
        deployment_role: Some(HeldRole::Policy { role: 1 }),
    })))
}
pub fn project(project: u32, name: &[u8]) -> contract::MeProject {
    contract::MeProject {
        left_out: 0,
        project,
        name: DocumentText::complete(contract::Text::new(name.into(), 32).expect("project name fits")),
        role: HeldRole::Owner,
        pool: None,
        templates: List::with_capacity(0),
        creating: None,
        models: List::with_capacity(0),
        defaults: List::with_capacity(0),
        public: None,
        members: 0,
    }
}

pub fn project_frame(party: u64) -> WatchEvent {
    let WatchEvent::Delivered(Delivery::Me(mut me)) = frame(party) else { unreachable!() };
    me.projects = List::from_boxed(Box::new([project(PROJECT, b"Project-1")]));
    WatchEvent::Delivered(Delivery::Me(me))
}

pub const PARTY: u64 = 73;
pub fn on_adoption_page() -> crate::Domain {
    let limits = limits();
    let mut root = crate::unlinked(&limits, SEED);
    let frame = start(&mut root, List::with_capacity(0));
    let mut out = Queue::uncapped();
    confirm_project(&mut root, frame, PARTY, &mut out);
    crate::step(
        &mut root,
        &env(&limits),
        Event::Went { place: crate::Place::Address(Address::Adopt { project: PROJECT }) },
        &mut out,
    );
    root
}
pub fn form_act(root: &mut crate::Domain, act: forge::Act) -> Queue<Request> {
    let limits = limits();
    let mut out = Queue::uncapped();
    crate::step(root, &env(&limits), Event::Act { action: crate::Action::Forge(act) }, &mut out);
    crate::take(root, &env(&limits), &mut out);
    out
}
pub fn write(field: forge::Text, text: &[u8], typed: forge::Typed) -> forge::Act {
    forge::Act::Write { field, text: Box::from(text), typed }
}
pub fn valid_fields() -> Box<[forge::Act]> {
    Box::new([
        write(forge::Text::Owner, b"acme", forge::Typed::Bytes),
        write(forge::Text::Name, b"shop", forge::Typed::Bytes),
        write(forge::Text::Landing, b"main", forge::Typed::Bytes),
    ])
}
pub fn filled() -> crate::Domain {
    let mut root = on_adoption_page();
    for act in valid_fields() {
        assert!(form_act(&mut root, act).is_empty());
    }
    root
}
pub fn act_then_adopt(root: &mut crate::Domain, acts: &[forge::Act]) -> u32 {
    for act in valid_fields() {
        assert!(form_act(root, act).is_empty());
    }
    for act in acts {
        assert!(form_act(root, act.clone()).is_empty());
    }
    let mut out = form_act(root, forge::Act::Adopt);
    sends(&mut out)
}
pub fn sends(out: &mut Queue<Request>) -> u32 {
    let mut sent = 0_u32;
    for _ in 0..out.len() {
        if let Some(Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { .. } },
        }) = out.pop()
        {
            sent = sent.checked_add(1).expect("bounded output count");
        }
    }
    sent
}
pub fn forge_event(root: &mut crate::Domain, event: forge::Event) -> Queue<Request> {
    let limits = limits();
    let mut out = Queue::uncapped();
    crate::step(root, &env(&limits), Event::Forge(event), &mut out);
    out
}
pub fn marked(root: &crate::Domain, place: Option<forge::Text>) -> Option<forge::Broken> {
    let form = root.forge().form().expect("on adoption page");
    match place {
        Some(field) => form.texts[field.index()].broken,
        None => form.home.broken,
    }
}
pub fn owner_empty() -> Box<[forge::Act]> {
    Box::new([write(forge::Text::Owner, b"", forge::Typed::Bytes)])
}
pub fn forge_zero() -> Box<[forge::Act]> {
    Box::new([write(forge::Text::Forge, b"0", forge::Typed::Forge(Some(0)))])
}
pub fn checks_twice() -> Box<[forge::Act]> {
    Box::new([write(forge::Text::Checks, b"1, 1", forge::Typed::Checks(None))])
}
pub fn context_home() -> Box<[forge::Act]> {
    Box::new([forge::Act::Choose { role: forge::Role::Context }])
}
pub fn no_ci_no_check() -> Box<[forge::Act]> {
    Box::new([forge::Act::Ci])
}
pub fn adopted() -> forge::Answer {
    forge::Answer::Adopted(forge::Adopted {
        landing: b"main".as_slice().into(),
        forge: FORGE,
        repository: 7,
        owner: Box::from(*b"acme"),
        name: Box::from(*b"shop"),
        role: forge::Role::Owned,
        home: true,
        kinds: forge::Kinds {
            read: true,
            push: true,
            open: true,
            land: true,
            review: false,
            status: false,
            comment: false,
            issue: false,
            branch: true,
        },
        protection: forge::Protection::Unknown,
    })
}
pub fn start(root: &mut crate::Domain, kept: List<skein_lib::RequestRecord<jig_client::Held>>) -> Token {
    start_at(root, kept, Address::Adopt { project: PROJECT })
}

/// The frame opens accounts in the iteration that confirms the stream's person.
pub fn accounts_watch(out: &Queue<Request>) -> Token {
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        jig_client::Down::Open {
                            watch,
                            subject: jig_client::Watchable::Jig(contract::Subject::Accounts),
                            ..
                        },
                },
        } = request
        {
            return *watch;
        }
    }
    panic!("the live link opens accounts")
}
pub fn start_at(
    root: &mut crate::Domain,
    kept: List<skein_lib::RequestRecord<jig_client::Held>>,
    address: Address,
) -> Token {
    start_at_into(root, kept, address, &mut Queue::uncapped())
}

pub fn start_at_into(
    root: &mut crate::Domain,
    kept: List<skein_lib::RequestRecord<jig_client::Held>>,
    address: Address,
    out: &mut Queue<Request>,
) -> Token {
    let limits = limits();
    crate::step(root, &env(&limits), Event::Start { address, kept: List::with_capacity(0), with: None }, out);
    crate::step(root, &env(&limits), Event::Client { event: jig_client::Event::StartUnlinked { kept } }, out);
    crate::step(
        root,
        &env(&limits),
        Event::Client { event: jig_client::Event::SignIn { with: jig_client::With::Transport } },
        out,
    );
    crate::step(
        root,
        &env(&limits),
        Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { served: true } } },
        out,
    );
    Token::new(0)
}
pub fn confirm(root: &mut crate::Domain, watch: Token, party: u64, out: &mut Queue<Request>) {
    deliver_frame(root, watch, frame(party), out);
}
pub fn confirm_project(root: &mut crate::Domain, watch: Token, party: u64, out: &mut Queue<Request>) {
    deliver_frame(root, watch, project_frame(party), out);
}
fn deliver_frame(root: &mut crate::Domain, watch: Token, event: WatchEvent, out: &mut Queue<Request>) {
    let limits = limits();
    crate::step(
        root,
        &env(&limits),
        Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch, event } } },
        out,
    );
}

pub fn adopted_bytes() -> jig_client::Family {
    use temper_client_protocol_wire::{self as wire, v1 as w};

    let kinds = w::Kinds {
        read: true,
        push: true,
        open: true,
        land: true,
        review: false,
        status: false,
        comment: false,
        issue: false,
        branch: true,
    };
    let adopted = w::Adopted {
        landing: b"main".as_slice().into(),
        forge: FORGE,
        repository: 7,
        owner: Box::from(*b"acme"),
        name: Box::from(*b"shop"),
        role: w::Role::Owned,
        home: true,
        kinds,
        protection: w::Protection::Unknown,
    };
    let answer = w::Answer { outcome: w::Outcome::Adopted(adopted) };
    jig_client::Family {
        family: wire::number(wire::Owner::Forge),
        version: wire::CLIENT_VERSION,
        bytes: wire::answer(&answer),
    }
}

pub fn inbox_home(filter: crate::address::Filter) -> (crate::Domain, Token) {
    inbox_home_with_limits(filter, &limits())
}
pub fn inbox_home_with_limits(filter: crate::address::Filter, limits: &Limits) -> (crate::Domain, Token) {
    let mut root = crate::unlinked(limits, SEED);
    let frame = start(&mut root, List::with_capacity(0));
    let mut out = Queue::uncapped();
    confirm(&mut root, frame, PARTY, &mut out);
    crate::step(
        &mut root,
        &env(limits),
        Event::Went { place: crate::Place::Address(Address::Inbox { filter }) },
        &mut out,
    );
    let mut watch = None;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        jig_client::Down::Open {
                            watch: token,
                            subject: jig_client::Watchable::Jig(contract::Subject::Inbox { .. }),
                            ..
                        },
                },
        } = request
        {
            watch = Some(token);
        }
    }
    (root, watch.expect("temper's inbox watch"))
}
pub fn inbox_entries(root: &mut crate::Domain, watch: Token, rows: List<contract::InboxEntry>) -> Queue<Request> {
    inbox_entries_on(root, &[watch], rows)
}
pub fn inbox_entries_on(
    root: &mut crate::Domain,
    watches: &[Token],
    rows: List<contract::InboxEntry>,
) -> Queue<Request> {
    let limits = limits();
    let mut out = Queue::uncapped();
    let inbox = {
        let counts = Needs { questions: 1, proposals: 0, escalations: 0, person_tasks: 0, words: 0 };
        crate::tests::documents::inbox(
            rows,
            counts
                .questions
                .saturating_add(counts.proposals)
                .saturating_add(counts.escalations)
                .saturating_add(counts.person_tasks),
            contract::Count { value: 0, limited: false },
            0,
            false,
        )
    };
    let env = env(&limits);
    let event = |watch, inbox| Event::Client {
        event: jig_client::Event::Up { up: crate::tests::documents::inbox_delivery(watch, inbox) },
    };
    if let Some((last, rest)) = watches.split_last() {
        for watch in rest {
            crate::step(root, &env, event(*watch, inbox.clone()), &mut out);
        }
        crate::step(root, &env, event(*last, inbox), &mut out);
    }
    out
}
pub fn inbox_entry(
    object: contract::ObjectKey,
    _group: contract::InboxGroup,
    project: u32,
    position: u64,
) -> contract::InboxEntry {
    crate::tests::documents::entry(object, project, position, Wall::EPOCH, None)
}

pub mod chats;

/// Answer each opening before a page leaves, as the engine does.
pub fn opened(root: &mut crate::Domain, out: &mut Queue<Request>) {
    let mut watches = List::with_capacity(limits().client.domain.watches);
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Open { watch, .. } },
        } = request
        {
            watches.push(watch).expect("bounded openings");
        }
    }
    for watch in &watches {
        crate::step(
            root,
            &env(&limits()),
            Event::Client {
                event: jig_client::Event::Up {
                    up: jig_client::Up::Watched { watch: *watch, event: WatchEvent::Opened },
                },
            },
            out,
        );
    }
}
pub mod chat;

pub mod task;

pub mod panel;
pub mod status;
