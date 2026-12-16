//! A run reads the instructions for why it runs (`jig/docs/design/domain/tasks/messages.md`, 6).
use jig_core_world::{fixtures, world::World};
use jig_core_world::{fixtures::live_row, stories::per_wake as story};
use jig_domain_contract::ops;
use jig_domain_people as people;
use jig_domain_tasks as tasks;

// The landing charter owns 1085 bytes with both models and both parts.
const LANDING_RUN_BYTES: u32 = 1104;
const LANDING_BASE: &[u8] = b"BASE: complete the goal.";
const LANDING_FIRST: &[u8] = b"FIRST: delegate the work and await its results.";
const LANDING_RESULT: &[u8] = b"RESULT: when landed, create producer-7 close-out; pass all landed reports and Left lists; retire the draft and its ten citation allowances through main CI; name the close-out and main-CI selection in the final report.";

fn landing_goal(seed: u64) -> (World, (u64, u64)) {
    let mut setup = story::setup(seed, true);
    setup.limits.engine.run_bytes = LANDING_RUN_BYTES;
    let charter = &mut setup.configuration.as_mut().expect("per-wake configuration").core.defaults.charters[1];
    charter.policy.instructions = LANDING_BASE.into();
    charter.parts = [(tasks::Reasons::FIRST, LANDING_FIRST), (tasks::Reasons::RESULT, LANDING_RESULT)]
        .into_iter()
        .map(|(on, instructions)| jig_domain_core::CharterPart { on, instructions: instructions.into() })
        .collect();
    let mut world = World::new(setup);
    let caller = fixtures::run(&world);
    let mut member = fixtures::member(&world, tasks::Executor::Agent { charter: 2 }, b"complete the goal");
    member.authority.budget.spend = 60;
    member.authority.delegation.tasks = 2;
    let task = fixtures::delegate(&mut world, caller, 1, member);
    let run = (task, live_row(&world, task).attempt);
    assert_assignment(&world, task, &landing_instructions(LANDING_FIRST), story::M1, &[]);
    assert!(live_row(&world, task).instructions().is_none(), "the charter supplies the instructions");
    assert_eq!(live_row(&world, task).run().expect("hosted fixture").reasons, tasks::Reasons::FIRST);
    assert_eq!(live_row(&world, task).offered(), tasks::Reasons::EMPTY);
    story::park(&mut world, caller, None);
    (world, run)
}

fn landing_instructions(part: &[u8]) -> Vec<u8> {
    [LANDING_BASE, b"\n\n", part].concat()
}

fn landing_delegates(world: &mut World, goal: (u64, u64)) -> [(u64, u64); 2] {
    let mut member = fixtures::member(world, tasks::Executor::Agent { charter: 1 }, b"complete the landing");
    member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    [1, 2].map(|completion| {
        let task = fixtures::delegate(world, goal, completion, member.clone());
        (task, live_row(world, task).attempt)
    })
}

fn landed(world: &mut World, run: (u64, u64), report: &[u8]) {
    world.send(jig_test_domain::Event::Answer {
        channel: skein_lib::Token::new(7),
        task: run.0,
        attempt: run.1,
        cumulative: 0,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: report.into() },
            cancel_delegates: false,
        },
        read: None,
        refused: Box::new([]),
    });
}

fn assert_landing_result(world: &World, goal: u64, reports: &[tasks::Word]) {
    assert_assignment(world, goal, &landing_instructions(LANDING_RESULT), story::M1, reports);
    let row = live_row(world, goal);
    assert_eq!(row.run().expect("hosted fixture").reasons, tasks::Reasons::RESULT);
    assert_eq!(row.offered(), tasks::Reasons::RESULT);
    assert_eq!(row.inbox.as_ref(), reports);
    assert!(row.delegates.is_empty());
}

#[test]
fn a_final_landing_result_supplies_the_result_part() {
    let (mut world, goal) = landing_goal(868);
    let delegates = landing_delegates(&mut world, goal);
    story::turn(&mut world, goal, None);
    story::park(&mut world, goal, None);
    let assignments = world.assignments.len();
    landed(&mut world, delegates[0], b"landed 75; Left: retire the draft");
    assert_eq!(world.assignments.len(), assignments, "a non-last success does not wake the goal");
    assert_eq!(live_row(&world, goal.0).phase, tasks::Phase::Active(tasks::Active::Idle));
    landed(&mut world, delegates[1], b"landed 77; Left: remove ten citation allowances");
    assert_eq!(world.assignments.len(), assignments + 1);
    let reports = live_row(&world, goal.0).inbox.clone();
    assert_eq!(reports.len(), 2);
    for (word, (delegate, report)) in reports.iter().zip(delegates.iter().zip([
        b"landed 75; Left: retire the draft".as_slice(),
        b"landed 77; Left: remove ten citation allowances".as_slice(),
    ])) {
        assert_eq!(word.from, tasks::Party::Task(delegate.0));
        assert_eq!(word.kind, tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) }));
        assert_eq!(word.words.as_ref(), report);
    }
    assert!(reports[0].number < reports[1].number);
    assert_landing_result(&world, goal.0, &reports);
    let final_run = fixtures::run(&world);
    assert!(final_run.1 > goal.1);
    story::turn(&mut world, final_run, Some(reports[1].number));
    landed(&mut world, final_run, b"close-out and main CI selected");
    world.close();
}

#[test]
fn a_landing_result_is_relayed_and_taken_without_selecting_its_part() {
    let (mut world, goal) = landing_goal(869);
    let child = story::child(&mut world, goal);
    story::turn(&mut world, goal, None);
    story::park(&mut world, goal, None);
    fixtures::ask(
        &mut world,
        85,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: goal.0,
                words: b"review progress".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let words = live_row(&world, goal.0).inbox[0].clone();
    let review = fixtures::run(&world);
    assert_assignment(&world, goal.0, LANDING_BASE, story::M1, std::slice::from_ref(&words));
    assert_eq!(live_row(&world, goal.0).run().expect("hosted fixture").reasons, tasks::Reasons::WORDS);
    assert_eq!(live_row(&world, goal.0).offered(), tasks::Reasons::EMPTY);
    let assignments = world.assignments.len();
    let mut relayed = world.inbound.clone();
    landed(&mut world, child, b"landed; Left: retire the draft");
    let report = live_row(&world, goal.0).inbox[1].clone();
    assert_eq!(report.kind, tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) }));
    assert_eq!(report.from, tasks::Party::Task(child.0));
    assert!(report.number > words.number);
    relayed.push(report.clone());
    assert_eq!(world.inbound, relayed, "the live run hears its wake-worthy result without a result part");
    assert_eq!(world.assignments.len(), assignments);
    fixtures::ask(
        &mut world,
        86,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: goal.0,
                words: b"finish reviewing".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let fence = live_row(&world, goal.0).inbox[2].number;
    assert!(fence > report.number);
    story::turn(&mut world, review, Some(fence));
    assert!(live_row(&world, goal.0).inbox.is_empty(), "the reading turn takes the relayed result");
    assert_eq!(live_row(&world, goal.0).run().expect("hosted fixture").reasons, tasks::Reasons::WORDS);
    assert_eq!(live_row(&world, goal.0).offered(), tasks::Reasons::EMPTY);
    assert_eq!(world.assignments.len(), assignments, "no result part is selected during the run");
    world.close();
}

