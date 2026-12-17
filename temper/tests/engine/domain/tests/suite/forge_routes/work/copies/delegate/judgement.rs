//! The change walk on the two dials and its copy chat's question judgements.
use super::*;

const PROJECT_WAYS: &[u8] = br"
offer = ['change']
[defaults]
questions = 'up'

[[defaults.sets]]
name = 'budgets'
patterns = ['tools/tiers/budgets.toml']
reaches = 'must-ask'

[[defaults.sets]]
name = 'code-rules'
patterns = ['AGENTS.md', 'DESIGN.md', '*/AGENTS.md', 'skein/docs/foundation/**']
reaches = 'must-ask'

[[defaults.sets]]
name = 'schemas'
patterns = ['*/crates/*/schema/**']
reaches = 'ask'
";

fn dependency(answers: Option<u64>) -> engine::Tool {
    let engine::Tool::Decided(mut call) = decided::tool(Kind::Dependency) else { unreachable!("decided call") };
    call.question = b"Which dependency should we add?".as_slice().into();
    call.options = Box::new([b"crc32fast".as_slice().into(), b"None".as_slice().into()]);
    call.paths =
        Box::new([b"temper/crates/temper-store/Cargo.toml".as_slice().into(), b"Cargo.lock".as_slice().into()]);
    call.answers = answers;
    engine::Tool::Decided(call)
}

fn change_walk() -> (World, engine::Assignment, u64, engine::Assignment) {
    let method = [b"takes = ['words']\n".as_slice(), GIVE].concat();
    start_handover(PROJECT_WAYS, &method, Always::Neither, 8)
}

pub(super) fn remember_card(world: &World, chat: u64, card: u64) -> Option<forge_top::ChatCard> {
    let Record::Forge { row } = world.store.rows.get(&engine::Key::Forge(forge_top::Key::ChatCard { chat, card }))?
    else {
        unreachable!("forge key")
    };
    let forge_top::Stored::ChatCard(row) = row.as_ref() else { unreachable!("card key") };
    Some(*row)
}

pub(in crate::forge_routes::work::copies) fn card_from(answer: &engine::CallAnswer, question: u64) -> u64 {
    let engine::CallAnswer::Decided {
        took: None,
        feedback: Some(forge_top::DecidedFeedback::Carded { question: asked, task }),
        ..
    } = answer
    else {
        panic!("carded: {answer:?}")
    };
    assert_eq!(*asked, question);
    *task
}

fn assert_one_card_need(world: &World, card: u64) {
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let needs: Vec<_> =
        core.people.inbox_needs(1).expect("inbox").iter().map(|entry| (entry.task, entry.kind)).collect();
    assert_eq!(needs, [(card, people::EntryKind::PersonTask)]);
}

fn chat_dependency(question: u64) -> engine::Tool {
    let engine::Tool::Decided(mut call) = dependency(Some(question)) else { unreachable!("decided") };
    call.question = b"Add crc32fast\r\nas a dependency?".as_slice().into();
    call.options = Box::new([b"Write\nour own".as_slice().into(), b"Add crc32fast".as_slice().into()]);
    call.took = 1;
    call.why = b"It is small and maintained.\nChoice: This line is context.".as_slice().into();
    engine::Tool::Decided(call)
}

fn dependency_question(
    world: &mut World,
    first: &engine::Assignment,
    change: u64,
    builder: &engine::Assignment,
) -> (engine::Assignment, u64) {
    world.producer_question(builder, 2, b"Can I add crc32fast?\n\nOur patch needs a checksum.");
    let chat = next_chat(world, first.task, first.attempt);
    let question = open_question(world, chat.task, change);
    assert_eq!(question_needs(world, question), [] as [u64; 0]);
    (chat, question)
}

