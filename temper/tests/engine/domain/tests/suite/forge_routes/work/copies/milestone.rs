//! A chat's milestone accept, cut only at committed acts (copies/offers.md, 3.3).
use super::super::super::{
    decided, goal_closer, goal_landing,
    work_documents::{edit, record, save},
};
use super::{
    delegate::hearing::{landed, notices},
    multiple::{GOALS, UNBUDGETED_GOALS, deliver_exit, deliver_milestone, deliver_milestone_at_base},
    *,
};
use forge_top::{CopyOfferState as State, LandRefusal};
use jig_domain_contract::settings::Budgets;
use temper_engine_domain_world::starting::words_documents_way;

const BUDGET: u64 = 6_000;
pub(super) const ACCEPT: u8 = 187;
const GOAL_WORDS: [&[u8]; 3] = [
    b"The store's new shape\n\nRewrite the store to the shape the draft names.",
    b"Reads of the new shape\n\nThe reads the pages draw.",
    b"Draw the pages\n\n",
];

pub(super) struct Offered {
    pub(super) world: World,
    pub(super) call: forge_top::AcceptOffer,
    documents: u64,
    after: Option<u64>,
}

pub(super) fn offered(wait: bool) -> Offered {
    let world = if wait {
        // The chat's own change is live. Accepting this later, dirty offer must not open another.
        let milestone = words_documents_way(b"milestone");
        method_world(
            unadopted_milestone(),
            &[
                (WAY_FILE, b"offer = ['land', 'milestone']\n"),
                (EXIT_FILE, method::STOCK_LAND.text),
                (b".temper/ways/milestone.toml", milestone.as_bytes()),
                (b".temper/charters/chat.md", b"+++\nsettings = 'chat'\n+++\nTalk through the work.\n"),
                (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nCoordinate the goal.\n"),
                (b".temper/charters/implementer.md", b"+++\nsettings = 'implementer'\n+++\nBuild the change.\n"),
            ],
        )
    } else {
        adopted(unadopted_milestone())
    };
    offer_in(world, wait)
}

pub(super) fn offered_goals(file: &[u8], slots: u32, timing: StoryLimits) -> Offered {
    offer_goals_on_worker(adopted(unadopted_milestone_with(timing)), false, file, slots)
}

pub(super) fn unadopted_milestone() -> World {
    unadopted_milestone_with(StoryLimits::default())
}

fn unadopted_milestone_with(timing: StoryLimits) -> World {
    // Lower the fake LLM prices so a goal with 20 can run.
    let mut model = stock::box_model();
    model.input_price = 1;
    model.cached_price = 1;
    model.cache_write_price = None;
    model.output_price = 1;
    model.price_unit = 1_000_000;
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let mut defaults = goal_branch::stock_defaults();
    defaults.models[0].model = model.clone();
    for charter in &mut defaults.charters {
        charter.policy.model = model.clone();
    }
    defaults.rules.minimum_run_spend = 1;
    let mut world = World::configured_stock_limits_with(&defaults, &model, &limits, timing);
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    world
}

fn offer_in(world: World, wait: bool) -> Offered {
    offer_goals(world, wait, GOALS)
}

fn offer_goals(world: World, wait: bool, file: &[u8]) -> Offered {
    offer_goals_on_worker(world, wait, file, 2)
}

fn offer_goals_on_worker(mut world: World, wait: bool, file: &[u8], slots: u32) -> Offered {
    world.send(protocol::hello_with(CHANNEL, 0, slots, stock_bounds(), Box::new([])));
    let (chat, _, _) = started(begin_chat(&mut world, 180, chat_request()), b"chat");
    let mut run = first_turn(&mut world, chat);
    if wait {
        deliver_exit(&mut world, &run, b"land", b"Separate draft to land");
        run = say(&mut world, chat, 181);
    }
    let documents = save(&mut world, &run, None, b"goals.md", file, edit(b"goals.md", wire::DocumentEdit::Added));
    let after = if wait {
        deliver_milestone(&mut world, &run, file);
        let answer = application(&mut world, 182, 182, Application::AcceptOffer(accept_request(chat, 1)));
        let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task }) = answer else { panic!("{answer:?}") };
        Some(task)
    } else {
        deliver_milestone_at_base(&mut world, &run, file);
        None
    };
    world.drain_cut();
    let call = forge_top::AcceptOffer {
        budget: forge_top::OpenBudget::Amount(BUDGET),
        ..accept_request(chat, 1 + u32::from(wait))
    };
    Offered { world, call, documents, after }
}

