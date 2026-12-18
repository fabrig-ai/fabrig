use jig_client_kit::{
    harness::{App, Until},
    observe,
};
use skein_fake_person::{Face, Find, Found, Step, TreeFace};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_protocol_wire::v1::Record;
use temper_client_world::{app::Temper, fixtures, front::Joint};

// Kept in the world: a goal's report crosses the worker link, the engine's part and the wire into the client's
// Goals rows, which only the joined pair tells. The goal page's report, headline and landing lines are
// `temper-client-view-work`'s goal tests.
#[test]
fn goals_query_carries_report_headlines_through_the_joined_engine() {
    use jig_client::{Asker, Handle, Latest, Watchable, contract as c};
    use skein_lib::{List, Reader};
    use temper_client_protocol_wire::{self as wire, v1 as w};
    let mut world = fixtures::world(fixtures::SEED);
    *world.front() = report_front();
    let chat = report_chat(world.front());
    fixtures::accept_goal_exit(world.front(), chat.task, b"A goal with a report.", 85, 100);
    world.front().next_client_limits(report_limits());
    let person = world.client_with(fixtures::PARTY, fixtures::chat_page(chat.task), report_limits(), report_root);
    world.run(Until::Steps(100));
    let goal = world.front().assignments.iter().find(|run| run.task != chat.task).expect("joined goal part").clone();
    let input = format!(
        r#"{{"scope":{{"kind":"goal","project":1,"goal":{}}},"description":"report: Two of three landed","body":"The report body."}}"#,
        goal.task
    );
    let messages = report_host_call(world.front(), &goal, 1, b"note", input.as_bytes());
    report_turn(world.front(), &goal, 1, messages);
    world.run(Until::Steps(100));
    let handle = Handle { asker: Asker(99), number: 1 };
    let mut parts = List::with_capacity(1);
    parts
        .push(c::PartAsk { owner: wire::FORGE, kind: wire::GOAL_PART, version: wire::CLIENT_VERSION })
        .expect("joined goal part");
    world.event(
        person,
        temper_client_domain::Event::Client {
            event: jig_client::Event::Watch {
                handle,
                subject: Watchable::Jig(c::Subject::Tasks {
                    query: c::TaskQuery {
                        project: Some(1),
                        requester: None,
                        root: None,
                        parent: None,
                        label: Some(2),
                        tracked: Some(true),
                        phase: None,
                        executor: None,
                        work_roots: false,
                        order: c::QueryOrder::Priority,
                        parts,
                    },
                    window: 16,
                }),
            },
        }
        .into(),
    );
    world.run(Until::Steps(100));
    let client = world.root(person).person().client();
    let Some(Latest::Jig(c::Delivery::Tasks(rows))) = client.document(handle).expect("joined goal part").latest else {
        panic!("Goals rows")
    };
    let row = rows.rows.iter().find(|row| row.chip.task == goal.task).expect("goal row");
    let Some(c::RowPart::Value(part)) = row.parts.get(0) else { panic!("goal part: {:?}", row.parts) };
    let part = w::GoalPart::decode(&w::CEILINGS, &mut Reader::new(&part.bytes)).expect("joined goal part");
    assert_eq!(part.report.as_ref().expect("joined goal part").headline.as_ref(), b"Two of three landed");
}

fn report_chat(front: &mut Joint) -> temper_engine_domain::Assignment {
    fixtures::adopt_goal_exit(front);
    let chat = fixtures::open_copy_chat(front, 1, 84, b"Write a report", 20);
    let run = front.engine.last_assignment();
    assert_eq!(run.task, chat);
    run
}

