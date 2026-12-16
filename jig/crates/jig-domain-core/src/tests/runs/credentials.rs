use crate::tests::*;
use jig_domain_link::{Form, Hello, Scheme};

#[test]
fn a_run_waits_while_a_credential_it_needs_is_unusable() {
    let (mut core, limits) = core();
    core.lifecycle.set_opened_for_test(true);
    make_task(&mut core, &limits, 1);
    let mut placed = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Hello {
            worker: 0,
            channel: Token::new(1),
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
        &mut placed,
    );
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Logins { channel: Token::new(1), logins: Box::new([]) },
        &mut placed,
    );
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.accounts };
    let mut out = Queue::uncapped();
    accounts::step(&mut core.accounts, &env, accounts::Event::Want, &mut out);
    while out.pop().is_some() {}
    accounts::step(
        &mut core.accounts,
        &env,
        accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: Duration::from_secs(60),
        }),
        &mut out,
    );
    while out.pop().is_some() {}
    assert_eq!(core.preparation.keep_credentials(1, Box::new([7])), None);
    let context = settings::charters::context(1, 1);
    assert_eq!(core.run_admission(&context, Wall::EPOCH, Box::new([])), RunAdmission::Wait(RunWait::Credential));
    core.preparation.remember_due(1, false);
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    accounts::step(
        &mut core.accounts,
        &env,
        accounts::Event::Credential { number: 7, generation: 1, valid: Duration::from_secs(60) },
        &mut out,
    );
    let context = core.take_due(core.decision.now(), core.decision.wall()).expect("credential frees the waiting task");
    let RunAdmission::Allow(_) = core.run_admission(&context, Wall::EPOCH, Box::new([])) else {
        panic!("credential permits the current allowance")
    };
}
