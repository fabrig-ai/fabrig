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