fn assert_assignment(
    world: &World,
    task: u64,
    instructions: &[u8],
    model: tasks::ModelEffort,
    messages: &[tasks::Word],
) {
    let assignment = world.assigned.as_ref().expect("delegate assigned");
    assert_eq!(assignment.task, task);
    assert_eq!(assignment.run.policy.instructions.as_ref(), instructions);
    let (name, effort, account) = if model == story::M1 {
        (b"scripted".as_slice(), b"low".as_slice(), 1)
    } else {
        assert_eq!(model, story::M2);
        (b"research".as_slice(), b"high".as_slice(), 2)
    };
    assert_eq!(assignment.run.policy.model.name.as_ref(), name);
    assert_eq!(assignment.run.policy.model.effort.as_deref(), Some(effort));
    assert_eq!(assignment.grants[0].account, account);
    assert_eq!(assignment.messages.as_ref(), messages);
    assert!(!assignment.run.policy.resume);
}

fn first(seed: u64, parts: bool, later: bool) -> (World, (u64, u64)) {
    let mut world = story::world(seed, parts);
    world.grant_account(2);
    let task = story::delegate(&mut world, later);
    assert_assignment(&world, task, if parts { b"S\n\nF" } else { b"S" }, story::M1, &[]);
    assert_eq!(world.inbound.len(), 0);
    let row = live_row(&world, task);
    assert_eq!(row.run().expect("hosted fixture").reasons, tasks::Reasons::FIRST);
    assert_eq!(row.offered(), if parts { tasks::Reasons::EMPTY } else { tasks::Reasons::ALL });
    let choice = row.llm().expect("stored choice");
    assert_eq!(choice.main, Some(story::M1));
    assert_eq!(choice.later.as_ref().and_then(|later| later.main), later.then_some(story::M2));
    let attempt = row.attempt;
    (world, (task, attempt))
}

fn words_and_an_amendment_are_always_relayed() {
    let (mut world, run) = first(864, true, true);
    fixtures::ask(
        &mut world,
        81,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: run.0,
                words: b"person's words".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let mut amendment = jig_test_profile::fixtures::person_unchanged(b"new goal");
    let mut spec = live_row(&world, run.0).spec.clone();
    spec.words = b"amended goal".as_slice().into();
    amendment.spec =
        Some(people::Spec { asks: false, words: spec.words.clone(), parameters: Box::new([]), inputs: Box::new([]) });
    fixtures::ask(
        &mut world,
        82,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task: run.0,
                revision: 0,
                change: jig_domain_contract::ops::Amending::People { amendment: Box::new(amendment), release: None },
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Amended { task: run.0, released: false }))
    );
    let row = live_row(&world, run.0);
    assert_eq!(row.spec.words, spec.words);
    assert_eq!(row.revisions.spec, 1);
    assert_eq!(row.run().expect("hosted fixture").reasons, tasks::Reasons::FIRST);
    assert_eq!(row.offered(), tasks::Reasons::EMPTY);
    assert_eq!(row.inbox.len(), 2);
    assert_eq!(world.inbound, row.inbox.as_ref());
    let [words, amendment] = world.inbound.as_slice() else { panic!("both messages relayed") };
    assert!(matches!(words.from, tasks::Party::Person(_)));
    assert_eq!(words.kind, tasks::MessageKind::Words);
    assert_eq!(words.words.as_ref(), b"person's words");
    assert!(matches!(amendment.kind, tasks::MessageKind::Amendment { .. }));
    assert!(words.number < amendment.number);
    assert_assignment(&world, run.0, b"S\n\nF", story::M1, &[]);
    let read = amendment.number;
    story::turn(&mut world, run, Some(read));
    assert!(live_row(&world, run.0).inbox.is_empty());
    world.close();
}

fn an_undecided_escalation_wakes_its_part() {
    let (mut world, first) = first(863, true, true);
    let task = first.0;
    let child = story::escalation(&mut world, first);
    let entry = world.inbound.last().expect("escalation relayed despite first part").clone();
    assert_eq!(
        entry.kind,
        tasks::MessageKind::Escalation { task: child, revision: live_row(&world, child).revisions.hold }
    );
    assert!(matches!(live_row(&world, child).escalation,
        tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(holder), .. } if holder == task));
    assert!(live_row(&world, task).inbox.is_empty(), "entries take no inbox room");
    story::park(&mut world, first, None);
    let next = world.assigned.as_ref().expect("undecided escalation wakes next run");
    assert_eq!(next.task, task);
    assert!(next.attempt > first.1);
    assert_eq!(next.run.policy.instructions.as_ref(), b"S\n\nH");
    assert_eq!(next.run.policy.model.name.as_ref(), b"research");
    assert_eq!(next.run.policy.model.effort.as_deref(), Some(b"high".as_slice()));
    assert_eq!(next.messages.as_ref(), std::slice::from_ref(&entry));
    assert_eq!(world.inbound, [entry]);
    let row = live_row(&world, task);
    assert_eq!(row.run().expect("hosted fixture").reasons, tasks::Reasons::ESCALATION);
    assert_eq!(row.offered(), tasks::Reasons::ESCALATION);
    assert!(row.inbox.is_empty());
    assert!(matches!(live_row(&world, child).escalation,
        tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(holder), .. } if holder == task));
    world.close();
}

fn a_question_waits_for_its_part() {
    question_row(862, true);
}

fn a_charter_without_parts_relays_the_question_and_keeps_its_model() {
    question_row(865, false);
}

