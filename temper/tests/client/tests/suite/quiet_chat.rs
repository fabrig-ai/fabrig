//! The kept launchpad and an idle chat on the shipped TUI host and the real
//! engine watches (temper/docs/design/client/tui/pages/launchpad.md, 2 and 7).
use jig_client_kit::harness::{ClientId, World};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_contract::ops::{Act, Actor, Batch, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_people::{Budget, Outcome, Reply};
use skein_lib::{Duration, Reader, ReplyTo, Token};
use skein_ui_screen_terminal::Key;
use std::collections::BTreeMap;
use temper_client_protocol_wire::{self as forge, v1 as f};
use temper_client_world::{
    app::Temper,
    fixtures,
    front::{Joint, printed_link},
    tui::{Traffic, Tui},
};
use temper_engine_domain::{self as engine, Delivery, Event, PartyInput};
use temper_engine_domain_world::direct::Driver;

const TERMINAL: ClientId = ClientId(1_000);
const HERE: u32 = 1;
const ELSEWHERE: u32 = 2;
const ME_WATCH: u64 = 0; // The stream's hello opens Me.
const MINUTE: Duration = Duration::from_secs(60);
// One second to sign in, then the three-second launchpad start bound.
const LAUNCHPAD_WAIT: Duration = Duration::from_secs(4);
// Leave room for all six checkpoints inside the sampled minute.
const BETWEEN_WRITES: Duration = Duration::from_secs(8);
// Give the unrelated runs their own named slice; a committed turn spends three.
const RUN_BUDGET: u64 = 20;
const OWN_CHAT_HOLDER: u32 = 1;
const WITH_OTHER_HOLDER: u32 = OWN_CHAT_HOLDER + 1;
const OPENED_CHAT: &[u8] = b"Release checks";
const OPENED_REPLY: &[u8] = b"The release notes are ready.";

fn other_sign_in(driver: &mut Driver) -> u64 {
    let token = Token::new(1200);
    let reply = ReplyTo::new(token);
    driver.send(Event::Party(PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(token),
        identity: jig_domain_people::Identity {
            key: temper_engine_domain_forge::user_key(1, 8),
            login: b"neighbour".as_slice().into(),
            name: b"Neighbour".as_slice().into(),
        },
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::WebReply { to, reply: Reply::SignedIn { sign_in, .. } } if *to == reply => Some(*sign_in),
            _ => None,
        })
        .expect("the other project's owner signed in")
}

fn act(driver: &mut Driver, sign_in: u64, key: u8, op: Op) -> Outcome {
    let token = Token::new(u64::from(key));
    let reply = ReplyTo::new(token);
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party { reply: ReplyTo::new(token), sign_in, key: [key; 16] },
            ApplicationScope::Project(ELSEWHERE),
            op,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::WebReply { to, reply: Reply::Outcome(outcome) } if *to == reply => Some(outcome.clone()),
            _ => None,
        })
        .expect("committed outcome in the other project")
}

fn unrelated_run(world: &mut World<Temper, Joint>, tui: &mut Tui, sign_in: u64, create: u8, close: u8) {
    let driver = &mut world.front().engine;
    let mut ops = driver.chat_ask(ELSEWHERE, b"Review the other project's release").ops.into_boxed().into_vec();
    let Some(Op::Create { batch: Batch::People(mut batch) }) = ops.pop() else { panic!("a chat creation") };
    batch[0].budget = Budget::Named;
    batch[0].authority.spend = RUN_BUDGET;
    let outcome = act(driver, sign_in, create, Op::Create { batch: Batch::People(batch) });
    let Outcome::Created { first: task, .. } = outcome else { panic!("other chat: {outcome:?}") };
    assert_eq!(driver.last_assignment().task, task, "the other person's run starts");
    tui.run(world, BETWEEN_WRITES);

    fixtures::reading_turn(world.front(), task, b"I checked the release tags.");
    let spent = world.front().engine.task(task).expect("the saved task").run_spent();
    assert!(spent > 0, "the turn saves the task with spend");
    tui.run(world, BETWEEN_WRITES);

    let driver = &mut world.front().engine;
    let attempt = driver.task(task).expect("the run to finish").attempt;
    driver.answer(
        fixtures::QUESTION_WORKER,
        task,
        attempt,
        spent,
        jig_domain_tasks::End::Finished {
            result: jig_domain_tasks::TaskResult::Report {
                raised: Box::new([]),
                words: b"Release checked".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    driver.settle();
    let outcome =
        act(driver, sign_in, close, Op::Cancel { task, reason: b"Review complete".as_slice().into(), grace: None });
    assert!(driver.task(task).is_none(), "the other person's task ends: {outcome:?}");
    tui.run(world, BETWEEN_WRITES);
}

fn kind(opening: &w::Open) -> &'static str {
    if opening.subject.owner == w::Owner::Jig {
        return match w::Subject::decode(&w::CEILINGS, &mut Reader::new(&opening.subject.record)).expect("jig subject") {
            w::Subject::Me => "Me",
            w::Subject::Task(_) => "Task",
            w::Subject::Tree(_) => "Tree",
            w::Subject::Chips(_) => "Chips",
            w::Subject::Inbox(_) => "Inbox",
            w::Subject::Tasks(_) => "Tasks",
            w::Subject::Run(_) => "RunState",
            w::Subject::Deployment => "Deployment",
            w::Subject::Accounts => "Accounts",
            w::Subject::Settings => "Settings",
            w::Subject::Terminal(_) => "Terminal",
            w::Subject::Summary(_) => "Summary",
        };
    }
    let family =
        w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&opening.subject.record)).expect("family subject");
    match forge::decode_watching(&family.record, &f::CEILINGS).expect("forge subject").watch {
        f::Watch::Change(_) => "ChangePanel",
        f::Watch::Forges => "Forges",
        f::Watch::Bases => "Bases",
        f::Watch::Landing(_) => "LandingPanel",
        f::Watch::Landings(_) => "LandingsPanel",
        f::Watch::Dismissed => "Dismissals",
        f::Watch::Changes(_) => "ChangesPanel",
        f::Watch::Status(_) => "ProjectStatus",
        f::Watch::Dial => "Dials",
        f::Watch::Decided(_) => "Decisions",
        f::Watch::Trials => "Trials",
        f::Watch::Approvals => "Approvals",
        f::Watch::Ways(_) => "WaysPanel",
        f::Watch::Follows(_) => "FollowsPanel",
        f::Watch::Devices => "Devices",
        f::Watch::Findings(_) => "Findings",
        f::Watch::Copy(_) => "CopyAnswer",
        f::Watch::Offers => "Offers",
        f::Watch::Chats(_) => "Chats",
    }
}

