//! The task and conversation parts read watch refusals beside the values they hold.
use super::fixtures as f;
use crate::{bindings::Bindings, forge_sign_in::Forges, pages, words::Times};
use jig_client::{Down, Readable, Readout, TooLarge, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Env, List, Queue, Time, Token, bytes};
use skein_ui::{Builder, Node, Role, Tree};
use temper_client_domain::{Address, Domain, Event, Request, forge};
use temper_client_protocol_wire::{self as wire, v1 as w};

const TASK: u64 = f::task::TASK;
const CHILD: u64 = 12;
const GOAL: u64 = 25;
const GOAL_STARTED: u64 = 1;
const TASK_TITLE: &[u8] = b"Rotate the tokens";
const CHILD_TITLE: &[u8] = b"Check the old key";
const GOAL_TITLE: &[u8] = b"Publish the reports";
const COMMITTED: &[u8] = b"Checking the credentials."; // task::activity's assistant turn
const HELD: &[u8] = b"Looking at the old ";
const CONTINUED: &[u8] = b"key.";
const NEXT_TURN: u32 = 2; // The committed fixture is turn 1.
const DOCUMENT: TooLarge = TooLarge { field: "Owned.record", bound: 16 };
const RUN: TooLarge = TooLarge { field: "StreamText.value", bound: 65_536 };
const TAKEN: [u8; 32] = [1; 32];
const REFUSED: [u8; 32] = [2; 32];
const NOTICE: &[u8] = b"This couldn't be shown: it's too large to read.";
const READ_ANSWER: &[u8] = b"This task is too large to read.";
const TASK_DETAILS: &[u8] = b"Task 9: Owned.record passes its bound of 16.";
const LIVE_DETAILS: &[u8] = b"Conversation: StreamText.value passes its bound of 65536.";

struct Page {
    root: Domain,
    opened: List<(Watchable, Token)>,
    reads: List<(c::Read, Token)>,
}
impl Page {
    fn open(address: Address) -> Self {
        let mut page = Self {
            root: temper_client_domain::unlinked(&f::domain_limits(), f::SEED),
            opened: List::uncapped(),
            reads: List::uncapped(),
        };
        let kept = List::with_capacity(0);
        page.step(Event::Client { event: jig_client::Event::StartUnlinked { kept } });
        page.step(Event::Start { address, kept: List::with_capacity(0), with: Some(jig_client::With::Transport) });
        page.up(Up::Served { served: true });
        page.watched(
            Token::new(0),
            c::WatchEvent::Delivered(c::Delivery::Me(Box::new(f::chat::messaging_me(f::fixture_me(b"Shop"))))),
        );
        page
    }

    fn step(&mut self, event: Event) {
        let mut out = Queue::uncapped();
        let env = Env { now: Time::ZERO, wall: f::NOW, limits: f::domain_limits() };
        temper_client_domain::step(&mut self.root, &env, event, &mut out);
        while let Some(request) = out.pop() {
            let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request else { continue };
            if let Down::Open { watch, subject, .. } = down {
                self.opened.push((subject, watch)).expect("open in fixture");
            } else if let Down::Read { read, what: Readable::Jig(what) } = down {
                self.reads.push((what, read)).expect("read in fixture");
            }
        }
    }

    fn up(&mut self, up: Up) {
        self.step(Event::Client { event: jig_client::Event::Up { up } });
    }

    fn watch(&self, subject: Watchable) -> Token {
        for (opened, watch) in self.opened.iter().rev() {
            if *opened == subject {
                return *watch;
            }
        }
        panic!("watch opened: {subject:?}");
    }

    fn watched(&mut self, watch: Token, event: c::WatchEvent) {
        self.up(Up::Watched { watch, event });
    }

    fn document(&mut self, watch: Token, value: c::Delivery) {
        self.watched(watch, c::WatchEvent::Document { value, digest: TAKEN });
    }

    fn refused(&mut self, watch: Token, refused: TooLarge, digest: Option<[u8; 32]>) {
        self.watched(watch, c::WatchEvent::TooLarge { refused, digest });
    }

