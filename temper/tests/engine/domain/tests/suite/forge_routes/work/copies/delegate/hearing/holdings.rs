//! Quiet work lines are heard even when the news cannot keep a separate slot.
use super::*;
use crate::forge_routes::question_deferrals::host_write;

const HOLD_BYTES: usize = 256;
const PACE: Duration = Duration::from_secs(30 * 60);
const ENTERED: &[u8] = b"Restoring still fails";

#[test]
fn a_landing_starts_a_quiet_work_line_that_settles_at_the_next_fence() {
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let mut world =
        with_goal_way(message_world(&limits, 256), b"offer = ['deliver', 'hand-it-over']", &[(CHANGE_PATH, HANDOVER)]);
    let (chat, _goal) = accept_goal(&mut world, 180, 181);
    let hand = say(&mut world, chat, 182);
    let title = long_title(chat);
    let branch = hand.workspace.repositories[0].push.as_deref().expect("copy branch");
    let head = world.run_push_edit(&hand, branch, b"chat.txt", b"Long-titled handover", 1);
    let facts = wire::OfferFacts {
        title: title.as_bytes().into(),
        ..offer_facts(wire::FinishHook::Same, Some(HAND), Some(HOOK))
    };
    assert_eq!(
        deliver_as(&mut world, &hand, head, facts),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(head) })
    );
    let change = accept_work_at(&mut world, chat, 2, 183);
    let claims = world.assigned.len();
    // The still-live goal makes this landing independent of the last-result wake.
    deliver_change(&mut world, change, b"Small fix");
    let merge = landed(&mut world, change);
    world.until(Until::Ready);
    assert_idle(&world, chat, claims);

    assert_eq!(world.store.change(change).expect("landed row").title.as_ref(), title.as_bytes());
    let words = format!("Your work landed: task {change}, `{title}`, into main at {merge} (offer 2).");
    assert_eq!(notices(&world, chat), std::slice::from_ref(&words));
    assert!(words.len() > HOLD_BYTES);
    let end = (0..=HOLD_BYTES).rev().find(|&at| words.is_char_boundary(at)).expect("UTF-8 prefix");
    assert!(end < HOLD_BYTES, "the cut must fall inside a character");
    let line = &words[..end];
    assert_work_line(&world, chat, 1, line);
    assert_eq!(copy(&world, chat).work_lines, 1);

    let wake = say(&mut world, chat, 184);
    assert_eq!(heard_work(&wake), [words.as_bytes()]);
    assert_offered(&wake, 1, line);
    take_at_fence(&mut world, &wake);
    assert!(live_task(&world, chat).connector_holdings().is_empty(), "the fence also settled the holding");
    let claims = world.assigned.len();
    crate::forge_routes::park_after_turn(&mut world, &wake, wake.messages.last().map(|word| word.number), 1);
    world.until(Until::Ready);
    assert_idle(&world, chat, claims);
    world.jump(PACE);
    world.until(Until::Ready);
    assert_idle(&world, chat, claims);
    assert!(live_task(&world, chat).inbox.iter().all(|word| word.kind != tasks::MessageKind::HoldingReminder));
    world.close();
}

fn long_title(chat: u64) -> String {
    // Leave room under the offer's 256-byte title limit, and put the holding
    // boundary inside a multibyte character for either adjacent task width.
    let prefix = "Your work landed: task ".len() + chat.to_string().len() + 3;
    let pad = (HOLD_BYTES - prefix + 2) % 3;
    format!("{}{}", "x".repeat(pad), "界".repeat(84))
}

#[test]
fn both_work_lines_are_heard_after_their_news_merges() {
    let (mut world, chat, goal) = goal_in(bounded_inbox(3));
    // The delegate and copy topic reserve two slots. Queue the person's
    // words in the third while the worker is draining, before it can claim.
    let claims = world.assigned.len();
    queue_chat_wake(&mut world, chat, 1);
    record(&mut world, &goal, 1, RED_KEY, ENTERED);
    finish_red(&mut world, &goal, 2, RED_KEY, HOW_ENDED.as_bytes());
    let lines = notices(&world, chat);
    let [first, second] = lines.as_slice() else { panic!("two news events in activity: {lines:?}") };
    assert_work_line(&world, chat, 1, first);
    assert_work_line(&world, chat, 2, second);
    let waiting =
        live_task(&world, chat).inbox.iter().filter(|word| word.words.starts_with(b"Your work")).collect::<Vec<_>>();
    let [merged] = waiting.as_slice() else { panic!("one merged copy-topic hint: {waiting:?}") };
    assert_eq!(merged.words.as_ref(), second.as_bytes());
    assert_eq!(merged.hits, 2);
    let wake = claim_after_draining(&mut world, chat, &goal, claims);
    // The tight page can leave even the merged news out. Neither holding
    // needs that news to be taken.
    assert!(heard_work(&wake).iter().all(|words| *words == second.as_bytes()));
    assert_offered(&wake, 1, first);
    assert_offered(&wake, 2, second);
    take_at_fence(&mut world, &wake);
    assert!(live_task(&world, chat).connector_holdings().is_empty(), "both lines settled at the fence");
    world.close();
}

