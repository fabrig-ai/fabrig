//! Run documents alongside normal holds, using the checkout world's same forge and disk.
use super::{
    Case, Event, Failure, Landing, Message, Outcome, Prepared, Remote, Request, Start, Token, World, merge_spec,
    translate,
};
use temper_fake_git::counts::Remote as _;
use temper_worker_domain_checkout::{
    Admission, DocumentsSavePhase,
    documents::{Change, Edit, Item, Operation, Saved},
    git::Missing,
    goal_plan::Why,
};

const REF: &[u8] = b"refs/temper/temper/1/d2";
const REMOTE: &[u8] = b"forge/temper";
const DIR: &[u8] = b"documents-2";

fn item(start: Option<u64>) -> Item {
    Item {
        destination: None,
        name: DIR.into(),
        remote: REMOTE.into(),
        git: None,
        identity: 0,
        account: None,
        reference: REF.into(),
        start: start.map(translate::commit),
        writable: true,
        task: 2,
        run: 9,
    }
}

fn prepare(world: &mut World, start: Option<u64>, copy: Option<bool>) -> Prepared {
    prepare_item(world, item(start), copy)
}

fn prepare_item(world: &mut World, item: Item, copy: Option<bool>) -> Prepared {
    let mut spec = merge_spec(world, Case::Unchanged);
    if let Some(copy) = copy {
        let repo = &mut spec.repositories[0];
        repo.start = Start::Branch { branch: b"topic".as_slice().into() };
        repo.copy = copy;
        repo.save = None;
    } else {
        spec.repositories = Box::new([]);
    }
    spec.documents = Some(Box::new(item));
    let Request::Prepared { prepared, .. } = world.finish(Event::Prepare { client: Token::new(9), spec }, false) else {
        panic!("prepare terminal");
    };
    prepared
}

fn ready(prepared: &Prepared) -> Token {
    let Prepared::Ready { workspace, .. } = prepared else { panic!("prepare documents: {prepared:?}") };
    *workspace
}

fn path(workspace: Token, file: &[u8]) -> Vec<u8> {
    let mut dir = translate::dir(workspace);
    dir.extend_from_slice(b"/");
    dir.extend_from_slice(DIR);
    if !file.is_empty() {
        dir.extend_from_slice(b"/");
        dir.extend_from_slice(file);
    }
    dir
}

fn release(world: &mut World) {
    assert!(matches!(
        world.finish(Event::Release { hold: world.hold.expect("active") }, false),
        Request::Released { .. }
    ));
}

fn move_ref(world: &mut World, expected: Option<u64>, name: &[u8], bytes: &[u8]) -> u64 {
    move_ref_at(world, REF, expected, name, bytes)
}

fn move_ref_at(world: &mut World, reference: &[u8], expected: Option<u64>, name: &[u8], bytes: &[u8]) -> u64 {
    let commit = world
        .forge
        .commit_documents(expected, [(name.to_vec(), bytes.to_vec())].into(), b"Other writer")
        .expect("scenario fixture");
    assert_eq!(
        world.forge.move_documents(REMOTE, reference, commit, expected),
        Ok(temper_fake_checkout::git::Pushed::Pushed)
    );
    commit
}

pub fn prepares_a_plain_directory_and_resets_the_warm_copy() {
    let world = &mut World::new(27, Case::Unchanged, 8);
    let workspace = ready(&prepare(world, None, Some(true)));
    let directory = path(workspace, b"");
    assert!(world.disk.exists(&directory));
    assert!(world.disk.tree(&directory).is_empty());
    release(world);
    let before = move_ref(world, None, b"note.md", b"previous\0bytes\r\n");
    let tip = move_ref(world, Some(before), b"note.md", b"later\xff");
    assert_eq!(ready(&prepare(world, Some(tip), Some(true))), workspace);
    assert_eq!(world.disk.content(&path(workspace, b"note.md")), Some(b"later\xff".as_slice()));
    assert!(!world.disk.exists(&path(workspace, b".git")));
    world.disk.write(&path(workspace, b"note.md"), b"edited during the run");
    world.disk.write(&path(workspace, b"extra.md"), b"new, unsaved");
    release(world);
    assert_eq!(ready(&prepare(world, Some(before), Some(true))), workspace);
    assert_eq!(world.disk.content(&path(workspace, b"note.md")), Some(b"previous\0bytes\r\n".as_slice()));
    assert!(!world.disk.exists(&path(workspace, b"extra.md")));
    release(world);
    let unreachable = world
        .forge
        .commit_documents(None, [(b"other.md".to_vec(), b"other".to_vec())].into(), b"Not reached")
        .expect("scenario fixture");
    let Prepared::Failed { failure, .. } = prepare(world, Some(unreachable), Some(true)) else {
        panic!("ref cannot reach start")
    };
    assert_eq!(failure, Failure::Missing { repository: 1, missing: Missing::Commit });
    release(world);
}

