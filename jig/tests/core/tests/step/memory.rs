use jig_domain_core as core;
use jig_domain_core::test_access;
use skein_lib::{Env, Time, Wall};
use skein_world::domain::heap::Meter;

/// Empty closure: 992 measured additional bytes plus a quarter, rounded up
/// to two significant digits.
const EMPTY_CLOSURE_HEAP_CEILING: u64 = 1_300;

// Peak 4,255 bytes measured 10-29; testing-strategy.md 6.
const FINISHING_QUERIES_HEAP_CEILING: u64 = 5_400;

#[test]
fn settled_finishing_queries_allocate_nothing_and_empty_closure_stays_under_its_heap_ceiling() {
    let limits = jig_test_profile::limits().engine;
    let meter = Meter::new();
    meter.start();
    let mut domain = jig_test_profile::new_engine(jig_test_profile::config(192).core, &limits).expect("fixture core");
    test_access::core_mut(&mut domain).counters = core::Counters::new(test_access::core(&domain).counters.deployment());
    let setup = meter.end();
    // The current catalogue adds a boxed default, the resolved charter map and a
    // charter-model row per charter; two run-byte bounds cover the owned model and policy bytes.
    let bound = FINISHING_QUERIES_HEAP_CEILING
        + skein_lib::Map::<u32, core::Charter>::price(limits.tasks.charters).expect("resolved charter map")
        + u64::try_from(size_of::<jig_domain_tasks::CharterModels>()).expect("charter-model row")
            * u64::from(limits.tasks.charters)
        + u64::from(limits.run_bytes) * 2
        + u64::try_from(size_of::<core::settings::CatalogueModel>()).expect("catalogue record")
        + u64::try_from(size_of::<core::EndpointFacts>()).expect("endpoint facts");
    meter.check(setup, bound, &limits);
    let held = meter.held();
    meter.start();
    for _ in 0..100 {
        assert!(core::engine::idle(&domain));
    }
    let queries = meter.end();
    assert_eq!((queries.held(), queries.peak()), (held, held));
    meter.check(queries, bound, &limits);
    meter.start();
    let mut out = skein_lib::Queue::uncapped();
    core::engine::finish(&mut domain, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, &mut out);
    let closed = meter.end();
    assert!(out.is_empty());

    assert!(closed.peak() - held <= EMPTY_CLOSURE_HEAP_CEILING, "empty closure stays under its heap ceiling");
    drop(out);
    meter.check(closed, bound, &limits);
    meter.start();
    let mut quiet = skein_lib::Queue::with_capacity(0);
    jig_domain_views::step(
        &mut test_access::core_mut(&mut domain).views,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.views },
        jig_domain_views::Event::Text {
            run: skein_lib::Token::new(41),
            turn: jig_domain_views::TurnName { attempt: 1, turn: 1, retry: 0 },
            offset: 0,
            text: Box::new(*b"x"),
            call: None,
        },
        &mut quiet,
    );
    let retained = meter.end();
    assert!(quiet.is_empty());
    meter.check(retained, bound, &limits);
    let held = meter.held();
    meter.start();
    for _ in 0..100 {
        assert!(!core::engine::idle(&domain));
    }
    let queries = meter.end();
    assert_eq!((queries.held(), queries.peak()), (held, held), "retained metadata inspection also allocates nothing");
    meter.check(queries, bound, &limits);
}
