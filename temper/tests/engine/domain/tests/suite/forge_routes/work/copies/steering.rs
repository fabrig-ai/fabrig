//! A chat steers only the goals of its accepted milestone (temper/docs/design/domain/milestones.md, 5 and 11).
use super::super::super::{goal_landing, landing::wakes, park_after_turn};
pub(crate) use super::milestone::push_goal_work;
use super::{
    delegate::next_chat,
    milestone::{Offered, accept_milestone, act, land_goal, offered_goals},
    *,
};
use temper_engine_domain_world::fixtures::task_amendment;

const GOALS: &[u8] =
    b"# Goals\n\n## a: Store layout\nBudget: 20\n\n## b: Store reader\nBudget: 20\n\n## c: Pages\nBudget: 20\n";
// All three independent goals and the chat can hold an assignment at once.
const SLOTS: u32 = 4;
// Main, the copy's three refs, two per live goal and room for a change.
const BRANCHES: u32 = 12;
// Three goal heads and room for the closer's checks on updated heads.
const STATUSES: u32 = 12;
const STEER: u8 = 188;
const RESUME: u8 = 189;
const ACT: u64 = 190;
const SECOND_ACT: u64 = 191;
const CANCEL: u64 = 192;
const CLEANUP: u8 = 193;
const PERSON: u64 = 1;
const WORDS: &[u8] = b"Keep the old layout readable";
const DEPENDENCY_REASON: &[u8] = b"Follow the agreed order";
const GATHERING: &str = "a gathering: you steer its delegates below as your own, one level down, by message (words, or a deferral until one ends), introduce, amend, release, measure and cancel";

pub(crate) struct Story {
    pub(crate) world: World,
    chat: u64,
    pub(crate) milestone: u64,
    pub(crate) goals: [u64; 3],
}

impl Story {
    pub(crate) fn new() -> Self {
        let timing =
            StoryLimits { forge_branches: Some(BRANCHES), forge_statuses: Some(STATUSES), ..StoryLimits::default() };
        let Offered { mut world, call, .. } = offered_goals(GOALS, SLOTS, timing);
        let chat = call.task;
        let (milestone, goals) = accept_milestone(&mut world, call);
        let goals = goals.as_ref().try_into().expect("three goals started");
        Self { world, chat, milestone, goals }
    }

    pub(crate) fn steer(&mut self) -> engine::Assignment {
        let first = first_turn(&mut self.world, self.chat);
        wake_chat(&mut self.world, &first, STEER)
    }
}

fn wake_chat(world: &mut World, previous: &engine::Assignment, key: u8) -> engine::Assignment {
    let task = previous.task;
    act(world, key, Op::Message { task, words: b"Go on".as_slice().into(), kind: MessageKind::Words });
    next_chat(world, task, previous.attempt)
}

fn plan(chat: &engine::Assignment) -> String {
    let section = chat
        .sections
        .iter()
        .map(temper_engine_smith::section)
        .find(|section| section.title.as_ref() == b"Plan")
        .expect("Plan section");
    String::from_utf8(section.text.into_vec()).expect("Plan is text")
}

fn goal_line(goal: u64, milestone: u64) -> String {
    format!("delegate {goal} of {milestone}: ")
}

#[test]
fn a_chats_plan_lists_its_milestone_and_live_goals() {
    let mut story = Story::new();
    let [a, b, c] = story.goals;
    for goal in [a, b, c] {
        first_turn(&mut story.world, goal);
    }
    let brief = plan(&story.steer());
    let milestone = story.milestone;
    let delegation: Vec<_> = brief.lines().filter(|line| line.starts_with("delegate ")).collect();
    assert_eq!(
        delegation,
        [
            format!("delegate {milestone}: due, spec revision 0, {GATHERING}"),
            format!("{}running, spec revision 0", goal_line(a, milestone)),
            format!("{}running, spec revision 0", goal_line(b, milestone)),
            format!("{}running, spec revision 0", goal_line(c, milestone)),
        ]
    );
    assert!(story.goals.iter().all(|goal| live_task(&story.world, *goal).dependencies.is_empty()));
    story.world.close();
}

