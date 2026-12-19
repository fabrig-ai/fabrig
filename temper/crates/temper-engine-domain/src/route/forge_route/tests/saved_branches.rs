//! A closing task's saved work names the branches the forge deletes as it closes.
use super::super::{forge, saved_branches, tasks};
use super::two_forges;
use alloc::boxed::Box;

const TASK: u64 = 7;
const ROOT: u64 = 1;

fn saved(connector: u16, forge: u16, repository: u32) -> tasks::SavedResource {
    tasks::SavedResource {
        connector,
        path: Box::new([Box::from(forge.to_be_bytes().as_slice()), Box::from(repository.to_be_bytes().as_slice())]),
    }
}

fn branch(forge: u16, repository: u32, task: u64) -> forge::Name {
    let name = skein_lib::Decimal::of(task);
    let marker = skein_lib::bytes::concat(&[b"s", name.as_bytes()]);
    forge::Name {
        forge,
        repository,
        what: forge::What::Branch(Box::new([
            Box::from(b"temper".as_slice()),
            Box::from(b"1".as_slice()),
            marker.as_ref().into(),
        ])),
    }
}

#[test]
fn saved_work_names_its_tasks_branch_in_each_repository_the_forge_holds() {
    let (domain, env) = two_forges();
    let ours = domain.config.forge_connector;
    let other = ours.checked_add(1).expect("another connector");
    let (first, second) = (saved(ours, 1, 1), saved(ours, 3, 1));
    for (what, resources, expected) in [
        ("nothing saved", &[][..], Box::<[forge::Name]>::from([])),
        ("one repository", &[first.clone()][..], Box::from([branch(1, 1, TASK)])),
        (
            "two forges' repositories",
            &[first.clone(), second.clone()][..],
            Box::from([branch(1, 1, TASK), branch(3, 1, TASK)]),
        ),
        ("another connector's work", &[saved(other, 1, 1)][..], Box::from([])),
        ("a repository the forge does not hold", &[saved(ours, 9, 9)][..], Box::from([])),
        (
            "a malformed path",
            &[tasks::SavedResource { connector: ours, path: Box::new([Box::from(b"x".as_slice())]) }][..],
            Box::from([]),
        ),
    ] {
        assert_eq!(saved_branches(&domain, &env, TASK, ROOT, resources).as_ref(), expected.as_ref(), "{what}");
    }
}
