use jig_client::contract as c;
use skein_lib::{Duration, Env, List, Queue, RequestLimits, Secret, Time, Token, Wall, Writer};
use temper_client_domain::{self as d, Domain, Event, Limits, Request, forge};
use temper_client_protocol_wire::v1::Record;

pub(super) mod conversation;

pub(super) fn ended_rows(calls: &[c::Block]) -> Box<[c::DecodedActivityLine]> {
    use conversation::{ATTEMPT, line, turn};
    let mut turn = turn(calls);
    turn.source.position = 2;
    turn.source.at = Wall::from_nanos(Duration::from_secs(8).as_nanos());
    Box::new([
        line(1, c::Activity::RunBegan { attempt: ATTEMPT, why: c::RunWhy::Made, resumed: false, fresh: None }),
        turn,
    ])
}
pub(super) fn delegation_call() -> c::Block {
    delegate_call(1, &[conversation::DELEGATE])
}

pub(super) fn delegate_call(number: u64, tasks: &[u64]) -> c::Block {
    let mut delegated = conversation::call(number, b"delegate", br#"{"title":"Check the records"}"#, false);
    if let c::Block::Call(call) = &mut delegated {
        call.objects = List::uncapped();
        for task in tasks {
            call.objects.push(c::ObjectKey::Task(*task)).expect("the delegate call's tasks fit");
        }
    }
    delegated
}

pub(super) fn note_call(tool: &[u8], outcome: &[u8], failed: bool) -> c::Block {
    use conversation::{call, text};
    let mut block = call(1, tool, b"{}", failed);
    if let c::Block::Call(call) = &mut block {
        call.outcome = Some(text(outcome));
    }
    block
}

const ROLE_CHOICES: &[u8] = "That's a rule for every port. Add it to my rules?\n\n1. Yes, add it — it applies from my next run\n2. Just for this port\n3. Tell it something else".as_bytes();
pub(super) fn talk_root(case: &str, calls: &[c::Block]) -> Domain {
    talk_root_with_budgets(case, calls, c::Budgets::On)
}
pub(super) fn talk_root_with_budgets(case: &str, calls: &[c::Block], budgets: c::Budgets) -> Domain {
    talk_watching(case, calls, budgets).0
}
pub(super) fn talk_watching(case: &str, calls: &[c::Block], budgets: c::Budgets) -> (Domain, conversation::Watches) {
    use conversation::{ATTEMPT, Input, line, root_watching, task, text, turn, words};
    let mut role = task();
    role.chip.title = c::DocumentText::complete(text(b"Porter"));
    role.budget.numbers.spent = 49;
    role.budget.numbers.budget = 60;
    role.talk =
        if case == "closed" { None } else { Some(c::Talk { party: 73, opened: Wall::EPOCH, last: Wall::EPOCH }) };
    if case == "proposal" {
        role.proposals = List::from_boxed(Box::new([c::ProposalKey { proposer: c::Proposer::Party(11), number: 13 }]));
    }
    let mut rows = List::uncapped();
    rows.push(words(c::Requester::Person(73), b"Earlier activity is private to an earlier talk")).unwrap();
    rows.push(line(
        2,
        c::Activity::RunEnded {
            attempt: ATTEMPT,
            spent: 0,
            end: c::RunEnd::Parked,
            bound: None,
            cut: List::with_capacity(0),
        },
    ))
    .unwrap();
    if case != "unknown cost" {
        rows.push(line(3, c::Activity::TalkOpened { party: 73 })).unwrap();
    }
    let mut said =
        words(c::Requester::Person(73), b"Fine. From now on, port likely() and unlikely() as plain conditions.");
    said.source.position = 4;
    rows.push(said).unwrap();
    let working = case == "working before a reply";
    if case == "parked without a reply" {
        rows.push(line(
            5,
            c::Activity::RunEnded {
                attempt: ATTEMPT,
                spent: 0,
                end: c::RunEnd::Parked,
                bound: None,
                cut: List::with_capacity(0),
            },
        ))
        .unwrap();
    } else if !working {
        // The reply ends the run within the open talk.
        let mut reply_blocks = List::uncapped();
        for block in calls {
            reply_blocks.push(block.clone()).unwrap();
        }
        reply_blocks.push(c::Block::Text(text(ROLE_CHOICES))).unwrap();
        let mut reply = turn(reply_blocks.as_slice());
        reply.source.position = 5;
        rows.push(reply).unwrap();
        for (position, spent, seconds) in [(6, 30, 18), (7, 12, 24)] {
            let mut end = line(
                position,
                c::Activity::RunEnded {
                    attempt: ATTEMPT,
                    spent,
                    end: c::RunEnd::Parked,
                    bound: None,
                    cut: List::with_capacity(0),
                },
            );
            end.source.at = Wall::from_nanos(Duration::from_secs(seconds).as_nanos());
            rows.push(end).unwrap();
        }
    }
    root_watching(
        &Input {
            proposal: case == "proposal",
            talk: true,
            working,
            now: case != "no Now",
            weekly: case != "period",
            budgets,
            task: Some(Box::new(role)),
            rows: rows.into_boxed(),
            ..Input::empty()
        },
        &conversation::chat_limits(),
    )
}

pub const ADDRESS: &crate::Origin =
    &crate::Origin::Http(core::net::SocketAddr::V4(core::net::SocketAddrV4::new(core::net::Ipv4Addr::LOCALHOST, 8367)));
pub fn name_origin() -> crate::Origin {
    crate::Origin::Https { name: Box::from(*b"dev.fabrig.ai"), port: 443 }
}
pub fn long_name_origin() -> crate::Origin {
    let name = skein_lib::bytes::concat(&[&[b'a'; 63], b".", &[b'b'; 63], b".", &[b'c'; 63], b".", &[b'd'; 61]]);
    assert_eq!(name.len(), 253);
    crate::Origin::Https { name, port: 8443 }
}
pub const NOW: Wall = Wall::EPOCH;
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
                // The page and session reads, including Home’s three Dashboard watches beside the launchpad.
                handles: 27,
                watches: 27,
                turn_bytes: 65536,
                backoff: jig_client::Backoff { first: Duration::from_millis(10), most: Duration::from_millis(80) },
                authority: 12,
                heartbeat: Duration::from_millis(100),
                reads: 12, // The launchpad's two cards coexist with Home and session reads.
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

        // The TUI's host asks for every chat's opening whole
        // (temper/docs/design/client/tui/pages/chat.md, 1, *Reading back*).
        Limits {
            forge: forge::Limits { field_bytes: 256, checks: 8 },
            client,
            launchpad: 0,
            row_uses: 8,
            window_bytes: None,
            opening: temper_client_domain::limits::Opening::Tail,
            kept: temper_client_domain::limits::KeptChats::NONE,
        }
    }
}

