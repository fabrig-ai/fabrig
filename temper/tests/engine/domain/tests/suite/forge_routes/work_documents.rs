//! A goal's documents travel beside its code (temper/docs/design/domain/documents/README.md, 2–5).
use super::goal_branch::{GOAL_PLAN_LINE, assert_design_home, branch_tip, forge_hold};
use super::*;
use jig_domain_contract::{
    ops::{MessageKind, Op},
    requests::ApplicationScope,
};
use skein_forge::api::Read;
use temper_protocol_worker_wire::v1 as wire;

const CHANNEL: Token = Token::new(7);
const REPO: &[u8] = b"org/repo";
const CONTRACTS: &[u8] = b"contracts.md";
const CONTENT: &[u8] = b"One decision per change.\n";

pub(super) fn goal_line(name: &str) -> String {
    format!(
        "The goal's plan is its documents, the directory {name} in your workspace: Markdown files at its top level, \
        at most 32, each at most 65,536 bytes and 262,144 in all, saved as you deliver and as each run ends, read by \
        the goal's changes, and kept on the goal's record; they never land."
    )
}

pub(super) fn chat_line(name: &str) -> String {
    format!(
        "Your documents are the directory {name} in your workspace: your drafts and notes where the project's \
        guide names no place for drafts, Markdown files at its top level, at most 32, each at most 65,536 bytes and \
        262,144 in all, saved with your copy at each turn's end and as you deliver; they never land."
    )
}

pub(super) fn assert_line(run: &engine::Assignment, line: &str) {
    let section = run
        .sections
        .iter()
        .find(|section| section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Documents))
        .expect("documents brief section");
    assert_eq!(section.body, engine::BriefBody::Text(line.as_bytes().into()));
}

fn record(world: &World, work: u64) -> Option<&forge_top::Documents> {
    match world.store.rows.get(&Key::Forge(forge_top::Key::Documents { work })) {
        Some(Record::Forge { row }) => {
            let forge_top::Stored::Documents(documents) = row.as_ref() else { panic!("documents row") };
            Some(documents)
        }
        _ => None,
    }
}

fn ask_documents(
    world: &mut World,
    run: &engine::Assignment,
    item: &engine::DocumentsItem,
    reference: &[u8],
    expected: Option<[u8; 32]>,
    commit: [u8; 32],
) -> Option<wire::Answer> {
    world.ask_admission(
        (CHANNEL, run.task, run.attempt),
        wire::Admit {
            tag: item.tag,
            branch: reference.into(),
            expected,
            commit,
            offer: None,
            rewind: false,
            documents: Some(wire::DocumentsChange {
                files: skein_lib::List::from_boxed(Box::new([wire::EditedDocument {
                    name: CONTRACTS.into(),
                    edit: wire::DocumentEdit::Added,
                }])),
                patch: b"--- /dev/null\n+++ b/contracts.md\n@@ -0,0 +1 @@\n+One decision per change.\n"
                    .as_slice()
                    .into(),
                cut: 0,
            }),
        },
    )
}

fn tell(world: &mut World, run: &engine::Assignment, landing: wire::DocumentsLanding) -> Option<wire::Answer> {
    world.ask_worker((CHANNEL, run.task, run.attempt), &wire::Ask::Documents(wire::DocumentsEnd { landing }))
}

fn refused(words: &[u8]) -> wire::Answer {
    wire::Answer::Unadmitted(wire::Unadmitted { words: words.into() })
}

fn park_with_documents(world: &mut World, run: &engine::Assignment, outcome: forge_top::CopyLanding) {
    world.scripted_read_inbox(run);
    let mut end = world.protocol.answer(
        CHANNEL,
        run.task,
        run.attempt,
        0,
        tasks::End::Parked,
        engine::Parts { documents: Some(Box::new(outcome)), ..engine::Parts::none() },
    );
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut end
    else {
        panic!("worker answer")
    };
    answer.turns = live_task(world, run.task).turn;
    world.send(end);
    world.until(Until::Ready);
}

fn invite_next(world: &mut World, previous: &engine::Assignment) -> engine::Assignment {
    let task = previous.task;
    if let Some(next) = world.assigned.iter().find(|run| run.task == task && run.attempt > previous.attempt) {
        return next.clone();
    }
    let outcome = milestones::ask(
        world,
        95,
        people::PartyIntent::one(
            ApplicationScope::Project(1),
            Op::Message { task, kind: MessageKind::Words, words: b"Continue with the plan".as_slice().into() },
        ),
    );
    for _ in 0..1000 {
        if let Some(next) = world.assigned.iter().find(|run| run.task == task && run.attempt > previous.attempt) {
            return next.clone();
        }
        world.tick();
    }
    panic!(
        "goal {task}'s next attempt was not assigned after {outcome:?}: {:?}",
        world.root.tasks().task(task).map(|row| &row.phase)
    );
}

