//! A copy chat hears its own linked change's end.
use super::*;
use crate::forge_routes::{goal_landing, park_after_turn};

const FIRST_OFFER: u32 = 1;
const ACCEPT: u8 = 183;
const SAY: u8 = 184;

fn propose(world: &mut World, run: &engine::Assignment, finish: wire::FinishHook) -> u64 {
    let branch = run.workspace.repositories[0].push.as_deref().expect("copy branch");
    let head = world.run_push_edit(run, branch, b"chat.txt", b"Checked edit", 1);
    let facts = wire::OfferFacts { wake: true, ..offer_facts(finish, Some(b"land"), None) };
    deliver_as(world, run, head, facts);
    head
}

fn accept(world: &mut World, chat: u64, offer: u32) -> u64 {
    let answer = application(world, ACCEPT, u64::from(ACCEPT), Application::AcceptOffer(accept_request(chat, offer)));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task }) = answer else {
        panic!("the offered edit opens a change: {answer:?}");
    };
    task
}

fn opened(world: World, finish: wire::FinishHook) -> (World, u64, u64, u64) {
    let (mut world, chat) = start_watched_chat_in(world);
    let run = first_turn(&mut world, chat);
    let head = propose(&mut world, &run, finish);
    let change = accept(&mut world, chat, FIRST_OFFER);
    (world, chat, change, head)
}

fn landed(world: &mut World, chat: u64, change: u64, head: u64, offer: u32) -> String {
    wait_landed(world, CHANNEL, chat, change, head);
    let merge = delegate::hearing::landed(world, change);
    world.until(Until::Ready);
    let title = std::str::from_utf8(DELIVERY_TITLE).expect("UTF-8 title fixture");
    format!("Your work landed: task {change}, `{title}`, into main at {merge} (offer {offer}).")
}

fn end_lines(world: &World, chat: u64) -> Vec<(&[u8], tasks::NewsClass, bool)> {
    world
        .store
        .rows
        .values()
        .filter_map(|record| {
            let Record::Core(core::Record::Tasks(tasks::Stored::Activity(row))) = record else { return None };
            let tasks::Line::Heard(news) = &row.line else { return None };
            let tasks::MessageKind::News { class, .. } = news.kind else { return None };
            (row.task == chat && news.words.starts_with(b"Your work")).then_some((
                news.words.as_ref(),
                class,
                news.each,
            ))
        })
        .collect()
}

fn wake_run(world: &World, chat: u64) -> (&engine::Assignment, &[u8]) {
    let run =
        world.assigned.iter().rev().find(|run| run.task == chat && run.attempt > 1).expect("the end woke the chat");
    let messages: Vec<_> = run.messages.iter().filter(|word| word.words.starts_with(b"Your work")).collect();
    let [message] = messages.as_slice() else { panic!("one line in the run's messages: {messages:?}") };
    assert!(matches!(message.kind, tasks::MessageKind::News { class: tasks::NewsClass::Wakes, .. }));
    let line = message.words.as_ref();
    assert_eq!(end_lines(world, chat), [(line, tasks::NewsClass::Wakes, true)]);
    (run, line)
}

fn runs(world: &World, chat: u64) -> usize {
    world.assigned.iter().filter(|run| run.task == chat).count()
}

fn park_after_reading(world: &mut World, run: &engine::Assignment) {
    world.scripted_read_inbox(run);
    let row = live_task(world, run.task);
    assert!(row.inbox.iter().all(|word| !word.words.starts_with(b"Your work")), "the fence takes the end line");
    assert!(row.connector_holdings().is_empty(), "the fence settles the quiet work line");
    park_after_turn(world, run, None, row.turn());
    world.until(Until::Ready);
    assert_eq!(live_task(world, run.task).phase, tasks::Phase::Active(tasks::Active::Idle));
}

#[test]
fn a_finish_refusal_wakes_with_the_hooks_tail() {
    const TAIL: &str = "hook refused\u{2028}lint output";
    let (mut world, chat, change, _) = opened(adopted(unadopted().with_finish_job()), wire::FinishHook::Other);
    delegate::refuse_finish_with(&mut world, TAIL.as_bytes());
    wait_end(&mut world, change);
    let (run, line) = wake_run(&world, chat);
    let title = std::str::from_utf8(DELIVERY_TITLE).expect("UTF-8 title fixture");
    let line_text = std::str::from_utf8(line).expect("the end news is text");
    assert!(line_text.starts_with(&format!("Your work won't land: task {change}, `{title}`, failed: hook refused")));
    assert!(line_text.ends_with(&format!("lint output (offer {FIRST_OFFER}).")));
    let refusal = format!("Finish job refused: {TAIL}");
    assert!(run.messages.iter().any(|word| {
        word.words.as_ref() == refusal.as_bytes()
            && matches!(word.kind, tasks::MessageKind::News { class: tasks::NewsClass::Kept, .. })
    }));
    let holdings = live_task(&world, chat).connector_holdings();
    assert!(holdings.iter().any(|holding| holding.line.as_ref() == line));
    world.close();
}

fn wait_end(world: &mut World, change: u64) {
    for _ in 0..BOUND {
        if goal_landing::ended(world, change).is_some() {
            world.until(Until::Ready);
            return;
        }
        world.tick();
    }
    panic!("change never ended: {:?}", world.store.change(change));
}

#[test]
fn a_live_run_hears_the_landing_without_another_wake() {
    let (mut world, chat, change, head) = opened(world(), wire::FinishHook::Same);
    let run = say(&mut world, chat, SAY);
    let line = landed(&mut world, chat, change, head, FIRST_OFFER);
    let news =
        live_task(&world, chat).inbox.iter().find(|word| word.words.as_ref() == line.as_bytes()).expect("the end line");
    assert!(matches!(news.kind, tasks::MessageKind::News { class: tasks::NewsClass::Wakes, .. }));
    assert!(world.delivered_messages.get(&(chat, run.attempt)).is_some_and(|messages| messages.contains(&news.number)));
    park_after_reading(&mut world, &run);
    assert_eq!(runs(&world, chat), 2);
    world.close();
}