fn question_row(seed: u64, parts: bool) {
    let (mut world, first) = first(seed, parts, parts);
    let task = first.0;
    let question = story::question(&mut world, first);
    assert_eq!(question.from, tasks::Party::Task(world.assigned.as_ref().expect("asking delegate").task));
    assert_eq!(
        world.inbound.as_slice(),
        if parts { &[] } else { std::slice::from_ref(&question) },
        "only an offered question is relayed"
    );
    assert_eq!(live_row(&world, task).inbox.as_ref(), std::slice::from_ref(&question));
    // A later offered fence passes the question without taking it when its kind is withheld.
    let read = if parts {
        fixtures::ask(
            &mut world,
            83,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task,
                    words: b"carry on".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            ),
        );
        let words = world.inbound.last().expect("person's words are always offered");
        assert_eq!(words.kind, tasks::MessageKind::Words);
        assert!(words.number > question.number);
        Some(words.number)
    } else {
        None
    };
    story::turn(&mut world, first, read);
    assert_eq!(live_row(&world, task).inbox.as_ref(), std::slice::from_ref(&question));
    let relayed = world.inbound.clone();
    story::park(&mut world, first, read);
    let next = world.assigned.as_ref().expect("question wakes next run");
    assert!(next.attempt > first.1);
    assert_assignment(
        &world,
        task,
        if parts { b"S\n\nQ" } else { b"S" },
        if parts { story::M2 } else { story::M1 },
        std::slice::from_ref(&question),
    );
    assert_eq!(world.inbound, relayed, "the next start carries the question without a duplicate relay");
    let row = live_row(&world, task);
    assert_eq!(
        row.run().expect("hosted fixture").reasons,
        if parts { tasks::Reasons::QUESTION.union(tasks::Reasons::WORDS) } else { tasks::Reasons::QUESTION }
    );
    assert_eq!(row.offered(), if parts { tasks::Reasons::QUESTION } else { tasks::Reasons::ALL });
    assert_eq!(row.inbox.as_ref(), [question]);
    assert_eq!(row.llm().expect("original choice retained").main, Some(story::M1));
    world.close();
}

fn waiting(world: &World) -> Option<&[u8]> {
    world.assigned.as_ref().expect("assignment").brief.iter().find_map(|section| match section {
        jig_domain_brief::GatherPlaced::Core { kind: jig_domain_brief::Core::Waiting, text } => Some(text.as_ref()),
        _ => None,
    })
}

fn start_question_holder(setup: jig_core_world::world::Setup, wake: tasks::WakePolicy) -> (World, (u64, u64)) {
    let mut world = World::new(setup);
    world.grant_account(2);
    let caller = fixtures::run(&world);
    let mut member = fixtures::member(&world, tasks::Executor::Agent { charter: 2 }, b"answer questions");
    member.authority.budget.spend = 60;
    member.wake = Some(wake);
    let task = fixtures::delegate(&mut world, caller, 1, member);
    let first = (task, live_row(&world, task).attempt);
    assert_eq!(waiting(&world), None);
    (world, first)
}

fn read_question_in_run(seed: u64, wakes: bool, asker_parks: bool) -> (World, (u64, u64), tasks::Word, u64) {
    let mut setup = story::setup(seed, true);
    setup.limits.engine.tasks.retries.run.retries = 2;
    let wake = tasks::WakePolicy { questions: wakes, ..tasks::WakePolicy::DEFAULT };
    let (mut world, first) = start_question_holder(setup, wake);
    let task = first.0;
    let child = story::child(&mut world, first);
    let question = story::question_from(&mut world, child, first.0);
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::task_input(
        tasks::Event::Subscribe {
            reads_project: false,
            reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(9481)),
            task: first.0,
            subscription: tasks::Subscription {
                number: 9481,
                kind: tasks::SubscriptionKind::Task { target: child.0, held: false, result: true },
            },
        },
    )));
    assert!(live_row(&world, first.0).subscriptions.iter().any(|watch| watch.number == 9481));
    if asker_parks {
        story::park_on_wakes(&mut world, child, None);
        assert_eq!(live_row(&world, child.0).phase, tasks::Phase::Active(tasks::Active::Idle));
    }
    story::turn(&mut world, first, None);
    story::park_on_wakes(&mut world, first, None);
    if !wakes {
        fixtures::ask(
            &mut world,
            84,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task,
                    words: b"read the question".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            ),
        );
    }
    let next = world.assigned.as_ref().expect("question run");
    let run = (next.task, next.attempt);
    assert!(next.messages.contains(&question));
    let read = next.messages.last().expect("question or words").number;
    assert_eq!(waiting(&world), None, "a start message is not repeated");
    story::turn(&mut world, run, Some(read));
    (world, run, question, read)
}