#[test]
fn a_chat_sends_words_as_itself_to_a_milestone_goal() {
    let mut story = Story::new();
    let chat = story.steer();
    let [a, _, _] = story.goals;
    let world = &mut story.world;
    let sent = world.scripted_call(
        &chat,
        ACT,
        engine::Tool::Message { target: a, form: engine::MessageForm::Words, words: WORDS.into() },
    );
    let engine::CallAnswer::Sent { message, deferred: false, passed: None, subject: None } = sent else {
        panic!("the goal took the words: {sent:?}");
    };
    assert!(live_task(world, a).inbox.iter().any(|word| word.number == message && word.words.as_ref() == WORDS));
    assert!(world.store.rows.values().any(|row| matches!(row,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(line)))
            if line.task == a && matches!(&line.line, tasks::Line::Words { message: number, by: tasks::Party::Task(by), kind: tasks::MessageKind::Words, words }
                if *number == message && *by == chat.task && words.as_ref() == WORDS)
    )), "the goal's activity names the sending chat");
    story.world.close();
}

#[test]
fn a_chat_defers_a_goals_question_until_another_goal_lands() {
    let Story { mut world, chat, milestone, goals: [a, b, _] } = Story::new();
    let first = first_turn(&mut world, chat);
    let asker = first_turn(&mut world, b);
    let sent = world.scripted_call(
        &asker,
        ACT,
        engine::Tool::Message {
            target: milestone,
            form: engine::MessageForm::Question,
            words: b"Can I read the new layout?".as_slice().into(),
        },
    );
    let engine::CallAnswer::Sent { message: question, deferred: false, passed: Some(passed), subject: None } = sent
    else {
        panic!("the question passes the milestone: {sent:?}");
    };
    assert_eq!(
        passed,
        jig_domain_core::MessagePass { addressed: milestone, reader: tasks::Party::Task(chat), question: true }
    );
    let turn = next_chat(&mut world, chat, first.attempt);
    assert!(turn.messages.iter().any(|word| word.number == question
        && word.kind == tasks::MessageKind::Question
        && word.from == tasks::Party::Task(b)));
    let answer = world.scripted_call(
        &turn,
        SECOND_ACT,
        engine::Tool::Message {
            target: b,
            form: engine::MessageForm::Defer { question, until: tasks::DeferUntil::Task { task: a } },
            words: b"Wait until the layout lands".as_slice().into(),
        },
    );
    let rendered = temper_engine_smith::answer(&answer);
    assert!(!rendered.error(), "{answer:?}");
    assert_eq!(rendered.text(), format!("Question {question} deferred").as_bytes());
    let turns = live_task(&world, turn.task).turn();
    park_after_turn(&mut world, &turn, None, turns);
    world.drain_cut();
    assert_parked(&world, &turn);

    land_goal(&mut world, a);
    let next = next_chat(&mut world, chat, turn.attempt);
    assert!(
        next.messages.iter().any(|word| word.kind == tasks::MessageKind::DeferralMet { question }),
        "the first wake after deferring carries the met deferral"
    );
    world.close();
}

fn assert_parked(world: &World, chat: &engine::Assignment) {
    assert_eq!(live_task(world, chat.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(!world.assigned.iter().any(|run| run.task == chat.task && run.attempt > chat.attempt));
}

pub(crate) fn add_after(
    world: &mut World,
    chat: &engine::Assignment,
    milestone: u64,
    target: u64,
    after: u64,
    call: u64,
) {
    let brief = plan(chat);
    let prefix = goal_line(target, milestone);
    let revision: u64 = brief
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|line| line.split_once(", spec revision "))
        .and_then(|(_, revision)| revision.split(',').next())
        .unwrap_or_else(|| panic!("expected goal {target}'s specification revision in Plan: {brief:?}"))
        .parse()
        .expect("numbered revision");
    let mut amendment = task_amendment(None, None, DEPENDENCY_REASON);
    amendment.dependencies = Some(Box::new([after]));
    let answer =
        world.scripted_call(chat, call, engine::Tool::Amend { keep_parameters: true, target, revision, amendment });
    assert!(
        matches!(answer, engine::CallAnswer::Amended { task, revision: next, .. } if task == target && next == revision + 1),
        "{answer:?}"
    );
}

#[test]
fn a_chat_amends_one_goal_to_wait_on_another() {
    let mut story = Story::new();
    let chat = story.steer();
    let [_, b, c] = story.goals;
    let world = &mut story.world;
    add_after(world, &chat, story.milestone, c, b, ACT);
    assert_eq!(live_task(world, c).waiting_on.as_ref(), [b]);
    assert!(
        world.store.rows.values().any(|row| matches!(row,
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::History(line)))
                if line.task == c && line.by == tasks::Party::Task(chat.task) && line.change == tasks::Change::Amended
                    && line.reason.as_ref() == DEPENDENCY_REASON
        )),
        "the goal's activity names the amending chat"
    );
    story.world.close();
}

