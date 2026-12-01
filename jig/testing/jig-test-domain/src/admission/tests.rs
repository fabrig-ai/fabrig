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
            &env.with(env.limits.engine.people),
            people::Event::Restore { record },
            &mut ignored,
        );
    }
    let people_env = env.with(env.limits.engine.people);
    assert!(test_access::core_mut(&mut domain.engine).people.start_link());
    test_access::core_mut(&mut domain.engine).people.start_sweep();
    assert!(test_access::core_mut(&mut domain.engine).people.start_complete(&people_env));
    assert!(test_access::core(&domain.engine).people.ready());
    let commits = fixtures::fill_to_watermark(&mut domain, &env);
    for _ in 0..commits {
        test_access::core_mut(&mut domain.engine).counters.next_commit();
    }
    env.now = Time::from_nanos(2);
    env.wall = expiry;
    super::try_step(&mut domain, &env, Event::Timer(jig_domain_core::Timer::People))
        .expect("sign-in expiry advances admitted work even at the watermark");
    assert_eq!(test_access::core(&domain.engine).people.sign_in_person(1), None);
    assert_eq!(test_access::core(&domain.engine).people.next_wall_expiry(), None);
    assert_eq!(test_access::core(&domain.engine).people.next_deadline(), None);
}
