//! Where a change's delegates start: a repair on the change's branch, a resolver in a merge in progress, a gate
//! on the reviewed branch, none of them landing or pinned a document head.
use super::*;
use temper_engine_domain_forge_change as change;

const CHILD: u64 = 90;

#[test]
fn a_change_delegate_starts_where_its_kind_works_and_lands_nowhere() {
    let branch: Box<[u8]> = b"temper/51".as_slice().into();
    let base: Box<[u8]> = b"main".as_slice().into();
    // (kind, whether the change has a head, start, the branch pushed to and the task that holds it)
    let rows = [
        (
            change::Delegate::Repair(change::Repair::Ci),
            true,
            items::Start::Branch(branch.clone()),
            Some((&branch, true)),
        ),
        (
            change::Delegate::Repair(change::Repair::Gate(1)),
            true,
            items::Start::Branch(branch.clone()),
            Some((&branch, true)),
        ),
        (
            change::Delegate::Resolve { base: fixtures::BASE },
            true,
            items::Start::Merge { branch: branch.clone(), base: fixtures::BASE },
            Some((&branch, true)),
        ),
        (
            change::Delegate::Resolve { base: fixtures::BASE },
            false,
            items::Start::Merge { branch: base.clone(), base: fixtures::BASE },
            Some((&branch, true)),
        ),
        (change::Delegate::Gate { number: 1, head: fixtures::HEAD }, true, items::Start::Branch(branch.clone()), None),
    ];
    for (index, (kind, headed, start, push)) in rows.into_iter().enumerate() {
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let mut row = fixtures::opening_row();
        row.change.last_head = headed.then_some(fixtures::HEAD);
        row.delegate = Some((CHILD, kind));
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        let item = d
            .workspace_item(items::Seed {
                project: 5,
                modify: true,
                task: CHILD,
                parent: Some(fixtures::CHANGE),
                repository: REPO,
                run_branch: Box::from(b"run".as_slice()),
                saved_branch: None,
            })
            .expect("the delegate's item");
        assert_eq!(item.start, start, "row {index}");
        match push {
            Some((branch, _)) => {
                assert_eq!(item.push.as_deref(), Some(&branch[..]), "row {index}");
                assert_eq!(item.holder, Some(fixtures::CHANGE), "row {index}");
            }
            None => {
                assert_eq!(item.push, None, "row {index}");
                assert_eq!(item.holder, None, "row {index}");
            }
        }
        assert_eq!(item.landing, None, "row {index}");
        assert_eq!(item.pin, None, "row {index}");
    }
}
