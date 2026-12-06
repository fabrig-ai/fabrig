//! The read and watch of a person's live copies (temper/docs/design/domain/copies/following.md, 7).
use super::{attention::sign_in_other, delegate::hearing, *};
use jig_domain_core::reads::Answer;
use jig_protocol_engine_clients::ToApplication;
use temper_client_protocol_wire::{self as client, v1 as c};
use temper_engine_service_vocabulary::{family, forges::Forges};

// The restart oracle allocates its watcher tokens starting at 0x4e33.
const CHATS: Token = Token::new(0x71a);
const READ_CHATS: ReplyTo = ReplyTo::new(Token::new(0x4e35));
const OTHER_PROJECT: u32 = 2;

fn send(world: &mut World, input: ToApplication) {
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        input,
        &Forges::with_capacity(0),
        None,
        &family::Deployment { welcome: false, owned: true, program_login: None, push: None },
        None,
        &c::CEILINGS,
    )
    .expect("a chats request reaches the root");
    world.send(event);
}

#[track_caller]
fn read(world: &mut World, project: Option<u32>) -> Option<c::Chats> {
    send(
        world,
        ToApplication::Read {
            reply: READ_CHATS,
            sign_in: world.signed_in.expect("chats reader"),
            family: client::FORGE,
            version: client::CLIENT_VERSION,
            record: client::reading(&c::Reading { read: c::Read::Chats(c::ChatsRead { project }) }),
            scope: ApplicationScope::Deployment, // The request does not choose the read's scope.
            window: core::documents::Window { rows: 0, after: None },
        },
    );
    for _ in 0..BOUND {
        if let Some(index) = world.chats_reads.iter().position(|(reply, _)| *reply == READ_CHATS) {
            let (_, answer) = world.chats_reads.remove(index);
            let bytes = family::forge_read(engine::ForgeReadAnswer::Chats(answer), b"", &c::CEILINGS)
                .expect("encode the chats read");
            return Some(client::decode_chats(&bytes, &c::CEILINGS).expect("decode the chats read"));
        }
        if let Some(index) = world.reads.iter().position(|(reply, _)| *reply == READ_CHATS) {
            assert_eq!(world.reads.remove(index).1, Answer::None(core::reads::Why::Unknown));
            return None;
        }
        world.tick();
    }
    panic!("chats read did not return");
}

fn watch(world: &mut World, project: Option<u32>) {
    send(
        world,
        ToApplication::Watch {
            watcher: CHATS,
            sign_in: world.signed_in.expect("chats watcher"),
            family: client::FORGE,
            version: client::CLIENT_VERSION,
            record: client::watching(&c::Watching { watch: c::Watch::Chats(c::ChatsSubject { project }) }),
            scope: ApplicationScope::Deployment,
            window: core::documents::Window { rows: 0, after: None },
        },
    );
}

#[track_caller]
fn watched(world: &mut World, check: impl Fn(&c::Chats) -> bool) -> c::Chats {
    for _ in 0..BOUND {
        if let Some(index) = world.oracle_documents.iter().position(|(watch, _)| *watch == CHATS) {
            let (_, document) = world.oracle_documents.remove(index);
            world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: CHATS }));
            let bytes =
                family::document(document, &Forges::with_capacity(0), &c::CEILINGS).expect("encode watched chats");
            let chats = client::decode_chats(&bytes, &c::CEILINGS).expect("decode watched chats");
            if check(&chats) {
                return chats;
            }
        }
        world.tick();
    }
    panic!("matching chats delivery missing");
}

fn unwatch(world: &mut World) {
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: CHATS }));
    world.oracle_settle();
    world.oracle_documents.retain(|(watch, _)| *watch != CHATS);
}

fn numbers(chats: &c::Chats) -> Vec<(u64, u32)> {
    chats.rows.iter().map(|row| (row.chat, row.project)).collect()
}

