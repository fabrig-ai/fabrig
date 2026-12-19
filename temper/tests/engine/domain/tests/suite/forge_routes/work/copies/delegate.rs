//! A person's accept starts an independent work in the chat's tree.
use super::super::super::work_documents::{edit, save};
use super::{multiple::deliver_exit, *};
use forge_top::{CopyOfferState as State, LandRefusal};
use jig_client::contract as c;
use temper_engine_domain_world::tier_task_show;

#[path = "delegate/hearing.rs"]
pub(super) mod hearing;

#[path = "delegate/decision_brief.rs"]
mod decision_brief;

#[path = "delegate/judgement.rs"]
pub(super) mod judgement;

const HAND: &[u8] = b"change";
const LAND: &[u8] = b"land";
const BUDGET: u64 = 3_000;
const WORDS: &[u8] = b"The chat's edit\n\nChecked changes";
const GOAL_WAY: &[u8] = b"deliver";
const GOAL_PATH: &[u8] = b".temper/ways/deliver.toml";
const CHANGE_PATH: &[u8] = b".temper/ways/change.toml";

pub(super) fn chat(world: &mut World) -> (u64, engine::Assignment) {
    host_stock(world);
    let (chat, _, _) = started(begin_chat(world, 180, chat_request()), b"chat");
    (chat, first_turn(world, chat))
}

fn call_for(chat: u64, offer: u32) -> forge_top::AcceptOffer {
    forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(BUDGET), ..accept_request(chat, offer) }
}

fn accept(world: &mut World, key: u8, chat: u64, offer: u32) -> ApplicationAnswer {
    application(world, key, u64::from(key), Application::AcceptOffer(call_for(chat, offer)))
}

fn work_task(answer: &ApplicationAnswer, after: Option<u64>) -> u64 {
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, after: waits, goals }) = answer else {
        panic!("delegate offer did not start: {answer:?}");
    };
    assert_eq!(*waits, after);
    assert!(goals.is_empty());
    *task
}

#[test]
fn stock_handover_keeps_the_party_funded_work_and_answer_across_restart() {
    let mut world = adopted(unadopted().with_budgets_on());
    let (chat, first) = chat(&mut world);
    deliver_exit(&mut world, &first, LAND, b"Standalone patch");
    let second = say(&mut world, chat, 181);
    let docs =
        save(&mut world, &second, None, b"draft.md", b"Offered draft\n", edit(b"draft.md", wire::DocumentEdit::Added));
    deliver_exit(&mut world, &second, HAND, b"Change");
    let third = say(&mut world, chat, 182);
    save(&mut world, &third, Some(docs), b"draft.md", b"Later draft\n", edit(b"draft.md", wire::DocumentEdit::Changed));
    reply(&mut world, &third, engine::Parts::none());
    let chat_before = live_task(&world, chat).numbers;
    assert_eq!(live_task(&world, chat).authority.delegation.depth, 0);
    let (pool, before) = jig_domain_core::test_access::core(world.root.test_engine()).person_pool(PROJECT, 1);

    let answer = accept(&mut world, 183, chat, 2);
    let change = work_task(&answer, None);
    let row = live_task(&world, change);
    assert_eq!((row.root, row.work, row.requester, row.funder), (chat, change, tasks::Party::Task(chat), pool));
    assert_eq!(row.numbers.budget, BUDGET);
    assert_eq!(row.spec.words.as_ref(), WORDS);
    assert!(row.dependencies.is_empty());
    assert_eq!(live_task(&world, chat).numbers, chat_before);
    assert_eq!(
        jig_domain_core::test_access::core(world.root.test_engine()).person_pool(PROJECT, 1).1.reserved,
        before.reserved + BUDGET
    );
    assert!(
        row.spec.parameters.contains(&tasks::Parameter::Bytes {
            name: forge_top::routing::HANDED_DOCUMENTS,
            value: format!("{chat}:{}", String::from_utf8_lossy(&forge_top::commit_text(&translate::commit(docs))))
                .into_bytes()
                .into_boxed_slice(),
        })
    );
    assert_eq!(jig_domain_core::test_access::core(world.root.test_engine()).work(change).unwrap().name.as_ref(), HAND);
    let opened = world.store.change(change).expect("registered change");
    assert_eq!(forge_top::tag(opened.repository.forge, opened.repository.repository), copy(&world, chat).repository);
    assert_eq!(opened.base.as_ref(), b"main");
    let policy = opened.way_policy.as_ref().expect("Change's own rule");
    assert!(policy.landing.ci && policy.landing.up_to_date);
    let [gate] = policy.gates.as_ref() else { panic!("one review gate") };
    assert_eq!(gate.name.as_ref(), b"review");
    assert_eq!(copy(&world, chat).offer(2).unwrap().state, State::Started { task: change });
    assert_eq!(copy(&world, chat).offer(1).unwrap().state, State::Standing);

    watch_copy(&mut world, chat);
    let view = watched_copy(&mut world);
    let [work] = view.started.as_slice() else { panic!("one started work") };
    assert_eq!(
        (work.offer, work.way.as_ref(), work.task, work.state.as_ref()),
        (2, HAND, change, b"landing".as_slice())
    );
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: COPY_WATCH }));
    let allocated = world.root.deployment().tasks;
    world.drain_cut();
    world.crash_restart(change);
    world.sign_in();
    assert_eq!(application(&mut world, 183, 184, Application::AcceptOffer(call_for(chat, 2))), answer);
    assert_eq!(
        accept(&mut world, 185, chat, 2),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: chat,
            offer: 2,
            reason: LandRefusal::Started { task: change },
        })
    );
    assert_eq!(world.root.deployment().tasks, allocated);
    world.close();
}