#[test]
fn a_chat_cannot_message_or_cancel_its_goals_change() {
    let mut story = Story::new();
    let [a, b, _] = story.goals;
    let chat = story.steer();
    let goal = first_turn(&mut story.world, a);
    let world = &mut story.world;
    // The change stays live without starting a producer before its prerequisite.
    let change = engine::ChangeCall {
        after: Box::new([engine::ChangeAfter::Task(b)]),
        ..engine::ChangeCall::words(b"Adapt the old layout".as_slice().into(), None)
    };
    let made = world.scripted_call(&goal, ACT, engine::Tool::Change { changes: Box::new([change]) });
    let engine::CallAnswer::Delegated(made) = made else { panic!("A made its change: {made:?}") };
    let target = made[0].task;
    let words = world.scripted_call(
        &chat,
        SECOND_ACT,
        engine::Tool::Message { target, form: engine::MessageForm::Words, words: WORDS.into() },
    );
    let rendered = temper_engine_smith::answer(&words);
    assert!(rendered.error() && rendered.text().starts_with(b"Authority refused: task reference"), "{words:?}");
    let cancel = world.scripted_call(&chat, CANCEL, engine::Tool::Cancel { target, reason: WORDS.into() });
    let rendered = temper_engine_smith::answer(&cancel);
    assert!(rendered.error(), "{cancel:?}");
    assert_eq!(rendered.text(), format!("Refused: task {target} no reference").as_bytes());
    assert!(!live_task(world, target).inbox.iter().any(|word| word.from == tasks::Party::Task(chat.task)));
    assert!(!matches!(live_task(world, target).phase, tasks::Phase::Closing(_)));

    // Drain the fixture's unfinished change before the world's cold readback.
    wakes::cancel(world, CLEANUP, target);
    for _ in 0..BOUND {
        if goal_landing::ended(world, target).is_some() {
            break;
        }
        world.tick();
    }
    assert!(goal_landing::ended(world, target).is_some(), "person's cancellation drained");
    story.world.close();
}

#[test]
fn a_goals_landing_is_kept_news_not_a_chat_wake() {
    let mut story = Story::new();
    let chat = story.steer();
    let [a, _, _] = story.goals;
    let world = &mut story.world;
    reply(world, &chat, engine::Parts::none());
    let (change, merge) = land_goal(world, a);
    world.drain_cut();
    assert_parked(world, &chat);
    let row = world.store.change(change).expect("goal's landing");
    let title = str::from_utf8(&row.title).expect("landing title");
    let line = format!("Your work landed: task {change}, `{title}`, into main at {merge} (offer 1).");
    let next = wake_chat(world, &chat, RESUME);
    assert!(
        next.messages
            .iter()
            .any(|word| matches!(word.kind, tasks::MessageKind::News { class: tasks::NewsClass::Kept, .. })
                && word.words.as_ref() == line.as_bytes()),
        "the next turn hears the kept landing"
    );
    story.world.close();
}

#[test]
fn a_goals_exhausted_run_reaches_the_person_past_the_chat() {
    let mut story = Story::new();
    let chat = story.steer();
    let [a, _, _] = story.goals;
    let world = &mut story.world;
    reply(world, &chat, engine::Parts::none());
    let mut run = first_turn(world, a);
    let class = tasks::Class::Run;
    loop {
        let event = world.protocol.answer(CHANNEL, a, run.attempt, 0, tasks::End::Failed(class), engine::Parts::none());
        world.send(event);
        world.drain_cut();
        if !matches!(live_task(world, a).phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })) {
            break;
        }
        run = (0..BOUND)
            .find_map(|_| {
                world.tick();
                world.assigned.iter().find(|next| next.task == a && next.attempt > run.attempt).cloned()
            })
            .expect("another try is assigned after backoff");
    }
    world.drain_cut();
    let row = live_task(world, a);
    assert!(
        matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Failures(failed), .. } if failed == class),
        "{:?}",
        row.phase
    );
    assert!(
        matches!(row.escalation, tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Person(PERSON), revision, .. } if revision == row.revisions.hold),
        "{:?}",
        row.escalation
    );
    let needs = test_access::core(world.root.test_engine()).people.inbox_needs(PERSON).expect("person's inbox");
    assert!(
        needs.iter().any(
            |entry| entry.task == a && entry.kind == people::EntryKind::Escalation { revision: row.revisions.hold }
        )
    );
    assert!(
        !live_task(world, chat.task)
            .inbox
            .iter()
            .any(|word| matches!(word.kind, tasks::MessageKind::Escalation { task, .. } if task == a))
    );
    assert_parked(world, &chat);
    story.world.close();
}