/// Kept beside the kit's `a_dependency_question_reaches_the_person_and_their_answer_lands_the_change`: this
/// one's point is the copy chat (`decided` naming the question, the chat copy's states, the card record),
/// where the port uses a goal.
#[test]
fn on_as_set_the_chat_asks_by_a_card_and_answers_its_builder() {
    let (mut world, first, change, builder) = change_walk();
    let answer = world.scripted_call(&builder, 1, dependency(None));
    let reach = decided::reach(Kind::Dependency, Class::Ask, false);
    assert_eq!(answer, engine::CallAnswer::Decided { took: None, reach: Some(reach), feedback: None });
    let [asked] = decided::rows(&world).try_into().expect("builder's asked row");
    assert_eq!((asked.task, asked.party, asked.took), (builder.task, 1, None));
    assert_eq!(asked.reach.reason, Reason::Kind);

    let (chat, question) = dependency_question(&mut world, &first, change, &builder);
    let before = world.party_copy(PROJECT, chat.task).expect("chat copy");
    assert!(before.started[0].questions.is_empty());
    let answer = world.scripted_call(&chat, 201, chat_dependency(question));
    let card = card_from(&answer, question);
    decided::assert_feedback(
        &answer,
        &format!(
            "Ask: dependency asks your person unless their dial is hands-off. Your question waits for your person as task {card}; once they answer, answer question {question} with `message`, in the answer form."
        ),
        false,
    );
    let kept = forge_top::ChatCard { chat: chat.task, card, asker: change, question, reach };
    assert_eq!(remember_card(&world, chat.task, card), Some(kept));
    assert_one_card_need(&world, card);
    assert_eq!(live_task(&world, card).spec.words.as_ref(), b"Add crc32fast as a dependency?\n\nIt is small and maintained.\nChoice: This line is context.\n\nYour work asks: Can I add crc32fast?\n\nChoice: Add crc32fast (recommended)\nChoice: Write our own");
    let [_, row] = decided::rows(&world).try_into().expect("builder and chat asked rows");
    assert_eq!((row.task, row.took), (chat.task, None));
    assert_eq!(row.answered, Some(forge_top::DecisionAnswer { asker: change, question, head: None }));
    assert!(row.options.is_empty());
    assert!(row.why.is_empty());
    let copy = world.party_copy(PROJECT, chat.task).expect("chat copy");
    assert_eq!(copy.started[0].state.as_ref(), b"asks you");
    assert_eq!(
        copy.started[0].questions.as_ref(),
        &[forge_top::CopyWorkQuestion { task: change, number: question, card: Some(card) }]
    );

    park_card_chat(&mut world, &chat);
    answer_card(&mut world, card, people::PersonResult::Report { words: b"Yes, add it".as_slice().into() });
    let next = next_chat(&mut world, chat.task, chat.attempt);
    assert!(next.messages.iter().any(|word| matches!(word.kind, tasks::MessageKind::Result(_))
        && word.from == tasks::Party::Task(card)
        && word.words.as_ref() == b"Yes, add it"));
    assert!(next.messages.iter().any(|word| word.kind == (tasks::MessageKind::DeferralMet { question })));
    assert_eq!(remember_card(&world, chat.task, card), Some(kept), "the open question still owns the record");
    let answer = world.scripted_call(
        &next,
        202,
        engine::Tool::Message {
            target: change,
            form: engine::MessageForm::Answer { question },
            words: b"Add it and keep the lockfile in this patch".as_slice().into(),
        },
    );
    assert!(matches!(answer, engine::CallAnswer::Sent { .. }), "{answer:?}");
    crate::forge_routes::questions::wait_answer(&mut world, builder.task, change);
    let replies = crate::forge_routes::questions::replies(&world, builder.task, change);
    assert!(replies.iter().any(|word| matches!(word.kind, tasks::MessageKind::Answer { .. })
        && word.words.as_ref() == b"Add it and keep the lockfile in this patch"));
    assert!(!replies.iter().any(|word| word.words.as_ref() == b"Yes, add it"));
    assert_eq!(remember_card(&world, chat.task, card), None);
    world.close();
}

