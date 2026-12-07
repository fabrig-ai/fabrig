//! A question's offer clock follows the holder's escalation link.
use super::*;

const MINUTE: u64 = 60;
const PAST_HORIZON: u64 = 7 * HOUR;
const ANSWERED_AFTER: u64 = 8 * HOUR;
const RELAY_WORDS: &[u8] = b"A delegate asks: which result should I use?";

fn procedure_tree(seed: u64) -> QuestionTree {
    use crate::passed_messages::{configured, decide, party_make};
    const CONNECTOR: u16 = jig_core_world::fixtures::CONNECTOR;
    const AGENT: tasks::Executor = tasks::Executor::Agent { charter: 1 };
    let takes = tasks::ProcedureTakes { connector: CONNECTOR, code: 1, words: false, questions: true };
    let (config, mut limits) = configured(seed, &[takes], 8, None);
    limits.engine.fleet.slots = 3;
    let mut world = crate::passed_messages::world(seed, config, &limits);
    let covering = world.assignments[0];
    let procedure = tasks::Executor::Procedure { connector: CONNECTOR, code: 1 };
    let holder = party_make(&mut world, Some(covering.0), procedure, 1, 90);
    let asker = party_make(&mut world, Some(holder), AGENT, 0, 91);
    decide(&mut world, holder, Box::new([]));
    let run = run_for(&world, asker);
    let (now, at) = clocks(&world, T);
    world.set_clock(now, at);
    question_call(&mut world, run, holder, tasks::MessageKind::Question, QUESTION_TEXT, 2);
    let Some((_, _, core::CallPart::Sent { message, deferred: false, .. })) = world.answers.last() else {
        panic!("delegate's question refused: {:?}", world.answers.last());
    };
    let question = *message;
    QuestionTree { world, covering, first: (holder, 0), asker, question }
}

fn procedure_asks_above(tree: &mut QuestionTree) -> u64 {
    crate::passed_messages::decide(
        &mut tree.world,
        tree.first.0,
        Box::new([ops::Op::AskAbove {
            task: tree.covering.0,
            words: RELAY_WORDS.into(),
            asker: tree.asker,
            question: tree.question,
        }]),
    );
    let word = live_row(&tree.world, tree.covering.0)
        .inbox
        .iter()
        .find(|word| word.from == tasks::Party::Task(tree.first.0) && word.kind == tasks::MessageKind::Question)
        .expect("the procedure sent its question without refusal");
    assert_eq!(word.words.as_ref(), RELAY_WORDS);
    word.number
}

fn committed_task(snapshot: &jig_core_world::store_peer::DurableSnapshot, task: u64) -> &tasks::TaskRecord {
    let key = root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)));
    let Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) = snapshot.rows.get(&key) else {
        panic!("live task in applied transaction")
    };
    row
}

#[test]
fn a_procedure_ask_above_links_in_its_send_commit_and_holds_the_bound() {
    let mut tree = procedure_tree(17261);
    fire_at(&mut tree.world, plus(T, MINUTE));
    tree.world.store_peer = Some(jig_core_world::store_peer::StorePeer::after(tree.world.store.applied));
    let above = procedure_asks_above(&mut tree);
    let snapshots = tree.world.store_peer.take().expect("observed store").take();
    let commit = snapshots
        .iter()
        .find(|snapshot| committed_task(snapshot, tree.covering.0).inbox.iter().any(|word| word.number == above))
        .expect("transaction that delivered the question");
    let holding = committed_task(commit, tree.first.0)
        .question_lines
        .iter()
        .find(|line| line.message == tree.question)
        .and_then(|line| line.holding.as_ref());
    assert_eq!(holding.and_then(|hold| hold.escalated), Some(tasks::AskedAbove::Question(above)));

    fire_at(&mut tree.world, plus(T, QUESTION_SPAN));
    at_task(&tree, tree.first.0, T);
    assert_eq!(question_wait(&tree).bound, core::Bound::None(core::Unbounded::Behind(tree.first.0)));
    let answered = plus(T, QUESTION_SPAN + 1);
    fire_at(&mut tree.world, answered);
    answer_above(&mut tree, above);
    offers_after_recount(&mut tree, answered);
}

#[test]
fn a_procedure_ask_above_sends_without_linking_a_question_held_elsewhere() {
    let mut tree = procedure_tree(17262);
    fire_at(&mut tree.world, plus(T, QUESTION_SPAN));
    at_task(&tree, tree.covering.0, plus(T, QUESTION_SPAN));
    let before = live_row(&tree.world, tree.asker).questions.clone();
    procedure_asks_above(&mut tree);
    assert_eq!(live_row(&tree.world, tree.asker).questions, before, "another task's holding did not change");
}

fn ask_above(tree: &mut QuestionTree) -> u64 {
    question_call(&mut tree.world, tree.first, tree.covering.0, tasks::MessageKind::Question, QUESTION_TEXT, 2);
    let Some((_, _, core::CallPart::Sent { message, deferred: false, .. })) = tree.world.answers.last() else {
        panic!("the holder's question was refused: {:?}", tree.world.answers.last());
    };
    *message
}