fn read_question(seed: u64, wakes: bool) -> (World, (u64, u64), tasks::Word) {
    let (mut world, run, question, read) = read_question_in_run(seed, wakes, false);
    story::park_on_wakes(&mut world, run, Some(read));
    assert!(live_row(&world, run.0).inbox.is_empty());
    if wakes {
        assert_eq!(live_row(&world, run.0).phase, tasks::Phase::Active(tasks::Active::Idle));
        assert_eq!(live_row(&world, run.0).tries(), tasks::Tries::NONE);
    }
    fixtures::ask(
        &mut world,
        85,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: run.0,
                words: b"person's words".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    (world, run, question)
}

#[test]
fn a_dead_watch_reminds_once_with_the_question_part_and_spends_no_tries() {
    let (mut world, run, question, read) = read_question_in_run(866, true, true);
    story::park_on_wakes(&mut world, run, Some(read));
    let next = world.assigned.as_ref().expect("one reminder run");
    assert_eq!(next.task, run.0);
    assert!(next.attempt > run.1);
    assert_eq!(live_row(&world, run.0).tries(), tasks::Tries::NONE);
    assert_eq!(next.run.policy.instructions.as_ref(), b"S\n\nQ");
    let [reminder] = next.messages.as_ref() else { panic!("just the holding reminder") };
    assert_eq!(reminder.kind, tasks::MessageKind::QuestionReminder { question: question.number });
    assert!(reminder.number > question.number);
    assert!(
        waiting(&world).unwrap().ends_with(b"Which next?\n"),
        "the reminder does not take the question's place in the brief"
    );
    let next_run = (next.task, next.attempt);
    let number = reminder.number;
    story::turn(&mut world, next_run, Some(number));
    story::park_on_wakes(&mut world, next_run, Some(number));
    assert_eq!(live_row(&world, next_run.0).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(live_row(&world, next_run.0).tries(), tasks::Tries::NONE);
    world.close();
}

fn person_words(world: &mut World, task: u64, call: u8) -> u64 {
    fixtures::ask(
        world,
        call,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::Message { task, words: b"other words".as_slice().into(), kind: tasks::MessageKind::Words },
        ),
    );
    live_row(world, task).inbox.last().expect("person's word").number
}

fn holder_has_seen(world: &World, holder: u64, question: u64) -> bool {
    live_row(world, holder)
        .question_lines
        .iter()
        .find(|line| line.message == question)
        .expect("question position")
        .holding
        .as_ref()
        .is_some_and(|holding| holding.heard.is_some())
}

fn next_attempt(world: &World, prior: (u64, u64)) -> (u64, u64) {
    let next = world.assigned.as_ref().expect("unread word wakes the holder again");
    assert_eq!(next.task, prior.0);
    assert!(next.attempt > prior.1);
    (next.task, next.attempt)
}

#[test]
fn a_start_cut_and_a_committed_relay_leave_the_question_unseen_until_its_fence() {
    let mut setup = story::setup(871, true);
    setup.limits.engine.tasks.run_inbox = 1;
    let (mut world, first) = start_question_holder(setup, tasks::WakePolicy::DEFAULT);
    let older = person_words(&mut world, first.0, 84);
    let question = story::question(&mut world, first);
    story::turn(&mut world, first, None);
    story::park_on_wakes(&mut world, first, None);
    let second = next_attempt(&world, first);
    assert_eq!(world.assigned.as_ref().unwrap().messages.iter().map(|word| word.number).collect::<Vec<_>>(), [older]);
    assert!(!holder_has_seen(&world, first.0, question.number), "the question was cut from the start");
    story::turn(&mut world, second, Some(older));
    assert!(world.inbound.contains(&question), "reading the older word frees room for the committed relay");
    assert!(!holder_has_seen(&world, first.0, question.number), "a committed relay is not a read");
    story::park_on_wakes(&mut world, second, Some(older));
    let third = next_attempt(&world, second);
    assert_eq!(live_row(&world, third.0).due_reason, tasks::Why::Message { message: question.number });
    assert_eq!(world.assigned.as_ref().unwrap().messages.as_ref(), std::slice::from_ref(&question));
    story::turn(&mut world, third, Some(question.number));
    assert!(holder_has_seen(&world, first.0, question.number));
    world.close();
}

#[test]
fn a_refused_question_stays_unseen_until_the_next_runs_fence_takes_it() {
    let setup = story::setup(872, true);
    let (mut world, first) = start_question_holder(setup, tasks::WakePolicy::DEFAULT);
    let question = story::question(&mut world, first);
    story::turn(&mut world, first, None);
    story::park_on_wakes(&mut world, first, None);
    let second = next_attempt(&world, first);
    assert_eq!(world.assigned.as_ref().unwrap().messages.as_ref(), std::slice::from_ref(&question));
    let later = person_words(&mut world, first.0, 85);
    world.turn_refusing(1, 0, Some(later), &[question.number], b"refuse the question, read the later word");
    assert!(!holder_has_seen(&world, first.0, question.number));
    story::park_on_wakes(&mut world, second, Some(later));
    let third = next_attempt(&world, second);
    assert_eq!(live_row(&world, third.0).due_reason, tasks::Why::Message { message: question.number });
    assert_eq!(world.assigned.as_ref().unwrap().messages.as_ref(), std::slice::from_ref(&question));
    story::turn(&mut world, third, Some(question.number));
    assert!(holder_has_seen(&world, first.0, question.number));
    world.close();
}

#[test]
fn a_reminder_reserves_start_room_before_older_words_but_keeps_number_order() {
    let mut setup = story::setup(873, false);
    setup.limits.engine.tasks.run_inbox = 2;
    let quiet = tasks::WakePolicy { words: tasks::WakeRule::Never, ..tasks::WakePolicy::DEFAULT };
    let (mut world, first) = start_question_holder(setup, quiet);
    let child = story::child(&mut world, first);
    let question = story::question_from(&mut world, child, first.0);
    question_action(&mut world, child, 2, first.0, tasks::MessageKind::Words, b"older quiet word");
    question_action(&mut world, child, 3, first.0, tasks::MessageKind::Words, b"newer quiet word");
    let older = live_row(&world, first.0).inbox[1].number;
    let newer = live_row(&world, first.0).inbox[2].number;
    story::park_on_wakes(&mut world, child, None);
    story::turn(&mut world, first, Some(question.number));
    story::park_on_wakes(&mut world, first, Some(question.number));
    let second = next_attempt(&world, first);
    let [oldest, reminder] = world.assigned.as_ref().unwrap().messages.as_ref() else { panic!("two slots") };
    assert_eq!(oldest.number, older);
    assert!(older < newer && newer < reminder.number);
    assert_eq!(reminder.kind, tasks::MessageKind::QuestionReminder { question: question.number });
    let number = reminder.number;
    story::turn(&mut world, second, Some(number));
    story::park_on_wakes(&mut world, second, Some(number));
    assert_eq!(live_row(&world, first.0).phase, tasks::Phase::Active(tasks::Active::Idle));
    // A fence may admit the next deferred offer afterward, but may not take it retroactively.
    assert_eq!(live_row(&world, first.0).inbox[0].number, newer);
    world.close();
}

fn assigned_message_reminder(world: &World) -> tasks::Word {
    let assigned = world.assigned.as_ref().expect("reminder run");
    assigned
        .messages
        .iter()
        .find(|word| word.kind == tasks::MessageKind::HoldingReminder)
        .expect("message reminder")
        .clone()
}

#[test]
fn an_unrecorded_answer_reminds_and_survives_in_the_brief_after_restart() {
    const SEED: u64 = 872;
    let (mut world, run) = first(SEED, true, false);
    let tasks::Party::Task(caller) = live_row(&world, run.0).requester else { panic!("delegate's requester") };
    let caller = (caller, live_row(&world, caller).attempt);
    let question = story::question_from(&mut world, run, caller.0);
    let text = b"The second form: 3.2's table is wrong.\nUse both lines.";
    question_action(&mut world, caller, 2, run.0, tasks::MessageKind::Answer { question: question.number }, text);
    let answer = live_row(&world, run.0).inbox[0].clone();
    assert_eq!(answer.kind, tasks::MessageKind::Answer { question: question.number });
    assert_eq!(world.inbound.last(), Some(&answer), "the live run hears the whole answer");
    story::turn(&mut world, run, Some(answer.number));
    assert!(live_row(&world, run.0).inbox.is_empty());
    story::park(&mut world, run, Some(answer.number));
    assert_eq!(world.assigned.as_ref().expect("answer wake").task, run.0, "answer wakes its asker");
    let second = next_attempt(&world, run);
    let reminder = assigned_message_reminder(&world);
    assert_assignment(&world, run.0, b"S", story::M1, std::slice::from_ref(&reminder));
    let row = live_row(&world, run.0);
    assert_eq!(row.last_message, answer.number, "the reminder is not an inbox message");
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert_eq!(row.run().expect("hosted fixture").reasons, tasks::Reasons::EMPTY);
    let expected = format!(
        "Answers to your questions, not yet recorded, oldest first:\nTask {1} answered your question {2} (message {0}); once it is in a spec or a note, mark_read messages=[{0}], or name {0} in that note's records:\n{3}\n",
        answer.number,
        caller.0,
        question.number,
        std::str::from_utf8(text).expect("answer's text")
    );
    assert_eq!(waiting(&world), Some(expected.as_bytes()));
    story::turn(&mut world, second, Some(reminder.number));
    story::park(&mut world, second, Some(reminder.number));
    assert_eq!(live_row(&world, run.0).phase, tasks::Phase::Active(tasks::Active::Idle));
    story::turn(&mut world, caller, Some(question.number));
    story::park(&mut world, caller, None);
    world.stop();
    let assignments = world.assignments.len();
    world.restart_with(story::setup(SEED, true).configuration.expect("same configuration"));
    reconnect_worker(&mut world);
    assert_eq!(world.assignments.len(), assignments, "a restart does not wake it again");
    let message = person_words(&mut world, run.0, 92);
    let row = live_row(&world, run.0);
    assert!(row.attempt > second.1, "words wake their recipient: {:?}", row.phase);
    assert_eq!(world.assigned.as_ref().expect("fresh run").messages[0].number, message);
    assert_eq!(waiting(&world), Some(expected.as_bytes()), "the unread starting word is not in Waiting");
    world.close();
}

#[test]
fn waiting_orders_open_questions_then_kept_answers_then_words() {
    use std::fmt::Write as _;

    let mut setup = story::setup(873, false);
    setup.limits.engine.brief.read_bytes = 768;
    setup.limits.engine.brief.brief_bytes = 1024;
    let (mut world, run) = start_question_holder(setup, tasks::WakePolicy::DEFAULT);
    let tasks::Party::Task(caller) = live_row(&world, run.0).requester else { panic!("delegate's requester") };
    let caller = (caller, live_row(&world, caller).attempt);
    let directions = person_words(&mut world, run.0, 94);
    question_action(&mut world, run, 2, caller.0, tasks::MessageKind::Question, b"Which first?");
    let question = live_row(&world, caller.0).inbox.last().expect("first question").number;
    question_action(&mut world, caller, 2, run.0, tasks::MessageKind::Answer { question }, b"first");
    question_action(&mut world, run, 3, caller.0, tasks::MessageKind::Question, b"And then?");
    let later = live_row(&world, caller.0).inbox.last().expect("second question").number;
    question_action(&mut world, caller, 3, run.0, tasks::MessageKind::Answer { question: later }, b"second\n");
    let answers = live_row(&world, run.0).inbox[1..].to_vec();
    assert_eq!(answers.len(), 2);
    story::turn(&mut world, caller, Some(later));
    story::park(&mut world, caller, None);
    let child = story::child(&mut world, run);
    let open = story::question_from(&mut world, child, run.0);
    story::turn(&mut world, run, Some(open.number));
    assert!(live_row(&world, run.0).inbox.is_empty());
    story::park(&mut world, run, Some(open.number));
    next_attempt(&world, run);
    let mut expected = format!(
        "Questions asked of you, still open, oldest first:\nTask {0} asks (question {1}); answer with message target={0}, form=answer, question={1}:\nWhich next?\n\nAnswers to your questions, not yet recorded, oldest first:\n",
        child.0, open.number
    );
    for (answer, (question, text)) in answers.iter().zip([(question, "first"), (later, "second")]) {
        assert_eq!(answer.kind, tasks::MessageKind::Answer { question });
        writeln!(
            expected,
            "Task {0} answered your question {question} (message {1}); once it is in a spec or a note, mark_read messages=[{1}], or name {1} in that note's records:\n{text}",
            caller.0, answer.number
        ).expect("write answer to expected text");
    }
    writeln!(
        expected,
        "\nWords sent to you, not yet recorded, oldest first:\nPerson 1 wrote (message {directions}); once it is in a spec or a note, mark_read messages=[{directions}], or name {directions} in that note's records:\nother words"
    ).expect("write words to expected text");
    assert_eq!(waiting(&world), Some(expected.as_bytes()));
    world.close();
}

#[test]
fn unrecorded_person_words_survive_a_park_in_the_next_brief() {
    let (mut world, run) = first(869, true, false);
    let words = b"Also add a /ready endpoint beside /health.";
    fixtures::ask(
        &mut world,
        88,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: run.0,
                words: words.as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let message = world.inbound.last().expect("person's words relayed").clone();
    let tasks::Party::Person(person) = message.from else { panic!("person's message") };
    story::turn(&mut world, run, Some(message.number));
    assert!(live_row(&world, run.0).inbox.is_empty(), "the committed turn took the words");
    assert_eq!(live_row(&world, run.0).unrecorded().iter().map(|kept| &kept.word).collect::<Vec<_>>(), [&message]);
    story::park(&mut world, run, Some(message.number));
    let next = world.assigned.as_ref().expect("unrecorded words wake a fresh run");
    assert_eq!(next.task, run.0);
    assert!(next.attempt > run.1);
    let reminder = assigned_message_reminder(&world);
    assert_eq!(next.messages.as_ref(), [reminder], "only the reminder, not the read words, is a start message");
    let expected = format!(
        "Words sent to you, not yet recorded, oldest first:\nPerson {person} wrote (message {0}); once it is in a spec or a note, mark_read messages=[{0}], or name {0} in that note's records:\nAlso add a /ready endpoint beside /health.\n",
        message.number
    );
    assert_eq!(waiting(&world), Some(expected.as_bytes()));
    world.close();
}

#[test]
fn unrecorded_person_words_survive_a_stopped_run_in_the_next_brief() {
    let (mut world, run) = first(870, true, false);
    fixtures::ask(
        &mut world,
        89,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: run.0,
                words: b"Also add a /ready endpoint beside /health.".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let message = world.inbound.last().expect("person's words relayed").clone();
    let tasks::Party::Person(person) = message.from else { panic!("person's message") };
    story::turn(&mut world, run, Some(message.number));
    assert!(live_row(&world, run.0).inbox.is_empty());
    fixtures::ask(
        &mut world,
        90,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task: run.0, reason: Box::from(b"Parking the task".as_slice()) },
        ),
    );
    assert!(world.cancellations.contains(&run), "the live attempt was stopped");
    world.send(jig_test_domain::Event::Answer {
        channel: skein_lib::Token::new(7),
        task: run.0,
        attempt: run.1,
        cumulative: 0,
        end: tasks::End::Recheck,
        read: Some(message.number),
        refused: Box::new([]),
    });
    let revision = live_row(&world, run.0).revisions.hold;
    fixtures::ask(
        &mut world,
        91,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task: run.0, revision, again: None },
        ),
    );
    let next = world.assigned.as_ref().expect("released task's fresh run");
    assert_eq!(next.task, run.0);
    assert!(next.attempt > run.1);
    assert!(next.messages.is_empty());
    let expected = format!(
        "Words sent to you, not yet recorded, oldest first:\nPerson {person} wrote (message {0}); once it is in a spec or a note, mark_read messages=[{0}], or name {0} in that note's records:\nAlso add a /ready endpoint beside /health.\n",
        message.number
    );
    assert_eq!(waiting(&world), Some(expected.as_bytes()));
    world.close();
}