pub fn words() -> crate::words::Words {
    static WORDS: std::sync::OnceLock<crate::words::Words> = std::sync::OnceLock::new();
    WORDS
        .get_or_init(|| {
            let limits = limits();
            let shared = temper_client_view_words::words::Words::english(
                temper_client_protocol_wire::number(temper_client_protocol_wire::Owner::Forge),
                limits.client.domain.text,
                temper_client_view_words::words::Shell::Terminal,
            )
            .expect("view English fits");
            crate::words::Words::english(shared, &limits).expect("TUI English fits")
        })
        .clone()
}
/// The link's limits for the fixtures' records, built once per process.
pub fn link_limits() -> &'static jig_client_protocol_link::Limits {
    static LINK: std::sync::OnceLock<jig_client_protocol_link::Limits> = std::sync::OnceLock::new();
    LINK.get_or_init(|| jig_client_protocol_link::Limits::new(limits().client.domain, 8).expect("link limits"))
}
pub fn view() -> crate::View {
    view_of(words())
}
pub fn view_of(words: crate::words::Words) -> crate::View {
    crate::View::new(&crate::limits(&limits(), &skein_ui::Limits::EMPTY, 512).expect("tree limits"), words)
}
pub fn event(root: &mut Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    temper_client_domain::step(root, &Env { now: Time::ZERO, wall: NOW, limits: limits() }, event, &mut out);
    temper_client_domain::settle(root, &Env { now: Time::ZERO, wall: NOW, limits: limits() }, &mut out);
    out
}
pub fn client(root: &mut Domain, event: jig_client::Event) -> Queue<Request> {
    self::event(root, Event::Client { event })
}
pub fn signed_out() -> Domain {
    let mut root = temper_client_domain::unlinked(&limits(), SEED);
    client(&mut root, jig_client::Event::StartUnlinked { kept: List::with_capacity(0) });
    root
}
pub fn starting() -> (Domain, Token) {
    let mut root = signed_out();
    event(
        &mut root,
        Event::Start {
            address: temper_client_domain::Address::Inbox { filter: temper_client_domain::address::Filter::ALL },
            kept: List::with_capacity(0),
            with: Some(jig_client::With::Transport),
        },
    );
    (root, Token::new(0))
}
pub fn live(me: Option<c::Me>) -> (Domain, Token) {
    let (mut root, watch) = starting();
    client(&mut root, jig_client::Event::Up { up: jig_client::Up::Served { served: true } });
    match me {
        Some(me) => deliver(&mut root, watch, me),
        None => {
            deliver(&mut root, watch, self::me(&[]));
            client(&mut root, jig_client::Event::Unwatch { handle: temper_client_domain::pages::me_handle() });
        }
    }
    (root, watch)
}
pub fn deliver(root: &mut Domain, watch: Token, me: c::Me) {
    client(
        root,
        jig_client::Event::Up {
            up: jig_client::Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))) },
        },
    );
}
pub fn asking() -> (Domain, Token) {
    let mut root = temper_client_domain::new(&limits(), SEED);
    let mut out = event(
        &mut root,
        Event::Start {
            address: temper_client_domain::Address::Inbox { filter: temper_client_domain::address::Filter::ALL },
            kept: List::with_capacity(0),
            with: Some(jig_client::With::Link { secret: Secret::new(Box::new([0; 32])), held: None }),
        },
    );
    let mut exchange = None;
    for _ in 0..out.len() {
        if let Some(Request::Client {
            request: jig_client::Request::Exchange { exchange: token, message: jig_client::Message::SignInLink(_), .. },
        }) = out.pop()
        {
            assert!(exchange.replace(token).is_none());
        }
    }
    (root, exchange.expect("link exchange"))
}
pub fn answer(root: &mut Domain, exchange: Token, answer: jig_client_protocol_wire::SignInAnswer) {
    let mut writer = Writer::new(
        usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("answer fits"),
    );
    answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("answer room");
    client(root, jig_client::Event::Reply { exchange, message: writer.finish() });
}
pub fn refused(answer: jig_client_protocol_wire::SignInAnswer) -> Domain {
    let (mut root, exchange) = asking();
    self::answer(&mut root, exchange, answer);
    assert_eq!(root.client().link().state, jig_client::Link::SignedOut);
    root
}
pub fn full() -> jig_client_protocol_wire::SignInAnswer {
    use jig_client_protocol_wire::{SignInAnswer, SignInsFull};
    SignInAnswer::Full(SignInsFull { sign_ins: u32::MAX, earliest: 0, link_until: 0 })
}
pub fn me(names: &[&[u8]]) -> c::Me {
    use c::{DocumentText, HeldRole, Me, MeParty, MeProject, Needs, PartyKind};
    let mut projects = List::with_capacity(u32::try_from(names.len()).unwrap());
    for (index, name) in names.iter().enumerate() {
        projects
            .push(MeProject {
                left_out: 0,
                members: 0,
                defaults: List::with_capacity(0),
                public: None,
                project: u32::try_from(index).unwrap().checked_add(1).unwrap(),
                name: DocumentText::complete(c::Text::new(Box::from(*name), 32).expect("name fits")),
                role: HeldRole::Policy { role: 1 },
                pool: None,
                templates: List::with_capacity(0),
                creating: None,
                models: List::with_capacity(0),
            })
            .expect("project room");
    }
    Me {
        charters: List::with_capacity(0),
        providers: List::with_capacity(0),
        providers_cut: false,
        key_bytes: 256,
        redirect_bytes: 256,
        words_bytes: 8192,
        sign_in_expires: Wall::from_nanos(86_400_000_000_000),
        budgets: jig_client::contract::Budgets::On,
        party: MeParty {
            number: 73,
            kind: PartyKind::Person,
            login: DocumentText::complete(c::Text::new(Box::from(*b"owner"), 32).expect("login fits")),
            name: DocumentText::complete(c::Text::new(Box::from(*b"Owner"), 32).expect("name fits")),
        },
        projects,
        needs: Needs { questions: 0, proposals: 0, escalations: 0, person_tasks: 0, words: 0 },
        needs_total: 0,
        updates: c::Count { value: 0, limited: false },
        results_seen: 0,
        cut: false,
        retention: Duration::from_secs(1000),
        deployment_role: None,
    }
}
pub fn index(tree: &skein_ui::Tree, id: skein_ui::NodeId) -> usize {
    for (index, node) in tree.nodes().iter().enumerate() {
        if node.id == id {
            return index;
        }
    }
    panic!("fixture node exists")
}
pub fn count(tree: &skein_ui::Tree, role: skein_ui::Role) -> usize {
    let mut count = 0_usize;
    for node in tree.nodes() {
        if node.role == role {
            count = count.checked_add(1).unwrap();
        }
    }
    count
}
pub fn text(tree: &skein_ui::Tree, node: &skein_ui::Node) -> Box<[u8]> {
    let index = index(tree, node.id);
    let end = index.checked_add(usize::try_from(node.size).unwrap()).unwrap();
    let mut bytes = 0_usize;
    for child in &tree.nodes()[index..end] {
        for run in &child.text {
            bytes = bytes.checked_add(run.text.len()).unwrap();
        }
    }
    let mut writer = Writer::new(bytes);
    for child in &tree.nodes()[index..end] {
        for run in &child.text {
            writer.put(&run.text).unwrap();
        }
    }
    writer.finish()
}
pub fn find<'a>(tree: &'a skein_ui::Tree, role: skein_ui::Role, words: &[u8]) -> &'a skein_ui::Node {
    for node in tree.nodes() {
        if node.role == role && (node.name.as_deref() == Some(words) || text(tree, node).as_ref() == words) {
            return node;
        }
    }
    panic!("node says expected words: {role:?} {words:?}")
}
pub fn bottom_halves(tree: &skein_ui::Tree) -> (&skein_ui::Node, &skein_ui::Node) {
    for bottom in tree.nodes() {
        if bottom.region == Some(crate::look::BOTTOM) {
            let left = &tree.nodes()[index(tree, bottom.id).checked_add(1).unwrap()];
            let right = &tree.nodes()[index(tree, left.id).checked_add(usize::try_from(left.size).unwrap()).unwrap()];
            assert_eq!(left.role, skein_ui::Role::Status);
            assert_eq!(right.role, skein_ui::Role::Paragraph);
            return (left, right);
        }
    }
    panic!("fixture has a bottom row")
}
pub fn build(view: &mut crate::View, tui: &crate::Tui, root: &Domain) -> Queue<skein_ui::Patch> {
    let mut out = Queue::with_capacity(crate::limits(&limits(), &skein_ui::Limits::EMPTY, 512).unwrap().patches);
    crate::build(view, tui, root, NOW, &mut out);
    out
}