#[test]
fn work_line_numbers_belong_to_each_copy_and_survive_restart() {
    let (mut world, chat, goal) = accepted_goal();
    record(&mut world, &goal, 1, RED_KEY, ENTERED);
    finish_red(&mut world, &goal, 2, RED_KEY, HOW_ENDED.as_bytes());
    let lines = notices(&world, chat);
    assert_work_line(&world, chat, 1, &lines[0]);
    assert_work_line(&world, chat, 2, &lines[1]);
    let wake = say(&mut world, chat, 182);
    reply(&mut world, &wake, engine::Parts::none());
    assert_eq!(live_task(&world, chat).connector_holdings(), []);
    world.drain_cut();
    world.crash_restart(chat);
    world.sign_in();
    world.until(Until::Ready);
    record(&mut world, &goal, 3, "follow-up red", ENTERED);
    assert_work_line(&world, chat, 3, &notices(&world, chat)[2]);
    assert_eq!(copy(&world, chat).work_lines, 3);

    let (second, other_goal) = accept_goal(&mut world, 183, 184);
    record(&mut world, &other_goal, 1, RED_KEY, ENTERED);
    assert_work_line(&world, second, 1, &notices(&world, second)[0]);
    assert_eq!((copy(&world, chat).work_lines, copy(&world, second).work_lines), (3, 1));
    world.close();
}

#[test]
fn a_refused_work_line_keeps_its_news_but_never_retries() {
    const ROOM: u32 = 4;
    let (mut world, chat, goal) = goal_in(bounded_inbox(ROOM));
    let claims = world.assigned.len();
    queue_chat_wake(&mut world, chat, 2);
    for number in 1..=u64::from(ROOM) {
        record(&mut world, &goal, number, &format!("red {number}"), ENTERED);
    }
    let kept = usize::try_from(ROOM).expect("fixture holding room");
    assert_eq!(live_task(&world, chat).connector_holdings().len(), kept);
    let refused = u64::from(ROOM) + 1;
    record(&mut world, &goal, refused, "refused but kept as news", ENTERED);
    let refused_subject = format!("work line {refused}");
    let lines = notices(&world, chat);
    assert_eq!(lines.len(), kept + 1);
    assert!(lines[kept].contains("recorded red refused but kept as news"));
    assert_eq!(live_task(&world, chat).connector_holdings().len(), kept);
    assert!(
        live_task(&world, chat)
            .connector_holdings()
            .iter()
            .all(|holding| holding.subject.as_ref() != refused_subject.as_bytes())
    );
    assert_eq!(copy(&world, chat).work_lines, refused);

    let wake = claim_after_draining(&mut world, chat, &goal, claims);
    take_at_fence(&mut world, &wake);
    let remaining = live_task(&world, chat).connector_holdings().len();
    assert!(remaining < kept, "the fence freed room for a retry");
    world.jump(PACE);
    world.until(Until::Ready);
    let holdings = live_task(&world, chat).connector_holdings();
    assert!(holdings.len() <= remaining, "no new holding after room opens");
    assert!(holdings.iter().all(|holding| holding.subject.as_ref() != refused_subject.as_bytes()));
    assert_eq!(copy(&world, chat).work_lines, refused);
    world.close();
}

#[test]
fn naming_a_live_work_line_in_message_defer_settles_it() {
    let (mut world, chat, goal) = accepted_goal();
    record(&mut world, &goal, 1, RED_KEY, ENTERED);
    finish_red(&mut world, &goal, 2, RED_KEY, HOW_ENDED.as_bytes());
    let wake = say(&mut world, chat, 182);
    take_at_fence(&mut world, &wake);
    record(&mut world, &goal, 3, "third line", ENTERED);
    assert_work_line(&world, chat, 3, &notices(&world, chat)[2]);
    let at = world.env.wall.as_nanos() + PACE.as_nanos();
    let input = format!(r#"{{"form":"defer","holding":"work line 3","words":"to read later","until":{{"at":{at}}}}}"#);
    let (error, words) = host_write(&mut world, &wake, b"message", input.clone(), 1);
    assert_eq!((error, words.as_ref()), (false, b"work line 3 deferred".as_slice()));
    assert_eq!(live_task(&world, chat).connector_holdings(), []);
    let (error, words) = host_write(&mut world, &wake, b"message", input, 2);
    assert_eq!((error, words.as_ref()), (true, b"Refused: work line 3 is no holding of this task's".as_slice()));
    world.close();
}

#[test]
fn a_holding_notice_with_an_unknown_subject_changes_no_copy_holding() {
    let (mut world, chat, goal) = accepted_goal();
    record(&mut world, &goal, 1, RED_KEY, ENTERED);
    world.drain_cut();
    // Jig can keep subjects that temper doesn't recognize. Restore one under
    // the forge connector so its next receipt exercises the real root route.
    let mut row = live_task(&world, chat).clone();
    let holdings = &mut row.agent_mut().expect("the chat is an agent").connector_holdings;
    let [held] = holdings.as_mut() else { panic!("one work line before the cut") };
    held.subject = b"work line 01".as_slice().into();
    world.store.seed(Box::new([Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row))))]), Box::new([]));
    world.crash_restart(chat);
    world.sign_in();
    let wake = say(&mut world, chat, 182);
    assert!(
        wake.messages
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Holding && word.words.starts_with(b"You hold work line 01: "))
    );
    take_at_fence(&mut world, &wake);
    let [held] = live_task(&world, chat).connector_holdings() else { panic!("the unknown subject must not settle") };
    assert_eq!(held.subject.as_ref(), b"work line 01");
    assert_eq!(held.state.heard.expect("jig heard it").attempt, u32::try_from(wake.attempt).unwrap());
    assert_eq!(copy(&world, chat).work_lines, 1);
    world.close();
}

