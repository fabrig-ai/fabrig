//! Read documents through the task's authorization and the fake forge.
use super::*;
use engine::{DocumentsRead as Query, ForgeRead as Read, ForgeReadAnswer as Answer};
use jig_domain_core::reads::{self, Why};
use skein_forge::api::{Commit, Read as ForgeRead};
use skein_lib::Wall;

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 1000;
const REPLY: Token = Token::new(1110);
const SUBJECT: &[u8] = b"Write the plan";
const NAME: &[u8] = b"a plan.md";
const OTHER_NAME: &[u8] = b"z.md";
const SAVES: u64 = 52;
const OTHER: u64 = 17;

fn goal_with_room() -> (World, u64) {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        StoryLimits { forge_commits: Some(64), ..StoryLimits::default() },
    )
    .with_forge_pages(b"https://docs.example/forge/");
    world.adopt();
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let (world, goal, _) = super::goal_branch::running_goal_in(world);
    (world, goal.task)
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

fn seed(world: &mut World, task: u64, head: Commit, reference: &[u8], kept: bool) {
    let repository = forge_world::REPO;
    let saved = forge_top::CopySave { at: world.env.wall, outcome: forge_top::CopyLanding::Landed { commit: head } };
    let mut rows = vec![Record::Forge {
        row: Box::new(forge_top::Stored::Documents(forge_top::Documents {
            work: task,
            repository,
            reference: reference.into(),
            head: Some(head),
            saved: Some(saved),
        })),
    }];
    if kept {
        rows.push(Record::Forge {
            row: Box::new(forge_top::Stored::KeptDocuments(forge_top::KeptDocuments {
                work: task,
                repository,
                commit: head,
                state: forge_top::KeptState::Kept {
                    files: Box::new([forge_top::DocumentFile {
                        name: NAME.into(),
                        bytes: b"retained\n".as_slice().into(),
                    }]),
                    left: 0,
                },
            })),
        });
    }
    world.store.seed(rows.into_boxed_slice(), Box::new([]));
    world.crash_restart(task);
    world.sign_in();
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
fn documents_read_pins_the_files_and_pages_the_head_history() {
    let (mut world, task) = goal_with_room();
    let base = world.fake.branch(b"org/repo", b"main").expect("home exists");
    let mut ids = Vec::new();
    let mut parent = base;
    for i in 0..SAVES {
        let text = format!("save {i}\n");
        parent = commit(&mut world, parent, Box::new([file(OTHER_NAME, b"second\n"), file(NAME, text.as_bytes())]));
        ids.push(translate::commit(parent));
    }
    let reference = format!("refs/temper/temper/{task}/d{task}");
    world.external(
        1,
        raw::Op::Git(raw::Git::PushRef { reference: reference.as_bytes().into(), commit: parent, expected: None }),
    );
    let head = translate::commit(parent);
    let at = world.fake.object(parent).expect("saved object").time;
    seed(&mut world, task, head, reference.as_bytes(), false);

    world.forge_reads = Some(Vec::new());
    world.hold_reads_at_any_step = true;
    world.held_reads = Some(Vec::new());
    ask(&mut world, task, Query::Show { at: None });
    for _ in 0..STEPS {
        if !world.held_reads.as_ref().unwrap().is_empty() {
            break;
        }
        world.tick();
    }
    assert!(world.documents_reads.is_empty(), "no reply before the forge answers");
    assert!(world.held_reads.as_ref().unwrap().iter().any(|request| matches!(request,
        engine::Request::Forge { op: skein_forge::api::Op::Read(ForgeRead::File { head: pinned, path, .. }), .. }
        if *pinned == head && path.is_empty())));
    world.oracle_settle();
    let value = shown(answer(&mut world)).expect("head version");
    assert_eq!((value.commit, value.kept), (head, false));
    assert_eq!(value.files.iter().map(|file| file.name.as_ref()).collect::<Vec<_>>(), [NAME, OTHER_NAME]);
    assert_eq!(value.files[0].bytes.as_ref(), b"save 51\n");
    let hex = forge_top::commit_text(&head);
    let url = skein_lib::bytes::concat(&[b"https://docs.example/forge/org/repo/src/commit/", &hex, b"/a%20plan.md"]);
    assert_eq!(value.files[0].link, url);
    for (_, read) in world.forge_reads.take().unwrap() {
        if let ForgeRead::File { head: pinned, path, .. } = read
            && (path.is_empty() || path.as_ref() == NAME || path.as_ref() == OTHER_NAME)
        {
            assert_eq!(pinned, head);
        }
    }

    let old = forge_top::commit_text(&ids[0]);
    for selector in [old.as_ref(), &old[..12]] {
        let value = show(&mut world, task, Some(selector)).expect("older version");
        assert_eq!(value.commit, ids[0]);
        assert_eq!(value.files[0].bytes.as_ref(), b"save 0\n");
    }
    let unknown = b"a1a1a1a1a1a1";
    assert_eq!(
        show(&mut world, task, Some(unknown)).unwrap_err().as_ref(),
        format!("a1a1a1a1a1a1 is no version of task {task}'s documents").as_bytes()
    );

    let first = versions(&mut world, task, 1);
    assert!(first.more);
    assert_eq!(first.commits.len(), 50);
    assert!(
        first
            .commits
            .iter()
            .zip(ids.iter().rev())
            .all(|(row, id)| row.commit == *id && row.subject.as_ref() == SUBJECT)
    );
    assert_eq!(first.commits[0].time, at);
    let second = versions(&mut world, task, 2);
    assert!(!second.more);
    assert_eq!(
        second.commits.iter().map(|commit| commit.commit).collect::<Vec<_>>(),
        [ids[1], ids[0], translate::commit(base)]
    );

    ask(&mut world, task, Query::TaskDetails);
    let Answer::TaskDetails(details) = answer(&mut world) else { panic!("task details") };
    let documents = details.documents.expect("the goal's documents");
    assert_eq!(documents.reference.as_ref(), reference.as_bytes());
    assert_eq!(documents.head, Some(head));
    assert_eq!(documents.saved.expect("last save").outcome, forge_top::CopySaveOutcome::Landed);
}

#[test]
fn documents_read_preserves_task_visibility_and_uses_only_a_matching_kept_copy() {
    let (mut world, task) = goal_with_room();
    assert_eq!(show(&mut world, task, None).unwrap_err().as_ref(), format!("task {task} has no documents").as_bytes());

    let gone = translate::commit(999);
    let reference = format!("refs/temper/temper/{task}/d{task}");
    seed(&mut world, task, gone, reference.as_bytes(), true);
    let kept = show(&mut world, task, None).expect("kept at the missing head");
    assert_eq!((kept.commit, kept.kept), (gone, true));
    assert_eq!(kept.files[0].bytes.as_ref(), b"retained\n");

    let Answer::DocumentsVersions(Err(words)) = ({
        ask(&mut world, task, Query::Versions { page: 1 });
        answer(&mut world)
    }) else {
        panic!("missing forge history must refuse")
    };
    assert_eq!(words, forge_top::forge_error_words(skein_forge::api::Error::Missing));

    // This sign-in belongs to a known person without a role in the task's project.
    let person = people::Stored::Person {
        number: OTHER,
        identity: people::Identity {
            key: forge_top::user_key(1, 8),
            login: b"elsewhere".as_slice().into(),
            name: b"Other person".as_slice().into(),
        },
    };
    let session = world.signed_in.expect("a retained session to replace");
    let sign_in = people::Stored::SignIn {
        number: session,
        person: OTHER,
        expires: Wall::from_nanos(world.env.wall.as_nanos().saturating_add(Duration::from_secs(600).as_nanos())),
    };
    world.store.seed(
        Box::new([
            Record::Core(jig_domain_core::Record::People(person)),
            Record::Core(jig_domain_core::Record::People(sign_in)),
        ]),
        Box::new([]),
    );
    world.crash_restart(95);
    world.until(Until::Ready);
    world.signed_in = Some(session);
    assert_eq!(world.party_read(reads::Read::Task { task }), reads::Answer::None(Why::Unknown));
    world.forge_reads = Some(Vec::new());
    ask(&mut world, task, Query::Show { at: None });
    for _ in 0..STEPS {
        if let Some((_, refusal)) = world.reads.iter().find(|(reply, _)| *reply == ReplyTo::new(REPLY)) {
            assert_eq!(*refusal, reads::Answer::None(Why::Unknown));
            assert_eq!(world.documents_reads, []);
            assert_eq!(world.forge_reads.as_deref(), Some([].as_slice()));
            return;
        }
        world.tick();
    }
    panic!("documents did not return the task's refusal");
}
