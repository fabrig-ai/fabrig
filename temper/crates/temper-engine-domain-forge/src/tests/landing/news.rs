//! The words a member's goal hears of its landing, and the report the landing ends with.
use super::*;
use skein_forge::api;

const TASK: u64 = 61;
const FIRST: u64 = 7;

fn commit(byte: u8) -> api::Commit {
    let mut commit = [0; 32];
    commit[..20].fill(byte);
    commit
}

/// Three changes, each proving at its own prefix on the same base.
fn train() -> Domain {
    let mut env = env();
    env.limits.landing_members = 4;
    let mut d = landing_fixture_with(domain_with_limits(&env.limits));
    let mut row = merge_landing_row(false);
    let first = row.landing.members[0].clone();
    row.landing.preparation = 0;
    let mut members = skein_lib::List::uncapped();
    for (change, unit, prefix) in [(FIRST, 0, 0x10), (8, 1, 0x11), (9, 2, 0x12)] {
        let member =
            policy::Member { change, unit, candidate: Some(commit(prefix)), base: Some(commit(0x01)), ..first.clone() };
        members.push(member).expect("room for fixture members");
    }
    row.landing.members = members.into_boxed();
    restore_landing(&mut d, row);
    d
}

fn words(d: &Domain, member: u16, step: LandingNews) -> Option<Box<[u8]>> {
    let (change, words) = d.landing_news_words(TASK, member, step)?;
    let expected = FIRST.checked_add(u64::from(member)).expect("fixture change number");
    assert_eq!(change, expected, "the member that hears it");
    Some(words)
}

#[test]
fn a_member_hears_that_it_joined_with_its_peers_in_order() {
    let mut d = train();
    let heard = |d: &Domain, member| words(d, member, LandingNews::Joined);
    assert_eq!(
        heard(&d, 0).as_deref(),
        Some(b"landing 61: change 7 joined, into org/repo main, round 1, with changes 8, 9".as_slice())
    );
    assert_eq!(
        heard(&d, 1).as_deref(),
        Some(b"landing 61: change 8 joined, into org/repo main, round 1, with changes 7, 9".as_slice())
    );
    assert_eq!(
        heard(&d, 2).as_deref(),
        Some(b"landing 61: change 9 joined, into org/repo main, round 1, with changes 7, 8".as_slice())
    );
    assert_eq!(heard(&d, 3), None, "no fourth member");
    let mut row = d.landing(TASK).expect("landing").clone();
    row.landing.preparation = 3;
    row.landing.members = Box::new([row.landing.members[0].clone()]);
    restore_landing(&mut d, row);
    assert_eq!(
        heard(&d, 0).as_deref(),
        Some(b"landing 61: change 7 joined, into org/repo main, round 3".as_slice()),
        "a landing of one names no peers, and the round it is in"
    );
}

#[test]
fn a_member_hears_the_prefix_it_proves_and_the_top_it_proves_under() {
    let d = train();
    let cases: &[(u16, &[u8])] = &[
        (
            0,
            b"landing 61: change 7 proving at 1010101010101010101010101010101010101010 \
            on 0101010101010101010101010101010101010101, under 1212121212121212121212121212121212121212",
        ),
        (
            1,
            b"landing 61: change 8 proving at 1111111111111111111111111111111111111111 \
            on 0101010101010101010101010101010101010101, under 1212121212121212121212121212121212121212",
        ),
        (
            2,
            b"landing 61: change 9 proving at 1212121212121212121212121212121212121212 \
            on 0101010101010101010101010101010101010101",
        ),
    ];
    for &(member, expected) in cases {
        assert_eq!(words(&d, member, LandingNews::Proving).as_deref(), Some(expected));
    }
    let mut row = d.landing(TASK).expect("landing").clone();
    row.landing.members[0].candidate = None;
    let mut d = d;
    restore_landing(&mut d, row);
    assert_eq!(words(&d, 0, LandingNews::Proving), None, "a member with no prefix proves nothing yet");
}

#[test]
fn a_member_hears_where_it_landed_or_why_it_left() {
    let mut d = train();
    assert_eq!(words(&d, 0, LandingNews::Landed), None, "nothing landed yet");
    let mut row = d.landing(TASK).expect("landing").clone();
    row.landing.members[0].landed = Some(commit(0x10));
    row.landing.members[1].left = Some(policy::Leave::Cancelled);
    row.landing.members[2].left = Some(policy::Leave::HeadMoved { head: commit(0x77) });
    restore_landing(&mut d, row);
    assert_eq!(
        words(&d, 0, LandingNews::Landed).as_deref(),
        Some(b"landing 61: change 7 landed at 1010101010101010101010101010101010101010".as_slice())
    );
    assert_eq!(words(&d, 1, LandingNews::Left).as_deref(), Some(b"landing 61: change 8 left: cancelled".as_slice()));
    assert_eq!(
        words(&d, 2, LandingNews::Left).as_deref(),
        Some(b"landing 61: change 9 left: head moved to 7777777777777777777777777777777777777777".as_slice())
    );
    assert_eq!(words(&d, 0, LandingNews::Left), None, "a member that did not leave has no reason");
}

#[test]
fn the_landing_reports_each_members_prefix_or_why_it_left() {
    let mut d = train();
    let mut row = d.landing(TASK).expect("landing").clone();
    row.landing.members[0].landed = Some(commit(0x10));
    row.landing.members[1].left = Some(policy::Leave::Cancelled);
    row.landing.members[2].left = Some(policy::Leave::HeadMoved { head: commit(0x77) });
    restore_landing(&mut d, row);
    let report = d.landing_result_words(TASK, 4096);
    let expected = b"org/repo 1010101010101010101010101010101010101010\n\
                     org/repo change 8 left: cancelled\n\
                     org/repo change 9 left: head moved to 7777777777777777777777777777777777777777\n";
    assert_eq!(report.as_ref(), expected);
}