fn defer_until(tree: &mut QuestionTree, until: tasks::DeferUntil) {
    let first = tree.first;
    assert_eq!(
        defer_call(tree, first, until, 3),
        core::CallPart::Sent { message: tree.question, deferred: true, passed: None, subject: None }
    );
}

fn linked_question(seed: u64, cap: Option<Wall>) -> (QuestionTree, u64) {
    let mut tree = question_tree(seed, cap);
    fire_at(&mut tree.world, plus(T, MINUTE));
    let above = ask_above(&mut tree);
    defer_until(&mut tree, tasks::DeferUntil::Answer { question: above });
    (tree, above)
}

fn answer_above(tree: &mut QuestionTree, question: u64) {
    question_call(
        &mut tree.world,
        tree.covering,
        tree.first.0,
        tasks::MessageKind::Answer { question },
        ANSWER_TEXT,
        2,
    );
}

fn outlasts_deferral(tree: &mut QuestionTree, behind: u64) {
    for seconds in [QUESTION_SPAN, PAST_HORIZON] {
        fire_at(&mut tree.world, plus(T, seconds));
        at_task(tree, tree.first.0, T);
        assert_eq!(question_wait(tree).bound, core::Bound::None(core::Unbounded::Behind(behind)));
    }
    assert!(at_first_holder(tree).deferral.is_none(), "the deferral itself expired");
}

fn offers_after_recount(tree: &mut QuestionTree, recounted: Wall) {
    assert_eq!(at_first_holder(tree).escalated, None);
    assert_eq!(at_first_holder(tree).recount, Some(recounted));
    let bound = plus(recounted, QUESTION_SPAN);
    fire_at(&mut tree.world, before(bound));
    at_task(tree, tree.first.0, T);
    assert_eq!(question_wait(tree).bound, core::Bound::At { at: bound, then: core::AtBound::PassUp });
    fire_at(&mut tree.world, bound);
    at_task(tree, tree.covering.0, bound);
    let offer = live_row(&tree.world, tree.asker).questions[0].offer.as_ref().expect("fresh offer");
    assert!(offer.holding.is_none());
}

#[test]
fn a_link_to_a_question_outlasts_its_deferral_until_answered() {
    let (mut tree, above) = linked_question(17256, None);
    let holder = tree.first.0;
    outlasts_deferral(&mut tree, holder);
    let answered = plus(T, ANSWERED_AFTER);
    fire_at(&mut tree.world, answered);
    answer_above(&mut tree, above);
    offers_after_recount(&mut tree, answered);
}

fn sign_in(world: &mut World) -> u64 {
    world.send(jig_core_world::fixtures::sign_in(
        Token::new(19_901),
        0,
        &OWNER_SUBJECT.to_be_bytes(),
        b"person",
        b"Person",
    ));
    world.sign_in.expect("requester signed in")
}

#[test]
fn a_link_to_a_person_task_outlasts_its_deferral_until_end() {
    let seed = 17257;
    let (config, mut limits) = jig_core_world::test_support::person::person_world_fixture(seed);
    limits.engine.tasks.person_stall = Duration::from_secs(12 * HOUR);
    // The holder keeps room for two delegate results, the question and its watch.
    limits.engine.tasks.inbox_messages = 10;
    limits.engine.tasks.inbox_bytes = 2048;
    let delegation = tasks::Delegation {
        kinds: Box::new([tasks::AuthorityExecutor::Charter(1), tasks::AuthorityExecutor::Role(LAST_ROLE)]),
        tasks: 2,
        depth: 1,
    };
    let mut tree = question_tree_configured(seed, None, (config, limits), Some(delegation));
    let first = tree.first;
    let executor = tasks::Executor::Person(tasks::PersonAddress::Person(QUESTION_PERSON));
    let mut task = member(&tree.world, executor, b"Decide which result to use");
    task.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    task.authority.budget.spend = 0;
    let above = delegate(&mut tree.world, first, 2, task);
    fire_at(&mut tree.world, plus(T, MINUTE));
    defer_until(&mut tree, tasks::DeferUntil::Task { task: above });
    outlasts_deferral(&mut tree, above);
    let answered = plus(T, ANSWERED_AFTER);
    fire_at(&mut tree.world, answered);
    sign_in(&mut tree.world);
    let revision = live_row(&tree.world, above).revisions.person;
    let intent = people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(QUESTION_PROJECT),
        ops::Op::AnswerPerson {
            task: above,
            revision,
            result: people::PersonResult::Report { words: ANSWER_TEXT.into() },
        },
    );
    ask(&mut tree.world, 95, intent);
    assert_eq!(
        tree.world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::PersonAnswered { task: above }))
    );
    offers_after_recount(&mut tree, answered);
}