#[test]
fn an_open_question_survives_its_read_in_the_next_brief() {
    let (mut world, run, question) = read_question(866, true);
    let tasks::Party::Task(asker) = question.from else { panic!("delegate asks") };
    let expected = format!(
        "Questions asked of you, still open, oldest first:\nTask {asker} asks (question {0}); answer with message target={asker}, form=answer, question={0}:\nWhich next?\n",
        question.number
    );
    assert_eq!(waiting(&world), Some(expected.as_bytes()));
    assert!(world.assigned.as_ref().expect("fresh run").attempt > run.1);
    world.close();
}

#[test]
fn an_open_question_selects_its_part_when_person_words_wake_the_run() {
    for wakes in [true, false] {
        let (mut world, run, _) = read_question(867, wakes);
        assert_eq!(
            live_row(&world, run.0).run().expect("hosted fixture").reasons,
            tasks::Reasons::WORDS.union(tasks::Reasons::QUESTION),
            "questions wake: {wakes}"
        );
        assert_eq!(world.assigned.as_ref().expect("words run").run.policy.instructions.as_ref(), b"S\n\nQ");
        assert!(live_row(&world, run.0).offered().contains(tasks::Reasons::QUESTION));
        world.close();
    }
}

fn question_action(
    world: &mut World,
    run: (u64, u64),
    completion: u32,
    target: u64,
    kind: tasks::MessageKind,
    words: &[u8],
) {
    world.send(world.run_act(
        jig_domain_core::CallKey { task: run.0, attempt: run.1, completion, position: 0 },
        skein_lib::ReplyTo::new(skein_lib::Token::new(9300 + u64::from(completion))),
        ops::Op::Message { task: target, kind, words: words.into() },
        None,
    ));
}

