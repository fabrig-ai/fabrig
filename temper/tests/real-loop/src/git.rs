//! Hosted fake git on the real filesystem, sharing the caller's pipe lifecycle.
use crate::world::{Kind, Proc};
use skein_world::{HostedProgram, Inherited, StartupRoot};
use std::cell::RefCell;
use temper_fake_git_hosted::Typed;

thread_local! { static SHARED: RefCell<Option<Typed>> = const { RefCell::new(None) }; }
pub(crate) fn warm_runtime() {
    SHARED.with(|_| {});
}
/// The hosted factory is a function pointer. Lend it this world's transport
/// only while the loop runs, including a loop that returns a finding.
pub(crate) fn with_transport<T>(transport: Typed, run: impl FnOnce() -> T) -> T {
    SHARED.with(|shared| {
        assert!(shared.borrow().is_none(), "no forge transport from a preceding story");
        *shared.borrow_mut() = Some(transport);
        let outcome = run();
        drop(shared.borrow_mut().take());
        outcome
    })
}
#[must_use]
fn transport() -> Typed {
    SHARED.with(|shared| shared.borrow().as_ref().expect("world's forge").clone())
}
fn git(spawn: &skein_io::kernel::Spawn, inherited: &Inherited) -> Proc {
    Proc::new(Kind::Git(Box::new(temper_fake_git_hosted::git(spawn, inherited, transport()))))
}
pub(crate) fn program() -> HostedProgram<Proc> {
    HostedProgram { program: b"/usr/bin/git".as_slice().into(), make: git, instances: 1, operations: 1 }
}
#[cfg(test)]
#[test]
fn a_failed_forge_run_clears_its_transport_before_the_next() {
    let (first, _) = crate::forge::State::new(crate::forge::fixture());
    let (next, _) = crate::forge::State::new(crate::forge::fixture());
    let failed = with_transport(first.transport, || Err::<(), _>("referee finding"));
    assert_eq!(failed, Err("referee finding"));
    assert!(with_transport(next.transport, || SHARED.with(|slot| slot.borrow().is_some())));
    SHARED.with(|slot| assert!(slot.borrow().is_none(), "no story's transport survives"));
}

pub(crate) fn roots(spawn: &skein_io::kernel::Spawn) -> Vec<StartupRoot> {
    vec![StartupRoot {
        name: b"worker".as_slice().into(),
        path: skein_shell::keeper::descriptor_path(spawn.root)
            .unwrap_or_else(|error| panic!("git worker root {:?}: {error:?}", spawn.root)),
    }]
}