fn second_home(world: &mut World) {
    let token = Token::new(175);
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: ApplicationScope::Project(OTHER_PROJECT),
        reply_to: ReplyTo::new(token),
        sign_in: world.signed_in.expect("owner of both projects"),
        key: [175; 16],
        digest: [175; 32],
        carried: None,
        request: Application::Forge(forge_top::Ask::Adopt(forge_top::Adoption {
            project: OTHER_PROJECT,
            home: true,
            forge: 1,
            host: b"forge.example".as_slice().into(),
            owner: b"org".as_slice().into(),
            name: b"lib".as_slice().into(),
            prefix: b"temper/".as_slice().into(),
            role: forge_top::Role::Owned,
            landing: b"main".as_slice().into(),
            ci: true,
            checks: Box::new([]),
        })),
    }));
    for _ in 0..BOUND {
        if world.root.project_temper_revision(OTHER_PROJECT).is_some_and(|row| row.number > 0) {
            return;
        }
        world.tick();
    }
    panic!("project two's home not read: {:?}", world.adopted);
}

fn start_here(world: &mut World, key: u8, project: u32, title: &[u8]) -> u64 {
    let call = StartChat { project, words: title.into(), ..chat_request() };
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: ApplicationScope::Project(project),
        reply_to: ReplyTo::new(Token::new(u64::from(key))),
        sign_in: world.signed_in.expect("person starting a chat"),
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: Application::StartChat(Box::new(call)),
    }));
    for _ in 0..BOUND {
        let answers = world.work_answers.as_ref().expect("recording work answers");
        if let Some((_, answer)) = answers.iter().find(|(to, _)| to.raw() == u64::from(key)) {
            return started(answer.clone(), b"chat").0;
        }
        world.tick();
    }
    panic!("chat start did not return");
}

fn words(world: &mut World, key: u8, project: u32, chat: u64) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: world.signed_in.expect("person sending words"),
                key: [key; 16],
            },
            ApplicationScope::Project(project),
            Op::Message { task: chat, words: b"Latest words".as_slice().into(), kind: MessageKind::Words },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.oracle_settle();
}

#[test]
fn chats_read_and_watch_order_rows_by_activity_across_projects() {
    use temper_engine_domain_world::forge_routes::{StoryLimits, box_limits};
    let mut world = World::configured_stock_limits_with(
        &goal_branch::stock_defaults(),
        &stock::box_model(),
        &box_limits(),
        StoryLimits { across: true, forge_branches: Some(8), ..StoryLimits::default() },
    )
    .with_second_project();
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    let mut world = adopted(world);
    second_home(&mut world);
    host_stock(&mut world);
    let a = start_here(&mut world, 181, PROJECT, b"First chat");
    first_turn(&mut world, a);
    let b = start_here(&mut world, 182, OTHER_PROJECT, b"Second chat");
    first_turn(&mut world, b);
    words(&mut world, 183, OTHER_PROJECT, b);
    jump(&mut world, 1);
    words(&mut world, 184, PROJECT, a);

    world.drain_cut();
    let chats = read(&mut world, None).expect("read all chats");
    let first = [(a, PROJECT), (b, OTHER_PROJECT)];
    let second = [(b, OTHER_PROJECT), (a, PROJECT)];
    assert_eq!(numbers(&chats), first);
    assert!(!chats.cut);
    assert!(chats.rows.iter().all(|row| !row.cut));
    watch(&mut world, None);
    assert_eq!(watched(&mut world, |_| true), chats);

    jump(&mut world, 1);
    words(&mut world, 185, OTHER_PROJECT, b);
    let moved = watched(&mut world, |chats| numbers(chats) == second);
    assert_eq!(read(&mut world, None).unwrap(), moved);
    unwatch(&mut world);
    let project_chats = read(&mut world, Some(OTHER_PROJECT)).expect("project two chats");
    assert_eq!(numbers(&project_chats), [(b, OTHER_PROJECT)]);
    watch(&mut world, Some(OTHER_PROJECT));
    assert_eq!(watched(&mut world, |_| true), project_chats);
    world.close();
}