#[derive(Clone, Copy)]
#[expect(clippy::struct_excessive_bools, reason = "independent gates of the goal command and sheet")]
pub struct GoalCase {
    pub body: Option<&'static [u8]>,
    pub repository: bool,
    pub linked: bool,
    pub asking: bool,
    pub ways: bool,
    pub funds: u64,
    pub reserved: u64,
}
impl GoalCase {
    pub const READY: Self = Self {
        body: Some(b"# Plan\n\nWords\n"),
        repository: true,
        linked: false,
        asking: false,
        ways: true,
        funds: 100,
        reserved: 0,
    };

    #[expect(clippy::too_many_lines, reason = "the fixture answers the chat's public reads and watches")]
    pub fn root(self) -> Domain {
        use jig_client::{Down, Readable, Up, Watchable};
        use temper_client_domain::Address;
        use temper_client_protocol_wire::{self as wire, v1 as w};
        let mut root = signed_out();
        let mut out = event(
            &mut root,
            Event::Start {
                address: Address::Chat { task: 9 },
                kept: List::uncapped(),
                with: Some(jig_client::With::Transport),
            },
        );
        append(&mut out, client(&mut root, jig_client::Event::Up { up: Up::Served { served: true } }));
        let link = link_limits();
        let mut task =
            jig_client_protocol_link::translate::documents::task(jig_client_test_records::task_record(), link).unwrap();
        task.chip.task = 9;
        task.project = 1;
        task.label = 7;
        task.chip.executor = c::ChipExecutor::Agent {
            charter: if self.asking || self.body.is_some() { 1 } else { 12 },
            scope: None,
            kind: None,
        };
        task.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
        task.chip.phase = c::Phase::Active;
        task.flags.conversation = true;
        task.result = None;
        task.run_wait = None;
        task.requester = c::Requester::Person(73);
        task.delegates = List::uncapped();
        task.acts = List::from_boxed(Box::new([c::Offered {
            act: c::ActKind::Cancel,
            admission: c::Admission::Allowed,
            effect: None,
        }]));
        let mut me = me(&[b"Demo"]);
        let project = me.projects.get_mut(0).unwrap();
        let mut chat = super::foot::template(6);
        chat.executor = c::TemplateExecutor::Charter(12);
        let mut asking = super::foot::template(5);
        asking.executor = c::TemplateExecutor::Charter(1);
        project.templates = List::uncapped();
        project.templates.push(chat).unwrap();
        project.templates.push(asking).unwrap();
        if self.ways {
            for (number, name, shown) in [
                (8, None, b"Custom".as_slice()),
                (4, Some(b"draft-goal".as_slice().into()), b"goal landed whole"),
                (2, Some(b"goal".as_slice().into()), b"goal"),
            ] {
                let mut way = super::foot::template(number);
                way.name = name;
                way.shown = c::DocumentText::complete(c::Text::new(shown.into(), 32).unwrap());
                way.tracked = Some(1);
                project.templates.push(way).unwrap();
            }
        }
        if self.reserved > 0 {
            project.pool = Some(c::PoolLedger {
                source: c::Funder::Pool { project: 1, person: 73, period: 0 },
                parent: None,
                numbers: c::Numbers { budget: self.reserved, spent: 0, spent_below: 0, reserved: self.reserved },
                left: 0,
                closed: false,
                began: None,
                next: None,
            });
        }
        project.creating = Some(c::Creating {
            within: c::CreateBounds {
                authority: Box::new(task.authority.clone()),
                pool_left: self.funds,
                charters: List::from_boxed(Box::new([1])),
                procedures: List::uncapped(),
                latest: None,
                budget: self.funds,
                maximum_budget: 100,
                maximum_deadline: None,
            },
            beyond: c::Beyond::Refused(c::Refusal::NotOffered),
        });
        let me_opened = {
            Up::Watched { watch: Token::new(0), event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me.clone()))) }
        };
        let mut me_output = client(&mut root, jig_client::Event::Up { up: me_opened });
        while let Some(request) = me_output.pop() {
            out.push(request);
        }
        while let Some(request) = out.pop() {
            let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request else { continue };
            let up = match down {
                Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task: 9 }), .. } => {
                    Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task.clone()))) }
                }
                Down::Open { watch, subject: Watchable::Jig(c::Subject::Chips { .. }), .. } if self.linked => {
                    Up::Watched {
                        watch,
                        event: c::WatchEvent::Delivered(c::Delivery::Chips(List::from_boxed(Box::new([goal_chip(
                            task.chip.clone(),
                        )])))),
                    }
                }
                Down::Open { watch, subject: Watchable::Family { record, .. }, .. } => {
                    let bytes = match &wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap().watch {
                        w::Watch::Forges => wire::forges(&w::Forges {
                            playground_revision: 0,
                            forges: goal_forges(self.repository),
                            full: List::with_capacity(0),
                            linked: false,
                        }),
                        w::Watch::Dismissed => {
                            let mut dismissed = List::with_capacity(wire::DISMISSED);
                            if self.linked {
                                dismissed
                                    .push(w::PersonFact::GoalFrom(w::GoalFrom { project: 1, chat: 9, goal: 25, at: 1 }))
                                    .unwrap();
                            }
                            wire::dismissals(&w::Dismissals { dismissed })
                        }
                        w::Watch::Change(_)
                        | w::Watch::Bases
                        | w::Watch::Follows(_)
                        | w::Watch::Landing(_)
                        | w::Watch::Landings(_)
                        | w::Watch::Changes(_)
                        | w::Watch::Status(_)
                        | w::Watch::Dial
                        | w::Watch::Decided(_)
                        | w::Watch::Trials
                        | w::Watch::Approvals
                        | w::Watch::Ways(_)
                        | w::Watch::Devices
                        | w::Watch::Offers
                        | w::Watch::Chats(_)
                        | w::Watch::Copy(_)
                        | w::Watch::Findings(_) => continue,
                    };
                    Up::FamilyDelivered {
                        watch,
                        record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                        digest: [0; 32],
                    }
                }
                Down::Read { read, what: Readable::Jig(c::Read::Notes { scope, .. }) } => {
                    let mut rows = List::uncapped();
                    if let Some(body) = self.body {
                        rows.push(c::Note {
                            number: 1,
                            revision: c::Revision { value: 1 },
                            scope,
                            description: c::DocumentText::complete(
                                c::Text::new(b"Plan".as_slice().into(), 32).unwrap(),
                            ),
                            body: c::DocumentText::complete(c::Text::new(body.into(), 32).unwrap()),
                            writer: c::NoteAuthor::Task { task: 9, attempt: 1 },
                            tasks: List::uncapped(),
                            changed: None,
                            acts: List::uncapped(),
                            cut: false,
                        })
                        .unwrap();
                    }
                    Up::ReadDone {
                        read,
                        result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(
                            c::NotePage { rows, before: None, after: None, cut: false },
                        )))),
                    }
                }
                Down::Save { .. }
                | Down::Erase { .. }
                | Down::Send { .. }
                | Down::Open { .. }
                | Down::Continue { .. }
                | Down::Close { .. }
                | Down::Read { .. } => continue,
            };
            append(&mut out, client(&mut root, jig_client::Event::Up { up }));
        }
        if self.body.is_some() {
            event(
                &mut root,
                Event::Act {
                    action: d::Action::Pages(d::pages::Act::Mode { mode: d::pages::chat::document::Mode::Split }),
                },
            );
        }
        assert_eq!(root.pages().address(), &Address::Chat { task: 9 });
        root
    }
}
pub(super) fn goal_chip(mut chip: c::Chip) -> c::Chip {
    chip.task = 25;
    chip.title =
        c::DocumentText::complete(c::Text::new(b"Farewell line for the hello page".as_slice().into(), 64).unwrap());
    chip
}
fn append(out: &mut Queue<Request>, mut more: Queue<Request>) {
    while let Some(request) = more.pop() {
        out.push(request);
    }
}
pub(super) fn goal_forges(repository: bool) -> List<temper_client_protocol_wire::v1::ForgeRow> {
    use temper_client_protocol_wire::v1 as w;
    let mut repositories = List::with_capacity(1);
    if repository {
        repositories
            .push(w::Adoption {
                owner: b"work".as_slice().into(),
                name: b"shop".as_slice().into(),
                project: 1,
                landing: Some(b"main".as_slice().into()),
            })
            .unwrap();
    }
    List::from_boxed(Box::new([w::ForgeRow {
        installation_revision: 0,
        catching_up: None,
        number: 2,
        host: b"git.example".as_slice().into(),
        kind: w::Kind::Forgejo,
        mode: w::Mode::Owned,
        connection: w::Connection::Connected(w::Connected { id: 1, login: b"temper".as_slice().into() }),
        offer: w::Offer::NotOffered,
        first: None,
        starts_with: w::StartsWith::Repository,
        installations: List::with_capacity(0),
        ended: None,
        app: None,
        web: None,
        repositories,
        owned: None,
        admin: false,
        ended_stop: None,
        read_only: false,
        makings: List::with_capacity(0),
    }]))
}