fn offered_with_takes(takes: &[u8]) -> Offered {
    let method = [takes, GATHER].concat();
    let world = method_world(
        unadopted_milestone(),
        &[
            (WAY_FILE, b"offer = ['milestone']"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (b".temper/ways/milestone.toml", &method),
        ],
    );
    offer_in(world, false)
}

pub(super) fn accept_milestone(world: &mut World, call: forge_top::AcceptOffer) -> (u64, Box<[u64]>) {
    let answer = application(world, ACCEPT, u64::from(ACCEPT), Application::AcceptOffer(call));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, goals, .. }) = answer else {
        panic!("{answer:?}")
    };
    world.drain_cut();
    (task, goals)
}

#[test]
fn a_milestone_with_no_goal_budgets_starts_each_goal_at_zero_while_off() {
    let mut world = adopted(unadopted_milestone());
    budgets_off(&mut world, 179);
    let Offered { mut world, call, .. } = offer_goals(world, false, UNBUDGETED_GOALS);
    let (milestone, goals) = accept_milestone(&mut world, call);
    let [first, second] = goals.as_ref() else { panic!("two goals started") };
    let row = live_task(&world, milestone);
    assert!(row.concluded().is_some());
    assert_eq!(row.delegates, goals);
    for &goal in &goals {
        let row = live_task(&world, goal);
        assert_eq!(row.numbers.budget, 0);
        assert_eq!(row.authority.budget.spend, 0);
    }
    assert_eq!(live_task(&world, *second).dependencies.as_ref(), &[*first]);
    let run = first_turn(&mut world, *first);
    let cap = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    assert!(cap > 0);
    assert_eq!(run.run.budget, cap);
    world.close();
}

#[test]
fn turning_budgets_on_refuses_the_first_unbudgeted_goal_and_tells_the_chat() {
    const WHY: &[u8] =
        b"offer 1's goal `reads` has no budget: it was offered while budgets were off; the chat delivers it again";
    let mut world = adopted(unadopted_milestone());
    budgets_off(&mut world, 179);
    // The budgeted goal alone exceeds the accept's budget, but a missing budget refuses first.
    let file = [b"## shape: Shape\nBudget: 20\n\n".as_slice(), UNBUDGETED_GOALS].concat();
    let Offered { mut world, call, documents, .. } = offer_goals(world, false, &file);
    set_budgets(&mut world, 183, Budgets::On);
    let before = world.root.deployment().tasks;
    let standing = copy(&world, call.task).clone();
    let short = forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(1), ..call };
    let refused = ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
        task: call.task,
        offer: call.offer,
        reason: LandRefusal::Words { words: WHY.into() },
    });
    assert_eq!(application(&mut world, 184, 184, Application::AcceptOffer(short)), refused);
    assert_eq!(application(&mut world, 184, 185, Application::AcceptOffer(short)), refused);
    world.drain_cut();
    assert_eq!(world.root.deployment().tasks, before);
    assert_eq!(copy(&world, call.task), &standing);
    assert_eq!(standing.offer(call.offer).unwrap().state, State::Standing);
    assert_eq!(live_task(&world, call.task).phase, tasks::Phase::Active(tasks::Active::Idle));

    let run = say(&mut world, call.task, 186);
    let news = [b"Accept of offer 1 refused: ".as_slice(), WHY].concat();
    let notices: Vec<_> = run.messages.iter().filter(|note| note.words.as_ref() == news).collect();
    let [note] = notices.as_slice() else { panic!("expected one kept refusal after replay: {notices:?}") };
    assert!(matches!(note.kind, tasks::MessageKind::News { class: tasks::NewsClass::Kept, .. }));
    save(&mut world, &run, Some(documents), b"goals.md", GOALS, edit(b"goals.md", wire::DocumentEdit::Changed));
    let next = copy(&world, call.task).next_offer;
    deliver_milestone_at_base(&mut world, &run, GOALS);
    let (milestone, goals) = accept_milestone(&mut world, forge_top::AcceptOffer { offer: next, ..call });
    assert_eq!(milestone, before + 1);
    assert_eq!(goals.len(), GOAL_WORDS.len());
    for &goal in &goals {
        assert_eq!(live_task(&world, goal).numbers.budget, 2_000);
    }
    world.close();
}