fn write(world: &mut World, ending: bool) -> Request {
    let hold = world.hold.expect("held");
    let message = Message { title: b"Deliver tree".as_slice().into(), body: Box::new([]) };
    world.finish(if ending { Event::Save { hold, message } } else { Event::Push { hold, message, way: None } }, false)
}

fn admit(request: Request, old: Option<u64>) -> (Token, u64, Change) {
    admit_at(request, old, None)
}

fn admit_at(request: Request, old: Option<u64>, source: Option<u64>) -> (Token, u64, Change) {
    let Request::AdmitPush {
        hold, branch, expected, commit, admission: Admission::Documents { change, parent }, ..
    } = request
    else {
        panic!("documents must be admitted: {request:?}")
    };
    assert_eq!(&*branch, REF);
    assert_eq!(expected, old.map(translate::commit));
    assert_eq!(parent, source.map(translate::commit));
    (hold, translate::fake(commit), change)
}

fn settle(world: &mut World, hold: Token) -> Request {
    let tell =
        world.finish(Event::PushAdmission { hold, answer: Ok(temper_worker_domain_checkout::Admitted::Push) }, false);
    let Request::TellDocuments { hold: asked, .. } = tell else {
        panic!("push ends are told before the write terminal: {tell:?}")
    };
    assert_eq!(hold, asked);
    assert!(
        matches!(
            write(world, false),
            Request::Pushed { outcome: Outcome::Refused { refusal: temper_worker_domain_checkout::Refusal::Busy }, .. }
        ),
        "no new delivery while a documents end is untold"
    );
    world.finish(Event::DocumentsTold { hold, answer: Ok(()) }, false)
}

fn answer(request: Request, end: bool) -> (Box<[Landing]>, Saved) {
    let outcome = match request {
        Request::Saved { outcome, .. } if end => outcome,
        Request::Pushed { outcome, .. } if !end => outcome,
        other => panic!("write terminal: {other:?}"),
    };
    let Outcome::Pushed { landings, documents: Some(documents) } = outcome else {
        panic!("documents outcome: {outcome:?}")
    };
    (landings, *documents)
}

fn assert_landed(saved: &Saved, commit: u64) {
    assert_eq!(*saved, Saved::Landing(Box::new(Landing::Landed { commit: translate::commit(commit) })));
}

pub fn waits_for_documents_and_admits_ordered_edits_under_the_last_lease() {
    let world = &mut World::new(28, Case::Unchanged, 8);
    let workspace = ready(&prepare(world, None, Some(false)));
    let docs = |name: &[u8]| path(workspace, name);
    let repo = [translate::dir(workspace).as_slice(), b"/temper/code"].concat();
    world.disk.write(&repo, b"repository edit");
    world.disk.write(&docs(b"z.md"), b"to be removed\n");
    world.disk.write(&docs(b"b.md"), b"before\n");
    let before = world.forge.branch(REMOTE, b"topic");
    let ask = write(world, false);
    let (hold, first, change) = admit(ask, None);
    assert_eq!(world.forge.branch(REMOTE, b"topic"), before, "don't push repositories before documents settle");
    assert_eq!(world.forge.parent(first), None);
    assert!(world.document_ops.iter().any(|op| matches!(op, Operation::Commit { title, .. } if title.as_ref() == b"Documents of task 2, saved by run 9 as it delivered")));
    assert_eq!(
        change.files.iter().map(|file| (&*file.name, file.edit)).collect::<Vec<_>>(),
        [(b"b.md".as_slice(), Edit::Added), (b"z.md", Edit::Added)]
    );
    let (repos, saved) = answer(settle(world, hold), false);
    assert_landed(&saved, first);
    assert!(matches!(repos[0], Landing::Landed { .. }));
    let doc_push =
        world.trace.iter().position(|line| line.contains("operation: Push { reference")).expect("scenario fixture");
    let repo_push = world.trace.iter().position(|line| line.contains("op: Push { at:")).expect("scenario fixture");
    assert!(doc_push < repo_push);
    assert_eq!(world.forge.fetch_documents(REMOTE, REF), Ok(first));
    world.disk.write(&docs(b"a.md"), b"added\n");
    world.disk.write(&docs(b"b.md"), b"after\n");
    world.disk.remove(&docs(b"z.md"));
    let large = b"a long repeated line whose unified addition takes many bytes\n".repeat(301);
    world.disk.write(&docs(b"m.md"), &large);
    let (hold, second, change) = admit(write(world, false), Some(first));
    assert_eq!(world.forge.parent(second), Some(first));
    assert_eq!(
        change.files.iter().map(|file| (&*file.name, file.edit)).collect::<Vec<_>>(),
        [(b"a.md".as_slice(), Edit::Added), (b"b.md", Edit::Changed), (b"m.md", Edit::Added), (b"z.md", Edit::Removed),]
    );
    let mut full = skein_lib::Buffer::with_capacity(65_536);
    for (name, old, new) in [
        (b"a.md".as_slice(), None, Some(b"added\n".as_slice())),
        (b"b.md".as_slice(), Some(b"before\n".as_slice()), Some(b"after\n".as_slice())),
        (b"m.md".as_slice(), None, Some(large.as_slice())),
        (b"z.md".as_slice(), Some(b"to be removed\n".as_slice()), None),
    ] {
        assert_eq!(skein_lib::diff::unified(name, old, new, &mut full), 0);
    }
    assert!(full.as_slice().starts_with(&change.patch));
    assert!(change.patch.len() <= 16_384 && change.patch.len() >= 16_324);
    assert_eq!(change.cut, u64::from(full.len()) - change.patch.len() as u64);
    let (_, saved) = answer(settle(world, hold), false);
    assert_landed(&saved, second);
    assert_eq!(world.forge.tree(second), world.disk.tree(&docs(b"")));
    let (_, saved) = answer(write(world, true), true);
    assert_eq!(saved, Saved::Landing(Box::new(Landing::Unchanged)));
    release(world);
}