fn next_brief_after_read(world: &mut World, run: (u64, u64), key: u8) -> ((u64, u64), u64) {
    const WORDS: &[u8] = b"consider again";
    let read = live_row(world, run.0).inbox.last().map(|word| word.number);
    story::turn(world, run, read);
    story::park(world, run, read);
    fixtures::ask(
        world,
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: run.0,
                words: WORDS.into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let next = world.assigned.as_ref().expect("fresh brief");
    assert_eq!(next.task, run.0);
    assert!(next.attempt > run.1);
    let words = live_row(world, run.0)
        .inbox
        .iter()
        .rev()
        .find(|word| word.kind == tasks::MessageKind::Words && word.words.as_ref() == WORDS)
        .expect("the new directing words are delivered");
    ((next.task, next.attempt), words.number)
}

fn waiting_words(message: u64) -> String {
    format!(
        "Person 1 wrote (message {message}); once it is in a spec or a note, mark_read messages=[{message}], or name {message} in that note's records:\nconsider again\n"
    )
}

#[test]
fn waiting_keeps_whole_questions_oldest_first_and_drops_answers_and_ended_questions() {
    let mut setup = story::setup(868, false);
    // Two whole questions, their answer forms and the required task/tail fit together.
    setup.limits.engine.brief.read_bytes = 512;
    setup.limits.engine.brief.brief_bytes = 1024;
    let mut world = World::new(setup);
    world.grant_account(2);
    let task = story::delegate(&mut world, false);
    let run = (task, live_row(&world, task).attempt);
    let first = story::question(&mut world, run);
    let asker = world.assigned.as_ref().expect("asking child");
    let child = (asker.task, asker.attempt);
    let whole = b"Which form?\nTwo lines, kept whole.";
    question_action(&mut world, child, 2, run.0, tasks::MessageKind::Question, whole);
    let second = live_row(&world, run.0).inbox.last().expect("second question").number;
    let (run, first_words) = next_brief_after_read(&mut world, run, 87);
    let expected = format!(
        "Questions asked of you, still open, oldest first:\nTask {} asks (question {}); answer with message target={}, form=answer, question={}:\nWhich next?\nTask {} asks (question {second}); answer with message target={}, form=answer, question={second}:\n{}\n",
        child.0,
        first.number,
        child.0,
        first.number,
        child.0,
        child.0,
        core::str::from_utf8(whole).expect("question UTF-8")
    );
    assert_eq!(waiting(&world), Some(expected.as_bytes()));
    question_action(
        &mut world,
        run,
        1,
        child.0,
        tasks::MessageKind::Answer { question: first.number },
        b"the first form",
    );
    let (run, second_words) = next_brief_after_read(&mut world, run, 88);
    let expected = format!(
        "Questions asked of you, still open, oldest first:\nTask {} asks (question {second}); answer with message target={}, form=answer, question={second}:\n{}\n",
        child.0,
        child.0,
        core::str::from_utf8(whole).expect("question UTF-8")
    );
    let words = format!("Words sent to you, not yet recorded, oldest first:\n{}", waiting_words(first_words));
    let expected = format!("{expected}\n{words}");
    assert_eq!(waiting(&world), Some(expected.as_bytes()));
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::task_input(
        tasks::Event::CancelQuestion {
            reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(9400)),
            task: child.0,
            question: second,
        },
    )));
    next_brief_after_read(&mut world, run, 89);
    let expected = format!("{words}{}", waiting_words(second_words));
    assert_eq!(waiting(&world), Some(expected.as_bytes()));
    world.close();
}

fn first_run() {
    let (mut world, _) = first(861, true, true);
    world.close();
}

#[derive(Clone, Copy)]
enum Arriving {
    Question,
    Result,
}