#[test]
fn a_documents_only_milestone_passes_the_title_and_pinned_documents() {
    let Offered { mut world, call, documents, .. } = offered_with_takes(b"takes = ['documents']\n");
    let (milestone, goals) = accept_milestone(&mut world, call);
    assert_eq!(live_task(&world, milestone).spec.words.as_ref(), b"The chat's edit");
    assert_eq!(goals.len(), GOAL_WORDS.len());
    for &goal in &goals {
        let start = record(&world, goal).expect("goal's offered documents");
        assert_eq!(start.head, Some(translate::commit(documents)));
        assert_eq!(start.source, Some(call.task));
    }
    world.close();
}

#[test]
fn a_words_only_milestone_makes_goals_without_inherited_documents() {
    const GOAL_BUDGET: u64 = 2_000; // Each of GOALS's Budget: 20 lines.
    let Offered { mut world, call, documents, .. } = offered_with_takes(b"takes = ['words']\n");
    let (milestone, goals) = accept_milestone(&mut world, call);
    assert_eq!(live_task(&world, milestone).spec.words.as_ref(), b"The chat's edit\n\nChecked changes");
    let offer = copy(&world, call.task).offer(call.offer).expect("the accepted offer");
    assert_eq!(offer.documents, Some(translate::commit(documents)));
    assert_eq!(goals.len(), GOAL_WORDS.len());
    for (index, (&goal, words)) in goals.iter().zip(GOAL_WORDS).enumerate() {
        assert!(record(&world, goal).is_none(), "goal {goal} inherited documents");
        let row = live_task(&world, goal);
        assert_eq!(row.spec.words.as_ref(), words);
        assert_eq!(row.dependencies.as_ref(), &goals[..index]);
        assert_eq!(row.numbers.budget, GOAL_BUDGET);
    }
    world.close();
}

fn send(world: &mut World, call: forge_top::AcceptOffer) {
    send_application(world, ACCEPT, u64::from(ACCEPT), Application::AcceptOffer(call));
}

fn checkpoint(world: &mut World, call: forge_top::AcceptOffer, count: usize) -> forge_top::MilestoneStart {
    for _ in 0..BOUND {
        if let Some(progress) = copy(world, call.task).milestone_start(call.offer) {
            assert!(progress.made.len() <= count, "the engine did not expose the committed cut");
            if progress.made.len() == count {
                assert_eq!(progress.key, [ACCEPT; 16]);
                assert_eq!(
                    copy(world, call.task).offer(call.offer).expect("the accepted offer").state,
                    State::Starting { task: progress.milestone }
                );
                return progress.clone();
            }
        }
        world.tick();
    }
    panic!("accept never made it to place {count}: {:?}", world.work_answers);
}

fn whole(world: &mut World, call: forge_top::AcceptOffer) -> (u64, Box<[u64]>) {
    for _ in 0..BOUND {
        if let State::Started { task } = copy(world, call.task).offer(call.offer).expect("the accepted offer").state {
            assert!(copy(world, call.task).milestone_start(call.offer).is_none());
            let row = live_task(world, task);
            assert_eq!(row.concluded().expect("the milestone is whole").by, 1);
            assert_eq!(row.requester, tasks::Party::Task(call.task));
            assert_eq!(
                row.funder,
                jig_domain_core::test_access::core(world.root.test_engine()).person_pool(PROJECT, 1).0
            );
            assert_eq!(row.spec.words.as_ref(), b"The chat's edit\n\nChecked changes");
            assert_eq!(row.numbers.budget, BUDGET);
            return (task, row.delegates.clone());
        }
        world.tick();
    }
    panic!("accept never became whole: {:?}", world.work_answers);
}