pub fn offered_documents_fetch_at_the_pin_and_save_under_an_absent_lease() {
    const SOURCE: &[u8] = b"refs/temper/temper/1/d1";
    const NOTE: &[u8] = b"note.md";
    let world = &mut World::new(71, Case::Unchanged, 8);
    let offered = move_ref_at(world, SOURCE, None, NOTE, b"at the offer\n");
    let chat_tip = move_ref_at(world, SOURCE, Some(offered), NOTE, b"after the offer\n");
    let mut from_offer = item(Some(offered));
    from_offer.reference = SOURCE.into();
    from_offer.destination = Some(REF.into());

    let workspace = ready(&prepare_item(world, from_offer.clone(), None));
    assert_eq!(world.disk.content(&path(workspace, NOTE)), Some(b"at the offer\n".as_slice()));
    let (_, unchanged) = answer(write(world, true), true);
    assert_eq!(unchanged, Saved::Landing(Box::new(Landing::Unchanged)));
    assert!(world.forge.fetch_documents(REMOTE, REF).is_err());
    assert!(!world.document_ops.iter().any(|op| matches!(op, Operation::Commit { .. } | Operation::Push { .. })));
    release(world);

    let workspace = ready(&prepare_item(world, from_offer, None));
    world.disk.write(&path(workspace, NOTE), b"owned now\n");
    let (hold, first, edit) = admit_at(write(world, false), None, Some(offered));
    assert_eq!(world.forge.parent(first), Some(offered));
    assert_eq!(edit.files[0].edit, Edit::Changed);
    let (_, saved) = answer(settle(world, hold), false);
    assert_landed(&saved, first);
    assert_eq!(world.forge.fetch_documents(REMOTE, SOURCE), Ok(chat_tip));
    assert_eq!(world.forge.fetch_documents(REMOTE, REF), Ok(first));

    world.disk.write(&path(workspace, NOTE), b"another save\n");
    let (hold, second, _) = admit(write(world, true), Some(first));
    assert_eq!(world.forge.parent(second), Some(first));
    let (_, saved) = answer(settle(world, hold), true);
    assert_landed(&saved, second);
    release(world);

    let workspace = ready(&prepare(world, Some(second), None));
    assert_eq!(world.disk.content(&path(workspace, NOTE)), Some(b"another save\n".as_slice()));
    release(world);
}

