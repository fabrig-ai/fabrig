//! Root admission by variant and backlog (programming-model.md, 7.1–7.2).

use crate::{Domain, Event, Limits, step};
use alloc::boxed::Box;
use jig_domain_core::engine::{self, party};
use skein_lib::Env;

pub use jig_domain_core::engine::Class;

/// Class an event by its variant and payload alone.
#[must_use]
pub fn class(event: &Event) -> Class {
    match event {
        Event::CoreForTest(event) => {
            if event.new_work() {
                Class::New
            } else {
                Class::Taken
            }
        }
        Event::Engine(input) => engine::class(input),
        Event::Timer(timer) => {
            if timer.new_work() {
                Class::New
            } else {
                Class::Taken
            }
        }
        Event::Link { link, .. } => link.class(),
        Event::Connector { event, .. } => match event.new_work() {
            Some(false) => Class::Taken,
            Some(true) => Class::New,
            None => unreachable!("settings routing: apps-world"),
        },
        Event::WatchApplication { .. }
        | Event::ReadApplication { .. }
        | Event::Application { .. }
        | Event::Credential { .. }
        | Event::StartBegin { .. }
        | Event::ProjectionEffect { .. }
        | Event::TopicCall { .. }
        | Event::EffectCall { .. } => Class::New,
        Event::Store(_)
        | Event::WriterRead { .. }
        | Event::Stop
        | Event::ConnectorTimer { .. }
        | Event::ConnectorPage { .. }
        | Event::StartPageRefused { .. }
        | Event::CallAnswered { .. }
        | Event::Turn { .. }
        | Event::Answer { .. }
        | Event::Committed { .. }
        | Event::Failed { .. } => Class::Taken,
    }
}

/// Return new work to its owner at the watermark; store answers keep arrival order.
#[expect(clippy::result_large_err, reason = "the admission boundary returns the original owned event")]
pub fn try_step(domain: &mut Domain, env: &Env<Limits>, event: Event) -> Result<(), Event> {
    match event {
        Event::Engine(engine::Event::Party(party::In::PublicRead { reply, read })) => {
            if public_admits(domain, &env.limits) {
                step(domain, env, Event::Engine(engine::Event::Party(party::In::PublicRead { reply, read })));
            } else {
                crate::client_documents::public_busy(domain, reply);
            }
            Ok(())
        }
        event @ (Event::Committed { .. } | Event::Failed { .. }) => {
            step(domain, env, event);
            Ok(())
        }
        event @ (Event::Store(_)
        | Event::Engine(engine::Event::Store(_))
        | Event::ConnectorPage { .. }
        | Event::StartPageRefused { .. }) => {
            domain.store_answers.push(Box::new(event));
            Ok(())
        }
        Event::CoreForTest(event) if crate::test_support::is_notes_answer(&event) => {
            let event = Event::CoreForTest(event);
            domain.store_answers.push(Box::new(event));
            Ok(())
        }
        event @ (Event::Link { .. }
        | Event::Stop
        | Event::WatchApplication { .. }
        | Event::ReadApplication { .. }
        | Event::Application { .. }
        | Event::WriterRead { .. }
        | Event::ConnectorTimer { .. }
        | Event::StartBegin { .. }
        | Event::Timer(..)
        | Event::Engine(..)
        | Event::CoreForTest(..)
        | Event::Credential { .. }
        | Event::Connector { .. }
        | Event::ProjectionEffect { .. }
        | Event::TopicCall { .. }
        | Event::EffectCall { .. }
        | Event::CallAnswered { .. }
        | Event::Turn { .. }
        | Event::Answer { .. }) => {
            if class(&event) == Class::New && !admits(domain, &env.limits) {
                return Err(event);
            }
            step(domain, env, event);
            Ok(())
        }
    }
}

/// What the root holds of admitted work, in entries (the draft's 4.1):
/// the journal's backlog, the queued store answers, and its own `now`
/// and `busy` outputs not yet released.
pub(crate) fn backlog(domain: &Domain) -> u64 {
    domain
        .journal
        .backlog()
        .checked_add(u64::from(domain.store_answers.len()))
        .expect("four u32 counts fit in u64")
        .checked_add(u64::from(domain.now.len()))
        .expect("five u32 counts fit in u64")
        .checked_add(u64::from(domain.busy.len()))
        .expect("six u32 counts fit in u64")
}

/// Public reads enter only while the journal runs and the backlog is under the public watermark.
pub(crate) fn public_admits(domain: &Domain, limits: &Limits) -> bool {
    !domain.journal.stopped() && backlog(domain) < u64::from(limits.public_watermark)
}

