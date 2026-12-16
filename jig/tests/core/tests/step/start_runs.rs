//! Decision opening gates stale listings when the start opens (domain/engine/restart.md, domain/engine/fleet.md).
use jig_core_kit::fixtures::start::Start;
use jig_domain_core::engine::{Peer, host};
use jig_domain_core::test_access;
use jig_domain_link::{Hello, Hosting, LinkDown};
use skein_lib::{Duration, Env, Time, Token, Wall};

fn listing(start: &mut Start, worker: u32) -> Vec<(Token, Token, Token)> {
    let channel = Token::new(7 + u64::from(worker));
    let run = Token::new(41 + u64::from(worker));
    let attempt = Token::new(11);
    start.step(jig_domain_core::Event::Host(
        host::Channel(channel),
        host::In::Hello {
            worker,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([Hosting { run, attempt, phase: jig_domain_link::Phase::Active }]),
            },
        },
    ));
    let mut cancelled = Vec::new();
    while let Some(output) = start.out.pop() {
        if let jig_domain_core::Request::Held(Peer::Host(
            host::Channel(channel),
            host::Down::Link(LinkDown::Cancel { run, attempt }, _),
        )) = output
        {
            cancelled.push((channel, run, attempt));
        }
    }
    cancelled
}

#[test]
fn stale_worker_listings_cancel_only_after_either_start_opens() {
    {
        let mut limits = jig_test_profile::limits().engine;
        limits.fleet.workers = 2;
        let mut configured = jig_test_profile::config(301).core;
        configured.defaults.workers = Box::new([
            jig_domain_core::settings::WorkerSetting {
                number: 1,
                name: Box::from(b"alpha".as_slice()),
                places: 1,
                digest: Some([7; 32]),
                withdrawn: false,
            },
            jig_domain_core::settings::WorkerSetting {
                number: 2,
                name: Box::from(b"beta".as_slice()),
                places: 1,
                digest: Some([7; 32]),
                withdrawn: false,
            },
        ]);
        let engine = jig_test_profile::new_engine(configured, &limits).expect("configured engine");
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let mut start = Start::new(engine, env, false);
        // The held Wires continuation is the last point before open the ports expose.
        start.before_open();
        assert!(!test_access::core(&start.engine).start_opened());
        assert!(!test_access::core(&start.engine).start_opened());
        assert_eq!(listing(&mut start, 0).len(), 0);
        start.advance();
        assert_eq!(start.phases.last(), Some(&None));
        assert!(test_access::core(&start.engine).start_opened());
        assert!(test_access::core(&start.engine).start_opened());
        assert_eq!(listing(&mut start, 1), [(Token::new(8), Token::new(42), Token::new(11))]);
    }
}