    fn answer(&mut self, what: c::Read, result: c::ReadResult) {
        for (asked, read) in self.reads.iter().rev() {
            if *asked == what {
                self.up(Up::ReadDone { read: *read, result: Readout::Jig(result) });
                return;
            }
        }
        panic!("read sent: {what:?}");
    }

    fn draw(&self) -> Tree {
        let limits = f::tree_limits();
        let words = f::browser_words();
        let mut b = Builder::new(&limits);
        let mut bindings = Bindings::new(limits.bindings);
        let mut times = Times::new(f::NOW);
        let receiving = &f::domain_limits().client.domain;
        if self.root.pages().chat().is_some() {
            pages::chat::main(
                &mut b,
                &self.root,
                &words,
                &mut bindings,
                (receiving.rows, receiving.text),
                &mut times,
                None,
            );
        } else {
            pages::task::main(&mut b, &self.root, &words, &mut bindings, receiving.rows, &mut times, &Forges::new());
        }
        b.finish()
    }
}

const PROCEDURE: c::ChipExecutor = c::ChipExecutor::Procedure { connector: f::FORGE, kind: 1 };
const AGENT: c::ChipExecutor = c::ChipExecutor::Agent { charter: f::chat::CHAT_CHARTER, scope: None, kind: None };

fn owner(executor: c::ChipExecutor, priority: Option<u32>) -> c::Task {
    let mut task = f::task::document();
    task.chip.task = TASK;
    task.chip.title = f::task::document_words(TASK_TITLE);
    task.chip.executor = executor;
    task.priority = priority;
    task
}

fn children(task: &c::Task) -> c::Delivery {
    let mut chip = task.chip.clone();
    chip.task = CHILD;
    chip.title = f::task::document_words(CHILD_TITLE);
    chip.executor = AGENT;
    c::Delivery::Tree(Box::new(c::Tree {
        root: task.chip.clone(),
        rows: List::from_boxed(Box::new([c::TreeRow {
            chip,
            parent: TASK,
            depth: 1,
            proposals: List::with_capacity(0),
            spent: 0,
            dependencies: List::with_capacity(0),
            cut: false,
        }])),
        folded: List::with_capacity(0),
        held_below: 0,
        next: None,
    }))
}

fn task_watch(page: &Page) -> Token {
    page.watch(Watchable::Jig(c::Subject::Task { task: TASK }))
}

fn tree_watch(page: &Page) -> Token {
    page.watch(Watchable::Jig(c::Subject::Tree { task: TASK, window: f::domain_limits().client.domain.rows }))
}

fn named(nodes: &[Node], role: Role, name: &[u8]) -> Option<usize> {
    f::chat_helpers::named_position(nodes, role, Some(name))
}

fn part<'a>(nodes: &'a [Node], role: Role, name: &[u8]) -> &'a [Node] {
    let at = named(nodes, role, name).expect("part is present");
    let end = at.checked_add(usize::try_from(nodes[at].size).expect("part size fits")).expect("part end fits");
    &nodes[at..end]
}

fn notice(nodes: &[Node], detail: &[u8]) -> usize {
    let at = named(nodes, Role::Status, NOTICE).expect("shared watch refusal status");
    let end = at.checked_add(usize::try_from(nodes[at].size).expect("status size fits")).expect("status end fits");
    assert_eq!(nodes[end].role, Role::Disclosure);
    assert_eq!(nodes[end].name.as_deref(), Some(b"Details".as_slice()));
    assert_eq!(f::nodes_text(part(&nodes[end..], Role::Disclosure, b"Details")).as_ref(), detail);
    at
}

fn contains(nodes: &[Node], text: &[u8]) -> bool {
    bytes::find(&f::nodes_text(nodes), text).is_some()
}