fn queue_chat_wake(world: &mut World, chat: u64, words: u8) {
    world.send(protocol::up(CHANNEL, host::LinkUp::Draining, engine::Parts::none()));
    for key in 182..182 + words {
        review_person(
            world,
            key,
            people::PartyIntent::one(
                ApplicationScope::Project(PROJECT),
                Op::Message { task: chat, words: b"Go on".as_slice().into(), kind: MessageKind::Words },
            ),
        );
    }
    world.until(Until::Ready);
    let queued = live_task(world, chat).inbox.iter().filter(|word| word.words.as_ref() == b"Go on").count();
    assert_eq!(queued, usize::from(words));
}

fn claim_after_draining(world: &mut World, chat: u64, goal: &engine::Assignment, claims: usize) -> engine::Assignment {
    assert!(world.assigned[claims..].iter().all(|run| run.task != chat));
    world.send(protocol::lost(CHANNEL));
    world.send(protocol::hello_with(
        CHANNEL,
        0,
        2,
        stock_bounds(),
        Box::new([protocol::hosting(goal.task, goal.attempt, jig_domain_link::Phase::Active)]),
    ));
    (0..BOUND)
        .find_map(|_| {
            world.tick();
            world.assigned[claims..].iter().find(|run| run.task == chat).cloned()
        })
        .expect("the returning worker claims the chat for the person's words")
}

fn bounded_inbox(room: u32) -> World {
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    limits.tasks.inbox_messages = room;
    limits.tasks.run_inbox = room;
    limits.people.inbox_entries = room;
    message_world(&limits, 200)
}

fn goal_in(world: World) -> (World, u64, engine::Assignment) {
    let mut world = with_goal_way(world, b"offer = ['deliver']", &[]);
    let (chat, goal) = accept_goal(&mut world, 180, 181);
    (world, chat, goal)
}

fn record(world: &mut World, goal: &engine::Assignment, call: u64, key: &str, why: &[u8]) {
    red(world, goal, call, RedCall::Record { key: key.as_bytes().into(), at: Box::new(HEAD), why: why.into() });
}

fn finish_red(world: &mut World, goal: &engine::Assignment, call: u64, key: &str, why: &[u8]) {
    red(world, goal, call, RedCall::End { key: key.as_bytes().into(), why: why.into() });
}

fn assert_idle(world: &World, chat: u64, claims: usize) {
    assert_eq!(live_task(world, chat).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(world.assigned[claims..].iter().all(|run| run.task != chat));
}

fn assert_work_line(world: &World, chat: u64, number: u64, line: &str) {
    let subject = format!("work line {number}");
    let holding = live_task(world, chat)
        .connector_holdings()
        .iter()
        .find(|holding| holding.subject.as_ref() == subject.as_bytes());
    let holding = holding.unwrap_or_else(|| panic!("expected a holding for {subject}"));
    assert_eq!((holding.generation, holding.wakes, holding.line.as_ref()), (1, false, line.as_bytes()));
    assert!(holding.entry.is_some());
    assert!(holding.state.heard.is_none() && holding.state.reminder.is_none());
}

fn assert_offered(run: &engine::Assignment, number: u64, line: &str) {
    let expected = format!("work line {number}: {line}");
    assert!(
        run.messages.iter().any(|word| word.kind == tasks::MessageKind::Holding && word.words.strip_prefix(b"You hold ") == Some(expected.as_bytes()))
        || run.sections.iter().any(|section| {
            section.kind == engine::BriefKind::Core(jig_domain_brief::Core::Holdings)
                && matches!(&section.body, engine::BriefBody::Text(text) if text.split(|&byte| byte == b'\n').any(|line| line == expected.as_bytes()))
        }),
        "neither the page nor the brief offered {expected}"
    );
}

fn take_at_fence(world: &mut World, run: &engine::Assignment) {
    let read = run.messages.last().map(|word| word.number);
    world.send(protocol::turn(CHANNEL, run.task, run.attempt, 1, 0, read, b"I heard the work"));
    world.until(Until::Ready);
    assert_eq!(live_task(world, run.task).turn(), 1);
}