fn goal_world(takes: &[u8]) -> World {
    let method = [takes, GOAL].concat();
    method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['deliver']"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (GOAL_PATH, &method),
        ],
    )
}

#[test]
fn agent_accept_reads_the_newest_recipes_and_starts_at_the_offered_documents() {
    for (takes, expected) in [
        (b"takes = ['words', 'documents']\n".as_slice(), WORDS),
        (b"takes = ['documents']\n".as_slice(), DELIVERY_TITLE),
    ] {
        let mut world = goal_world(takes);
        let (chat, run) = chat(&mut world);
        assert_work_shown(&mut world, chat, b"chat", b"");
        let docs = save(&mut world, &run, None, b"draft.md", b"Plan\n", edit(b"draft.md", wire::DocumentEdit::Added));
        deliver_exit(&mut world, &run, GOAL_WAY, b"Proposed goal");
        let offered = copy(&world, chat).offer(1).unwrap().clone();
        let renamed = GOAL_FILE.replace("Get it done", "Build it together");
        let method = [takes, renamed.as_bytes()].concat();
        let revision = observe_revision(&mut world, &[(GOAL_PATH, &method)]);
        assert!(revision > offered.revision);

        let start = Application::AcceptOffer(accept_request(chat, 1));
        let goal = work_task(&application(&mut world, 183, 183, start), None);
        assert_work_shown(&mut world, goal, GOAL_WAY, b"Build it together");
        let row = live_task(&world, goal);
        assert_eq!((row.root, row.work, row.requester), (chat, goal, tasks::Party::Task(chat)));
        assert_eq!(row.spec.words.as_ref(), expected);
        let work = jig_domain_core::test_access::core(world.root.test_engine()).work(goal).expect("goal's work");
        assert_eq!((work.name.as_ref(), work.revision), (GOAL_WAY, revision));
        let digest = skein_lib::state_digest(&(row.recipe.as_ref().unwrap(), &work.parameters, &work.recipes));
        assert_eq!(offered.recipe_digest, Some(digest));
        let assignment = first_turn(&mut world, goal);
        let item = assignment.workspace.documents.expect("documents on the first assignment");
        assert_eq!(item.start, Some(translate::commit(docs)));
        let home = run.workspace.documents.expect("chat documents ref");
        assert_eq!(item.reference, home.reference);
        assert!(item.destination.is_some());
        world.close();
    }
}