#[test]
fn a_card_need_carries_the_askers_path_and_the_chats_reach() {
    use jig_domain_core::documents as d;
    use temper_client_protocol_wire::{self as wire, v1 as w};
    const WATCH: Token = Token::new(0x40b);
    let (mut world, first, change, builder) = change_walk();
    let (chat, question) = dependency_question(&mut world, &first, change, &builder);
    let card = card_from(&world.scripted_call(&chat, 201, chat_dependency(question)), question);
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: WATCH,
        sign_in: world.signed_in.expect("inbox reader"),
        subject: d::Watched::Inbox {
            project: Some(PROJECT),
            parts: skein_lib::List::from_boxed(Box::new([d::PartAsk {
                owner: wire::FORGE,
                kind: wire::NEED_PART,
                version: wire::CLIENT_VERSION,
            }])),
        },
        window: d::Window { rows: 16, after: None },
    }));
    world.drain_cut();
    let (_, d::Document::Inbox(inbox)) =
        world.documents.iter().find(|(watch, _)| *watch == WATCH).expect("inbox watch")
    else {
        panic!("expected inbox document");
    };
    let [need] = inbox.needs.as_slice() else { panic!("one need: {:?}", inbox.needs) };
    assert_eq!(need.object, d::InboxObject::PersonTask);
    assert!(matches!(&need.task, d::TaskLink::Live(chip) if chip.number == card));
    let [d::RowPart::Made(bytes)] = need.parts.as_slice() else { panic!("one made part: {:?}", need.parts) };
    let part = wire::decode_need_part(bytes, &w::CEILINGS).expect("card's need part");
    let reach = decided::reach(Kind::Dependency, Class::Ask, false);
    assert_eq!(
        part.card,
        Some(w::NeedCard { asker: change, question, reach: temper_protocol_reaches::reach_record(&reach) })
    );
    assert_eq!(
        part.path.as_slice(),
        [
            w::NeedNode { task: builder.task, kind: w::NeedNodeKind::Build },
            w::NeedNode { task: change, kind: w::NeedNodeKind::Change },
            w::NeedNode { task: chat.task, kind: w::NeedNodeKind::Chat },
        ]
    );
    assert_eq!(need_read(&mut world, PROJECT, card).as_deref(), Some(&part), "a point read makes the watch’s part");
    assert!(need_read(&mut world, PROJECT, u64::MAX).is_none(), "no such card");
    assert!(need_read(&mut world, PROJECT + 1, card).is_none(), "wrong project");
    super::super::attention::sign_in_other(&mut world);
    assert!(need_read(&mut world, PROJECT, card).is_none(), "the card is inaccessible to this person");
    world.close();
}

fn need_read(world: &mut World, project: u32, task: u64) -> Option<Box<temper_client_protocol_wire::v1::NeedPart>> {
    use jig_domain_core::reads::{Answer, Why};
    const REPLY: ReplyTo = ReplyTo::new(Token::new(0x40c));
    world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
        reply: REPLY,
        sign_in: world.signed_in.expect("reader signed in"),
        scope: ApplicationScope::Project(project),
        query: engine::ForgeRead::Need { project, task },
    }));
    world.oracle_settle();
    if let Some((reply, part)) = world.need_reads.pop() {
        assert_eq!(reply, REPLY);
        Some(part)
    } else {
        let at = world
            .reads
            .iter()
            .position(|(reply, _)| *reply == REPLY)
            .unwrap_or_else(|| panic!("no need-read terminal for task {task} in project {project}"));
        assert_eq!(world.reads.remove(at).1, Answer::None(Why::Unknown));
        None
    }
}

pub(super) fn park_card_chat(world: &mut World, chat: &engine::Assignment) {
    let mut event =
        world.protocol.answer(CHANNEL, chat.task, chat.attempt, 0, tasks::End::Parked, engine::Parts::none());
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("worker answer")
    };
    answer.turns = live_task(world, chat.task).turn();
    world.send(event);
    world.drain_cut();
    assert_eq!(live_task(world, chat.task).phase, tasks::Phase::Active(tasks::Active::Idle));
}

pub(in crate::forge_routes::work::copies) fn answer_card(world: &mut World, card: u64, result: people::PersonResult) {
    let revision = live_task(world, card).revisions.person;
    let outcome = party_act(
        world,
        [185; 16],
        people::PartyIntent::one(ApplicationScope::Project(PROJECT), Op::AnswerPerson { task: card, revision, result }),
    );
    assert_eq!(outcome, people::Outcome::PersonAnswered { task: card });
    world.drain_cut();
}