#[test]
fn milestone_accept_resumes_on_its_live_session_after_the_gathering_and_after_one_goal() {
    let Offered { mut world, call, documents, after } = offered(false);
    let later = say(&mut world, call.task, 181);
    let changed = save(
        &mut world,
        &later,
        Some(documents),
        b"extra.md",
        b"Not part of the offer",
        edit(b"extra.md", wire::DocumentEdit::Added),
    );
    assert_ne!(changed, documents);
    reply(&mut world, &later, engine::Parts::none());
    let before = world.root.deployment().tasks;
    send(&mut world, call);
    let first = checkpoint(&mut world, call, 0);
    assert_eq!(first.milestone, before + 1);
    world.crash_restart(1);
    let second = checkpoint(&mut world, call, 1);
    assert_eq!(second.milestone, first.milestone);
    world.crash_restart(2);
    // No client request is sent until the original keyed answer is already durable.
    let (milestone, goals) = whole(&mut world, call);
    assert_eq!(milestone, first.milestone);
    assert_eq!(goals.len(), 3);
    assert_eq!(goals[0], second.made[0]);
    let after_shape = [goals[0]];
    let after_reads = [goals[0], goals[1]];
    for ((&goal, words), depends) in goals.iter().zip(GOAL_WORDS).zip([&[][..], &after_shape[..], &after_reads[..]]) {
        let row = live_task(&world, goal);
        assert_eq!(row.requester, tasks::Party::Task(milestone));
        assert_eq!(row.funder, tasks::Funder::Task(milestone));
        assert_eq!(row.spec.words.as_ref(), words);
        assert_eq!(row.numbers.budget, 2_000);
        assert_eq!(row.dependencies.as_ref(), depends);
        let Some(Record::Forge { row }) =
            world.store.rows.get(&engine::Key::Forge(forge_top::Key::Documents { work: goal }))
        else {
            panic!("goal {goal} did not get documents");
        };
        let forge_top::Stored::Documents(start) = row.as_ref() else { panic!("documents row") };
        assert_eq!(start.head, Some(translate::commit(documents)));
        assert_eq!(start.source, Some(call.task));
    }
    let allocated = world.root.deployment().tasks;
    let answer = application(&mut world, ACCEPT, 190, Application::AcceptOffer(call));
    assert_eq!(
        answer,
        ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task: milestone, goals: goals.clone(), after })
    );
    assert_eq!(world.root.deployment().tasks, allocated);
    assert_eq!(
        application(&mut world, 191, 191, Application::AcceptOffer(call)),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: call.task,
            offer: call.offer,
            reason: LandRefusal::Started { task: milestone },
        })
    );
    for (&goal, key) in goals.iter().zip([192, 193, 194]) {
        cancel_task_with_key(&mut world, goal, key);
    }
    world.drain_cut();
    let row = world.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(milestone))));
    assert!(
        matches!(row, Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row))))
        if matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words , .. }))
            if words.as_ref() == b"Concluded: 0 done, 0 failed, 3 cancelled.")),
        "{row:?}"
    );
    world.close();
}

#[test]
fn milestone_accept_with_a_live_change_makes_the_goals_wait_for_it() {
    let Offered { mut world, call, after, .. } = offered(true);
    let kept = after.expect("chat's live change");
    let offer = copy(&world, call.task).offer(call.offer).expect("the milestone offer");
    assert_ne!(offer.commit, offer.base);
    assert!(offer.landing.is_none());
    let answer = application(&mut world, ACCEPT, 187, Application::AcceptOffer(call));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, after, goals }) = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(after, Some(kept));
    assert!(live_task(&world, task).dependencies.is_empty());
    for (i, &goal) in goals.iter().enumerate() {
        let row = live_task(&world, goal);
        assert_eq!(row.dependencies.as_ref(), &[&goals[..i], &[kept]].concat());
        assert!(row.waiting_on.contains(&kept));
    }
    cancel_task(&mut world, kept);
    world.close();
}

pub(super) fn act(world: &mut World, key: u8, op: Op) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: world.signed_in.expect("the owner is signed in"),
                key: [key; 16],
            },
            ApplicationScope::Project(PROJECT),
            op,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
}