#[test]
fn handover_is_held_if_its_landing_fails() {
    let mut world = adopted(unadopted().with_finish_job());
    let (chat, first) = chat(&mut world);
    let branch = first.workspace.repositories[0].push.as_ref().unwrap();
    let head = world.run_push_edit(&first, branch, b"chat.txt", b"Draft in the repository", 1);
    deliver(&mut world, &first, head, wire::FinishHook::Other);
    let second = say(&mut world, chat, 181);
    deliver_exit(&mut world, &second, HAND, b"Further work");
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: landing }) =
        application(&mut world, 182, 182, Application::AcceptOffer(accept_request(chat, 1)))
    else {
        panic!("the chat's landing starts");
    };
    let work = work_task(&accept(&mut world, 183, chat, 2), Some(landing));
    assert_eq!(live_task(&world, work).waiting_on.as_ref(), &[landing]);
    refuse_finish(&mut world);
    for _ in 0..BOUND {
        if matches!(live_task(&world, work).phase, tasks::Phase::Held { .. }) {
            break;
        }
        world.tick();
    }
    assert!(
        matches!(live_task(&world, work).phase, tasks::Phase::Held { why: tasks::Hold::Dependency(task), .. } if task == landing)
    );
    assert!(world.store.change(work).is_none());
    world.close();
}

pub(super) fn refuse_finish(world: &mut World) {
    refuse_finish_with(world, b"hook refused");
}

pub(super) fn refuse_finish_with(world: &mut World, output: &[u8]) {
    let capable = Token::new(8);
    let mut hello = protocol::hello_with(capable, 0, 2, stock_bounds(), Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: declared, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello");
    };
    declared.jobs = Box::new([temper_engine_service_vocabulary::limits::finish_bound()]);
    world.send(protocol::lost(CHANNEL));
    world.send(hello);
    for _ in 0..BOUND {
        if !world.jobs.is_empty() {
            break;
        }
        world.tick();
    }
    let [job] = world.jobs.as_slice() else { panic!("one finish job") };
    let result = wire::FinishAnswer::Refused(wire::Diagnostic { output: output.into(), cut: 0 })
        .encode(&wire::CEILINGS)
        .expect("finish refusal fits the wire");
    let answer = world.protocol.answer_job(
        capable,
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } },
    );
    world.send(answer);
}

#[test]
fn a_pool_tightened_after_delivery_refuses_the_whole_handover() {
    let mut world = adopted(unadopted().with_budgets_on());
    let (chat, run) = chat(&mut world);
    deliver_exit(&mut world, &run, HAND, b"Proposed change");
    let (_, pool) = jig_domain_core::test_access::core(world.root.test_engine()).person_pool(PROJECT, 1);
    let allocated = world.root.deployment().tasks;
    let offer = copy(&world, chat).offer(1).unwrap().clone();
    let left = BUDGET - 1;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party { reply: ReplyTo::new(Token::new(181)), sign_in: world.signed_in.unwrap(), key: [181; 16] },
            ApplicationScope::Project(PROJECT),
            Op::SetPool { person: 1, budget: pool.reserved + pool.spent + pool.spent_below + left },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.drain_cut();
    assert_eq!(
        accept(&mut world, 182, chat, 1),
        ApplicationAnswer::Adopt(ApplicationOutcome::CoreRefused(people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: BUDGET, left },
            proposable: Some(people::Accepter::Role(0))
        },))
    );
    assert_eq!(copy(&world, chat).offer(1), Some(&offer));
    assert_eq!(world.root.deployment().tasks, allocated);
    world.close();
}

fn handover_with_questions_up() -> (World, u64, u64, engine::Assignment) {
    let method = [b"takes = ['words']\n".as_slice(), GIVE].concat();
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['change']\n[defaults]\nquestions = 'up'"),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (CHARTER, CHARTER_WORDS),
            (CHANGE_PATH, &method),
        ],
    );
    let (chat, run) = chat(&mut world);
    deliver_exit(&mut world, &run, HAND, b"Proposed change");
    let start = Application::AcceptOffer(accept_request(chat, 1));
    let change = work_task(&application(&mut world, 181, 181, start), None);
    let run = wait_producer(&mut world, change);
    (world, chat, change, run)
}

pub(crate) fn handover_with_question() -> (World, u64, u64, engine::Assignment, u64) {
    let (mut world, chat, change, run) = handover_with_questions_up();
    let question = IMPLEMENTATION_QUESTION;
    world.producer_question(&run, 1, question);
    for _ in 0..BOUND {
        if live_task(&world, chat).inbox.iter().any(|word| word.words.as_ref() == question) {
            break;
        }
        world.tick();
    }
    let words: Vec<_> = live_task(&world, chat).inbox.iter().filter(|word| word.words.as_ref() == question).collect();
    let [asked] = words.as_slice() else {
        panic!("one question with the chat: {words:?}");
    };
    assert_eq!((asked.from, &asked.kind), (tasks::Party::Task(change), &tasks::MessageKind::Question));
    let message = asked.number;
    world.drain_cut();
    (world, chat, change, run, message)
}