#[track_caller]
fn copy_answer(world: &mut World, chat: u64) -> c::CopyAnswer {
    let copy = world.party_copy(PROJECT, chat).expect("read copy at the same moment");
    let bytes = family::forge_read(engine::ForgeReadAnswer::Copy(Some(copy)), b"", &c::CEILINGS).expect("encode copy");
    client::decode_copy_answer(&bytes, &c::CEILINGS).expect("decode copy")
}

#[track_caller]
fn only_chat(chats: &c::Chats) -> &c::ChatRow {
    let [row] = chats.rows.as_slice() else { panic!("one chat: {chats:?}") };
    row
}

#[test]
fn chats_read_uses_the_chat_task_header_and_its_own_change() {
    let milestone::Offered { mut world, call, .. } = milestone::offered(true);
    let chat = call.task;
    let chats = read(&mut world, None).unwrap();
    let row = only_chat(&chats);
    let (title, last_activity) = task_header(&mut world, chat);
    let copy_view = copy_answer(&mut world, chat);
    assert_eq!((row.chat, row.project), (chat, PROJECT));
    assert_eq!((row.title.as_ref(), row.last_activity), (title.as_ref(), last_activity));
    assert_eq!(row.state, copy_view.state);
    assert_eq!(row.change, copy_view.change);
    let link = copy(&world, chat).change.expect("chat's own change");
    let change = row.change.as_ref().expect("change shown");
    assert_eq!(change.task, link.task);
    assert!(!change.state.is_empty());
    world.close();
}

#[test]
fn chats_read_uses_the_copy_joins_goal_title_and_open_red() {
    const KEY: &[u8] = b"missing-tests";
    let (mut world, chat, goal) = hearing::accepted_goal();
    hearing::red(
        &mut world,
        &goal,
        1,
        engine::RedCall::Record { key: KEY.into(), at: Box::new([0xab; 20]), why: b"The tests fail".as_slice().into() },
    );
    let chats = read(&mut world, None).unwrap();
    let row = only_chat(&chats);
    let [work] = row.started.as_slice() else { panic!("one goal: {row:?}") };
    assert_eq!(row.started, copy_answer(&mut world, chat).started);
    assert_eq!(work.task, goal.task);
    let (title, _) = task_header(&mut world, goal.task);
    assert!(!title.is_empty());
    assert_eq!(work.title, title);
    assert_eq!(work.reds.as_slice(), [c::CopyWorkRed { goal: goal.task, key: KEY.into() }]);
    world.close();
}

#[test]
fn chats_watch_delivers_the_milestones_newly_landed_goal() {
    let milestone::Offered { mut world, call, .. } = milestone::offered(false);
    let chat = call.task;
    let answer = application(&mut world, milestone::ACCEPT, 187, Application::AcceptOffer(call));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, goals, .. }) = answer else {
        panic!("milestone start: {answer:?}");
    };
    let [first, _, _] = goals.as_ref() else { panic!("three goals: {goals:?}") };
    world.drain_cut();
    watch(&mut world, Some(PROJECT));
    let chats = watched(&mut world, |_| true);
    let row = only_chat(&chats);
    let [work] = row.started.as_slice() else { panic!("one milestone: {row:?}") };
    assert_eq!(row.started, copy_answer(&mut world, chat).started);
    assert_eq!(work.task, task);
    assert_eq!(work.title, task_header(&mut world, task).0);
    assert_eq!(work.milestone, Some(c::CopyWorkMilestone { goals: 3, landed: 0 }));

    milestone::land_goal(&mut world, *first);
    let moved = watched(&mut world, |chats| {
        only_chat(chats).started.as_slice()[0].milestone == Some(c::CopyWorkMilestone { goals: 3, landed: 1 })
    });
    assert_eq!(only_chat(&moved).started, copy_answer(&mut world, chat).started);
    world.close();
}