#[test]
fn a_refused_task_document_leaves_its_plan_drawn() {
    let mut page = Page::open(Address::Task { task: TASK });
    let task_watch = task_watch(&page);
    let task = owner(PROCEDURE, None);
    page.document(tree_watch(&page), children(&task));
    page.document(task_watch, c::Delivery::Task(Box::new(task)));
    page.refused(task_watch, DOCUMENT, Some(REFUSED));

    let tree = page.draw();
    let nodes = tree.nodes();
    let at = notice(nodes, TASK_DETAILS);
    assert!(at < named(nodes, Role::Region, b"Its tasks").expect("plan after the task header"));
    assert!(contains(nodes, CHILD_TITLE));
    assert!(!contains(nodes, TASK_TITLE));
    assert!(!contains(nodes, READ_ANSWER));
}

#[test]
fn refused_trees_draw_in_each_pages_tasks_section() {
    for (executor, priority, heading, detail) in [
        (PROCEDURE, None, b"Its tasks".as_slice(), b"Its tasks: Owned.record passes its bound of 16.".as_slice()),
        (AGENT, None, b"Plan", b"Plan: Owned.record passes its bound of 16."),
        (AGENT, Some(1), b"Tasks", b"Tasks: Owned.record passes its bound of 16."),
    ] {
        let mut page = Page::open(Address::Task { task: TASK });
        let tree_watch = tree_watch(&page);
        let task = owner(executor, priority);
        page.document(tree_watch, children(&task));
        page.document(task_watch(&page), c::Delivery::Task(Box::new(task)));
        page.refused(tree_watch, DOCUMENT, Some(REFUSED));

        let tree = page.draw();
        notice(part(tree.nodes(), Role::Region, heading), detail);
        assert!(contains(tree.nodes(), TASK_TITLE));
        assert!(!contains(tree.nodes(), CHILD_TITLE));
    }
}

#[test]
fn a_refused_tree_neither_rereads_ended_children_nor_reopens_a_held_card() {
    const OLD_HOLD: u64 = 1;
    const NEW_HOLD: u64 = 2;

    let mut page = Page::open(Address::Task { task: TASK });
    let watch = tree_watch(&page);
    let task = owner(PROCEDURE, None);
    let c::Delivery::Tree(mut tree) = children(&task) else { panic!("tree delivery") };
    let mut child = owner(AGENT, None);
    child.chip.task = CHILD;
    f::task::phase(&mut child, c::ChipPhase::Held { reason: c::HoldCategory::Budget, revision: NEW_HOLD });
    tree.rows.get_mut(0).expect("child row").chip = child.chip.clone();

    page.document(task_watch(&page), c::Delivery::Task(Box::new(task)));
    let (read, _) = page.reads.last().expect("ended children read").clone();
    let c::Read::Tasks { query, .. } = &read else { panic!("ended children read") };
    assert_eq!(query.parent, Some(TASK));
    let no_page = c::ReadResult::None(c::ReadNone::Unknown);
    page.answer(read.clone(), no_page.clone());
    page.document(watch, c::Delivery::Tree(tree));
    assert!(page.root.pages().task().unwrap().ended.as_ref().unwrap().reading);
    page.answer(read, no_page);

    // The card reply can still describe an earlier hold than the chip in the tree.
    f::task::phase(&mut child, c::ChipPhase::Held { reason: c::HoldCategory::Budget, revision: OLD_HOLD });
    child.hold = Some(Box::new(c::ChipHold {
        placed: None,
        words: None,
        circle: None,
        account: None,
        source: None,
        reason: c::HoldCategory::Budget,
        revision: OLD_HOLD,
        before: c::PriorPhase::Active(c::RunStage::Idle),
        escalation: None,
        tries: c::FailureTries { transient: 0, permanent: 0, run: 0, agent: 0, lost: 0, invalid: 0, infrastructure: 0 },
        hold_wait_since: None,
    }));
    let reply = c::ReadValue::Task(Box::new(child));
    page.answer(c::Read::Task { task: CHILD }, c::ReadResult::Value(reply.clone()));
    let task = page.root.pages().task().unwrap();
    let card = task.cards.get(0).expect("held card");
    let card_handle = card.handle;
    assert_eq!(card.page.as_ref(), Some(&reply));
    assert!(!task.ended.as_ref().unwrap().reading);
    let reads = page.reads.len();

    page.refused(watch, DOCUMENT, Some(REFUSED));

    let task = page.root.pages().task().unwrap();
    assert!(!task.ended.as_ref().unwrap().reading, "a refusal does not reread ended children");
    let card = task.cards.get(0).expect("same held card");
    assert_eq!(card.handle, card_handle, "a refusal does not reprocess the retained tree's newer hold");
    assert_eq!(card.page.as_ref(), Some(&reply));
    assert_eq!(page.reads.len(), reads);
}