#[test]
fn an_unlisted_chat_still_lets_its_person_answer_the_producers_question() {
    let (mut world, chat, change, _, message) = handover_with_question();
    let needs =
        jig_domain_core::test_access::core(world.root.test_engine()).people.inbox_needs(1).expect("person's inbox");
    assert!(needs.iter().any(|entry| entry.task == chat && entry.kind == (people::EntryKind::Question { message })));
    let view = world.party_copy(PROJECT, chat).expect("chat copy");
    let [work] = view.started.as_ref() else { panic!("one handover") };
    assert_eq!(work.state.as_ref(), b"asks you");
    assert_eq!(work.title, task_header(&mut world, change).0);
    assert_eq!(work.questions.as_ref(), &[forge_top::CopyWorkQuestion { task: change, number: message, card: None }]);
    world.close();
}

fn party_act(world: &mut World, key: skein_lib::RequestKey, intent: people::PartyIntent) -> people::Outcome {
    let before = world.web_replies.len();
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act {
            by: Actor::Party {
                reply: ReplyTo::new(Token::new(0x4e34)),
                sign_in: world.signed_in.expect("owner session"),
                key,
            },
            scope: intent.scope,
            ops: intent.ops,
            compound: intent.compound,
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    for _ in 0..BOUND {
        match world.web_replies.get(before) {
            Some(people::Reply::Outcome(answer)) => return answer.clone(),
            Some(people::Reply::Refused(why)) => return people::Outcome::refused(why.clone()),
            Some(reply) => panic!("unexpected party reply: {reply:?}"),
            None => {}
        }
        world.tick();
    }
    panic!("no outcome for the party's act: {:?}", &world.web_replies[before..]);
}

pub(super) fn ctl_act(world: &mut World, ask: &c::Ask, key: skein_lib::RequestKey) -> c::Answer {
    let (intent, models) = crate::root_routes::open_chat::client_request_with_models(ask, Box::new([]));
    assert!(models.is_empty());
    match party_act(world, key, intent) {
        people::Outcome::Compound { project, operations, first_message } => {
            c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Compound { project, operations, first_message }))
        }
        people::Outcome::QuestionAnswered { task, question, message } => {
            c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::QuestionAnswered { task, question, message }))
        }
        people::Outcome::Refused(refused) => {
            let refusal = match refused.party() {
                Some(people::Refusal::KeyConflict) => c::Refusal::KeyConflict,
                Some(people::Refusal::NotOffered) => c::Refusal::NotOffered,
                why => panic!("unexpected refusal of {ask:?}: {why:?}"),
            };
            c::Answer::Refused { refusal, at: refused.at }
        }
        answer => panic!("unexpected outcome of {ask:?}: {answer:?}"),
    }
}

fn close_args(number: &[u8]) -> [&[u8]; 8] {
    [b"task", b"cancel", number, b"End the chat", b"--grace", b"0s", b"--key", b"close-copy-chat"]
}

pub(super) fn close_handover(world: &mut World, chat: u64) {
    let chat_number = chat.to_string();
    let printed = tier_task_show::call(world, &close_args(chat_number.as_bytes()), false, ctl_act);
    assert_eq!(printed.status, 0, "{printed:?}");
}