#[test]
fn a_refused_milestone_goal_cancels_the_tree_and_leaves_the_offer_standing() {
    let Offered { mut world, call, .. } = offer_in(adopted(unadopted_milestone().with_budgets_on()), false);
    send(&mut world, call);
    let made = checkpoint(&mut world, call, 1);
    let role =
        match world.store.rows.get(&engine::Key::Core(jig_domain_core::Key::People(people::Key::Policy(PROJECT)))) {
            Some(Record::Core(jig_domain_core::Record::People(people::Stored::Policy { value, .. }))) => {
                value.roles.iter().find(|role| role.number == 0).expect("stock owner role").clone()
            }
            other => panic!("project's held policy: {other:?}"),
        };
    let mut lower = role.clone();
    lower.authority.spend = 1_900;
    act(&mut world, 188, Op::ChangePolicy { change: people::PolicyChange::Role(lower) });
    let refused = application(&mut world, ACCEPT, 189, Application::AcceptOffer(call));
    let ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused { reason: LandRefusal::Words { words }, .. }) =
        &refused
    else {
        panic!("{refused:?}")
    };
    assert!(words.starts_with(b"offer 1's goal `reads` was refused: "), "{words:?}");
    assert!(words.ends_with(b"19 left"), "{}", String::from_utf8_lossy(words));
    for task in [made.milestone, made.made[0]] {
        let phase = &live_task(&world, task).phase;
        let ending = match phase {
            tasks::Phase::Closing(closing) => &closing.ending,
            tasks::Phase::Ended(ending) => ending,
            other => panic!("task {task} was not cancelled: {other:?}"),
        };
        let tasks::Ending::Cancelled { reason, .. } = ending else { panic!("task {task} ended: {ending:?}") };
        assert_eq!(reason, words);
    }
    assert_eq!(copy(&world, call.task).offer(call.offer).expect("the accepted offer").state, State::Standing);
    assert_eq!(application(&mut world, ACCEPT, 190, Application::AcceptOffer(call)), refused);
    act(&mut world, 191, Op::ChangePolicy { change: people::PolicyChange::Role(role) });
    let retry = application(&mut world, 192, 192, Application::AcceptOffer(call));
    assert!(
        matches!(retry, ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, ref goals, .. }) if task != made.milestone && goals.len() == 3)
    );
    world.close();
}

#[test]
fn a_milestone_goal_asks_the_chat_and_decides_for_its_person() {
    let Offered { mut world, call, .. } = offered(false);
    let answer = application(&mut world, ACCEPT, 187, Application::AcceptOffer(call));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, goals, .. }) = answer else {
        panic!("{answer:?}")
    };
    let goal = first_turn(&mut world, goals[0]);
    let question = b"Which store layout should I use?";
    let answer = world.scripted_call(
        &goal,
        1,
        engine::Tool::Message { target: task, form: engine::MessageForm::Question, words: question.as_slice().into() },
    );
    let engine::CallAnswer::Sent { message, deferred: false, passed: Some(passed), subject: None } = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(
        passed,
        jig_domain_core::MessagePass { addressed: task, reader: tasks::Party::Task(call.task), question: true }
    );
    world.drain_cut();
    assert!(
        live_task(&world, call.task).inbox.iter().any(|word| word.number == message && word.words.as_ref() == question)
    );
    assert!(live_task(&world, task).inbox.is_empty());
    assert_eq!(super::delegate::question_needs(&world, message), [] as [u64; 0]);
    let words = b"Use the layout in the draft";
    let first = first_turn(&mut world, call.task);
    let chat = super::delegate::next_chat(&mut world, call.task, first.attempt);
    let answer = world.scripted_call(
        &chat,
        188,
        engine::Tool::Message {
            target: goal.task,
            words: words.as_slice().into(),
            form: engine::MessageForm::Answer { question: message },
        },
    );
    assert!(matches!(answer, engine::CallAnswer::Sent { .. }), "{answer:?}");
    world.drain_cut();
    assert!(live_task(&world, goal.task).inbox.iter().any(|word| word.words.as_ref() == words && word.kind == (tasks::MessageKind::Answer { question: message })));
    assert_eq!(super::delegate::question_needs(&world, message), Vec::<u64>::new());
    let answer = world.scripted_call(&goal, 2, decided::tool(temper_protocol_reaches::Kind::Wording));
    assert!(matches!(answer, engine::CallAnswer::Decided { took: Some(_), .. }), "{answer:?}");
    assert!(decided::rows(&world).iter().any(|row| row.task == goal.task && row.party == 1));
    world.close();
}

