//! A goal's documents travel beside its code.
use super::goal_branch::{assert_design_home, branch_tip};
use super::*;
use jig_domain_contract::{
    ops::{MessageKind, Op},
    requests::ApplicationScope,
};
use jig_domain_core::test_access;
use temper_protocol_worker_wire::v1 as wire;

#[path = "work_documents/holdings.rs"]
mod holdings;

const CHANNEL: Token = Token::new(7);
const REPO: &[u8] = b"org/repo";
const CONTRACTS: &[u8] = b"contracts.md";
const CONTENT: &[u8] = b"One decision per change.\n";
const PATCH: &[u8] =
    b"--- a/contracts.md\n+++ b/contracts.md\n@@ -1 +1 @@\n-One decision per change.\n+One review per change.\n";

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

pub(super) fn documents_text(run: &engine::Assignment) -> &[u8] {
    let section = run
        .sections
        .iter()
        .find(|section| section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Documents))
        .expect("documents brief section");
    let engine::BriefBody::Text(words) = &section.body else { panic!("documents brief text") };
    words
}

pub(super) fn assert_line(run: &engine::Assignment, line: &str) {
    assert_eq!(documents_text(run), line.as_bytes());
}

pub(super) fn record(world: &World, work: u64) -> Option<&forge_top::Documents> {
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
            merge_base: None,
            finish_hook: false,
            documents_parent: None,
            claims: None,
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

/// Record the fake worker's full-ref push and wait for the kept outcome.
pub(super) fn save(
    world: &mut World,
    run: &engine::Assignment,
    parent: Option<u64>,
    path: &[u8],
    content: &[u8],
    change: wire::DocumentsChange,
) -> u64 {
    let version = if let Some(parent) = parent {
        world.worker_commit(parent, path, content)
    } else {
        fake::root_commit(
            &mut world.fake,
            &world.fake_env.limits,
            Box::new([raw::File { path: path.into(), content: content.into() }]),
        )
        .expect("the root documents commit")
    };
    let commit = translate::commit(version);
    let item = run.workspace.documents.as_ref().expect("writer's documents");
    let (branch, expected, documents_parent) = match &item.destination {
        Some(destination) => (destination.clone(), None, parent.map(translate::commit)),
        None => (item.reference.clone(), parent, None),
    };
    assert_eq!(
        world.ask_admission(
            (CHANNEL, run.task, run.attempt),
            wire::Admit {
                merge_base: None,
                finish_hook: false,
                documents_parent,
                claims: None,
                tag: item.tag,
                branch: branch.clone(),
                expected: expected.map(translate::commit),
                commit,
                offer: None,
                rewind: false,
                documents: Some(change),
            }
        ),
        Some(wire::Answer::Admitted)
    );
    assert_eq!(
        world.external_at(REPO, 1, raw::Op::Git(raw::Git::PushRef { reference: branch, commit: version, expected })),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    assert_eq!(tell(world, run, wire::DocumentsLanding::Landed(wire::Commit { commit })), Some(wire::Answer::Kept));
    version
}

pub(super) fn edit(path: &[u8], edit: wire::DocumentEdit) -> wire::DocumentsChange {
    wire::DocumentsChange {
        files: skein_lib::List::from_boxed(Box::new([wire::EditedDocument { name: path.into(), edit }])),
        patch: Box::new([]),
        cut: 0,
    }
}

fn tell(world: &mut World, run: &engine::Assignment, landing: wire::DocumentsLanding) -> Option<wire::Answer> {
    world.ask_worker(
        (CHANNEL, run.task, run.attempt),
        &wire::Ask::Documents(wire::DocumentsEnd { landing, phase: None }),
    )
}

fn refused(words: &[u8]) -> wire::Answer {
    wire::Answer::Unadmitted(wire::Unadmitted { words: words.into() })
}

fn await_report(world: &mut World, run: &engine::Assignment) -> u64 {
    // The goal has work left while its holder parks.
    let answer = world.scripted_call(
        run,
        97,
        engine::Tool::Goal {
            work: engine::RoleWork::default(),
            recipe: None,
            agree: false,
            words: b"Review the plan's contracts".as_slice().into(),
            advisor: true,
        },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("a live advisor keeps the goal open: {answer:?}") };
    let [advisor] = made.as_ref() else { panic!("one advisor") };
    advisor.task
}

pub(super) fn park_with_documents(world: &mut World, run: &engine::Assignment, outcome: forge_top::CopyLanding) {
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
    answer.turns = live_task(world, run.task).turn();
    world.send(end);
    world.until(Until::Ready);
}

pub(super) fn invite_next(world: &mut World, previous: &engine::Assignment, key: u8) -> engine::Assignment {
    let task = previous.task;
    if let Some(next) = world.assigned.iter().find(|run| run.task == task && run.attempt > previous.attempt) {
        return next.clone();
    }
    let outcome = milestones::ask(
        world,
        key,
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
        test_access::core(world.root.test_engine()).tasks.task(task).map(|row| &row.phase)
    );
}

fn producer(world: &mut World, run: &engine::Assignment) -> engine::Assignment {
    producer_for(world, run, 96, "Build the contract")
}

fn producer_for(world: &mut World, run: &engine::Assignment, call: u64, words: &str) -> engine::Assignment {
    let before = world.assigned.len();
    let input = format!(r#"{{"words":"{words}","landing":"goal"}}"#);
    let answer = goal_landing::mine(world, run, call, input.as_bytes());
    let Some(engine::CallAnswer::Delegated(changes)) = answer else { panic!("expected a change: {answer:?}") };
    let change = changes[0].task;
    for _ in 0..1000 {
        if let Some(producer) = world.assigned[before..].iter().find(|producer| producer.workstream == change) {
            return producer.clone();
        }
        world.tick();
    }
    let row = world.store.change(change);
    let phase = row
        .as_ref()
        .and_then(|row| row.delegate.clone())
        .and_then(|(producer, _)| test_access::core(world.root.test_engine()).tasks.task(producer))
        .map(|row| &row.phase);
    panic!(
        "change {change} has no producer assignment: state {:?}, delegate {:?}, phase {phase:?}",
        row.as_ref().map(|row| &row.change.state),
        row.as_ref().and_then(|row| row.delegate.clone())
    );
}

fn topic_for(world: &World, task: u64, goal: u64) -> Option<u64> {
    let key = Key::Forge(forge_top::Key::Subscription { task, topic: forge_top::Topic::Documents { goal } });
    let Some(Record::Forge { row }) = world.store.rows.get(&key) else { return None };
    let forge_top::Stored::Subscription(row) = row.as_ref() else { panic!("documents subscription") };
    Some(row.number)
}

fn correction_words(world: &World, task: u64, subscription: u64) -> Vec<&[u8]> {
    live_task(world, task)
        .inbox
        .iter()
        .filter_map(|word| match word.kind {
            tasks::MessageKind::News { subscription: number, class: tasks::NewsClass::Wakes }
                if number == subscription =>
            {
                Some(word.words.as_ref())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn corrections_read_between_are_each_heard_and_wake_a_changes_agent_without_changing_its_snapshot() {
    let (mut world, designer, _) = goal_branch::running_stock_goal();
    let first = save(&mut world, &designer, None, CONTRACTS, CONTENT, edit(CONTRACTS, wire::DocumentEdit::Added));
    let producer = producer(&mut world, &designer);
    let ended = producer_for(&mut world, &designer, 97, "Build then withdraw");
    world.until(Until::Ready);
    assert!(topic_for(&world, ended.task, designer.task).is_some());
    cancel_task_with_key(&mut world, ended.task, 98);
    let ended_inbox = goal_landing::ended(&world, ended.task).expect("the ended task").inbox.clone();
    assert_eq!(topic_for(&world, ended.task, designer.task), None);
    let reader = producer.workspace.documents.as_ref().expect("producer's documents");
    assert_eq!(reader.start, Some(translate::commit(first)));
    let subscription = topic_for(&world, producer.task, designer.task).expect("first assignment subscribes");
    assert_eq!(topic_for(&world, designer.task, designer.task), None);

    let mut change = edit(CONTRACTS, wire::DocumentEdit::Changed);
    change.patch = PATCH.into();
    change.cut = 231;
    let second = save(&mut world, &designer, Some(first), CONTRACTS, b"One review per change.\n", change);
    let mut heard: Vec<Vec<u8>> = Vec::new();
    world.until(Until::Ready);
    heard.extend(correction_words(&world, producer.task, subscription).into_iter().map(<[u8]>::to_vec));
    world.scripted_read_inbox(&producer);
    assert_eq!(
        correction_words(&world, producer.task, subscription),
        Vec::<&[u8]>::new(),
        "read news leaves the inbox"
    );
    let third = save(
        &mut world,
        &designer,
        Some(second),
        b"notes.md",
        b"A note\n",
        edit(b"notes.md", wire::DocumentEdit::Added),
    );
    let short =
        |n| String::from_utf8(forge_top::commit_text(&translate::commit(n))[..12].to_vec()).expect("hex digits");
    let line = |after, before, files| {
        format!(
            "The goal's documents moved to {} from {}: {files}. Your documents directory holds the commit its run started at; the change follows.\n\n",
            short(after),
            short(before),
        )
    };
    let changed = line(second, first, "contracts.md changed")
        + std::str::from_utf8(PATCH).expect("patch text")
        + "[231 bytes cut]";
    let added = line(third, second, "notes.md added");
    assert_eq!(
        tell(&mut world, &designer, wire::DocumentsLanding::Landed(wire::Commit { commit: translate::commit(third) })),
        Some(wire::Answer::Kept)
    );
    world.until(Until::Ready);
    heard.extend(correction_words(&world, producer.task, subscription).into_iter().map(<[u8]>::to_vec));
    assert_eq!(heard, [changed.as_bytes(), added.as_bytes()]);
    assert_eq!(goal_landing::ended(&world, ended.task).expect("the ended task").inbox, ended_inbox);
    assert!(live_task(&world, designer.task).inbox.iter().all(|word| word.words.as_ref() != changed.as_bytes()));
    assert_eq!(reader.start, Some(translate::commit(first)), "the assignment pins its own version");
    world.close();
}

fn read_stale_save(world: &mut World, next: &engine::Assignment, commit: [u8; 32]) {
    let task = next.task;
    assert_eq!(live_task(world, task).phase, tasks::Phase::Active(tasks::Active::Running { attempt: next.attempt }));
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
        "the failure's kept news is still in the inbox"
    );
    let holding = saved.unsaved_holding.as_ref().expect("the failed save starts a holding");
    assert_eq!(holding.holding.state, forge_top::HoldingState::Delivered);
    assert_eq!(holding.line.as_ref(), news.as_bytes());
    let offer = format!("You hold unsaved documents: {news}");
    assert!(
        next.messages
            .iter()
            .any(|word| { word.kind == tasks::MessageKind::Holding && word.words.as_ref() == offer.as_bytes() }),
        "the next run is offered the failure"
    );
    world.scripted_read_inbox(next);
    let holding = record(world, task)
        .expect("the work keeps its documents record")
        .unsaved_holding
        .as_ref()
        .expect("the work keeps its settled holding");
    assert_eq!(holding.holding.state, forge_top::HoldingState::Settled, "a stale save is done once heard");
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

    park_with_documents(&mut world, &designer, forge_top::CopyLanding::Moved);
    let next = world
        .assigned
        .iter()
        .find(|run| run.task == designer.task && run.attempt > designer.attempt)
        .expect("the unsaved documents holding wakes the designer")
        .clone();
    read_stale_save(&mut world, &next, commit);
    let digits = forge_top::commit_text(&commit);
    let short = std::str::from_utf8(&digits[..12]).unwrap();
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