#[test]
fn a_stale_link_recounts_at_restart_instead_of_its_old_bound() {
    let (mut tree, above) = linked_question(17258, None);
    let mut stale = at_first_holder(&tree).clone();
    fire_at(&mut tree.world, plus(T, ANSWERED_AFTER));
    answer_above(&mut tree, above);

    // Seed a kept link whose target is already gone, independently of its deferral or watch.
    stale.deferral = None;
    let mut row = live_row(&tree.world, tree.first.0).clone();
    let line = row.question_lines.iter_mut().find(|line| line.message == tree.question).expect("first position");
    line.holding = Some(stale);
    crate::passed_messages::seed_row(&mut tree.world, row);
    let restarted = plus(T, ANSWERED_AFTER + HOUR);
    let (now, wall) = clocks(&tree.world, restarted);
    tree.world.set_clock(now, wall);
    tree.world.restart_current();
    offers_after_recount(&mut tree, restarted);
}

fn restore_timed_redeferral(tree: &mut QuestionTree, at: Wall) {
    // Reuse a numbered condition to model a stored `at` from a build that
    // admitted it (jig/docs/design/domain/tasks/deferrals.md, 3).
    defer_in_reading_turn(tree, tasks::DeferUntil::Task { task: tree.first.0 }, (4, 0));
    let mut row = live_row(&tree.world, tree.first.0).clone();
    let line = row.question_lines.iter_mut().find(|line| line.message == tree.question).expect("first position");
    let deferral = line.holding.as_mut().and_then(|holding| holding.deferral.as_mut()).expect("re-deferral");
    let [condition] = row.subscriptions.as_mut() else { panic!("one deferral condition") };
    assert_eq!(deferral.condition, Some(condition.number));
    deferral.until = tasks::DeferUntil::At { at };
    condition.kind = tasks::SubscriptionKind::Timer { at, period: None };
    crate::passed_messages::seed_row(&mut tree.world, row);
    tree.world.restart_current();
}

#[test]
fn a_timed_redeferral_meets_at_the_suppressed_offer_bound() {
    let (mut tree, above) = linked_question(17261, None);
    let holder = tree.first.0;
    let bound = plus(T, QUESTION_SPAN);
    let timer = before(bound);
    restore_timed_redeferral(&mut tree, timer);
    fire_at(&mut tree.world, before(timer));
    let deferred = at_first_holder(&tree).deferral.as_ref().expect("restored deferral");
    assert_eq!(deferred.until, tasks::DeferUntil::At { at: timer });
    assert_eq!(deferred.met, None);

    // At the suppressed offer bound, deliver the timer restored from the stored condition, before WaitBounds.
    let (now, wall) = clocks(&tree.world, bound);
    tree.world.set_clock(now, wall);
    tree.world.send(root::Event::Timer(core::Timer::Tasks));
    at_task(&tree, holder, T);
    assert_eq!(question_wait(&tree).bound, core::Bound::None(core::Unbounded::Behind(holder)));
    let holding = at_first_holder(&tree);
    assert_eq!(holding.escalated, Some(tasks::AskedAbove::Question(above)));
    assert!(holding.deferral.as_ref().and_then(|deferral| deferral.met).is_some());
    assert!(live_row(&tree.world, holder).subscriptions.is_empty(), "the one-shot condition fired");
}

#[test]
fn a_linked_question_passes_at_the_askers_deadline() {
    let cap = plus(T, QUESTION_SPAN + HOUR);
    let (mut tree, _) = linked_question(17259, Some(cap));
    fire_at(&mut tree.world, before(cap));
    at_task(&tree, tree.first.0, T);
    assert_eq!(question_wait(&tree).bound, core::Bound::At { at: cap, then: core::AtBound::PassUp });
    fire_at(&mut tree.world, cap);
    let wait = question_wait(&tree);
    assert_eq!(
        wait.object,
        core::WaitObject::Entry { kind: people::EntryKind::Question { message: tree.question }, at: last_role() }
    );
    assert_eq!(wait.bound, core::Bound::At { at: cap, then: core::AtBound::Overdue });
}

#[test]
fn only_the_overdue_question_above_is_a_need() {
    let (mut tree, above) = linked_question(17260, None);
    let person_at = plus(T, MINUTE + QUESTION_SPAN);
    let role_at = plus(person_at, PERSON_SPAN);
    let overdue_at = plus(role_at, PERSON_SPAN);
    for at in [person_at, role_at, overdue_at] {
        fire_at(&mut tree.world, at);
    }
    let wait = tree.world.domain.core().waits(tree.first.0);
    assert!(wait.own.iter().any(|wait| {
        wait.object == core::WaitObject::Entry { kind: people::EntryKind::Question { message: above }, at: last_role() }
            && wait.bound == core::Bound::At { at: overdue_at, then: core::AtBound::Overdue }
    }));
    let viewer = sign_in(&mut tree.world);
    tree.world.reads = Some(jig_core_world::reads::Parties::new(tree.world.store.applied));
    assert_eq!(
        jig_core_world::fixtures::inbox_objects(&mut tree.world, viewer, core::reads::Group::Needs),
        [core::documents::InboxObject::Question { message: above }]
    );
    assert_eq!(at_first_holder(&tree).escalated, Some(tasks::AskedAbove::Question(above)));
}