#[test]
fn a_refused_move_leaves_the_chat_and_its_work_open() {
    let (mut world, chat, change, _, _) = handover_with_question();
    let chat_number = chat.to_string();
    let printed = tier_task_show::call(&mut world, &close_args(chat_number.as_bytes()), false, |world, ask, key| {
        // Another session takes over after ctl reads the task. The submitted
        // move now fails, so the following cancel must not happen.
        assert_eq!(
            party_act(
                world,
                [185; 16],
                people::PartyIntent::one(
                    ApplicationScope::Project(PROJECT),
                    Op::Move { task: change, reason: b"Take over before close".as_slice().into() }
                )
            ),
            people::Outcome::Moved { task: change },
        );
        ctl_act(world, ask, key)
    });
    assert_eq!(printed.status, 2, "{printed:?}");
    assert!(
        String::from_utf8_lossy(&printed.stderr).contains(&format!("could not move task {change}; chat not closed"))
    );
    let (copy_ref, offer_ref) = (format!("temper/{chat}/p{chat}"), format!("temper/{chat}/o{chat}"));
    assert!(world.fake.branch(REPO_PATH, copy_ref.as_bytes()).is_some());
    assert!(world.fake.branch(REPO_PATH, offer_ref.as_bytes()).is_some());
    assert!(matches!(live_task(&world, chat).phase, tasks::Phase::Active(_) | tasks::Phase::Waiting));
    assert_eq!(live_task(&world, change).requester, tasks::Party::Person(1));
    world.close();
}

use super::super::super::decided;
use temper_protocol_reaches::{Class, Kind, Reason};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Always {
    Neither,
    Chat,
    Asker,
}

pub(super) const CHAT_CHARTER_WORDS: &[u8] = b"+++\nsettings = 'chat'\n+++\nRead the brief, then name the risk.\n";

const IMPLEMENTATION_QUESTION: &[u8] = b"Which behaviour should we keep?";

pub(crate) struct AskingHandover {
    pub(crate) world: World,
    pub(crate) chat: engine::Assignment,
    pub(crate) producer: engine::Assignment,
    pub(crate) change: u64,
    pub(crate) question: u64,
    head: Option<Box<[u8]>>,
}

pub(crate) fn asking_handover(
    way_class: &str,
    project_class: Class,
    always: Always,
    push: bool,
    rows: u32,
) -> AskingHandover {
    let method =
        [b"takes = ['words']\n".as_slice(), GIVE, format!("\n[reaches]\nimplementation = '{way_class}'\n").as_bytes()]
            .concat();
    let project_class = match project_class {
        Class::Decide => "decide",
        Class::Ask => "ask",
        Class::MustAsk => "must-ask",
        Class::Wait => unreachable!("no wait in a written table"),
    };
    let defaults = format!(
        "offer = ['change']\n[defaults]\nquestions = 'up'\n[defaults.reaches]\nimplementation = '{project_class}'\n"
    );
    let (mut world, first, change, producer) = start_handover(defaults.as_bytes(), &method, always, rows);
    let chat = first.task;
    let head = if push { Some(push_handover(&mut world, &producer)) } else { None };
    world.producer_question(&producer, 1, IMPLEMENTATION_QUESTION);
    let run = next_chat(&mut world, chat, first.attempt);
    let question = open_question(&mut world, chat, change);
    if let Some(commit) = head {
        park_pushed(&mut world, &producer, commit);
    }
    AskingHandover {
        world,
        chat: run,
        producer,
        change,
        question,
        head: head.map(|commit| forge_top::commit_text(&commit)),
    }
}

fn start_handover(
    project: &[u8],
    method: &[u8],
    always: Always,
    rows: u32,
) -> (World, engine::Assignment, u64, engine::Assignment) {
    let mut world = handover_world(project, method, rows, &[]);
    host_stock(&mut world);
    let mut request = chat_request();
    if always == Always::Chat {
        request.words = b"Make the change\nAsks: always".as_slice().into();
    }
    let (chat, _, _) = started(begin_chat(&mut world, 180, request), b"chat");
    let first = first_turn(&mut world, chat);
    let why = if always == Always::Asker { b"Checked changes\nAsks: always".as_slice() } else { b"Checked changes" };
    super::multiple::deliver_exit_with_body(&mut world, &first, HAND, b"Proposed change", why);
    let change = work_task(&application(&mut world, 181, 181, Application::AcceptOffer(accept_request(chat, 1))), None);
    let producer = wait_producer(&mut world, change);
    (world, first, change, producer)
}

fn handover_world(project: &[u8], method: &[u8], rows: u32, more_ways: &[(&[u8], &[u8])]) -> World {
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    limits.forge.decided_per_project = rows;
    let defaults = goal_branch::stock_defaults();
    let mut world = World::configured_stock_limits_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits { kinds: true, ..StoryLimits::default() },
    );
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    let mut files = vec![
        (WAY_FILE, project),
        (b".temper/charters/chat.md", CHAT_CHARTER_WORDS),
        (CHARTER, CHARTER_WORDS),
        (CHANGE_PATH, method),
    ];
    files.extend_from_slice(more_ways);
    method_world(world, &files)
}