#[test]
fn the_copy_counts_milestone_goals_and_hears_its_goals_landing() {
    let Offered { mut world, call, .. } = offered(false);
    let answer = application(&mut world, ACCEPT, 187, Application::AcceptOffer(call));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, goals, .. }) = answer else {
        panic!("{answer:?}")
    };
    let [first, _, _] = goals.as_ref() else { panic!("three goals made") };
    let (change, merge) = land_goal(&mut world, *first);
    let row = world.store.change(change).expect("closer's change");
    assert_eq!(row.base.as_ref(), b"main");
    let title = str::from_utf8(&row.title).expect("closer's title");
    assert_eq!(
        notices(&world, call.task),
        [format!("Your work landed: task {change}, `{title}`, into main at {merge} (offer 1).")]
    );
    let view = world.party_copy(PROJECT, call.task).expect("chat copy");
    let [work] = view.started.as_ref() else { panic!("one accepted milestone") };
    assert_eq!(work.task, task);
    assert_eq!(work.title, task_header(&mut world, task).0);
    assert_eq!(work.milestone, Some(forge_top::CopyWorkMilestone { goals: 3, landed: 1 }));
    world.close();
}

pub(super) fn land_goal(world: &mut World, first: u64) -> (u64, String) {
    let goal = first_turn(world, first);
    push_goal_work(world, &goal, b"store.txt", b"Store layout");
    goal_landing::finish_run(
        world,
        &goal,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"Implemented the layout".as_slice().into() },
    );
    let closer = (0..BOUND)
        .find_map(|_| {
            world.tick();
            live_task(world, goal.task).closer
        })
        .expect("goal's closer");
    let change = goal_closer::wait_landing(world, closer);
    let merge = landed(world, change);
    for _ in 0..BOUND {
        if goal_landing::ended(world, goal.task).is_some() {
            break;
        }
        world.tick();
    }
    (change, merge)
}

pub(crate) fn push_goal_work(world: &mut World, goal: &engine::Assignment, path: &[u8], words: &[u8]) {
    let branch = goal.workspace.repositories[0].push.as_deref().expect("goal branch");
    let head = world.run_push_edit(goal, branch, path, words, 1);
    goal_landing::status(world, head, raw::Check::Passed);
}

#[test]
fn a_signed_out_milestone_accept_waits_for_its_persons_same_key_retry() {
    let Offered { mut world, call, .. } = offered(false);
    send(&mut world, call);
    let first = checkpoint(&mut world, call, 0);
    let sign_in = world.signed_in.take().expect("accepting sign-in");
    world.send(engine::Event::Party(engine::PartyInput::SignOut { reply_to: ReplyTo::new(Token::new(188)), sign_in }));
    world.drain_cut();
    world.crash_restart(1);
    world.until(Until::Ready);
    world.drain_cut();
    assert_eq!(copy(&world, call.task).milestone_start(call.offer), Some(&first));
    world.sign_in();
    assert_ne!(world.signed_in, Some(sign_in));
    let other = forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(BUDGET + 1), ..call };
    send(&mut world, other);
    world.drain_cut();
    // Jig's refusal leaves through the journal's one-output release.
    for _ in 0..BOUND {
        if world.web_replies.contains(&people::Reply::Refused(people::Refusal::KeyConflict)) {
            break;
        }
        world.tick();
    }
    assert!(world.web_replies.contains(&people::Reply::Refused(people::Refusal::KeyConflict)));
    assert_eq!(copy(&world, call.task).milestone_start(call.offer), Some(&first));
    let answer = application(&mut world, ACCEPT, 191, Application::AcceptOffer(call));
    assert!(
        matches!(answer, ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, ref goals, .. })
        if task == first.milestone && goals.len() == 3),
        "{answer:?}"
    );
    world.close();
}