pub(super) fn report_front() -> Joint {
    use jig_domain_authority::{Executor, Scopes};
    use temper_engine_domain_world::{store::Store, walking};

    const REPORT_STORE_BYTES: u32 = 4096;
    // The chat-draft profile's two slots and report room, with project ways declared.
    let mut limits = temper_client_world::front::engine_limits();
    limits.fleet.slots = 2;
    limits.tasks.tasks = 3;
    limits.tasks.project_tasks = 3;
    limits.tasks.depth = 2;
    limits.tasks.tree_tasks = 3;
    limits.people.inbox_tasks = 6;
    limits.authority.executors = 2;
    limits.tasks.executor_kinds = 2;
    limits.documents.executors = 2;
    limits.people.requests = 12; // Adoption, copy, accept and the report story's observed acts.
    limits.forge.client.op_bytes = limits.forge.client.op_bytes.max(REPORT_STORE_BYTES);
    limits.journal.result_bytes = REPORT_STORE_BYTES;
    limits.journal.transcript_bytes = 32768;
    limits.tasks.spec_bytes = 1024;
    limits.people.words = 1024;
    limits.tasks.message_bytes = limits.people.words;
    limits.tasks.inbox_bytes = limits.tasks.result_bytes + 2 * limits.tasks.message_bytes;
    limits.journal.writes = 4096;
    limits.journal.deliveries = 64;
    limits.journal.held = 192;
    limits.watermark = temper_engine_domain::default_watermark(&limits.journal);
    let configs = std::array::from_fn(|_| {
        let mut config = walking::config(fixtures::SEED);
        config.core.connectors = Box::new([fixtures::FORGE]);
        config.core.parts = temper_engine_domain_forge::parts::kinds(fixtures::FORGE);
        for permission in &mut config.core.seed_projects[0].policy.permissions {
            permission.connector = fixtures::FORGE;
        }
        let kinds: Box<[Executor]> = Box::new([Executor::Charter(1), Executor::Role(0)]);
        let ceiling = &mut config.core.defaults.rules.ceiling;
        ceiling.delegation.kinds.clone_from(&kinds);
        ceiling.delegation.depth = 3;
        ceiling.delegation.tasks = 3;
        ceiling.notes = Scopes(1);
        let policy = &mut config.core.seed_projects[0].policy.policy;
        policy.ceiling.delegation.kinds.clone_from(&kinds);
        policy.roles[0].authority.delegation.kinds = kinds;
        policy.ceiling.delegation.depth = 3;
        policy.roles[0].authority.delegation.depth = 3;
        policy.ceiling.delegation.tasks = 3;
        policy.roles[0].authority.delegation.tasks = 3;
        policy.ceiling.notes = Scopes(1);
        policy.roles[0].authority.notes = Scopes(1);
        for template in &mut config.core.defaults.templates {
            if template.tracked.is_some() {
                template.deadline = jig_domain_people::TemplateDeadline::None;
            }
        }
        fixtures::configure_copy_work(&mut config, &mut limits);
        let goal = config.core.defaults.templates.iter_mut().find(|row| row.number == 2).expect("goal shape");
        goal.contract = jig_domain_tasks::Contract::Report { words: 128 };
        config
    });
    Joint::with_engine(fixtures::SEED, &report_limits(), Store::with_limits(&limits), configs, &limits, 2)
}

fn report_limits() -> temper_client_domain::Limits {
    let mut limits = fixtures::domain_limits();
    // Closing chat and Home watches overlap the session's and Goals' watches.
    limits.client.domain.watches = 24;
    limits.client.domain.handles = 24;
    limits
}

fn report_root(seed: u64) -> (temper_client_world::app::Root, temper_client_world::app::View) {
    let limits = report_limits();
    let words = fixtures::phrasebooks(&limits);
    let bounds = fixtures::view_bounds(&limits, &words);
    (
        temper_client_world::app::Root::Person(Box::new(temper_client_domain::unlinked(&limits, seed))),
        temper_client_world::app::View::Person(Box::new(temper_client_view::View::new(
            &bounds,
            &limits,
            words,
            fixtures::FORGE,
        ))),
    )
}

fn report_host_call(
    front: &mut Joint,
    run: &temper_engine_domain::Assignment,
    sequence: u32,
    tool: &[u8],
    input: &[u8],
) -> Vec<smith_domain_session::llm::Message> {
    use smith_domain_session::llm::{Block, Decoded, Message, Returned, Role, ToolCall};
    let (text, error) = temper_engine_domain_world::host_tool::host_tool(&mut front.engine, run, sequence, tool, input);
    assert!(!error, "{}: {}", String::from_utf8_lossy(tool), String::from_utf8_lossy(&text));
    let id = format!("{}-{sequence}", String::from_utf8_lossy(tool)).into_bytes().into_boxed_slice();
    vec![
        Message {
            role: Role::Assistant,
            content: Box::new([Block::ToolCall(ToolCall {
                id: id.clone(),
                name: tool.into(),
                input: input.into(),
                call: Decoded::Historical,
                replay: None,
            })]),
        },
        Message {
            role: Role::User,
            content: Box::new([Block::ToolResult { id, result: Returned::Text { text, error: false, replay: None } }]),
        },
    ]
}

