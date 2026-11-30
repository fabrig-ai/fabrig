//! A person's accept starts an independent work in the chat's tree.
use super::super::super::work_documents::{edit, save};
use super::{multiple::deliver_exit, *};
use forge_top::{CopyOfferState as State, LandRefusal};

#[path = "delegate/hearing.rs"]
mod hearing;

const HAND: &[u8] = b"hand-it-over";
const LAND: &[u8] = b"land";
const BUDGET: u64 = 3_000;
const WORDS: &[u8] = b"The chat's edit\n\nChecked changes";
const GOAL_WAY: &[u8] = b"deliver";
const GOAL_PATH: &[u8] = b".temper/ways/deliver.toml";
const CHANGE_PATH: &[u8] = b".temper/ways/hand-it-over.toml";

fn chat(world: &mut World) -> (u64, engine::Assignment) {
    host_stock(world);
    let (chat, _, _) = started(start(world, 180, chat_request()), b"chat");
    (chat, first_turn(world, chat))
}

fn call_for(chat: u64, offer: u32) -> forge_top::AcceptOffer {
    forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(BUDGET), ..accept_request(chat, offer) }
}

fn accept(world: &mut World, key: u8, chat: u64, offer: u32) -> ApplicationAnswer {
    application(world, key, u64::from(key), Application::AcceptOffer(call_for(chat, offer)))
}

fn work_task(answer: &ApplicationAnswer, after: Option<u64>) -> u64 {
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, after: waits }) = answer else {
        panic!("delegate offer did not start: {answer:?}");
    };
    assert_eq!(*waits, after);
    *task
}

#[test]
fn stock_handover_keeps_the_party_funded_work_and_answer_across_restart() {
    let mut world = world();
    let (chat, first) = chat(&mut world);
    deliver_exit(&mut world, &first, LAND, b"Standalone patch");
    let second = say(&mut world, chat, 181);
    let docs =
        save(&mut world, &second, None, b"draft.md", b"Offered draft\n", edit(b"draft.md", wire::DocumentEdit::Added));
    deliver_exit(&mut world, &second, HAND, b"Hand it over");
    let third = say(&mut world, chat, 182);
    save(&mut world, &third, Some(docs), b"draft.md", b"Later draft\n", edit(b"draft.md", wire::DocumentEdit::Changed));
    reply(&mut world, &third, engine::Parts::none());
    let chat_before = live_task(&world, chat).numbers;
    assert_eq!(live_task(&world, chat).authority.delegation.depth, 0);
    let (pool, before) = world.root.core().person_pool(PROJECT, 1);

    let answer = accept(&mut world, 183, chat, 2);
    let change = work_task(&answer, None);
    let row = live_task(&world, change);
    assert_eq!((row.root, row.work, row.requester, row.funder), (chat, change, tasks::Party::Task(chat), pool));
    assert_eq!(row.numbers.budget, BUDGET);
    assert_eq!(row.spec.words.as_ref(), WORDS);
    assert!(row.dependencies.is_empty());
    assert_eq!(live_task(&world, chat).numbers, chat_before);
    assert_eq!(world.root.core().person_pool(PROJECT, 1).1.reserved, before.reserved + BUDGET);
    assert!(
        row.spec.parameters.contains(&tasks::Parameter::Bytes {
            name: forge_top::routing::HANDED_DOCUMENTS,
            value: format!("{chat}:{}", String::from_utf8_lossy(&forge_top::commit_text(&translate::commit(docs))))
                .into_bytes()
                .into_boxed_slice(),
        })
    );
    assert_eq!(world.root.core().work(change).unwrap().name.as_ref(), HAND);
    let opened = world.store.change(change).expect("registered change");
    assert_eq!(forge_top::tag(opened.repository.forge, opened.repository.repository), copy(&world, chat).repository);
    assert_eq!(opened.base.as_ref(), b"main");
    let policy = opened.way_policy.as_ref().expect("Hand it over's own rule");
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
        let docs = save(&mut world, &run, None, b"draft.md", b"Plan\n", edit(b"draft.md", wire::DocumentEdit::Added));
        deliver_exit(&mut world, &run, GOAL_WAY, b"Proposed goal");
        let offered = copy(&world, chat).offer(1).unwrap().clone();
        let renamed = GOAL_FILE.replace("Get it done", "Build it together");
        let method = [takes, renamed.as_bytes()].concat();
        let revision = observe_revision(&mut world, &[(GOAL_PATH, &method)]);
        assert!(revision > offered.revision);

        let start = Application::AcceptOffer(accept_request(chat, 1));
        let goal = work_task(&application(&mut world, 183, 183, start), None);
        let row = live_task(&world, goal);
        assert_eq!((row.root, row.work, row.requester), (chat, goal, tasks::Party::Task(chat)));
        assert_eq!(row.spec.words.as_ref(), expected);
        let work = world.root.core().work(goal).expect("goal's work");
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
fn changed_delegate_recipes_reoffer_but_a_removed_exit_does_not_change_kind() {
    const TAKES: &[u8] = b"takes = ['words']\n";
    let mut world = goal_world(TAKES);
    let (chat, run) = chat(&mut world);
    deliver_exit(&mut world, &run, GOAL_WAY, b"Proposed goal");
    let before = copy(&world, chat).offer(1).unwrap().clone();
    let changed = GOAL_FILE.replace("tracked = true", "tracked = true\nbudget = 12.5");
    let method = [TAKES, changed.as_bytes()].concat();
    let revision = observe_revision(&mut world, &[(GOAL_PATH, &method)]);
    let allocated = world.root.deployment().tasks;
    assert_eq!(
        accept(&mut world, 183, chat, 1),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: chat,
            offer: 1,
            reason: LandRefusal::RecipeChanged {
                way: GOAL_WAY.into(),
                offered_revision: before.revision,
                current_revision: revision,
                again: Some(2),
            },
        })
    );
    let reoffered = copy(&world, chat).offer(2).unwrap().clone();
    assert_eq!((reoffered.commit, reoffered.title, reoffered.body), (before.commit, before.title, before.body));
    assert_ne!(reoffered.recipe_digest, before.recipe_digest);
    assert_eq!(
        accept(&mut world, 184, chat, 1),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: chat,
            offer: 1,
            reason: LandRefusal::Superseded { newest: 2 },
        })
    );
    observe_revision(&mut world, &[(WAY_FILE, b"offer = ['land']"), (EXIT_FILE, LAND_AT_ONCE)]);
    assert_eq!(
        accept(&mut world, 185, chat, 2),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: chat,
            offer: 2,
            reason: LandRefusal::WayNotExit { way: GOAL_WAY.into(), exits: Box::new([LAND.into()]), again: None },
        })
    );
    assert_eq!(copy(&world, chat).next_offer, 3);
    assert_eq!(world.root.deployment().tasks, allocated);
    world.close();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LandingEnd {
    Landed,
    Closed,
    Failed,
}