pub(crate) fn admits(domain: &Domain, limits: &Limits) -> bool {
    !domain.journal.stopped() && backlog(domain) < u64::from(limits.watermark)
}

pub(super) fn resume(domain: &mut Domain, env: &Env<Limits>) {
    for _ in 0..domain.store_answers.len() {
        if domain.journal.stopped() {
            break;
        }
        let event = domain.store_answers.pop().expect("queued store terminal");
        step(domain, env, *event);
    }
}

#[cfg(test)]
mod tests {
    use super::try_step;
    use crate::{Event, tests::fixtures};
    use jig_domain_core::engine::{self, party};
    use jig_domain_core::test_access;
    use jig_domain_host::LinkUp as Up;

    use skein_lib::{ReplyTo, Token};

    #[test]
    fn link_calls_are_new_work_and_new_work_waits_at_the_watermark() {
        let env = fixtures::env();
        let mut domain = fixtures::domain();
        let commits = fixtures::fill_to_watermark(&mut domain, &env);
        // These synthetic commits stand in for decisions that saved their headers.
        for _ in 0..commits {
            test_access::core_mut(&mut domain.engine).counters.next_commit();
        }
        let event = Event::Engine(engine::Event::Party(party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party { reply: ReplyTo::new(Token::new(7)), sign_in: 1, key: [1; 16] },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task: 1,
                    words: b"kept".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            )),
            carrying: None,
            models: Box::new([]),
        }));
        let event = try_step(&mut domain, &env, event).expect_err("new work waits at the watermark");
        let Event::Engine(engine::Event::Party(party::In::Act { act, carrying: None, .. })) = &event else {
            panic!("unadmitted input returns to its owner");
        };
        let [jig_domain_contract::ops::Op::Message { words, kind: jig_domain_contract::ops::MessageKind::Words, .. }] =
            act.ops.as_slice()
        else {
            panic!("same party input");
        };
        assert_eq!(words.as_ref(), b"kept");
        try_step(&mut domain, &env, Event::Committed { number: 1, fill: 0 }).expect("commit answers are taken");
        try_step(&mut domain, &env, event).expect("the same input enters below the watermark");
        let (run, call, deadline) = (Token::new(1), Box::<[u8]>::default(), skein_lib::Duration::ZERO);
        let up = Up::Call {
            contract: 1,
            run,
            attempt: run,
            tool: call.clone(),
            input: call.clone(),
            call,
            writes: false,
            deadline,
        };
        assert_eq!(super::class(&Event::Link { channel: run, link: crate::link::Event::Up(up) }), super::Class::New);
    }
}

#[cfg(test)]
mod expiry_tests {
    use crate::{Event, tests::fixtures};
    use jig_domain_core::test_access;
    use jig_domain_people as people;
    use skein_lib::{Queue, Time, Wall};

    #[test]
    fn wall_expiry_is_taken_at_the_watermark() {
        let mut env = fixtures::env();
        let mut domain = fixtures::domain();
        test_access::core_mut(&mut domain.engine).people.start_restore(env.wall);
        let expiry = Wall::from_nanos(10);
        let mut ignored = Queue::uncapped();
        for record in [
            people::Stored::Person {
                number: 1,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
                    login: Box::new([]),
                    name: Box::new([]),
                },
            },
            people::Stored::SignIn { number: 1, person: 1, expires: expiry },
        ] {
            people::step(
                &mut test_access::core_mut(&mut domain.engine).people,
                &env.with(env.limits.core.people),
                people::Event::Restore { record },
                &mut ignored,
            );
        }
        let people_env = env.with(env.limits.core.people);
        assert!(test_access::core_mut(&mut domain.engine).people.start_link());
        test_access::core_mut(&mut domain.engine).people.start_sweep();
        assert!(test_access::core_mut(&mut domain.engine).people.start_complete(&people_env));
        assert!(domain.engine.core().people.ready());
        let commits = fixtures::fill_to_watermark(&mut domain, &env);
        for _ in 0..commits {
            test_access::core_mut(&mut domain.engine).counters.next_commit();
        }
        env.now = Time::from_nanos(2);
        env.wall = expiry;
        super::try_step(&mut domain, &env, Event::Timer(jig_domain_core::Timer::People))
            .expect("sign-in expiry advances admitted work even at the watermark");
        assert_eq!(domain.engine.core().people.sign_in_person(1), None);
        assert_eq!(domain.engine.core().people.next_wall_expiry(), None);
        assert_eq!(domain.engine.core().people.next_deadline(), None);
    }
}