#[test]
fn chats_watch_drops_an_answered_question_and_reports_answers_from_the_chat() {
    use crate::forge_routes::decided;
    use temper_protocol_reaches::Class;
    for answered_by_chat in [false, true] {
        let class = if answered_by_chat { "decide" } else { "must-ask" };
        let delegate::AskingHandover { mut world, chat, change, question, .. } =
            delegate::asking_handover(class, Class::Decide, delegate::Always::Neither, false, 8);
        assert_eq!(delegate::question_needs(&world, question), [] as [u64; 0]);
        watch(&mut world, None);
        let chats = watched(&mut world, |_| true);
        let row = only_chat(&chats);
        let [work] = row.started.as_slice() else { panic!("one handover: {row:?}") };
        assert_eq!(row.started, copy_answer(&mut world, chat.task).started);
        assert_eq!(work.task, change);
        assert!(work.questions.is_empty());
        assert_eq!(work.answered, 0);
        let answer = world.scripted_call(&chat, 201, decided::question_tool(question));
        if answered_by_chat {
            assert!(matches!(answer, engine::CallAnswer::Decided { took: Some(_), .. }), "{answer:?}");
        } else {
            let card = delegate::judgement::card_from(&answer, question);
            let pending = watched(&mut world, |chats| !only_chat(chats).started.as_slice()[0].questions.is_empty());
            let [waiting] = only_chat(&pending).started.as_slice()[0].questions.as_slice() else { panic!("one card") };
            assert_eq!((waiting.number, waiting.card), (question, Some(card)));
            delegate::judgement::answer_card(
                &mut world,
                card,
                people::PersonResult::Report { words: b"Keep it".as_slice().into() },
            );
        }
        let moved = watched(&mut world, |chats| {
            let work = &only_chat(chats).started.as_slice()[0];
            work.questions.is_empty() && work.answered == u32::from(answered_by_chat)
        });
        let row = only_chat(&moved);
        assert_eq!(row.started.as_slice()[0].answered, u32::from(answered_by_chat));
        assert_eq!(row.started, copy_answer(&mut world, chat.task).started);
        world.close();
    }
}

#[test]
fn chats_exclude_unowned_ask_temper_and_closing_chats() {
    let (mut world, chat) = start_watched_chat();
    first_turn(&mut world, chat);
    ordinary_start(&mut world, 182);
    assert_eq!(numbers(&read(&mut world, None).unwrap()), [(chat, PROJECT)]);
    let owner = world.signed_in;
    sign_in_other(&mut world);
    assert!(read(&mut world, None).unwrap().rows.is_empty());
    assert_eq!(read(&mut world, Some(PROJECT)), None, "no project role");
    watch(&mut world, None);
    assert!(watched(&mut world, |_| true).rows.is_empty());
    unwatch(&mut world);
    // A project watch without a role is refused at admission, before it can end.
    world.watch_refusals = Some(Vec::new());
    watch(&mut world, Some(PROJECT));
    for _ in 0..BOUND {
        if world.watch_refusals.as_ref().is_some_and(|refusals| !refusals.is_empty()) {
            break;
        }
        world.tick();
    }
    assert_eq!(world.watch_refusals.take().expect("watch refusal tap"), [(CHATS, core::WatchRefusal::NotAllowed)]);
    world.signed_in = owner;

    watch(&mut world, None);
    assert_eq!(numbers(&watched(&mut world, |_| true)), [(chat, PROJECT)]);
    super::watch::start_close(&mut world, chat);
    assert!(watched(&mut world, |chats| chats.rows.is_empty()).rows.is_empty());
    assert!(live_task(&world, chat).grace.is_some(), "close has begun but the task is still live");
    assert!(read(&mut world, None).unwrap().rows.is_empty());
    world.close();
}
