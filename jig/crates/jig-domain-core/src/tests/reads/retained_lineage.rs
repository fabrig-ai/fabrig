//! Complete stored ancestry must not keep the live walk's provisional cut.
use crate::engine::Peer;
use crate::engine::store as engine_store;
use crate::tests::*;

const ROOT: u64 = 96;
const MIDDLE: u64 = 97;
const PARENT: u64 = 98;
const CHILD: u64 = 99;
// One parent fits the document's one line; two subscriptions exceed it.
const LINES: u32 = 1;

fn task_with_stored_parent(subscriptions: Box<[tasks::Subscription]>) -> Box<Task> {
    let (mut core, mut limits) = watch_core();
    limits.documents.lines = LINES;
    task_with_stored_lineage(&mut core, &limits, &[PARENT], subscriptions)
}

fn task_with_stored_lineage(
    core: &mut Core,
    limits: &Limits,
    ancestors: &[u64],
    subscriptions: Box<[tasks::Subscription]>,
) -> Box<Task> {
    let mut sample = core.tasks.task(1).unwrap().clone();
    sample.root = *ancestors.last().expect("root");
    sample.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
        raised: Box::new([]),
        words: Box::new([]),
    }));
    let child_depth = u32::try_from(ancestors.len()).expect("fixture depth");
    let mut depth = child_depth;
    let mut requesters = ancestors.iter().skip(1);
    let mut linked = List::allocated(child_depth);
    for number in ancestors {
        depth = depth.checked_sub(1).expect("one depth per ancestor");
        let mut ancestor = sample.clone();
        ancestor.number = *number;
        ancestor.depth = depth;
        if let Some(requester) = requesters.next() {
            ancestor.requester = tasks::Party::Task(*requester);
        }
        linked.push(Box::new(ancestor)).expect("room for every ancestor");
    }
    let mut child = sample;
    child.number = CHILD;
    child.requester = tasks::Party::Task(PARENT);
    child.depth = child_depth;
    child.subscriptions = subscriptions;
    let mut row = stored_row(Record::Tasks(tasks::Stored::Ended(Box::new(child))), None);
    row.ancestors = ancestors.into();
    row.linked = linked.into_boxed();
    let Peer::Store(engine_store::Out::Load { load, .. }) =
        read_start(core, limits, 10, crate::reads::Read::Task { task: CHILD })
    else {
        panic!("retained task load")
    };
    let answer = loaded_answer(
        core,
        limits,
        load,
        engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([row]), next: None }),
    );
    let Some(crate::reads::Answer::Ended(value)) = answer else { panic!("retained task document: {answer:?}") };
    let crate::reads::EndedValue::Task { document, .. } = value.value else { panic!("task") };
    document
}

#[test]
fn a_complete_stored_lineage_keeps_its_document_whole() {
    let task = task_with_stored_parent(Box::new([]));
    assert!(!task.cut);
    assert_eq!(task.lineage.len(), LINES);
    assert_eq!(task.lineage.get(0).unwrap().number, PARENT);
}

#[test]
fn a_stored_lineage_shows_the_nearest_ancestors_root_first() {
    let (mut core, mut limits) = watch_core();
    limits.tasks.depth = 4;
    for (lines, expected, cut) in [(2, &[MIDDLE, PARENT][..], true), (3, &[ROOT, MIDDLE, PARENT][..], false)] {
        limits.documents.lines = lines;
        let task = task_with_stored_lineage(&mut core, &limits, &[PARENT, MIDDLE, ROOT], Box::new([]));
        assert_eq!(task.lineage.as_slice().len(), expected.len(), "{lines} lines");
        for (chip, number) in task.lineage.iter().zip(expected) {
            assert_eq!(chip.number, *number, "{lines} lines");
        }
        assert_eq!(task.cut, cut, "{lines} lines");
        core.reclaim();
    }
}

#[test]
fn a_complete_stored_lineage_keeps_another_lists_cut() {
    let task = task_with_stored_parent(Box::new([
        tasks::Subscription { number: 1, kind: tasks::SubscriptionKind::Timer { at: Wall::EPOCH, period: None } },
        tasks::Subscription { number: 2, kind: tasks::SubscriptionKind::Timer { at: Wall::EPOCH, period: None } },
    ]));
    assert!(task.cut);
    assert_eq!(task.subscriptions.len(), LINES);
    assert_eq!(task.lineage.len(), LINES);
    assert_eq!(task.lineage.get(0).unwrap().number, PARENT);
}
