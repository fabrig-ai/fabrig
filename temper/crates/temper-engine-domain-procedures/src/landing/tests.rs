use super::{Duration, forge, prepare_job_spec};
use skein_lib::{Env, Queue, Time, Wall};
use temper_engine_domain_limits::Limits;
use temper_engine_domain_settings::startup::forge_limits;
use temper_engine_step_kit::{
    project_charters::{connected_forge_record, owned_repository},
    start::limits,
};

mod forming;
mod job_history;
mod members;
mod pending;
mod preparation;
mod refused;
mod results;

const CONNECTOR: u16 = 0;
const SHA1: [u8; 32] = [
    0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef,
    0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

fn two_forges() -> (forge::Domain, Env<Limits>) {
    let mut limits = limits();
    limits.forge.repositories = 3;
    limits.forge.client.repositories = 3;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let first = temper_engine_step_kit::start::configured_forges().first().unwrap().clone();
    let third = forge::Configured { number: 3, ..first.clone() };
    let mut forge = forge::Domain::new(&forge_limits(&env.limits), 7, config, &[], &[first, third], false)
        .expect("bounded forge fixture");
    forge.restore_begin(env.wall);
    for number in [1, 3] {
        let event = forge::Event::Restore { record: forge::Stored::Forge(connected_forge_record(number, None)) };
        forge::step(&mut forge, &env.with(env.limits.forge), event, &mut Queue::uncapped());
        let event = forge::Event::Restore { record: forge::Stored::Repository(owned_repository(number)) };
        forge::step(&mut forge, &env.with(env.limits.forge), event, &mut Queue::uncapped());
    }
    (forge, env)
}

fn restore(forge: &mut forge::Domain, env: &Env<Limits>, record: forge::Stored) {
    forge::step(forge, &env.with(forge_limits(&env.limits)), forge::Event::Restore { record }, &mut Queue::uncapped());
}

#[test]
fn a_prepare_job_has_at_least_ten_minutes_and_covers_the_deployment_hook_ceiling() {
    let mut limits = limits().forge;
    assert_eq!(prepare_job_spec(Box::new([]), &limits).deadline, Duration::from_secs(3_600));
    for (millis, seconds) in [(300_000, 600), (1_800_500, 1_801), (86_400_000, 86_400)] {
        limits.hook_timeout_max_ms = millis;
        let job = prepare_job_spec(Box::new([]), &limits);
        assert_eq!(job.deadline, Duration::from_secs(seconds), "deployment hook ceiling {millis} ms");
    }
}