fn wait_producer(world: &mut World, change: u64) -> engine::Assignment {
    for _ in 0..BOUND {
        if let Some((task, _)) = world.store.change(change).and_then(|row| row.delegate) {
            return first_turn(world, task);
        }
        world.tick();
    }
    panic!("handover placed its producer");
}

pub(super) fn next_chat(world: &mut World, chat: u64, after: u64) -> engine::Assignment {
    for _ in 0..BOUND {
        if let Some(run) = world.assigned.iter().find(|run| run.task == chat && run.attempt > after) {
            return run.clone();
        }
        world.tick();
    }
    panic!("question wakes the chat");
}

fn open_question(world: &mut World, chat: u64, asker: u64) -> u64 {
    world.drain_cut();
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let [question] = live_task(world, chat)
        .question_lines
        .iter()
        .filter(|line| line.answer.is_none())
        .filter_map(|line| {
            let ticket = core.tasks.question_ticket(chat, line.message)?;
            (ticket.asker == asker).then_some(line.message)
        })
        .collect::<Vec<_>>()
        .try_into()
        .expect("one open question from the asker at the chat");
    question
}

pub(super) fn question_needs(world: &World, question: u64) -> Vec<u64> {
    jig_domain_core::test_access::core(world.root.test_engine())
        .people
        .inbox_needs(1)
        .expect("person's inbox")
        .iter()
        .filter_map(|entry| (entry.kind == people::EntryKind::Question { message: question }).then_some(entry.task))
        .collect()
}

fn push_handover(world: &mut World, producer: &engine::Assignment) -> skein_forge::api::Commit {
    let branch = producer.workspace.repositories[0].push.as_deref().expect("hand-over branch");
    let base = world.fake.branch(REPO_PATH, b"main").expect("current main");
    let head = world.worker_commit(base, b"implementation.md", b"small change");
    world.run_push(producer, branch, head, 1);
    translate::commit(head)
}

fn park_pushed(world: &mut World, run: &engine::Assignment, commit: skein_forge::api::Commit) {
    let mut event = world.protocol.answer(
        CHANNEL,
        run.task,
        run.attempt,
        0,
        tasks::End::Parked,
        engine::Parts {
            pushed: Box::new([forge_top::Pushed { tag: run.workspace.repositories[0].tag, commit, checked: true }]),
            ..engine::Parts::none()
        },
    );
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("worker answer")
    };
    answer.turns = live_task(world, run.task).turn();
    world.send(event);
    world.drain_cut();
}

pub(super) fn person_answer_outcome(world: &mut World, chat: u64, question: u64) -> people::Outcome {
    party_act(
        world,
        [200; 16],
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Message {
                task: chat,
                kind: MessageKind::Answer { question },
                words: b"Person chose".as_slice().into(),
            },
        ),
    )
}

pub(super) fn person_answers(world: &mut World, chat: u64, question: u64) {
    let outcome = person_answer_outcome(world, chat, question);
    assert!(!matches!(outcome, people::Outcome::Refused(_)), "{outcome:?}");
    world.drain_cut();
    assert_eq!(
        jig_domain_core::test_access::core(world.root.test_engine()).people.question_person(chat, question),
        None
    );
}