fn producer(world: &mut World, run: &engine::Assignment) -> engine::Assignment {
    let before = world.assigned.len();
    let answer = goal_landing::mine(world, run, 96, br#"{"words":"Build the contract","landing":"goal"}"#);
    let Some(engine::CallAnswer::Delegated(changes)) = answer else { panic!("expected a change: {answer:?}") };
    let change = changes[0].task;
    for _ in 0..1000 {
        if let Some(producer) = world.assigned.get(before) {
            return producer.clone();
        }
        world.tick();
    }
    let row = world.store.change(change);
    let phase = row
        .as_ref()
        .and_then(|row| row.delegate)
        .and_then(|(producer, _)| world.root.tasks().task(producer))
        .map(|row| &row.phase);
    panic!(
        "change {change} has no producer assignment: state {:?}, delegate {:?}, phase {phase:?}",
        row.as_ref().map(|row| &row.change.state),
        row.as_ref().and_then(|row| row.delegate)
    );
}

fn assert_failed_save(world: &World, task: u64, commit: [u8; 32]) {
    let saved = record(world, task).expect("the work keeps a documents record");
    assert_eq!(saved.head, Some(commit));
    assert_eq!(saved.saved.as_ref().expect("the final save outcome").outcome, forge_top::CopyLanding::Moved);
    let digits = forge_top::commit_text(&commit);
    let short = std::str::from_utf8(&digits[..12]).expect("commit hex");
    let news = format!(
        "Your documents weren't saved as run {task} ended: their ref moved outside temper. They stay at {short}; the edits since weren't kept."
    );
    assert!(
        live_task(world, task).inbox.iter().any(|word| {
            matches!(word.kind, tasks::MessageKind::News { class: tasks::NewsClass::Kept, .. })
                && word.words.as_ref() == news.as_bytes()
        }),
        "the next run has the failure waiting in its inbox"
    );
}

#[test]
fn a_goal_designers_documents_settle_before_the_delivery_and_reach_its_next_runs() {
    let (mut world, designer, branch) = goal_branch::running_stock_goal();
    let item = designer.workspace.documents.as_ref().expect("designer gets a writable item");
    let home = &designer.workspace.repositories[0];
    assert_eq!((item.tag, item.provider, item.identity), (home.tag, home.provider, home.identity));
    assert_eq!((item.owner.as_ref(), item.repository.as_ref()), (home.owner.as_ref(), home.name.as_ref()));
    assert_eq!(item.reference.as_ref(), format!("refs/temper/temper/{}/d{}", designer.task, designer.task).as_bytes());
    assert_eq!((item.name.as_ref(), item.start, item.writable), (b"documents".as_slice(), None, true));
    assert_design_home(&designer, &goal_line("documents"));

    let version = fake::root_commit(
        &mut world.fake,
        &world.fake_env.limits,
        Box::new([raw::File { path: CONTRACTS.into(), content: CONTENT.into() }]),
    )
    .unwrap();
    let commit = translate::commit(version);
    assert_eq!(
        ask_documents(&mut world, &designer, item, &branch, None, commit),
        Some(refused(b"this documents reference is not assigned to the task's attempt"))
    );
    assert_eq!(
        ask_documents(&mut world, &designer, item, &item.reference, Some([9; 32]), commit),
        Some(refused(b"the expected head is not the documents' lease"))
    );
    assert_eq!(ask_documents(&mut world, &designer, item, &item.reference, None, commit), Some(wire::Answer::Admitted));
    assert!(record(&world, designer.task).is_none(), "admission alone does not make a documents record");

    let base = branch_tip(&mut world, &branch);
    let design = world.worker_commit(base, b"doc.md", b"The design uses contracts.md in the goal's documents");
    let writer = (CHANNEL, designer.task, designer.attempt);
    assert_eq!(
        world.ask_push(writer, home.tag, &branch, Some(base), design),
        Some(refused(b"its documents' save hasn't said how it ended"))
    );
    assert_eq!(
        world.external_at(
            REPO,
            1,
            raw::Op::Git(raw::Git::PushRef { reference: item.reference.clone(), commit: version, expected: None })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    assert_eq!(
        tell(&mut world, &designer, wire::DocumentsLanding::Landed(wire::Commit { commit })),
        Some(wire::Answer::Kept)
    );
    let kept = record(&world, designer.task).expect("settlement committed before the answer").clone();
    assert_eq!(kept.head, Some(commit));
    assert_eq!(kept.saved.as_ref().unwrap().outcome, forge_top::CopyLanding::Landed { commit });
    assert_eq!(
        tell(&mut world, &designer, wire::DocumentsLanding::Landed(wire::Commit { commit })),
        Some(wire::Answer::Kept)
    );
    assert_eq!(record(&world, designer.task), Some(&kept));
    world.run_push(&designer, &branch, design, 1);

    let timer = world.scripted_call(
        &designer,
        97,
        engine::Tool::Subscribe {
            kind: tasks::SubscriptionKind::Timer { at: skein_lib::Wall::from_nanos(u64::MAX), period: None },
        },
    );
    assert!(matches!(timer, engine::CallAnswer::Subscribed { .. }), "{timer:?}");
    park_with_documents(&mut world, &designer, forge_top::CopyLanding::Moved);
    assert_eq!(live_task(&world, designer.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_failed_save(&world, designer.task, commit);
    let digits = forge_top::commit_text(&commit);
    let short = std::str::from_utf8(&digits[..12]).unwrap();
    let next = invite_next(&mut world, &designer);
    assert!(next.attempt > designer.attempt);
    assert_eq!(next.workspace.documents.as_ref().unwrap().start, Some(commit));
    assert_design_home(&next, &goal_line("documents"));
    assert_ne!(
        ask_documents(&mut world, &designer, item, &item.reference, Some(commit), [8; 32]),
        Some(wire::Answer::Admitted)
    );
    let producer = producer(&mut world, &next);
    let reading = producer.workspace.documents.as_ref().expect("the goal gives its change a snapshot");
    assert_eq!(
        (reading.reference.as_ref(), reading.start, reading.writable),
        (item.reference.as_ref(), Some(commit), false)
    );
    assert_line(
        &producer,
        &format!(
            "Your goal's documents, its plan, are the read-only directory documents in your workspace, at {short} as the goal saved them when this run started; a correction reaches you as news."
        ),
    );
    assert_eq!(
        ask_documents(&mut world, &producer, reading, &item.reference, Some(commit), [8; 32]),
        Some(refused(b"this task's attempt has no writable documents assignment"))
    );
    world.close();
}

#[test]
fn new_goals_record_documents_with_or_without_dot_goal_but_make_no_empty_ref() {
    for project_plan in [false, true] {
        let (mut world, request) = goal_branch::stock_goal_world();
        if project_plan {
            goal_landing::project_plan(&mut world);
        }
        world.forge_reads = Some(Vec::new());
        let designer = assigned_chat(&mut world, 92, request);
        let branch = format!("temper/{}/g{}", designer.task, designer.task);
        assert_eq!(forge_hold(&world, branch.as_bytes()).unwrap().dot_goal, forge_top::DotGoal::Documents);
        assert!(
            world
                .forge_reads
                .as_ref()
                .unwrap()
                .iter()
                .all(|(_, read)| !matches!(read, Read::File { path, .. } if path.as_ref() == b".goal"))
        );
        park_with_documents(&mut world, &designer, forge_top::CopyLanding::Unchanged);
        assert!(record(&world, designer.task).is_none());
        assert!(world.store.rows.keys().all(|key| !matches!(key, Key::Forge(forge_top::Key::Writes(name)) if matches!(&name.what, forge_top::What::Branch(parts) if parts.first().is_some_and(|part| part.as_ref() == b"refs")))));
        world.close();
    }
}

#[test]
fn a_restored_goals_hold_selects_its_plan_location() {
    for ownership in [forge_top::DotGoal::Goal, forge_top::DotGoal::Project, forge_top::DotGoal::Unrecorded] {
        let (mut world, request) = goal_branch::stock_goal_world();
        let run = goal_branch::assigned_goal_with_ownership(&mut world, request, ownership);
        if ownership == forge_top::DotGoal::Goal {
            assert!(run.workspace.documents.is_none());
            assert_design_home(&run, GOAL_PLAN_LINE);
        } else {
            let documents = run.workspace.documents.as_ref().expect("the old hold gains documents");
            assert_eq!(documents.name.as_ref(), b"documents");
            assert!(documents.writable);
            assert_design_home(&run, &goal_line("documents"));
        }
        world.close();
    }
}
