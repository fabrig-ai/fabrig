//! A copy chat hears its own linked change's end (temper/docs/design/domain/copies/wake.md, 4).
use super::*;
use crate::forge_routes::{cancel_task_with_key, goal_landing, park_after_turn};

const FIRST_OFFER: u32 = 1;
const SECOND_OFFER: u32 = 2;
const OFFER: u8 = 182;
const ACCEPT: u8 = 183;
const SAY: u8 = 184;
const CANCEL: u8 = 185;

fn propose(world: &mut World, run: &engine::Assignment, wake: bool, finish: wire::FinishHook) -> u64 {
    let branch = run.workspace.repositories[0].push.as_deref().expect("copy branch");
    let head = world.run_push_edit(run, branch, b"chat.txt", b"Checked edit", 1);
    let facts = wire::OfferFacts { wake, ..offer_facts(finish, Some(b"land"), None) };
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
    let head = propose(&mut world, &run, true, finish);
    let change = accept(&mut world, chat, FIRST_OFFER);
    (world, chat, change, head)
}

fn superseded(wake: bool) -> (World, u64, u64, u64) {
    let (mut world, chat) = start_watched_chat();
    let first = first_turn(&mut world, chat);
    propose(&mut world, &first, !wake, wire::FinishHook::Same);
    let second = say(&mut world, chat, OFFER);
    let head = propose(&mut world, &second, wake, wire::FinishHook::Same);
    let change = accept(&mut world, chat, SECOND_OFFER);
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

fn wake_run(world: &World, chat: u64, line: &str) -> engine::Assignment {
    let run =
        world.assigned.iter().rev().find(|run| run.task == chat && run.attempt > 1).expect("the end woke the chat");
    let messages: Vec<_> = run.messages.iter().filter(|word| word.words.starts_with(b"Your work")).collect();
    let [message] = messages.as_slice() else { panic!("one line in the run's messages: {messages:?}") };
    assert!(matches!(message.kind, tasks::MessageKind::News { class: tasks::NewsClass::Wakes, .. }));
    assert_eq!(message.words.as_ref(), line.as_bytes());
    assert_eq!(end_lines(world, chat), [(line.as_bytes(), tasks::NewsClass::Wakes, true)]);
    run.clone()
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
fn a_landing_wakes_once_and_its_quiet_line_settles() {
    let (mut world, chat, change, head) = opened(world(), wire::FinishHook::Same);
    let line = landed(&mut world, chat, change, head, FIRST_OFFER);
    let run = wake_run(&world, chat, &line);
    let holdings = live_task(&world, chat).connector_holdings();
    let [holding] = holdings else { panic!("one holding: {holdings:?}") };
    assert_eq!(
        (holding.subject.as_ref(), holding.wakes, holding.line.as_ref()),
        (b"work line 1".as_slice(), false, line.as_bytes())
    );
    park_after_reading(&mut world, &run);
    assert_eq!(runs(&world, chat), 2);
    world.close();
}

#[test]
fn a_later_quiet_offer_supersedes_one_that_asked_to_wake() {
    let (mut world, chat, change, head) = superseded(false);
    let line = landed(&mut world, chat, change, head, SECOND_OFFER);
    assert_eq!(end_lines(&world, chat), [(line.as_bytes(), tasks::NewsClass::Kept, true)]);
    assert_eq!(live_task(&world, chat).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(runs(&world, chat), 2);
    world.close();
}

#[test]
fn a_later_waking_offer_supersedes_one_that_stayed_quiet() {
    let (mut world, chat, change, head) = superseded(true);
    let line = landed(&mut world, chat, change, head, SECOND_OFFER);
    wake_run(&world, chat, &line);
    assert_eq!(runs(&world, chat), 3);
    world.close();
}

fn unlanded(change: u64, reason: &str) -> String {
    let title = std::str::from_utf8(DELIVERY_TITLE).expect("UTF-8 title fixture");
    format!("Your work won't land: task {change}, `{title}`, {reason} (offer {FIRST_OFFER}).")
}

#[test]
fn a_cancelled_change_wakes_the_chat_that_asked() {
    let (mut world, chat, change, _) = opened(world(), wire::FinishHook::Same);
    cancel_task_with_key(&mut world, change, CANCEL);
    wake_run(&world, chat, &unlanded(change, "was cancelled"));
    world.close();
}

#[test]
fn a_finish_refusal_wakes_with_the_hooks_tail() {
    let (mut world, chat, change, _) = opened(adopted(unadopted().with_finish_job()), wire::FinishHook::Other);
    const TAIL: &str = "hook refused\u{2028}lint output";
    delegate::refuse_finish_with(&mut world, TAIL.as_bytes());
    wait_end(&mut world, change);
    let line = unlanded(change, "failed: hook refused lint output");
    let run = wake_run(&world, chat, &line);
    let refusal = format!("Finish job refused: {TAIL}");
    assert!(run.messages.iter().any(|word| {
        word.words.as_ref() == refusal.as_bytes()
            && matches!(word.kind, tasks::MessageKind::News { class: tasks::NewsClass::Kept, .. })
    }));
    let holdings = live_task(&world, chat).connector_holdings();
    assert!(holdings.iter().any(|holding| holding.line.as_ref() == line.as_bytes()));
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
fn a_contained_offer_wakes_with_nothing_to_land() {
    let (mut world, chat, change, head) = opened(world(), wire::FinishHook::Same);
    let old = world.fake.branch(REPO_PATH, b"main").expect("main's old head");
    assert_eq!(
        world.external(
            1,
            raw::Op::Git(raw::Git::Push { branch: b"main".as_slice().into(), commit: head, expected: Some(old) })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    wait_end(&mut world, change);
    let full = forge_top::commit_text(&translate::commit(head));
    let full = String::from_utf8_lossy(&full);
    let reason = format!("ended with nothing to land: The landing branch already contains its head {full}.");
    wake_run(&world, chat, &unlanded(change, &reason));
    world.close();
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

#[test]
fn a_closing_chat_does_not_hear_its_changes_end() {
    let (mut world, chat, change, _) = opened(world(), wire::FinishHook::Same);
    let _run = say(&mut world, chat, SAY);
    watch::start_close(&mut world, chat);
    cancel_task_with_key(&mut world, change, CANCEL);
    assert!(live_task(&world, chat).grace.is_some(), "the change ends in the chat's close grace");
    assert_eq!(copy(&world, chat).work_lines, 0);
    assert!(end_lines(&world, chat).is_empty());
    assert_eq!(runs(&world, chat), 2);
    world.close();
}

#[test]
fn red_ci_holds_the_change_without_an_end_line() {
    let (mut world, chat, change, head) = opened(world(), wire::FinishHook::Same);
    goal_landing::status(&mut world, head, raw::Check::Failed);
    wait_repair_hold(&mut world, chat, change, head);
    world.until(Until::Ready);
    let row = world.store.change(change).expect("the held change");
    let change::State::Held { hold, .. } = row.change.state else { panic!("red CI holds the change") };
    assert!(end_lines(&world, chat).is_empty());
    let prefix = format!("Change {change}: ");
    assert!(live_task(&world, chat).inbox.iter().any(|word| {
        word.words.strip_prefix(prefix.as_bytes()) == Some(hold.words.as_ref())
            && matches!(word.kind, tasks::MessageKind::News { class: tasks::NewsClass::Kept, .. })
    }));
    assert_eq!(row.ending, None);
    assert_eq!(runs(&world, chat), 1);
    world.close();
}