#[test]
fn a_full_decision_list_still_makes_one_card_in_the_call_commit_and_at_the_questions_bound() {
    let method = [b"takes = ['words']\n".as_slice(), GIVE].concat();
    let (mut world, first, change, builder) = start_handover(PROJECT_WAYS, &method, Always::Neither, 1);
    world.scripted_call(&builder, 1, dependency(None));
    let [asked] = decided::rows(&world).try_into().expect("full list with builder's row");
    let (chat, question) = dependency_question(&mut world, &first, change, &builder);
    world.scripted_read_inbox(&chat);
    let body = engine::Call {
        completion: live_task(&world, chat.task).turn() + 1,
        position: 1,
        tool: chat_dependency(question),
    };
    let event = world.protocol.call(CHANNEL, chat.task, chat.attempt, 201, body.clone());
    world.send(event);
    let mut made = None;
    for _ in 0..BOUND {
        for (_, writes) in &world.store.pending {
            for write in writes {
                if let engine::Write::Save(Record::Forge { row }) = write
                    && let forge_top::Stored::ChatCard(row) = row.as_ref()
                {
                    assert!(writes.iter().any(|write| matches!(write,
                        engine::Write::Save(Record::Core(core::Record::Tasks(tasks::Stored::Live(card)))) if card.number == row.card)));
                    assert!(writes.iter().any(|write| matches!(write,
                        engine::Write::Save(Record::Core(core::Record::Core(core::CoreRecord::Call(call))))
                        if call.part == (core::CallPart::Carded { asker: change, question, task: row.card }))));
                    assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Forge { row: saved }) if matches!(saved.as_ref(),
                        forge_top::Stored::Call { answer: forge_top::CallPayload::Decided { feedback: Some(forge_top::DecidedFeedback::Carded { task, .. }), .. }, .. } if *task == row.card))));
                    made = Some(*row);
                }
            }
        }
        if made.is_some() {
            break;
        }
        world.tick();
    }
    let kept = made.expect("card, link and answer saved in the call's commit");
    world.drain_cut();
    assert_eq!(
        kept,
        forge_top::ChatCard {
            chat: chat.task,
            card: kept.card,
            asker: change,
            question,
            reach: decided::reach(Kind::Dependency, Class::Ask, false)
        }
    );
    assert_eq!(decided::rows(&world), [asked]);
    world.restart_same();
    world.until(Until::Ready);
    assert_eq!(card_from(&world.scripted_call(&chat, 201, body.tool), question), kept.card);
    let duplicate = world.scripted_call(&chat, 202, chat_dependency(question));
    decided::assert_feedback(
        &duplicate,
        &format!("answers: question {question} was judged by your call already"),
        true,
    );
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let holding = core.tasks.question_holding(change, question).expect("the card holds its question");
    assert_eq!(holding.escalated, Some(tasks::AskedAbove::Task(kept.card)));
    assert_eq!(holding.deferral.as_ref().expect("card's deferral").until, tasks::DeferUntil::Task { task: kept.card });
    assert_one_card_need(&world, kept.card);
    let past = world.env.limits.waits.question.saturating_add(skein_lib::Duration::from_secs(1));
    world.jump(past);
    world.drain_cut();
    assert_one_card_need(&world, kept.card);
    assert_eq!(remember_card(&world, chat.task, kept.card), Some(kept));
    world.close();
}

#[test]
fn on_hands_off_the_builder_decides_a_dependency_for_the_chats_person() {
    let (mut world, chat, change, builder) = change_walk();
    decided::set_dial(&mut world, forge_top::DialPosition::HandsOff);
    let answer = world.scripted_call(&builder, 1, dependency(None));
    assert_eq!(
        answer,
        engine::CallAnswer::Decided {
            took: Some(b"crc32fast".as_slice().into()),
            reach: Some(decided::reach(Kind::Dependency, Class::Ask, true)),
            feedback: None,
        }
    );
    let [row] = decided::rows(&world).try_into().expect("one decision listed");
    assert_eq!((row.task, row.party, row.took), (builder.task, 1, Some(0)));
    assert!(live_task(&world, change).question_lines.is_empty());
    assert!(live_task(&world, chat.task).question_lines.is_empty());
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    assert!(core.people.inbox_needs(1).expect("person's inbox").is_empty());
    world.close();
}

#[test]
fn deciding_answers_the_asker_without_a_need() {
    let AskingHandover { mut world, chat, change, producer, question, .. } =
        asking_handover("decide", Class::Ask, Always::Neither, false, 8);
    assert_eq!(question_needs(&world, question), [] as [u64; 0]);
    let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
    decided::assert_feedback(
        &answer,
        &format!("Decided: your answer Small went to task {change}'s question {question}."),
        false,
    );
    let ticket = jig_domain_core::test_access::core(world.root.test_engine())
        .tasks
        .question_ticket(chat.task, question)
        .expect("settled question");
    assert_eq!(ticket.by, Some(tasks::QuestionAnswerer::Task(chat.task)));
    crate::forge_routes::questions::wait_answer(&mut world, producer.task, change);
    assert!(crate::forge_routes::questions::replies(&world, producer.task, change).iter().any(|word| {
        matches!(word.kind, tasks::MessageKind::Answer { .. }) && word.words.as_ref() == b"Small\n\nFits the design"
    }));
    assert_eq!(question_needs(&world, question), Vec::<u64>::new());
    world.close();
}