#[test]
fn an_opening_task_refusal_replaces_loading_until_delivery() {
    let mut page = Page::open(Address::Task { task: TASK });
    let watch = task_watch(&page);
    page.refused(watch, DOCUMENT, Some(REFUSED));

    let opening = page.draw();
    notice(opening.nodes(), TASK_DETAILS);
    assert!(!contains(opening.nodes(), b"Reading task"));
    assert!(!contains(opening.nodes(), READ_ANSWER));

    page.document(watch, c::Delivery::Task(Box::new(owner(PROCEDURE, None))));
    let healed = page.draw();
    assert!(!contains(healed.nodes(), NOTICE));
    assert!(contains(healed.nodes(), TASK_TITLE));
}

#[test]
fn an_oversized_read_answer_uses_the_reads_words() {
    let mut page = Page::open(Address::Task { task: TASK });
    page.up(Up::WatchEnded { watch: task_watch(&page), end: c::WatchEnd::SubjectEnded });
    page.answer(c::Read::Task { task: TASK }, c::ReadResult::None(c::ReadNone::TooLarge { bytes: DOCUMENT.bound }));

    let tree = page.draw();
    assert!(named(tree.nodes(), Role::Status, READ_ANSWER).is_some());
    assert!(!contains(tree.nodes(), NOTICE));
}

fn chat() -> Page {
    let mut page = Page::open(Address::Chat { task: TASK });
    let mut task = f::chat::messaging_task(true);
    task.chip.title = f::task::document_words(TASK_TITLE);
    task.requester = c::Requester::Person(f::chat::PARTY);
    task.flags.conversation = true;
    task.activity = 1;
    task.result = None;
    task.waits_on = c::WaitsOn::Nothing;
    f::task::phase(&mut task, c::ChipPhase::Active(c::RunStage::Running { attempt: f::task::RUN_ATTEMPT }));
    page.document(task_watch(&page), c::Delivery::Task(Box::new(task)));
    page.answer(
        c::Read::Activity { task: TASK, before: None, thinking: false },
        c::ReadResult::Value(c::ReadValue::Activity(Box::new(f::task::activity(true)))),
    );
    page
}

fn run_watch(page: &Page) -> Token {
    page.watch(Watchable::Jig(c::Subject::Run { task: TASK, turn: None, offset: 0 }))
}

fn run_text(bytes: &[u8], from: u32) -> c::RunText {
    let attempt = f::task::RUN_ATTEMPT;
    c::RunText {
        attempt,
        began: Some(f::NOW),
        turn: c::ProvisionalTurnName { attempt, number: NEXT_TURN, retry: 0 },
        from,
        through: from.checked_add(u32::try_from(bytes.len()).expect("fixture bytes fit")).expect("text offset fits"),
        text: c::Text::new(bytes.into(), f::domain_limits().client.domain.long_text).expect("fixture text"),
        cut: false,
        call: None,
        writing: None,
    }
}

fn stream(page: &mut Page, watch: Token, bytes: &[u8], from: u32) {
    page.watched(watch, c::WatchEvent::Delivered(c::Delivery::Run(Box::new(run_text(bytes, from)))));
}