fn report_turn(
    front: &mut Joint,
    run: &temper_engine_domain::Assignment,
    sequence: u32,
    messages: Vec<smith_domain_session::llm::Message>,
) {
    let mut turn = temper_worker_domain_world::protocol::session_turn(sequence, 0, 0, sequence == 1);
    turn.messages = messages.into_boxed_slice();
    let body = smith_protocol_channel::encode_turn(
        &turn,
        &smith_transcript::CEILINGS,
        &temper_worker_domain_world::protocol::endpoints(),
    )
    .expect("scripted report turn encodes");
    front.engine.send(temper_engine_domain_world::protocol::turn(
        skein_lib::Token::new(7),
        run.task,
        run.attempt,
        sequence,
        0,
        None,
        &body,
    ));
    front.engine.settle();
}

// Kept in the world: the engine's owner inbox (a Reply's task context, its read positions) reaching the client's
// two same-task cards. The cards' names are `temper-client-view`'s inbox tests.
#[test]
fn a_chat_reply_is_identified_by_its_task_in_the_native_inbox() {
    let mut world = fixtures::world(fixtures::SEED);
    let task = fixtures::replied_chat(world.front(), b"Hello");
    let person = world.client(fixtures::PARTY, fixtures::inbox());
    // An inbox entry is named by its kind and its source task (client/pages/README.md).
    let entry = |kind: &str| format!("{kind} from T{task}").into_bytes().into_boxed_slice();
    let reply = Find::named(Role::Heading { level: 3 }, b"replied")
        .within(Box::new([skein_fake_person::Target::Role { role: Role::Item, name: entry("Reply") }]));
    world.person(person, vec![Step::See { find: reply, within: fixtures::WITHIN }]);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");

    fixtures::cancel_replied_chat(world.front(), task);
    world.person(
        person,
        vec![
            Step::See { find: Find::named(Role::Status, b"Cancelled"), within: fixtures::WITHIN },
            Step::See { find: Find::named(Role::Heading { level: 3 }, b"replied"), within: fixtures::WITHIN },
        ],
    );
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    let tree = world.tree(person);
    for (object, heading, name) in [
        (jig_client::contract::ObjectKey::Result(task), format!("T{task} Hello ended").as_bytes(), entry("Updates")),
        (jig_client::contract::ObjectKey::Task(task), format!("T{task} Hello replied").as_bytes(), entry("Reply")),
    ] {
        let item = tree
            .nodes()
            .iter()
            .find(|node| node.role == Role::Item && Temper::card(tree, node.id) == Some(observe::key(object)))
            .expect("independent same-task inbox card");
        let mut face = TreeFace::subtree(tree, item.id).expect("card subtree");
        assert_eq!(face.find(&Find::named(Role::Item, &name)), Found::Node(item.id));
        assert!(matches!(face.find(&Find::exactly_named(Role::Heading { level: 3 }, heading)), Found::Node(_)));
    }
    let root = world.root(person).person();
    let inbox = root.pages().inbox().expect("inbox");
    let Some(jig_client::Latest::Jig(jig_client::contract::Delivery::Inbox(owner))) =
        root.client().document(inbox.entries).and_then(|document| document.latest)
    else {
        panic!("owner inbox delivered")
    };
    assert_eq!(owner.results_seen, 0, "Result read position is independent of conversation Seen");
    let reply = owner
        .updates
        .iter()
        .find(|row| row.task_number() == task && matches!(row.object, jig_client::contract::InboxObject::Reply { .. }))
        .expect("same-task unread Reply");
    assert_eq!(reply.unread, Some(true));
    let line = reply.reply.as_ref().expect("Reply task context");
    assert!(line.ended_at.is_some());
    let conversation = line.conversation.expect("conversation read position");
    assert_eq!(conversation.seen, 0);
    assert!(conversation.unread.value > 0);
}