#[test]
fn closing_a_copy_cancels_the_card_and_passes_the_original_question_to_its_person() {
    let AskingHandover { mut world, chat, change, question, .. } =
        asking_handover("ask", Class::Ask, Always::Neither, false, 8);
    let card = card_from(&world.scripted_call(&chat, 201, decided::question_tool(question)), question);
    watch_copy(&mut world, chat.task);
    let before = watched_copy(&mut world);
    assert_eq!(before.started.as_slice()[0].questions.as_slice()[0].card, Some(card));
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(183)),
                sign_in: world.signed_in.expect("owner"),
                key: [183; 16],
            },
            ApplicationScope::Project(PROJECT),
            Op::Cancel {
                task: chat.task,
                reason: b"End the chat".as_slice().into(),
                grace: Some(skein_lib::Duration::from_secs(5)),
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    let close = world
        .store
        .pending
        .iter()
        .find_map(|(_, writes)| {
            writes
                .iter()
                .any(|write| {
                    matches!(write,
                        engine::Write::Save(Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
                        if row.number == chat.task && row.grace.is_some()
                    )
                })
                .then_some(writes)
        })
        .expect("the close's commit");
    assert!(
        close.contains(&engine::Write::Erase(engine::Key::Forge(forge_top::Key::ChatCard { chat: chat.task, card })))
    );
    assert!(close.iter().any(|write| matches!(write,
        engine::Write::Save(Record::Core(core::Record::Tasks(tasks::Stored::Ended(row)))) if row.number == card
            && matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. })))));
    world.drain_cut();
    assert!(live_task(&world, chat.task).grace.is_some(), "still in the close's grace");
    assert_eq!(live_task(&world, change).requester, tasks::Party::Task(chat.task));
    assert_eq!(question_needs(&world, question), [change]);
    assert_eq!(remember_card(&world, chat.task, card), None);
    assert_eq!(watched_copy(&mut world).state, temper_client_protocol_wire::v1::CopyState::Closed);
    world.close();
}

// Resume from an admitted judgement that got as far as the forge before the
// holder closed or linked another ask. The root's admission would reject a fresh call.
fn resume_card_judgement(
    world: &mut World,
    chat: &engine::Assignment,
    asker: u64,
    question: u64,
) -> engine::CallAnswer {
    world.scripted_read_inbox(chat);
    let tool = decided::question_tool(question);
    let engine::Tool::Decided(call) = tool.clone() else { unreachable!("decided") };
    let completion = live_task(world, chat.task).turn() + 1;
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Decided {
        to: ReplyTo::new(Token::new(203)),
        key: forge_top::NamedCall { task: chat.task, attempt: chat.attempt, completion, position: 1 },
        party: 1,
        project: PROJECT,
        task: chat.task,
        always: false,
        work_classes: None,
        answering: Some((forge_top::DecisionAnswer { asker, question, head: None }, IMPLEMENTATION_QUESTION.into())),
        call,
    })));
    world.drain_cut();
    world.scripted_call_at(chat, 203, engine::Call { completion, position: 1, tool })
}

#[test]
fn late_card_judgements_keep_jigs_linked_and_closing_refusals() {
    for (closing, why) in [(false, forge_top::CardWhy::Linked), (true, forge_top::CardWhy::Closing)] {
        let AskingHandover { mut world, chat, change, question, .. } =
            asking_handover("must-ask", Class::MustAsk, Always::Neither, false, 8);
        let card = card_from(&world.scripted_call(&chat, 201, decided::question_tool(question)), question);
        if closing {
            let outcome = party_act(
                &mut world,
                [183; 16],
                people::PartyIntent::one(
                    ApplicationScope::Project(PROJECT),
                    Op::Cancel {
                        task: chat.task,
                        reason: b"Close this chat".as_slice().into(),
                        grace: Some(skein_lib::Duration::from_secs(5)),
                    },
                ),
            );
            assert!(!matches!(outcome, people::Outcome::Refused(_)), "{outcome:?}");
        }
        let before = world.root.deployment().tasks;
        let answer = resume_card_judgement(&mut world, &chat, change, question);
        assert_eq!(
            answer,
            engine::CallAnswer::Decided {
                took: None,
                reach: Some(decided::reach(Kind::Implementation, Class::MustAsk, false)),
                feedback: Some(forge_top::DecidedFeedback::Uncarded { question, why }),
            }
        );
        let explanation = if closing {
            "your chat is closing".to_owned()
        } else {
            format!("you have asked above about question {question} already")
        };
        decided::assert_feedback(
            &answer,
            &format!(
                "Ask: implementation asks your person, whatever their dial. No card was made: {explanation}; answer question {question} yourself, or ask your person here."
            ),
            false,
        );
        assert_eq!(world.root.deployment().tasks, before);
        if !closing {
            assert_one_card_need(&world, card);
        }
        world.close();
    }
}