#[test]
fn a_copy_chat_answers_its_handover_in_one_commit_and_replays() {
    const CALL: u64 = 201;
    let AskingHandover { mut world, chat, change, question, head, .. } =
        asking_handover("decide", Class::MustAsk, Always::Neither, true, 8);
    world.scripted_read_inbox(&chat);
    assert_eq!(question_needs(&world, question), [] as [u64; 0]);
    assert!(matches!(person_answer_outcome(&mut world, chat.task, question), people::Outcome::Refused(_)));
    let body = engine::Call {
        completion: live_task(&world, chat.task).turn() + 1,
        position: 1,
        tool: decided::question_tool(question),
    };
    let event = world.protocol.call(CHANNEL, chat.task, chat.attempt, CALL, body.clone());
    world.send(event);
    let mut committed_together = false;
    for _ in 0..BOUND {
        for (_, writes) in &world.store.pending {
            if writes.iter().any(|write| {
                matches!(write,
                engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge_top::Stored::Decided(_)))
            }) {
                assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Core(
                    core::Record::Tasks(tasks::Stored::Live(row)))) if row.number == change && row.inbox.iter().any(|word|
                    word.kind == (tasks::MessageKind::Answer { question }) && word.from == tasks::Party::Task(chat.task)
                       && word.words.as_ref() == b"Small\n\nFits the design"))), "answer and decision row share a commit");
                assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(),
                    forge_top::Stored::Call { answer: forge_top::CallPayload::Decided { feedback: Some(forge_top::DecidedFeedback::Answered { .. }), .. }, .. }))),
                    "named answer and decision row share a commit");
                committed_together = true;
            }
        }
        if committed_together {
            break;
        }
        world.tick();
    }
    assert!(committed_together);
    world.drain_cut();
    world.restart_same();
    world.until(Until::Ready);
    let answer = world.scripted_call_at(&chat, CALL, body);
    decided::assert_feedback(
        &answer,
        &format!("Decided: your answer Small went to task {change}'s question {question}."),
        false,
    );
    let [row] = decided::rows(&world).try_into().expect("one row across replay");
    assert_eq!(row.party, 1);
    assert_eq!(row.task, chat.task);
    assert_eq!(row.reach.class, Class::Decide);
    assert_eq!(row.answered, Some(forge_top::DecisionAnswer { asker: change, question, head }));
    assert!(row.answered.expect("linked decision").head.is_some());
    assert_eq!(
        jig_domain_core::test_access::core(world.root.test_engine()).people.question_person(chat.task, question),
        None
    );
    let ticket = jig_domain_core::test_access::core(world.root.test_engine())
        .tasks
        .question_ticket(chat.task, question)
        .expect("settled ticket");
    assert_eq!(ticket.by, Some(tasks::QuestionAnswerer::Task(chat.task)));
    let view = world.party_copy(PROJECT, chat.task).expect("chat copy");
    let [work] = view.started.as_ref() else { panic!("one handover") };
    assert_eq!(work.answered, 1);
    assert!(work.questions.is_empty());
    assert!(
        !live_task(&world, chat.task)
            .inbox
            .iter()
            .any(|word| word.kind == (tasks::MessageKind::QuestionAnswered { question }))
    );
    world.close();
}

#[test]
fn an_answer_by_message_leaves_the_late_decided_row_without_another_answer() {
    let AskingHandover { mut world, chat, change, question, .. } =
        asking_handover("decide", Class::Decide, Always::Neither, false, 8);
    let answer = world.scripted_call(
        &chat,
        202,
        engine::Tool::Message {
            target: change,
            form: engine::MessageForm::Answer { question },
            words: b"Keep it".as_slice().into(),
        },
    );
    assert!(matches!(answer, engine::CallAnswer::Sent { .. }), "{answer:?}");
    world.scripted_read_inbox(&chat);
    let tool = decided::question_tool(question);
    let engine::Tool::Decided(call) = tool.clone() else { panic!("decided call") };
    let completion = live_task(&world, chat.task).turn() + 1;
    // Resume at the forge boundary: the question passed the root's open check before the chat answered by message.
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Decided {
        to: ReplyTo::new(Token::new(201)),
        key: forge_top::NamedCall { task: chat.task, attempt: chat.attempt, completion, position: 1 },
        party: 1,
        project: PROJECT,
        task: chat.task,
        always: false,
        work_classes: None,
        answering: Some((forge_top::DecisionAnswer { asker: change, question, head: None }, Box::new([]))),
        call,
    })));
    world.drain_cut();
    let answer = world.scripted_call_at(&chat, 201, engine::Call { completion, position: 1, tool });
    decided::assert_feedback(&answer, &format!("Decided, but question {question} was answered meanwhile."), false);
    let [row] = decided::rows(&world).try_into().expect("the late decision row stays");
    assert_eq!(row.took, Some(0));
    assert_eq!(
        jig_domain_core::test_access::core(world.root.test_engine())
            .tasks
            .question_ticket(chat.task, question)
            .expect("settled ticket")
            .by,
        Some(tasks::QuestionAnswerer::Task(chat.task))
    );
    world.close();
}
