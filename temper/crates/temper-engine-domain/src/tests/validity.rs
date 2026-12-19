#[test]
fn forge_and_core_take_the_same_root_wait_figures() {
    use skein_lib::{Duration, Env, Time, Wall};

    let mut limits = super::resume_fixture::limits();
    limits.waits.step = Duration::from_secs(23);
    limits.waits.room = Duration::from_secs(47);
    limits.waits.sign_off = Duration::from_secs(61);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let core = crate::core_limits(&limits);
    let forge = crate::translate::environment_forge(&env);
    assert_eq!(core.waits, limits.waits);
    assert_eq!(forge.limits.waits, limits.waits);
}

/// One roster-bearing durable row must fit the journal's row bound before any clone of it is made.
#[test]
fn a_roster_row_past_the_journals_row_bound_is_refused_at_startup() {
    let size = u32::try_from(size_of::<jig_domain_people::Holding>()).expect("a small row");
    let mut limits = super::resume_fixture::limits();
    assert!(crate::valid(&limits));
    for (holdings, admitted) in
        [(limits.journal.transcript_bytes / size, true), (limits.journal.transcript_bytes, false)]
    {
        limits.people.holdings = holdings;
        assert_eq!(crate::valid(&limits), admitted, "{holdings} holdings");
    }
}