fn arriving_after_preparation(seed: u64, kind: Arriving) {
    let (mut world, run) = first(seed, true, true);
    let child = story::child(&mut world, run);
    story::turn(&mut world, run, None);
    story::park(&mut world, run, None);
    assert_eq!(live_row(&world, run.0).phase, tasks::Phase::Active(tasks::Active::Idle));
    world.domain.script_workspaces();
    let assignments = world.assignments.len();
    fixtures::ask(
        &mut world,
        84,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: run.0,
                words: b"prepare another run".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let prepared = world.domain.take_workspace().expect("brief prepared, workspace completion held before claim");
    assert_eq!(world.assignments.len(), assignments);
    assert_eq!(live_row(&world, run.0).phase, tasks::Phase::Active(tasks::Active::Preparing));
    let words = live_row(&world, run.0).inbox[0].clone();
    let relayed = world.inbound.clone();
    let (arriving, instructions, reason) = match kind {
        Arriving::Question => (story::question_from(&mut world, child, run.0), b"S\n\nQ", tasks::Reasons::QUESTION),
        Arriving::Result => (story::result_from(&mut world, child), b"S\n\nR", tasks::Reasons::RESULT),
    };
    assert_eq!(world.inbound, relayed, "no run has claimed the arriving word");
    assert_eq!(live_row(&world, run.0).inbox.as_ref(), [words.clone(), arriving.clone()]);
    world.retry_due();
    let refreshed = world.domain.take_workspace();
    world.send(prepared);
    if let Some(refreshed) = refreshed {
        world.send(refreshed);
    }
    assert_eq!(
        world.assignments.len(),
        assignments + 1,
        "an arriving kind must join the claimed run; phase: {:?}, refusals: {}",
        live_row(&world, run.0).phase,
        live_row(&world, run.0).run().expect("hosted fixture").refusals
    );
    assert_assignment(&world, run.0, instructions, story::M2, &[words, arriving.clone()]);
    let second = world.assigned.as_ref().expect("prepared run claimed");
    let second = (second.task, second.attempt);
    let row = live_row(&world, run.0);
    assert_eq!(row.run().expect("hosted fixture").reasons, tasks::Reasons::WORDS.union(reason));
    assert_eq!(row.offered(), reason);
    assert_eq!(world.inbound, relayed);
    story::turn(&mut world, second, Some(arriving.number));
    assert!(live_row(&world, run.0).inbox.is_empty());
    let assignments = world.assignments.len();
    story::park(&mut world, second, Some(arriving.number));
    assert_eq!(world.assignments.len(), assignments, "the workspace completion still gates a later claim");
    // A live timer leaves the question idle; the directing words get their first reminder.
    assert_eq!(live_row(&world, run.0).phase, tasks::Phase::Active(tasks::Active::Preparing));
    let reminder = world.domain.take_workspace().expect("the first reminder for unrecorded words");
    world.send(reminder);
    let next = world.assigned.as_ref().expect("words reminder run");
    let next = (next.task, next.attempt);
    let reminder = assigned_message_reminder(&world);
    story::turn(&mut world, next, Some(reminder.number));
    story::park(&mut world, next, Some(reminder.number));
    assert_eq!(live_row(&world, run.0).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(world.domain.take_workspace().is_none());
    assert_eq!(live_row(&world, run.0).tries(), tasks::Tries::NONE);
    if matches!(kind, Arriving::Question) {
        assert!(
            live_row(&world, run.0)
                .question_lines
                .iter()
                .any(|line| line.message == arriving.number && line.answer.is_none())
        );
    }
    world.close();
}

fn a_goal_interrupted_in_its_first_cut_keeps_its_parts_and_choice() {
    const SEED: u64 = 867;
    let setup = || {
        let mut setup = story::setup(SEED, true);
        setup.configuration.as_mut().expect("per-wake configuration").core.workers_in_process = true;
        setup
    };
    let mut world = World::new(setup());
    world.grant_account(2);
    let caller = fixtures::run(&world);
    let mut goal = fixtures::member(&world, tasks::Executor::Agent { charter: 2 }, b"Cut the goal into work");
    goal.label = 2;
    goal.tracked = Some(1);
    goal.authority.budget.spend = 60;
    goal.llm = Some(tasks::LlmChoice {
        account: None,
        main: Some(story::M1),
        subagents: Some(Box::new([])),
        later: Some(tasks::LlmLater { main: Some(story::M2), subagents: Some(Box::new([])) }),
    });
    let task = fixtures::delegate(&mut world, caller, 1, goal);
    assert_assignment(&world, task, b"S\n\nF", story::M1, &[]);
    let attempt = live_row(&world, task).attempt;
    story::park(&mut world, caller, None);
    story::turn(&mut world, (task, attempt), None);
    world.stop();
    assert_eq!(
        live_row(&world, task).run().expect("hosted fixture").reasons,
        tasks::Reasons::FIRST,
        "Recheck retains the first cut's reasons"
    );
    assert_eq!(live_row(&world, task).tries(), tasks::Tries::NONE);
    assert!(world.store.rows.values().any(|row| matches!(row,
        jig_test_domain::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Terminal(end)))
            if end.task == task && end.attempt == attempt && end.end == tasks::End::Recheck
    )));
    world.restart_with(setup().configuration.expect("same configuration"));
    reconnect_worker(&mut world);
    assert!(live_row(&world, task).attempt > attempt);
    assert_assignment(&world, task, b"S\n\nF", story::M1, &[]);
    assert_eq!(live_row(&world, task).run().expect("hosted fixture").reasons, tasks::Reasons::FIRST);
    let next = live_row(&world, task).attempt;
    story::park(&mut world, (task, next), None);
    world.close();
}

fn reconnect_worker(world: &mut World) {
    world.send(jig_test_domain::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(skein_lib::Token::new(7)),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: jig_domain_link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: skein_lib::Duration::from_millis(100),
                slots: 2,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    )));
    world.grant_account(1);
    world.grant_account(2);
}

fn covered_escalation(seed: u64) -> (World, (u64, u64), u64, tasks::Word) {
    let (mut world, first) = first(seed, true, true);
    let child = story::escalation(&mut world, first);
    let entry = world.inbound.last().expect("escalation relayed").clone();
    story::park(&mut world, first, None);
    assert_assignment(&world, first.0, b"S\n\nH", story::M2, std::slice::from_ref(&entry));
    assert_eq!(live_row(&world, first.0).offered(), tasks::Reasons::ESCALATION);
    let second = (first.0, live_row(&world, first.0).attempt);
    story::turn(&mut world, second, Some(entry.number));
    let assignments = world.assignments.len();
    story::park(&mut world, second, Some(entry.number));
    assert_eq!(world.assignments.len(), assignments + 1, "a heard escalation is reminded at park");
    let offer = world.assigned.as_ref().expect("reminder run");
    let reminder = offer
        .messages
        .iter()
        .find(|word| word.kind == tasks::MessageKind::HoldingReminder)
        .expect("a reminder for the heard escalation");
    assert_eq!(reminder.from, tasks::Party::Task(child));
    let read = reminder.number;
    let next_run = (offer.task, offer.attempt);
    story::turn(&mut world, next_run, Some(read));
    story::park(&mut world, next_run, Some(read));
    assert_waiting_entry(&world, second.0, child, &entry);
    (world, next_run, child, entry)
}

fn assert_waiting_entry(world: &World, holder: u64, child: u64, entry: &tasks::Word) {
    assert_eq!(live_row(world, holder).phase, tasks::Phase::Active(tasks::Active::Idle));
    let row = live_row(world, child);
    assert!(matches!(row.phase, tasks::Phase::Held { .. }));
    assert!(matches!(row.escalation,
        tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(task), entry: number, .. }
            if task == holder && number == entry.number));
}

