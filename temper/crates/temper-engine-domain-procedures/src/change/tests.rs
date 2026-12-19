use super::*;
mod landing;
use skein_lib::{List, Queue, Time, Wall};
use temper_engine_step_kit::{project_charters::owned_repository, start::limits};

/// A forge whose project 5 has `org/repo` (forge 1) and `org/extra` (forge 3), and whose project 6 has another.
fn adopted() -> forge::Domain {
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