#[test]
fn refused_live_text_keeps_its_prefix_and_composer() {
    let mut page = chat();
    let watch = run_watch(&page);
    stream(&mut page, watch, HELD, 0);
    page.refused(watch, RUN, None);

    let tree = page.draw();
    let log = part(tree.nodes(), Role::Log, b"Conversation");
    let at = notice(log, LIVE_DETAILS);
    assert!(contains(&log[..at], COMMITTED));
    assert!(contains(&log[..at], b"Looking at the old"));
    assert!(named(tree.nodes(), Role::TextArea, b"Message").is_some());

    stream(&mut page, watch, CONTINUED, u32::try_from(HELD.len()).unwrap());
    let healed = page.draw();
    assert!(!contains(healed.nodes(), NOTICE));
    assert!(contains(healed.nodes(), b"Looking at the old key."));
}

#[test]
fn an_agents_run_refusal_follows_its_retained_conversation() {
    let mut page = Page::open(Address::Task { task: TASK });
    page.document(task_watch(&page), c::Delivery::Task(Box::new(f::task::delegate())));
    page.answer(
        c::Read::Activity { task: TASK, before: None, thinking: false },
        c::ReadResult::Value(c::ReadValue::Activity(Box::new(f::task::activity(true)))),
    );
    let run = run_watch(&page);
    page.document(
        run,
        c::Delivery::RunState(Box::new(c::RunState {
            task: TASK,
            attempt: Some(f::task::RUN_ATTEMPT),
            committed_turn: 1,
            background: List::with_capacity(0),
            writing: Some(run_text(HELD, 0)),
            call: None,
        })),
    );
    page.refused(run, RUN, None);

    let tree = page.draw();
    let log = part(tree.nodes(), Role::Log, b"Conversation");
    let at = notice(log, LIVE_DETAILS);
    assert!(contains(&log[..at], COMMITTED));
    assert!(contains(&log[..at], b"Looking at the old"));
    assert!(contains(log, b"Task brief"));
}

fn link_goal(page: &mut Page) -> Token {
    let dismissed = page.watch(forge::dismissed::watch(&f::domain_limits().forge).expect("dismissed subject"));
    page.up(Up::FamilyDelivered {
        watch: dismissed,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::dismissals(&w::Dismissals {
                dismissed: List::from_boxed(Box::new([w::PersonFact::GoalFrom(w::GoalFrom {
                    project: f::PROJECT,
                    chat: TASK,
                    goal: GOAL,
                    at: GOAL_STARTED,
                })])),
            }),
        },
        digest: TAKEN,
    });
    let watch = page.watch(Watchable::Jig(c::Subject::Chips { tasks: List::from_boxed(Box::new([GOAL])) }));
    let mut chip = f::goal::document().chip;
    chip.task = GOAL;
    chip.title = f::task::document_words(GOAL_TITLE);
    page.document(watch, c::Delivery::Chips(List::from_boxed(Box::new([chip]))));
    watch
}

#[test]
fn chat_refusals_replace_the_task_and_linked_goal_separately() {
    let mut page = chat();
    let goal_watch = link_goal(&mut page);
    page.refused(goal_watch, DOCUMENT, Some(REFUSED));

    let tree = page.draw();
    let nodes = tree.nodes();
    let at = notice(nodes, b"Goal: Owned.record passes its bound of 16.");
    assert!(at < named(nodes, Role::Log, b"Conversation").expect("goal before the log"));
    assert!(contains(nodes, TASK_TITLE));
    assert!(!contains(nodes, GOAL_TITLE));

    page.refused(task_watch(&page), DOCUMENT, Some(REFUSED));
    let tree = page.draw();
    let nodes = tree.nodes();
    let at = notice(nodes, b"T9: Owned.record passes its bound of 16.");
    notice(&nodes[at.checked_add(1).expect("after task notice")..], b"Goal: Owned.record passes its bound of 16.");
    assert!(!contains(nodes, TASK_TITLE));
    assert!(contains(part(nodes, Role::Log, b"Conversation"), COMMITTED));
    assert!(named(nodes, Role::TextArea, b"Message").is_some());
}
