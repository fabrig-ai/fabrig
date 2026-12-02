#![expect(clippy::disallowed_methods, reason = "ordinary Rust step fixtures, programming-model.md 10.2")]
use super::*;
use crate::{Ended, Launch};
use skein_io::kernel;

#[test]
fn a_window_keeps_its_identity_but_releases_its_invocation_alarms() {
    let mut startup = Startup::new();
    let mut above = Queue::with_capacity(2);
    let mut below = Queue::uncapped();
    let id = [7; 16];
    startup.prepare(&mut above, &mut below);
    startup.window(Window::Resume(id), &mut above, &mut below);
    startup.launch(Time::from_nanos(10), &mut above, &mut below);
    assert_eq!(startup.startup_deadline(), Some(Time::from_nanos(10)));
    startup.initialized(&mut above, &mut below);
    startup.remember(&mut above, &mut below);
    assert_eq!(startup.startup_deadline(), None);
    assert_eq!(startup.session(), super::super::session::uuid(id));
    startup.relay_ended(Some(Time::from_nanos(20)), &mut above, &mut below);
    startup.relay_ended(Some(Time::from_nanos(30)), &mut above, &mut below);
    assert_eq!(startup.eof_deadline(), Some(Time::from_nanos(20)));
    startup.switch(&mut above, &mut below);
    assert_eq!(startup.eof_deadline(), None);
    startup.reset(&mut above, &mut below);
    assert_eq!(startup.phase(), Phase::Idle);
    assert_eq!(startup.running_session(), None);
    assert!(!startup.resuming());
    assert_eq!(startup.recorded(), Some(id));
    assert!(below.is_empty());
}

#[test]
fn closing_a_check_keeps_its_late_spawn_until_every_resource_settles() {
    let mut startup = Startup::new();
    let mut above = Queue::with_capacity(2);
    let mut below = Queue::uncapped();
    let owner = Token::new(10);
    let child = Token::new(20);
    let output = Token::new(21);
    let errors = Token::new(22);
    let mut requests = Queue::uncapped();
    let command = Command::new(
        owner,
        Launch {
            reach: None,
            program: b"/claude".as_slice().into(),
            arguments: Box::default(),
            environment: Box::default(),
            root: kernel::Fd::new(30),
            directory: Box::default(),
        },
        Time::from_nanos(10),
        128,
        &mut requests,
    );
    startup.checking(command, &mut above, &mut below);
    below.clear();
    startup.close(&mut above, &mut below);
    assert_eq!(startup.phase(), Phase::Ending);
    assert!(startup.owns(owner));
    assert_eq!(startup.check().expect("closing check").next_deadline(), None);
    assert!(below.is_empty());
    assert_eq!(
        startup.io_event(
            Time::from_nanos(1),
            io::Event::Spawned { owner, child, pipes: Box::new([output, errors]) },
            &mut above,
            &mut below
        ),
        None
    );
    assert!(
        below
            .iter()
            .filter_map(|effect| match effect {
                Below::Io(request) => Some(request),
                Below::File { .. } => None,
            })
            .any(|request| *request
                == io::Request::Signal {
                    child,
                    to: kernel::Target::Child,
                    signal: kernel::Signal::Kill,
                    reason: kernel::Reason::Closed
                })
    );
    assert_eq!(
        startup.io_event(
            Time::from_nanos(1),
            io::Event::Exited { owner, exit: kernel::Exit::Signal(9) },
            &mut above,
            &mut below
        ),
        None
    );
    for closed in [owner, output, errors] {
        assert_eq!(
            startup.io_event(Time::from_nanos(1), io::Event::Closed { owner: closed }, &mut above, &mut below),
            None
        );
        if closed != errors {
            assert!(startup.check().expect("retained check").ended().is_none());
        }
    }
    assert_eq!(startup.check().expect("settled check").ended(), Some(Ended::Deadline { detail: &[] }));
    startup.checked(&mut above, &mut below);
    assert!(!startup.owns(owner));
    startup.ended(&mut above, &mut below);
    assert_eq!(startup.phase(), Phase::Ended);
}