#[test]
fn a_quiet_tui_chat_streams_only_settings_while_other_work_runs() {
    let mut world = fixtures::tui_quiet_chat_world();
    let task = fixtures::chat(world.front(), OPENED_CHAT);
    world.front().asking_reply(task, OPENED_REPLY);
    let other = other_sign_in(&mut world.front().engine);

    let mut tui = Tui::start(&mut world, TERMINAL, None);
    tui.record_frames = false;
    tui.traffic = Some(Traffic::default());
    tui.press(&mut world, vec![Key::Paste(printed_link()), Key::Enter]);
    tui.run(&mut world, LAUNCHPAD_WAIT);
    let launchpad = tui.text();
    assert!(launchpad.contains(std::str::from_utf8(OPENED_CHAT).expect("chat title")), "{launchpad}");
    tui.press(&mut world, vec![Key::Down, Key::Enter]);
    tui.run(&mut world, fixtures::WITHIN);
    let chat = tui.text();
    assert!(chat.contains(std::str::from_utf8(OPENED_REPLY).expect("chat reply")), "{chat}");
    let setup = tui.traffic.as_ref().expect("observing setup");
    let limits = temper_client_shell_tui::limits::tui().native.client.client.domain;
    let link = jig_client_protocol_link::Limits::new(limits, limits.requests.requests).expect("link limits");
    let frame = setup
        .documents
        .iter()
        .rev()
        .filter(|record| record.delivery.watch == ME_WATCH)
        .find_map(|record| {
            let w::DeliveryValue::Me(me) =
                w::DeliveryValue::decode(&w::CEILINGS, &mut Reader::new(&record.delivery.document.record))
                    .expect("the hello's document")
            else {
                return None;
            };
            Some(jig_client_protocol_link::translate::documents::frame(me, &link).expect("me fits the host"))
        })
        .expect("the TUI receives Me");
    assert_eq!(frame.deployment_role, Some(jig_client::contract::HeldRole::Owner));
    assert_eq!(frame.projects.iter().map(|project| project.project).collect::<Vec<_>>(), [HERE]);
    for needed in ["Tasks", "Inbox", "Task", "CopyAnswer"] {
        let open = setup.openings.iter().find(|opening| kind(opening) == needed).expect("the page's watch opens");
        assert!(setup.documents.iter().any(|record| record.delivery.watch == open.watch), "fixture receives {needed}");
    }
    let status = tui.status();
    // A native chat shows its ordinary project and model, even in a running playground.
    assert_eq!(status, "● Live · project-1 · scripted");

    let start = world.now();
    let end = start.saturating_add(MINUTE);
    for (create, close) in [(51, 52), (53, 54)] {
        unrelated_run(&mut world, &mut tui, other, create, close);
    }
    assert!(world.now() < end, "both unrelated tasks end within the minute");
    let remaining = Duration::from_nanos(end.as_nanos() - world.now().as_nanos());
    tui.run(&mut world, remaining);

    let traffic = tui.traffic.take().expect("observed quiet minute");
    let mut kinds: BTreeMap<_, _> = traffic.openings.iter().map(|open| (open.watch, kind(open))).collect();
    kinds.insert(ME_WATCH, "Me");
    let mut counts = BTreeMap::<_, (usize, usize)>::new();
    let mut holders = Vec::new();
    for record in traffic.documents.iter().filter(|record| start <= record.at && record.at < end) {
        let kind = kinds[&record.delivery.watch];
        let count = counts.entry(kind).or_default();
        count.0 += 1;
        count.1 += record.bytes;
        if kind == "Settings" {
            let w::DeliveryValue::Settings(settings) =
                w::DeliveryValue::decode(&w::CEILINGS, &mut Reader::new(&record.delivery.document.record))
                    .expect("settings document")
            else {
                panic!("the Settings watch receives Settings");
            };
            holders.push(settings.held.iter().map(|revision| revision.holders).sum::<u32>());
        }
    }
    println!("whole documents in a quiet minute (count, encoded bytes): {counts:?}");
    // Settings counts deployment-wide revision holders. It stays live for the launchpad's
    // readiness while the chat stands, so Back draws from current rather than reread facts.
    assert_eq!(
        counts.keys().copied().collect::<Vec<_>>(),
        ["Settings"],
        "whole documents in a quiet minute (count, encoded bytes): {counts:?}"
    );
    assert_eq!(holders, [WITH_OTHER_HOLDER, OWN_CHAT_HOLDER, WITH_OTHER_HOLDER, OWN_CHAT_HOLDER]);
}
