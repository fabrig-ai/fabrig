use super::*;
mod landing;
use skein_lib::{List, Queue, Time, Wall};
use temper_engine_step_kit::{project_charters::owned_repository, start::limits};

/// A forge whose project 5 has `org/repo` (forge 1) and `org/extra` (forge 3), and whose project 6 has another.
pub(crate) fn adopted() -> forge::Domain {
    let mut limits = limits();
    limits.forge.repositories = 4;
    limits.forge.client.repositories = 4;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let mut configured = List::with_capacity(3);
    for number in [1, 3, 4] {
        let row = forge::Configured {
            admin_connect: false,
            bot: Box::new([]),
            owned: None,
            git: Box::new([]),
            web: None,
            read_only: false,
            number,
            kind: forge::Kind::Forgejo,
            mode: forge::Mode::Owned,
            asked: true,
        };
        configured.push(row).expect("bounded forges");
    }
    let configured = configured.into_boxed();
    let mut forge =
        forge::Domain::new(&env.limits.forge, 7, config, &[], &configured, false).expect("bounded forge fixture");
    forge.restore_begin(env.wall);
    let extra = forge::Repository { name: b"extra".as_slice().into(), ..owned_repository(3) };
    let other = forge::Repository { project: 6, name: b"other".as_slice().into(), ..owned_repository(4) };
    for row in [owned_repository(1), extra, other] {
        let record = forge::Event::Restore { record: forge::Stored::Repository(row) };
        forge::step(&mut forge, &env.with(env.limits.forge), record, &mut Queue::uncapped());
    }
    let restored = forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic };
    forge::step(&mut forge, &env.with(env.limits.forge), restored, &mut Queue::uncapped());
    forge
}

fn names(names: &[&[u8]]) -> Box<[Box<[u8]>]> {
    let mut list = List::with_capacity(3);
    for name in names {
        list.push(Box::from(*name)).expect("bounded names");
    }
    list.into_boxed()
}

/// The name of the repository a read of `named` reaches in `project`, or why none.
fn read(forge: &forge::Domain, project: u32, named: Option<&[u8]>) -> Result<Box<[u8]>, tasks::Refusal> {
    match named_repository(forge, project, named) {
        Ok(row) => Ok(row.name),
        Err(refusal) => Err(refusal),
    }
}

#[test]
fn a_read_names_the_only_repository_or_none_of_two() {
    let forge = adopted();
    assert_eq!(read(&forge, 6, None), Ok(b"other".as_slice().into()), "a project's only repository needs no name");
    assert_eq!(read(&forge, 6, Some(b"org/other")), Ok(b"other".as_slice().into()));
    assert_eq!(read(&forge, 5, None), Err(tasks::Refusal::Unknown), "two repositories are told apart by a name");
    assert_eq!(read(&forge, 5, Some(b"")), Err(tasks::Refusal::Unknown), "an empty name is no name");
    assert_eq!(read(&forge, 5, Some(b"org/extra")), Ok(b"extra".as_slice().into()));
    assert_eq!(read(&forge, 5, Some(b"org/missing")), Err(tasks::Refusal::Unknown));
    assert_eq!(
        read(&forge, 5, Some(b"org/other")),
        Err(tasks::Refusal::Unknown),
        "another project's repository is not read"
    );
    assert_eq!(read(&forge, 7, None), Err(tasks::Refusal::Unknown), "a project with none has none to read");
}

#[test]
fn a_refused_read_lists_the_project_repositories_alone() {
    let forge = adopted();
    assert_eq!(read_repositories(&forge, 5), names(&[b"org/repo", b"org/extra"]));
    assert_eq!(read_repositories(&forge, 6), names(&[b"org/other"]));
    assert!(read_repositories(&forge, 7).is_empty());
}

#[test]
fn a_changes_after_names_a_task_or_an_earlier_change_of_its_call_and_a_name_is_used_once() {
    let call = |name: Option<&[u8]>, after: &[boundary::ChangeAfter]| {
        #[expect(clippy::manual_map, reason = "step code matches an optional name without closures")]
        let named = match name {
            Some(name) => Some(Box::from(name)),
            None => None,
        };
        boundary::ChangeCall {
            name: named,
            after: after.into(),
            ..boundary::ChangeCall::words(b"Polish".as_slice().into(), None)
        }
    };
    let judged =
        |change: &boundary::ChangeCall, earlier: &[boundary::ChangeCall]| match change_dependencies(change, earlier) {
            Ok(found) => Ok(found),
            Err(ChangeRefused::Refusal(why)) => Err(why),
            Err(ChangeRefused::Words(words)) => panic!("a refusal in words: {words:?}"),
        };
    let found = |dependencies: &[Dependency]| Ok(Box::<[Dependency]>::from(dependencies));
    let named = |name: &[u8]| boundary::ChangeAfter::Name(name.into());
    let first = call(Some(b"first"), &[]);
    let second = call(Some(b"second"), &[named(b"first")]);
    let third = call(None, &[named(b"second"), boundary::ChangeAfter::Task(9), named(b"first")]);
    assert_eq!(judged(&first, &[]), found(&[]));
    assert_eq!(judged(&second, core::slice::from_ref(&first)), found(&[Dependency::Batch(0)]));
    assert_eq!(
        judged(&third, &[first.clone(), second]),
        found(&[Dependency::Batch(1), Dependency::Existing(9), Dependency::Batch(0)]),
        "in the order named, by the place of each name in the call"
    );
    assert_eq!(
        judged(&call(Some(b"second"), &[named(b"first")]), &[]),
        Err(tasks::Refusal::Dependencies),
        "a name no earlier change has"
    );
    assert_eq!(
        judged(&call(Some(b"first"), &[]), core::slice::from_ref(&first)),
        Err(tasks::Refusal::Duplicate),
        "a name of the call is used once"
    );
}
