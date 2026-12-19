//! Offered documents keep their pinned history through a restart and the first save.
use super::*;
use engine::{DocumentsRead as Query, ForgeRead as Read, ForgeReadAnswer as Answer};
use skein_lib::Wall;

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 1000;
const REPLY: Token = Token::new(1110);
const NAME: &[u8] = b"a plan.md";

fn world_with_room() -> World {
    let world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits { forge_commits: Some(64), ..StoryLimits::default() }),
    )
    .with_forge_pages(b"https://docs.example/forge/");
    goal_branch::method(world)
}

fn file(path: &[u8], content: &[u8]) -> raw::File {
    raw::File { path: path.into(), content: content.into() }
}

fn commit(world: &mut World, parent: u64, files: Box<[raw::File]>) -> u64 {
    fake::commit_tree(
        &mut world.fake,
        &world.fake_env.limits,
        Some(parent),
        None,
        files,
        b"Write the plan\n\nThe body is not a subject.",
    )
    .expect("the fake commit fits")
}

fn ask(world: &mut World, task: u64, query: Query) {
    let sign_in = world.signed_in.expect("reader signed in");
    world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
        reply: ReplyTo::new(REPLY),
        sign_in,
        scope: people::ApplicationScope::Deployment,
        query: Read::Documents { task, query },
    }));
}

fn answer(world: &mut World) -> Answer {
    for _ in 0..STEPS {
        if let Some((reply, answer)) = world.documents_reads.pop() {
            assert_eq!(reply, ReplyTo::new(REPLY));
            assert_eq!(world.documents_reads, []);
            return answer;
        }
        world.tick();
    }
    panic!("no documents answer: {:?}", world.reads);
}

fn show(world: &mut World, task: u64, at: Option<&[u8]>) -> Result<Box<engine::DocumentsVersion>, Box<[u8]>> {
    ask(world, task, Query::Show { at: at.map(Box::from) });
    shown(answer(world))
}

fn shown(answer: Answer) -> Result<Box<engine::DocumentsVersion>, Box<[u8]>> {
    let Answer::DocumentsShow(result) = answer else { panic!("not a documents version: {answer:?}") };
    result
}

fn versions(world: &mut World, task: u64, page: u32) -> engine::DocumentsVersionsPage {
    ask(world, task, Query::Versions { page });
    let Answer::DocumentsVersions(Ok(answer)) = answer(world) else { panic!("not a history page") };
    *answer
}

#[test]
fn offered_documents_keep_the_pinned_history_before_and_after_the_first_save() {
    use super::work_documents::{edit, invite_next, park_with_documents, record, save};
    const CHAT: u64 = 10;
    let mut world = world_with_room();
    let request = goal_branch::goal_request(goal_branch::DEFAULT_WORDS);
    let work = goal_branch::start_goal(&mut world, 90, request);
    assert_eq!(world.assigned, []);
    let read_ref = format!("refs/temper/temper/{work}/d{CHAT}").into_bytes().into_boxed_slice();
    let write_ref = format!("refs/temper/temper/{work}/d{work}").into_bytes().into_boxed_slice();
    let older = fake::root_commit(&mut world.fake, &world.fake_env.limits, Box::new([file(NAME, b"draft\n")])).unwrap();
    let offered = commit(&mut world, older, Box::new([file(NAME, b"offered\n")]));
    let chat_tip = commit(&mut world, offered, Box::new([file(NAME, b"newer than the offer\n")]));
    assert_eq!(
        world.external(
            1,
            raw::Op::Git(raw::Git::PushRef { reference: read_ref.clone(), commit: chat_tip, expected: None })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    let source = forge_top::Documents {
        ending: None,
        unsaved_holding: None,
        work: CHAT,
        repository: forge_world::REPO,
        reference: read_ref.clone(),
        head: Some(translate::commit(chat_tip)),
        source: None,
        saved: None,
    };
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Restore {
        record: forge_top::Stored::Documents(source),
    })));
    world.send(engine::Event::Forge(Box::new(forge_top::Event::StartDocuments {
        task: work,
        source: CHAT,
        commit: translate::commit(offered),
    })));
    world.until(Until::Ready);
    world.crash_restart(work);
    world.sign_in();

    let head = show(&mut world, work, None).expect("the offered head before the work has a ref");
    assert_eq!(head.commit, translate::commit(offered));
    assert_eq!(head.files[0].bytes.as_ref(), b"offered\n");
    let history = versions(&mut world, work, 1);
    assert_eq!(history.commits.iter().map(|v| v.commit).collect::<Vec<_>>(), [offered, older].map(translate::commit));

    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let first = reviews::next_assignment(&mut world, 0);
    assert_eq!(first.task, work);
    let item = first.workspace.documents.as_ref().unwrap();
    assert_eq!(item.reference, read_ref);
    assert_eq!(item.destination.as_deref(), Some(write_ref.as_ref()));
    assert_eq!(item.start, Some(translate::commit(offered)));
    assert!(item.writable);
    let timer = world.scripted_call(
        &first,
        97,
        engine::Tool::Subscribe {
            kind: tasks::SubscriptionKind::Timer { at: Wall::from_nanos(u64::MAX), period: None },
        },
    );
    assert!(matches!(timer, engine::CallAnswer::Subscribed { .. }), "{timer:?}");
    park_with_documents(&mut world, &first, forge_top::CopyLanding::Unchanged);
    assert_eq!(record(&world, work).unwrap().source, Some(CHAT));
    assert!(record(&world, work).unwrap().saved.is_none());

    let saving = invite_next(&mut world, &first, 95);
    let edit = edit(NAME, temper_protocol_worker_wire::v1::DocumentEdit::Changed);
    let owned = save(&mut world, &saving, Some(offered), NAME, b"owned\n", edit);
    let row = record(&world, work).unwrap();
    assert_eq!(row.source, None);
    assert_eq!(row.reference, write_ref);
    assert_eq!(row.head, Some(translate::commit(owned)));
    let head = show(&mut world, work, None).expect("the work's own head");
    assert_eq!(head.files[0].bytes.as_ref(), b"owned\n");
    let at = forge_top::commit_text(&translate::commit(older));
    let draft = show(&mut world, work, Some(&at)).expect("the work keeps the chat's older version");
    assert_eq!(draft.files[0].bytes.as_ref(), b"draft\n");
    let history = versions(&mut world, work, 1);
    assert_eq!(
        history.commits.iter().map(|v| v.commit).collect::<Vec<_>>(),
        [owned, offered, older].map(translate::commit)
    );
    park_with_documents(&mut world, &saving, forge_top::CopyLanding::Landed { commit: translate::commit(owned) });
    let later = invite_next(&mut world, &saving, 96);
    let item = later.workspace.documents.as_ref().unwrap();
    assert_eq!(item.reference, write_ref);
    assert_eq!(item.destination, None);
    assert_eq!(item.start, Some(translate::commit(owned)));
    world.close();
}
