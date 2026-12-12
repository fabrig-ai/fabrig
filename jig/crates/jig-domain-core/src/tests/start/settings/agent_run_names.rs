//! Startup run names are checked as configuration and never written as settings (jig/docs/design/domain/engine/settings.md, 1).
use super::*;
use crate::start::AgentRunNamesFault as Fault;
use crate::{Record as Stored, RunNames, Write};
use jig_domain_core_vocabulary::documents::summary::{AGENT_RUN_NAMES, AgentRunNames};
use skein_lib::{Decimal, bytes};

fn entry(charter: &[u8], first: &[u8], later: &[u8]) -> AgentRunNames {
    AgentRunNames { charter: charter.into(), runs: RunNames { first: first.into(), later: later.into() } }
}

fn entries(count: u32) -> Box<[AgentRunNames]> {
    let mut names = List::with_capacity(count);
    for number in 0..count {
        let charter = bytes::concat(&[b"charter-", Decimal::of(u64::from(number)).as_bytes()]);
        names
            .push(AgentRunNames {
                charter,
                runs: RunNames { first: b"agent".as_slice().into(), later: b"agent".as_slice().into() },
            })
            .unwrap();
    }
    names.into_boxed()
}

fn start_with(names: Box<[AgentRunNames]>) -> (Core, Env<Limits>) {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    let mut configured = config(401);
    configured.settings.agent_run_names = names;
    configured.defaults.charters[0].name = Some(b"goal".as_slice().into());
    let mut core = new_core(configured, &env.limits).expect("configured core");
    let _begun = core.start_begin(false, env.wall);
    (core, env)
}

#[test]
fn a_start_refuses_malformed_run_names_and_names_the_entry() {
    let goal = entry(b"goal", b"designer", b"coordinator");
    let excessive = entries(AGENT_RUN_NAMES + 1);
    let first_extra = excessive[skein_lib::usize_of(AGENT_RUN_NAMES)].charter.clone();
    for (names, charter, fault) in [
        (
            Box::<[_]>::from([entry(b"Goal", b"designer", b"coordinator")]),
            b"Goal".as_slice().into(),
            Fault::CharterName,
        ),
        (Box::new([entry(b"goal", b"Designer", b"coordinator")]), goal.charter.clone(), Fault::RunNames),
        (Box::new([entry(b"goal", b"designer", b"job")]), goal.charter.clone(), Fault::RunNames),
        (Box::new([goal.clone(), goal.clone()]), goal.charter.clone(), Fault::Duplicate),
        (excessive, first_extra, Fault::Count { bound: AGENT_RUN_NAMES }),
    ] {
        let (mut core, env) = start_with(names);
        let mut out = Queue::uncapped();
        let Action::Refused(failure) = core.start_done(&env, Phase::LoadCore, &mut out) else {
            panic!("the start must refuse {fault:?}");
        };
        assert_eq!(failure, Failure::AgentRunNames { charter, fault });
        assert!(out.is_empty(), "nothing was written or published");
    }
}

#[test]
fn first_start_accepts_run_names_without_resolving_or_reserving_them() {
    let cases: [Box<[AgentRunNames]>; 4] = [
        Box::new([]),
        Box::new([entry(b"goal", b"designer", b"coordinator")]),
        Box::new([entry(b"goal", b"designer", b"designer"), entry(b"unoffered", b"designer", b"coordinator")]),
        entries(AGENT_RUN_NAMES),
    ];
    for names in cases {
        let (mut core, env) = start_with(names);
        let mut out = Queue::uncapped();
        let Action::Commit(_) = core.start_done(&env, Phase::LoadCore, &mut out) else {
            panic!("configured run names fit: {:?}", core.start_failure());
        };
    }
}

#[test]
fn restarting_with_the_same_or_different_run_names_writes_no_settings() {
    let initial = entry(b"goal", b"designer", b"coordinator");
    let (mut first, env) = start_with(Box::new([initial.clone()]));
    let mut seed = Queue::uncapped();
    let Action::Commit(_) = first.start_done(&env, Phase::LoadCore, &mut seed) else {
        panic!("the first start seeds its defaults");
    };
    let header = first.counters.next_commit();
    for given in [initial, entry(b"goal", b"starter", b"finisher")] {
        let (mut restarted, env) = start_with(Box::new([given]));
        assert_eq!(
            restarted.restore_core(CoreRecord::Deployment(header), &env.limits),
            Restored::Deployment { commits: 1 }
        );
        for output in &seed {
            if let Output::Port(Request::Write(Write::Save(Stored::Core(CoreRecord::Settings(row))))) = output {
                assert_eq!(restore(&mut restarted, &env, row.clone()), Restored::Live);
            }
        }
        let mut out = Queue::uncapped();
        super::super::step_phase(restarted.start_done(&env, Phase::LoadCore, &mut out), Phase::LoadInbox);
        let rows = restarted.commit_restored_settings(&env, crate::settings::writes_bound(&env.limits).unwrap());
        for output in &rows {
            if let Output::Port(Request::Write(Write::Save(Stored::Core(CoreRecord::Settings(row))))) = output {
                panic!("run names wrote a setting: {row:?}");
            }
        }
        assert_eq!(restarted.settings.current().newest(), 1);
    }
}