#[test]
fn handover_waits_for_a_landing_and_is_held_if_it_fails_or_closes() {
    for end in [LandingEnd::Landed, LandingEnd::Closed, LandingEnd::Failed] {
        let mut world = if end == LandingEnd::Failed { adopted(unadopted().with_finish_job()) } else { world() };
        let (chat, first) = chat(&mut world);
        let branch = first.workspace.repositories[0].push.as_ref().unwrap();
        let head = world.run_push_edit(&first, branch, b"chat.txt", b"Draft in the repository", 1);
        let finish = if end == LandingEnd::Failed { wire::FinishHook::Other } else { wire::FinishHook::Same };
        deliver(&mut world, &first, head, finish);
        let second = say(&mut world, chat, 181);
        deliver_exit(&mut world, &second, HAND, b"Further work");
        let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: landing }) =
            application(&mut world, 182, 182, Application::AcceptOffer(accept_request(chat, 1)))
        else {
            panic!("the chat's landing starts");
        };
        let work = work_task(&accept(&mut world, 183, chat, 2), Some(landing));
        let row = live_task(&world, work);
        assert_eq!(row.dependencies.as_ref(), &[landing]);
        assert_eq!(row.waiting_on.as_ref(), &[landing]);
        assert!(row.spec.parameters.iter().all(|parameter| !matches!(
            parameter,
            tasks::Parameter::Bytes { name: forge_top::routing::HANDED_DOCUMENTS, .. }
        )));
        assert_eq!(world.party_copy(PROJECT, chat).unwrap().started[0].state.as_ref(), b"waiting");
        assert!(world.store.change(work).is_none());
        if end == LandingEnd::Landed {
            wait_landed(&mut world, CHANNEL, chat, landing, head);
            for _ in 0..BOUND {
                if world.store.change(work).is_some() {
                    break;
                }
                world.tick();
            }
            assert!(world.store.change(work).is_some(), "the satisfied dependency starts the change");
            assert_eq!(copy(&world, chat).offer(2).unwrap().state, State::Started { task: work });
        } else {
            if end == LandingEnd::Closed {
                super::super::super::cancel_task_with_key(&mut world, landing, 184);
            } else {
                refuse_finish(&mut world);
            }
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
        }
        world.close();
    }
}

fn refuse_finish(world: &mut World) {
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
    let result = wire::FinishAnswer::Refused(wire::Diagnostic { output: b"hook refused".as_slice().into(), cut: 0 })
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
    let mut world = world();
    let (chat, run) = chat(&mut world);
    deliver_exit(&mut world, &run, HAND, b"Proposed change");
    let (_, pool) = world.root.core().person_pool(PROJECT, 1);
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

#[test]
fn the_handover_producers_question_waits_with_the_chat_for_its_person() {
    let method = [b"takes = ['words']\n".as_slice(), GIVE].concat();
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['hand-it-over']\n[defaults]\nquestions = 'up'"),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (CHARTER, CHARTER_WORDS),
            (CHANGE_PATH, &method),
        ],
    );
    let (chat, run) = chat(&mut world);
    deliver_exit(&mut world, &run, HAND, b"Proposed change");
    let start = Application::AcceptOffer(accept_request(chat, 1));
    let change = work_task(&application(&mut world, 181, 181, start), None);
    let mut producer = None;
    for _ in 0..BOUND {
        producer = world.store.change(change).and_then(|row| row.delegate).map(|(task, _)| task);
        if producer.is_some() {
            break;
        }
        world.tick();
    }
    let run = first_turn(&mut world, producer.expect("change placed its producer"));
    let question = b"Which behaviour should we keep?";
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
    let needs = world.root.core().people.inbox_needs(1).expect("person's inbox");
    assert!(needs.iter().any(|entry| entry.task == chat && entry.kind == (people::EntryKind::Question { message })));
    world.close();
}
