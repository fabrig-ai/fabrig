//! A person's accept starts an independent work in the chat's tree.
use super::super::super::work_documents::{edit, save};
use super::{multiple::deliver_exit, *};
use forge_top::{CopyOfferState as State, LandRefusal};
use jig_client::contract as c;
use temper_engine_domain_world::tier_task_show;

#[path = "delegate/hearing.rs"]
pub(super) mod hearing;

#[path = "delegate/judgement.rs"]
mod judgement;

const HAND: &[u8] = b"change";
const OLD_HAND: &[u8] = b"hand-it-over";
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
fn a_delegate_offer_reoffers_only_if_its_name_is_still_an_exit() {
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
    // Its name becoming an exit again, with a different start, is a recipe change, not a removal.
    let revision = observe_revision(&mut world, &[(WAY_FILE, b"offer = ['deliver']"), (GOAL_PATH, LAND_AT_ONCE)]);
    assert_eq!(
        accept(&mut world, 186, chat, 2),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: chat,
            offer: 2,
            reason: LandRefusal::RecipeChanged {
                way: GOAL_WAY.into(),
                offered_revision: reoffered.revision,
                current_revision: revision,
                again: Some(3),
            },
        })
    );
    let again = copy(&world, chat).offer(3).expect("the same name still offers the checked commit");
    assert_eq!((again.way.as_deref(), again.commit, again.recipe_digest), (Some(GOAL_WAY), before.commit, None));
    assert_eq!(world.root.deployment().tasks, allocated);
    world.close();
}

/// Seed the former stock name on disk before the test restarts the domain.
fn seed_old_handover(world: &mut World, task: u64, number: u32) -> forge_top::CopyOffer {
    world.drain_cut();
    let mut row = copy(world, task).clone();
    let offer = row.mutable_offer(number).expect("the checked handover");
    assert!(offer.recipe_digest.is_some());
    offer.way = Some(OLD_HAND.into());
    let old = offer.clone();
    let mut header = world.store.header();
    header.commits += 1;
    world.store.submit(
        header.commits,
        Box::new([
            engine::Write::Save(Record::Forge { row: Box::new(forge_top::Stored::Copy(Box::new(row))) }),
            engine::Write::Save(Record::Core(core::Record::Core(core::CoreRecord::Deployment(header)))),
        ]),
        0,
    );
    world.store.apply();
    old
}

#[test]
fn a_stored_hand_it_over_offer_is_refused_and_reoffered_as_stock_change() {
    let mut world = world();
    let (chat, first) = chat(&mut world);
    deliver_exit(&mut world, &first, LAND, b"First patch");
    let second = say(&mut world, chat, 181);
    deliver_exit(&mut world, &second, LAND, b"Second patch");
    let third = say(&mut world, chat, 182);
    let docs = save(&mut world, &third, None, b"draft.md", b"Plan\n", edit(b"draft.md", wire::DocumentEdit::Added));
    let head = deliver_exit(&mut world, &third, HAND, b"Handover patch");
    let offer_ref = &third.workspace.repositories[0].copy.as_ref().unwrap().offer;
    let old = seed_old_handover(&mut world, chat, 3);
    world.crash_restart(chat);
    world.sign_in();
    let allocated = world.root.deployment().tasks;
    let writes = world.writes.len();
    let refused = accept(&mut world, 183, chat, 3);
    assert_eq!(
        refused,
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: chat,
            offer: 3,
            reason: LandRefusal::WayNotExit {
                way: OLD_HAND.into(),
                exits: Box::new([LAND.into(), HAND.into(), b"goal".as_slice().into(), b"milestone".as_slice().into()]),
                again: Some(4),
            },
        })
    );
    assert_eq!(world.root.deployment().tasks, allocated, "the refusal starts no work");
    assert_eq!(world.writes.len(), writes, "the reoffer writes no ref");
    assert_eq!(world.fake.branch(REPO_PATH, offer_ref), Some(head));
    let row = copy(&world, chat);
    assert!(row.offer(3).is_none());
    assert!(row.older_offers.iter().any(|entry| entry.number == 3 && entry.way.as_deref() == Some(OLD_HAND)));
    let again = row.offer(4).expect("the replacement");
    assert_eq!((again.way.as_deref(), again.state), (Some(HAND), State::Standing));
    assert_eq!((again.commit, again.documents), (old.commit, old.documents));
    assert_eq!(again.documents, Some(translate::commit(docs)));
    assert_eq!(application(&mut world, 183, 184, Application::AcceptOffer(call_for(chat, 3))), refused);
    assert_eq!(copy(&world, chat).next_offer, 5);

    let run = say(&mut world, chat, 185);
    assert!(run.messages.iter().any(|note| {
        matches!(note.kind, tasks::MessageKind::News { class: tasks::NewsClass::Kept, .. })
            && note.words.as_ref() == b"Accept of offer 3 refused: way `hand-it-over` is no longer an exit; offer 4 stands for the same commit"
    }));
    reply(&mut world, &run, engine::Parts::none());
    let change = work_task(&accept(&mut world, 186, chat, 4), None);
    let work = test_access::core(world.root.test_engine()).work(change).expect("started work");
    assert_eq!(work.name.as_ref(), HAND);
    world.close();
}