pub fn refuses_every_bound_before_even_a_repository_push() {
    for (case, why) in
        [Why::Link, Why::Directory, Why::Name, Why::Markdown, Why::FileBytes, Why::Files, Why::TotalBytes]
            .into_iter()
            .enumerate()
    {
        let world = &mut World::new(case as u64 + 30, Case::Unchanged, 8);
        let workspace = ready(&prepare(world, None, Some(false)));
        world.disk.write(&[translate::dir(workspace).as_slice(), b"/temper/code"].concat(), b"must not push");
        let regular = b"z.md";
        let name = match why {
            Why::Link => {
                world.disk.link(&path(workspace, regular), b"somewhere");
                regular.to_vec()
            }
            Why::Directory => {
                world.disk.mkdir(&path(workspace, regular));
                regular.to_vec()
            }
            Why::Name => {
                let name = [vec![b'x'; 126].as_slice(), b".md"].concat();
                world.disk.write(&path(workspace, &name), b"");
                name
            }
            Why::Markdown => {
                world.disk.write(&path(workspace, b"z.txt"), b"");
                b"z.txt".to_vec()
            }
            Why::FileBytes => {
                world.disk.write(&path(workspace, regular), &vec![b'x'; 65_537]);
                regular.to_vec()
            }
            Why::Files => {
                for i in (0..33).rev() {
                    world.disk.write(&path(workspace, format!("{i:02}.md").as_bytes()), b"");
                }
                b"32.md".to_vec()
            }
            Why::TotalBytes => {
                for i in 0..4 {
                    world.disk.write(&path(workspace, format!("a{i}.md").as_bytes()), &vec![b'x'; 65_536]);
                }
                world.disk.write(&path(workspace, regular), b"x");
                regular.to_vec()
            }
            Why::Submodule | Why::NotRegular => unreachable!("not these cases"),
        };
        let (repos, saved) = answer(write(world, false), false);
        assert_eq!(repos.as_ref(), [Landing::Aborted]);
        assert_eq!(
            saved,
            Saved::Invalid(temper_worker_domain_checkout::documents::Invalid { name: name.into_boxed_slice(), why })
        );
        assert_eq!(world.push_attempts, 0);
        assert!(world.document_ops.iter().all(|op| !matches!(op, Operation::Commit { .. } | Operation::Push { .. })));
        release(world);
    }
}

pub fn interleaving(seed: u64) {
    let world = &mut World::new(seed, Case::Unchanged, 8);
    let mut rng = skein_lib::Rng::new(seed);
    let mut ref_head = None;
    let mut ours = None;
    let unchanged = Saved::Landing(Box::new(Landing::Unchanged));
    for _ in 0..4 {
        let workspace = ready(&prepare(world, ours, None));
        for i in 0..8 {
            let n = if i == 7 { 4 } else { rng.below(5) };
            if n == 0 {
                ref_head = Some(move_ref(world, ref_head, b"outside.md", b"other writer"));
            } else if n == 1 {
                world.disk.write(&path(workspace, b"bad.txt"), b"not a document");
            } else if n == 2 {
                world.disk.remove(&path(workspace, b"bad.txt"));
                world.disk.write(&path(workspace, b"valid.md"), &[i]);
            } else {
                let ending = n == 4;
                let request = write(world, ending);
                if matches!(request, Request::AdmitPush { .. }) {
                    let (hold, commit, _) = admit(request, ours);
                    let tree = world.forge.tree(commit);
                    assert!(tree.len() <= 32 && tree.values().map(Vec::len).sum::<usize>() <= 262_144);
                    assert!(tree.iter().all(|(name, bytes)| name.len() <= 128
                        && name.ends_with(b".md")
                        && !name.contains(&b'/')
                        && bytes.len() <= 65_536));
                    assert_eq!(world.forge.parent(commit), ours);
                    let (_, saved) = answer(settle(world, hold), ending);
                    if ref_head == ours {
                        assert_landed(&saved, commit);
                        ours = Some(commit);
                        ref_head = ours;
                    } else {
                        assert_eq!(saved, Saved::Landing(Box::new(Landing::Moved)));
                    }
                    assert!(world.document_ops.iter().rev().any(|op| matches!(op, Operation::Push { expected, .. } if *expected == world.forge.parent(commit).map(translate::commit))));
                } else if let Request::TellDocuments { hold, outcome, phase, .. } = request {
                    assert!(!ending, "an unchanged run-end save answers directly");
                    assert_eq!(Some(hold), world.hold);
                    assert_eq!(phase, DocumentsSavePhase::Delivery);
                    assert_eq!(*outcome, Landing::Unchanged);
                    let reply = world.finish(Event::DocumentsTold { hold, answer: Ok(()) }, false);
                    let (_, saved) = answer(reply, false);
                    assert_eq!(saved, unchanged);
                } else {
                    let (_, saved) = answer(request, ending);
                    assert!(matches!(saved, Saved::Invalid(_) | Saved::Landing(_)));
                    assert!(ending || saved != unchanged, "an unchanged delivery must be told before it answers");
                }
                if ending {
                    break;
                }
            }
        }
        release(world);
    }
}