fn a_reminded_escalation_still_wakes_on_a_change() {
    let (mut world, run, child, entry) = covered_escalation(868);
    fixtures::ask(
        &mut world,
        85,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: run.0,
                words: b"Please check".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let words = live_row(&world, run.0).inbox[0].clone();
    assert_eq!(words.kind, tasks::MessageKind::Words);
    assert_assignment(&world, run.0, b"S\n\nH", story::M2, &[entry.clone(), words.clone()]);
    assert_eq!(
        live_row(&world, run.0).run().expect("hosted fixture").reasons,
        tasks::Reasons::WORDS.union(tasks::Reasons::ESCALATION)
    );
    let next = (run.0, live_row(&world, run.0).attempt);
    story::turn(&mut world, next, Some(words.number));
    story::park(&mut world, next, Some(words.number));
    let reminder_run = (run.0, live_row(&world, run.0).attempt);
    assert!(reminder_run.1 > next.1, "unrecorded directing words wake their holder");
    let reminder = assigned_message_reminder(&world);
    story::turn(&mut world, reminder_run, Some(reminder.number));
    story::park(&mut world, reminder_run, Some(reminder.number));
    assert_waiting_entry(&world, run.0, child, &entry);
    let revision = live_row(&world, child).revisions.hold;
    story::rehold(&mut world, child);
    let new_revision = live_row(&world, child).revisions.hold;
    assert!(new_revision > revision);
    let changed = world.assigned.as_ref().expect("changed entry wakes holder");
    assert_eq!(changed.task, run.0);
    assert!(changed.attempt > next.1);
    let [new_entry] = changed.messages.as_ref() else { panic!("new entry at start") };
    assert!(new_entry.number > entry.number);
    assert_eq!(new_entry.kind, tasks::MessageKind::Escalation { task: child, revision: new_revision });
    assert_eq!(
        live_row(&world, run.0).run().expect("hosted fixture").reasons,
        tasks::Reasons::ESCALATION.union(tasks::Reasons::WORDS)
    );
    world.close();
}

fn a_reminded_escalation_stays_parked_across_a_restart() {
    const SEED: u64 = 869;
    let (mut world, run, child, entry) = covered_escalation(SEED);
    let caller = fixtures::run(&world);
    story::park(&mut world, caller, None);
    world.stop();
    let assignments = world.assignments.len();
    world.restart_with(story::setup(SEED, true).configuration.expect("same configuration"));
    assert_eq!(world.assignments.len(), assignments, "restoring a hearing with a spent reminder must not assign a run");
    assert_waiting_entry(&world, run.0, child, &entry);
    world.close();
}

fn assert_charter_phase(world: &World, run: (u64, u64), model: &[u8], effort: &[u8], source: u32) {
    let assigned = world.assigned.as_ref().expect("assigned charter phase");
    assert_eq!((assigned.task, assigned.attempt), run);
    assert_eq!(assigned.run.policy.model.name.as_ref(), model);
    assert_eq!(assigned.run.policy.model.effort.as_deref(), Some(effort));
    assert_eq!(assigned.grants[0].account, source);
    let account = world.domain.core().accounts.source(source).expect("binding's source").account;
    let row = live_row(world, run.0);
    assert_eq!(row.kept_account(), Some(account));
    assert_eq!(row.llm(), None);
}

fn next_charter_activation(world: &mut World, run: (u64, u64), read: Option<u64>) -> (u64, u64) {
    story::turn(world, run, read);
    story::park(world, run, read);
    assert!(!live_row(world, run.0).run().expect("hosted fixture").activation_open);
    person_words(world, run.0, 94);
    next_attempt(world, run)
}

fn charter_phases_follow_accounts(seed: u64, claude: bool, switch: bool, next: &[u8], account: u32) {
    let (mut world, first) = story::phased_delegate(seed, claude, switch);
    let (model, first_account) = if claude { (b"opus".as_slice(), 2) } else { (b"astra".as_slice(), 1) };
    assert_charter_phase(&world, first, model, b"xhigh", first_account);
    let later = next_charter_activation(&mut world, first, None);
    assert_charter_phase(&world, later, next, b"high", account);
    world.close();
}

fn kept_park_and_retry_keep_the_charters_first_phase() {
    let (mut world, first) = story::phased_delegate(4613, true, false);
    assert_charter_phase(&world, first, b"opus", b"xhigh", 2);
    let tasks::Party::Task(caller) = live_row(&world, first.0).requester else { panic!("delegate's requester") };
    let caller = (caller, live_row(&world, caller).attempt);
    let question = story::question_from(&mut world, first, caller.0);
    story::turn(&mut world, first, None);
    story::park_on_wakes(&mut world, first, None);
    assert!(live_row(&world, first.0).run().expect("hosted fixture").activation_open);
    question_action(&mut world, caller, 2, first.0, tasks::MessageKind::Answer { question: question.number }, b"Go on");
    let continued = next_attempt(&world, first);
    assert_charter_phase(&world, continued, b"opus", b"xhigh", 2);
    world.end(tasks::End::Failed(tasks::Class::Transient), 0);
    world.retry_due();
    let retried = next_attempt(&world, continued);
    assert_charter_phase(&world, retried, b"opus", b"xhigh", 2);
    let answer = live_row(&world, retried.0).inbox.last().expect("answer to its question").number;
    story::turn(&mut world, retried, Some(answer));
    world.send(world.run_act(
        jig_domain_core::CallKey { task: retried.0, attempt: retried.1, completion: 2, position: 0 },
        skein_lib::ReplyTo::new(skein_lib::Token::new(9420)),
        ops::Op::MarkRead { messages: Box::new([answer]) },
        None,
    ));
    assert!(live_row(&world, retried.0).unrecorded().is_empty(), "the read answer won't wake the parked task");
    story::park(&mut world, retried, Some(answer));
    let row = live_row(&world, retried.0);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(!row.run().expect("hosted fixture").activation_open);
    person_words(&mut world, retried.0, 94);
    let later = next_attempt(&world, retried);
    assert_charter_phase(&world, later, b"opus", b"high", 2);
    world.close();
}

#[test]
fn per_wake_scenarios() {
    let mut bundle = super::bundle::Bundle::default();
    crate::bundle::case!(bundle, 861, first_run);
    crate::bundle::case!(bundle, 862, a_question_waits_for_its_part);
    crate::bundle::case!(bundle, 863, an_undecided_escalation_wakes_its_part);
    crate::bundle::case!(bundle, 864, words_and_an_amendment_are_always_relayed);
    crate::bundle::case!(bundle, 865, a_charter_without_parts_relays_the_question_and_keeps_its_model);
    bundle.case("arriving_after_preparation_question", 866, || arriving_after_preparation(866, Arriving::Question));
    bundle.case("arriving_after_preparation_result", 870, || arriving_after_preparation(870, Arriving::Result));
    crate::bundle::case!(bundle, 867, a_goal_interrupted_in_its_first_cut_keeps_its_parts_and_choice);
    crate::bundle::case!(bundle, 868, a_reminded_escalation_still_wakes_on_a_change);
    crate::bundle::case!(bundle, 869, a_reminded_escalation_stays_parked_across_a_restart);
    bundle.case("kept_claude_takes_later_opus", 4610, || charter_phases_follow_accounts(4610, true, false, b"opus", 2));
    bundle.case("openai_takes_later_astra", 4611, || charter_phases_follow_accounts(4611, false, false, b"astra", 1));
    bundle.case("later_sol_changes_provider", 4612, || charter_phases_follow_accounts(4612, true, true, b"sol", 1));
    crate::bundle::case!(bundle, 4613, kept_park_and_retry_keep_the_charters_first_phase);
}