#[test]
fn a_stored_hand_it_over_offer_needs_a_delegate_change_exit() {
    for (offers, exit) in [(b"offer = ['land']".as_slice(), LAND), (b"offer = ['change']".as_slice(), HAND)] {
        let mut world = world();
        let (chat, run) = chat(&mut world);
        deliver_exit(&mut world, &run, HAND, b"Handover patch");
        let old = seed_old_handover(&mut world, chat, 1);
        publish(
            &mut world,
            &[
                (WAY_FILE, offers),
                (EXIT_FILE, LAND_AT_ONCE),
                (CHANGE_PATH, LAND_AT_ONCE),
                (b".temper/charters/chat.md", CHARTER_WORDS),
            ],
            false,
        );
        let allocated = world.root.deployment().tasks;
        assert_eq!(
            accept(&mut world, 183, chat, 1),
            ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
                task: chat,
                offer: 1,
                reason: LandRefusal::WayNotExit { way: OLD_HAND.into(), exits: Box::new([exit.into()]), again: None },
            })
        );
        assert_eq!(world.root.deployment().tasks, allocated);
        assert_eq!(copy(&world, chat).next_offer, 2);
        assert_eq!(copy(&world, chat).offer(1), Some(&old));
        world.close();
    }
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

pub(super) fn refuse_finish(world: &mut World) {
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

fn handover_with_question() -> (World, u64, u64, engine::Assignment, u64) {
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
fn the_handover_producers_question_waits_with_the_chat_for_its_person() {
    let (mut world, chat, change, _, message) = handover_with_question();
    let needs =
        jig_domain_core::test_access::core(world.root.test_engine()).people.inbox_needs(1).expect("person's inbox");
    assert!(needs.iter().any(|entry| entry.task == chat && entry.kind == (people::EntryKind::Question { message })));
    let view = world.party_copy(PROJECT, chat).expect("chat copy");
    let [work] = view.started.as_ref() else { panic!("one handover") };
    assert_eq!(work.state.as_ref(), b"asks you");
    assert_eq!(work.title, task_header(&mut world, change).0);
    assert_eq!(
        work.questions.as_ref(),
        &[forge_top::CopyWorkQuestion { task: change, number: message, suggestion: None }]
    );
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

#[test]
#[expect(clippy::too_many_lines, reason = "One world story follows the handover through close, answer and landing.")]
fn task_cancel_keeps_the_handover_and_its_question_until_it_lands() {
    use crate::forge_routes::{goal_landing, questions};
    let (mut world, chat, change, producer, question) = handover_with_question();
    crate::forge_routes::park_after_turn(&mut world, &producer, None, 0);
    world.until(Until::Ready);
    let before = live_task(&world, change);
    assert_eq!(before.requester, tasks::Party::Task(chat));
    let (numbers, funder) = (before.numbers, before.funder);
    let chat_number = chat.to_string();
    let args = close_args(chat_number.as_bytes());
    let printed = tier_task_show::call(&mut world, &args, false, ctl_act);
    assert_eq!(printed.status, 0, "{printed:?}");

    let after = live_task(&world, change);
    assert_eq!(
        (after.requester, after.root, after.numbers, after.funder),
        (tasks::Party::Person(1), change, numbers, funder)
    );
    let needs =
        jig_domain_core::test_access::core(world.root.test_engine()).people.inbox_needs(1).expect("person's inbox");
    assert!(
        needs
            .iter()
            .any(|entry| entry.task == change && entry.kind == (people::EntryKind::Question { message: question }))
    );
    assert!(
        !needs
            .iter()
            .any(|entry| entry.task == chat && entry.kind == (people::EntryKind::Question { message: question }))
    );

    // The scripted worker returns the last chat run's terminal after cancellation.
    if let Some(run) = world.assigned.iter().rev().find(|run| run.task == chat).cloned() {
        goal_landing::finish_run(&mut world, &run, tasks::TaskResult::Report { words: b"Done".as_slice().into() });
    }
    let copy_ref = format!("temper/{chat}/p{chat}");
    let offer_ref = format!("temper/{chat}/o{chat}");
    for _ in 0..BOUND {
        if goal_landing::ended(&world, chat).is_some()
            && !world.store.rows.contains_key(&Key::Forge(forge_top::Key::Copy(chat)))
        {
            break;
        }
        world.tick();
    }
    assert!(matches!(
        goal_landing::ended(&world, chat).expect("chat ended").phase,
        tasks::Phase::Ended(tasks::Ending::Cancelled { .. })
    ));
    assert_eq!(world.fake.branch(REPO_PATH, copy_ref.as_bytes()), None);
    assert_eq!(world.fake.branch(REPO_PATH, offer_ref.as_bytes()), None);
    let printed = tier_task_show::call(&mut world, &args, false, ctl_act);
    assert_eq!(printed.status, 2, "fresh ctl cannot rebuild the compound: {printed:?}");
    assert_eq!(printed.stderr.as_ref(), format!("task {chat} has ended: cancelled\n").as_bytes());

    let task = change.to_string();
    let message = question.to_string();
    let printed = tier_task_show::call(
        &mut world,
        &[b"task", b"answer", task.as_bytes(), message.as_bytes(), b"Keep the new behaviour"],
        false,
        ctl_act,
    );
    assert_eq!(printed.status, 0, "{printed:?}");
    questions::wait_answer(&mut world, producer.task, change);
    assert!(
        questions::replies(&world, producer.task, change)
            .iter()
            .any(|word| word.words.as_ref() == b"Keep the new behaviour")
    );
    world.until(Until::Ready);
    let resumed = questions::next_producer(&mut world, change);
    assert!(resumed.attempt > producer.attempt, "the answer wakes the parked producer");
    assert!(resumed.messages.iter().any(|word| word.words.as_ref() == b"Keep the new behaviour"));
    let writable = &resumed.workspace.repositories[0];
    let branch = writable.push.as_deref().expect("handover producer's branch");
    let base = world.fake.branch(REPO_PATH, b"main").expect("main");
    let head = world.worker_commit(base, b"file", b"Keep the new behaviour");
    world.run_push(&resumed, branch, head, 1);
    let tasks::Contract::Change { connector, kind, .. } = live_task(&world, resumed.task).contract else {
        panic!("handover producer has a change contract")
    };
    let read = resumed.messages.last().map(|word| word.number);
    world.send(protocol::turn(CHANNEL, resumed.task, resumed.attempt, 1, 5, read, b"Pushed the requested change"));
    world.until(Until::Ready);
    let result = tasks::TaskResult::Change {
        title: tasks::ChangeTitle::new(b"Keep the new behaviour".as_slice().into()),
        connector,
        kind,
        resource: writable.tag,
        words: b"Pushed".as_slice().into(),
    };
    let mut finished = world.protocol.answer(
        CHANNEL,
        resumed.task,
        resumed.attempt,
        5,
        tasks::End::Finished { result, cancel_delegates: false },
        engine::Parts {
            pushed: Box::new([forge_top::Pushed { tag: writable.tag, commit: translate::commit(head), checked: true }]),
            ..engine::Parts::none()
        },
    );
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut finished
    else {
        panic!("worker terminal")
    };
    answer.read = read.map(Token::new);
    answer.turns = 1;
    world.send(finished);
    world.drain_cut();
    assert!(
        goal_landing::ended(&world, resumed.task).is_some(),
        "producer's finish: live={:?}, decision={:?}",
        jig_domain_core::test_access::core(world.root.test_engine()).tasks.task(resumed.task).map(|row| (
            &row.phase,
            &row.questions,
            &row.inbox
        )),
        world.store.change(change).map(|row| row.change.state),
    );
    goal_landing::status(&mut world, head, raw::Check::Passed);
    goal_landing::await_landed(&mut world, change);
    world.close();
}

const CHAT_PERSON: u64 = 1;
const PERSON_ANSWER: &[u8] = b"Keep the new behaviour";

pub(super) fn close_handover(world: &mut World, chat: u64) {
    let chat_number = chat.to_string();
    let printed = tier_task_show::call(world, &close_args(chat_number.as_bytes()), false, ctl_act);
    assert_eq!(printed.status, 0, "{printed:?}");
}

fn wait_person_question(world: &mut World, change: u64) -> u64 {
    for _ in 0..BOUND {
        for &child in &live_task(world, change).delegates {
            if let tasks::Executor::Person(_) = live_task(world, child).executor() {
                return child;
            }
        }
        world.tick();
    }
    panic!("no person task for change {change}: {:?}", world.store.change(change));
}

fn closed_handover_question() -> (World, u64, u64, u64, u64) {
    let (mut world, chat, change, producer) = handover_with_questions_up();
    close_handover(&mut world, chat);
    let number = world.producer_question(&producer, 1, IMPLEMENTATION_QUESTION);
    let person_task = wait_person_question(&mut world, change);
    (world, change, producer.task, number, person_task)
}

fn assert_person_answer(mut world: World, producer: u64, change: u64, question: u64, expected: &[u8]) {
    use crate::forge_routes::questions;
    questions::wait_answer(&mut world, producer, change);
    let answers = questions::replies(&world, producer, change);
    assert!(
        answers
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Answer { question } && word.words.as_ref() == expected),
        "answers to the producer: {answers:?}"
    );
    world.close();
}

#[test]
fn a_closed_chats_handover_asks_its_person_by_a_person_task() {
    let (mut world, change, producer, question, person_task) = closed_handover_question();
    let row = live_task(&world, person_task);
    assert_eq!(row.requester, tasks::Party::Task(change));
    assert_eq!(row.executor(), tasks::Executor::Person(tasks::PersonAddress::Person(CHAT_PERSON)));
    let words = str::from_utf8(IMPLEMENTATION_QUESTION).expect("question fixture");
    assert_eq!(row.spec.words.as_ref(), format!("Change {change} asks (question {question}): {words}").as_bytes());
    let intent = people::PartyIntent::one(
        ApplicationScope::Project(PROJECT),
        Op::AnswerPerson {
            task: person_task,
            revision: row.revisions.person,
            result: people::PersonResult::Report { words: PERSON_ANSWER.into() },
        },
    );
    let outcome = party_act(&mut world, [185; 16], intent);
    assert!(!matches!(outcome, people::Outcome::Refused(_)), "{outcome:?}");
    assert_person_answer(world, producer, change, question, PERSON_ANSWER);
}

#[test]
fn a_closed_chats_handover_answers_no_answer_when_its_person_task_is_cancelled() {
    let (mut world, change, producer, question, person_task) = closed_handover_question();
    world.drain_cut();
    world.restart_same();
    world.sign_in();
    let intent = people::PartyIntent::one(
        ApplicationScope::Project(PROJECT),
        Op::Cancel { task: person_task, reason: b"No answer".as_slice().into(), grace: None },
    );
    let outcome = party_act(&mut world, [185; 16], intent);
    assert!(!matches!(outcome, people::Outcome::Refused(_)), "{outcome:?}");
    assert_person_answer(world, producer, change, question, b"The change's person gave no answer.");
}

#[test]
fn a_question_queued_before_close_asks_its_person_when_its_turn_comes() {
    use temper_engine_domain_forge_change::Stands;
    const QUEUED: &str = "What should the test cover?";
    let (mut world, chat, change, producer, passed) = handover_with_question();
    let queued = world.producer_question(&producer, 2, QUEUED.as_bytes());
    for _ in 0..BOUND {
        if world.store.change(change).is_some_and(|row| row.questions.open.len() == 2) && world.store.pending.is_empty()
        {
            break;
        }
        world.tick();
    }
    let row = world.store.change(change).expect("hand-over change");
    let [first, second] = &*row.questions.open else { panic!("two taken questions: {:?}", row.questions.open) };
    assert_eq!(first.stands, Stands::Asked);
    assert_eq!((second.number, &second.stands), (queued, &Stands::Taken));
    close_handover(&mut world, chat);
    let task = change.to_string();
    let message = passed.to_string();
    let printed = tier_task_show::call(
        &mut world,
        &[b"task", b"answer", task.as_bytes(), message.as_bytes(), PERSON_ANSWER],
        false,
        ctl_act,
    );
    assert_eq!(printed.status, 0, "{printed:?}");
    let person_task = wait_person_question(&mut world, change);
    assert_eq!(
        live_task(&world, person_task).spec.words.as_ref(),
        format!("Change {change} asks (question {queued}): {QUEUED}").as_bytes(),
    );
    world.close();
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
    let mut world = method_world(
        world,
        &[
            (WAY_FILE, project),
            (b".temper/charters/chat.md", CHAT_CHARTER_WORDS),
            (CHARTER, CHARTER_WORDS),
            (CHANGE_PATH, method),
        ],
    );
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

fn wait_producer(world: &mut World, change: u64) -> engine::Assignment {
    for _ in 0..BOUND {
        if let Some((task, _)) = world.store.change(change).and_then(|row| row.delegate) {
            return first_turn(world, task);
        }
        world.tick();
    }
    panic!("handover placed its producer");
}

fn next_chat(world: &mut World, chat: u64, after: u64) -> engine::Assignment {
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

pub(super) fn person_answers(world: &mut World, chat: u64, question: u64) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(200)),
                sign_in: world.signed_in.expect("owner"),
                key: [200; 16],
            },
            ApplicationScope::Project(PROJECT),
            Op::Message {
                task: chat,
                kind: MessageKind::Answer { question },
                words: b"Person chose".as_slice().into(),
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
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
    let errors = world.call_errors.len();
    crate::forge_routes::questions::call(
        &mut world,
        &chat,
        202,
        engine::Tool::Message {
            target: change,
            form: engine::MessageForm::Answer { question },
            words: b"Not through message".as_slice().into(),
        },
    );
    let expected =
        format!("Task {change} has no question open to you; read_task on task {change} shows its questions.");
    assert_eq!(world.call_errors.len(), errors + 1);
    assert_eq!(world.call_errors[errors].text.as_ref(), expected.as_bytes());
    assert_eq!(question_needs(&world, question), [chat.task]);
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
    assert!(row.suggestion.is_none());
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
fn a_copy_read_counts_the_two_questions_the_chat_answered() {
    let AskingHandover { mut world, chat, producer, change, question, .. } =
        asking_handover("decide", Class::Decide, Always::Neither, false, 8);
    let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
    decided::assert_feedback(
        &answer,
        &format!("Decided: your answer Small went to task {change}'s question {question}."),
        false,
    );
    world.producer_question(&producer, 2, b"Can we make the same choice for the tests?");
    let next = open_question(&mut world, chat.task, change);
    assert_ne!(question, next);
    let answer = world.scripted_call(&chat, 202, decided::question_tool(next));
    decided::assert_feedback(
        &answer,
        &format!("Decided: your answer Small went to task {change}'s question {next}."),
        false,
    );
    let view = world.party_copy(PROJECT, chat.task).expect("chat copy");
    let [work] = view.started.as_ref() else { panic!("one handover") };
    assert_eq!(work.answered, 2);
    assert!(work.questions.is_empty());
    world.close();
}

#[test]
fn a_copy_chat_keeps_its_suggestion_and_does_not_judge_an_open_question_twice() {
    let AskingHandover { mut world, chat, change, question, .. } =
        asking_handover("must-ask", Class::Decide, Always::Neither, false, 8);
    let answer = world.scripted_call(&chat, 201, decided::question_tool(question + 1));
    decided::assert_feedback(&answer, &format!("answers: question {} is not open in your inbox", question + 1), true);
    assert_eq!(decided::rows(&world), []);
    assert_eq!(question_needs(&world, question), [chat.task], "a refused call leaves the question open");
    let tool = decided::question_tool(question);
    let answer = world.scripted_call(&chat, 202, tool.clone());
    decided::assert_feedback(
        &answer,
        &format!(
            "Ask: implementation asks your person, whatever their dial. Your suggestion Small waits beside question {question} for your person."
        ),
        false,
    );
    let [row] = decided::rows(&world).try_into().expect("one suggestion");
    let engine::Tool::Decided(input) = tool.clone() else { panic!("decided call") };
    assert_eq!(row.answered, Some(forge_top::DecisionAnswer { asker: change, question, head: None }));
    assert_eq!(
        row.suggestion,
        Some(forge_top::Suggestion { options: input.options, took: input.took, why: input.why })
    );
    assert_eq!(row.took, None);
    assert_eq!(
        jig_domain_core::test_access::core(world.root.test_engine()).people.question_person(chat.task, question),
        Some(1)
    );
    let view = world.party_copy(PROJECT, chat.task).expect("chat copy");
    let [work] = view.started.as_ref() else { panic!("one handover") };
    assert_eq!(work.answered, 0, "a suggestion did not answer the question");
    assert_eq!(
        work.questions.as_ref(),
        &[forge_top::CopyWorkQuestion {
            task: change,
            number: question,
            suggestion: Some(forge_top::CopyWorkSuggestion {
                took: b"Small".as_slice().into(),
                why: b"Fits the design".as_slice().into()
            }),
        }]
    );
    let answer = world.scripted_call(&chat, 203, tool.clone());
    decided::assert_feedback(&answer, &format!("answers: question {question} was judged by your call already"), true);
    assert_eq!(decided::rows(&world), std::slice::from_ref(&row));
    person_answers(&mut world, chat.task, question);
    let answer = world.scripted_call(&chat, 204, tool);
    decided::assert_feedback(&answer, &format!("answers: question {question} is not open in your inbox"), true);
    assert_eq!(decided::rows(&world), [row]);
    let view = world.party_copy(PROJECT, chat.task).expect("chat copy");
    assert!(view.started[0].questions.is_empty(), "the kept suggestion leaves with the question");
    world.close();
}

#[test]
fn always_in_either_tasks_words_lifts_the_askers_classes() {
    for always in [Always::Chat, Always::Asker] {
        let AskingHandover { mut world, chat, question, .. } =
            asking_handover("decide", Class::Decide, always, false, 8);
        let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
        assert!(
            matches!(answer, engine::CallAnswer::Decided { reach: Some(reach), .. } if reach.reason == Reason::Always)
        );
        decided::assert_feedback(
            &answer,
            &format!(
                "Ask: your words say Asks: always. Your suggestion Small waits beside question {question} for your person."
            ),
            false,
        );
        world.close();
    }
}

#[test]
fn a_person_who_answers_first_leaves_the_late_decided_row_without_another_answer() {
    let AskingHandover { mut world, chat, change, question, .. } =
        asking_handover("decide", Class::Decide, Always::Neither, false, 8);
    person_answers(&mut world, chat.task, question);
    world.scripted_read_inbox(&chat);
    let tool = decided::question_tool(question);
    let engine::Tool::Decided(call) = tool.clone() else { panic!("decided call") };
    let completion = live_task(&world, chat.task).turn() + 1;
    // Resume at the forge boundary: the question passed the root's open check before the person answered.
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Decided {
        to: ReplyTo::new(Token::new(201)),
        key: forge_top::NamedCall { task: chat.task, attempt: chat.attempt, completion, position: 1 },
        party: 1,
        project: PROJECT,
        task: chat.task,
        always: false,
        work_classes: None,
        answered: Some(forge_top::DecisionAnswer { asker: change, question, head: None }),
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
        Some(tasks::QuestionAnswerer::Person(1))
    );
    world.close();
}

#[test]
fn a_question_without_a_started_offer_is_not_of_the_chats_work() {
    let AskingHandover { mut world, chat, change, question, .. } =
        asking_handover("decide", Class::Decide, Always::Neither, false, 8);
    // Restore a copy alongside a delegated question not backed by any accepted offer.
    let mut detached = copy(&world, chat.task).clone();
    let offer = detached.mutable_offer(1).expect("hand-over offer");
    assert_eq!(offer.state, State::Started { task: change });
    offer.state = State::Retired;
    world
        .store
        .seed(Box::new([Record::Forge { row: Box::new(forge_top::Stored::Copy(Box::new(detached))) }]), Box::new([]));
    world.restart_same();
    world.until(Until::Ready);
    assert_eq!(open_question(&mut world, chat.task, change), question);
    let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
    decided::assert_feedback(&answer, &format!("answers: question {question} is not from your work"), true);
    assert_eq!(decided::rows(&world), []);
    assert_eq!(question_needs(&world, question), [chat.task], "a refused call leaves the question open");
    world.close();
}

#[test]
fn a_full_list_does_not_reply_or_keep_a_suggestion_for_the_next_question() {
    let AskingHandover { mut world, chat, change, producer, question, .. } =
        asking_handover("decide", Class::MustAsk, Always::Neither, false, 1);
    let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
    assert!(matches!(
        answer,
        engine::CallAnswer::Decided { feedback: Some(forge_top::DecidedFeedback::Answered { .. }), .. }
    ));
    let [row] = decided::rows(&world).try_into().expect("one kept decision");
    world.producer_question(&producer, 2, b"Which test covers it?");
    let next = open_question(&mut world, chat.task, change);
    assert_ne!(next, question);
    assert_eq!(question_needs(&world, next), [chat.task]);
    let answer = world.scripted_call(&chat, 202, decided::question_tool(next));
    assert_eq!(
        answer,
        engine::CallAnswer::Decided {
            took: None,
            feedback: None,
            reach: Some(decided::reach(Kind::Implementation, Class::Decide, false)),
        }
    );
    let rendered = temper_engine_smith::answer_for_decided(&answer, engine::AskHow::None);
    assert!(
        String::from_utf8_lossy(rendered.text())
            .starts_with("Not decided: your person's decided list is full for today.")
    );
    assert_eq!(decided::rows(&world), [row]);
    assert_eq!(question_needs(&world, next), [chat.task]);
    let copy = world.party_copy(PROJECT, chat.task).expect("chat copy");
    let [asked] = copy.started[0].questions.as_ref() else { panic!("one question: {copy:?}") };
    assert_eq!(asked.number, next);
    assert!(asked.suggestion.is_none());
    world.close();
}

#[test]
fn the_stock_copy_chats_message_grant_admits_only_the_answers_form() {
    let mut world = world();
    let (_, run) = chat(&mut world);
    assert_eq!(run.charter, 17);
    let ordinary = world.scripted_call(&run, 200, decided::tool(Kind::Implementation));
    assert!(
        matches!(ordinary, engine::CallAnswer::ToolDenied { .. }),
        "Message grants only the answers form: {ordinary:?}"
    );
    let linked = world.scripted_call(&run, 201, decided::question_tool(1));
    decided::assert_feedback(&linked, "answers: question 1 is not open in your inbox", true);
    assert_eq!(decided::rows(&world), []);
    world.close();
}
