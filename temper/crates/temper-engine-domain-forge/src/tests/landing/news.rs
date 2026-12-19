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

fn text(byte: u8) -> String {
    alloc::format!("{byte:02x}").repeat(20)
}

/// A landing of `count` members, changes 7, 8, ..., each proving at its own prefix on the same base.
fn train(count: u8) -> Domain {
    let mut env = env();
    env.limits.landing_members = 4;
    let mut d = landing_fixture_with(domain_with_limits(&env.limits));
    let mut row = merge_landing_row(false);
    let first = row.landing.members[0].clone();
    row.landing.preparation = 0;
    row.landing.members = (0..count)
        .map(|index| policy::Member {
            change: FIRST + u64::from(index),
            unit: u16::from(index),
            candidate: Some(commit(0x10 + index)),
            base: Some(commit(0x01)),
            ..first.clone()
        })
        .collect();
    restore_landing(&mut d, row);
    d
}

fn words(d: &Domain, member: u16, step: LandingNews) -> Option<String> {
    let (change, words) = d.landing_news_words(TASK, member, step)?;
    assert_eq!(change, FIRST + u64::from(member), "the member that hears it");
    Some(String::from_utf8(words.into_vec()).expect("news words"))
}

#[test]
fn a_member_hears_that_it_joined_with_its_peers_in_order() {
    let mut d = train(3);
    let heard = |d: &Domain, member| words(d, member, LandingNews::Joined);
    assert_eq!(
        heard(&d, 0).as_deref(),
        Some("landing 61: change 7 joined, into org/repo main, round 1, with changes 8, 9")
    );
    assert_eq!(
        heard(&d, 1).as_deref(),
        Some("landing 61: change 8 joined, into org/repo main, round 1, with changes 7, 9")
    );
    assert_eq!(
        heard(&d, 2).as_deref(),
        Some("landing 61: change 9 joined, into org/repo main, round 1, with changes 7, 8")
    );
    assert_eq!(heard(&d, 3), None, "no fourth member");
    let mut row = d.landing(TASK).expect("landing").clone();
    row.landing.preparation = 3;
    row.landing.members = Box::new([row.landing.members[0].clone()]);
    restore_landing(&mut d, row);
    assert_eq!(
        heard(&d, 0).as_deref(),
        Some("landing 61: change 7 joined, into org/repo main, round 3"),
        "a landing of one names no peers, and the round it is in"
    );
}

#[test]
fn a_member_hears_the_prefix_it_proves_and_the_top_it_proves_under() {
    let d = train(3);
    let top = text(0x12);
    for (member, prefix, under) in
        [(0_u16, 0x10, format!(", under {top}")), (1, 0x11, format!(", under {top}")), (2, 0x12, String::new())]
    {
        let expected = format!(
            "landing 61: change {} proving at {} on {}{under}",
            FIRST + u64::from(member),
            text(prefix),
            text(0x01)
        );
        assert_eq!(words(&d, member, LandingNews::Proving), Some(expected));
    }
    let mut row = d.landing(TASK).expect("landing").clone();
    row.landing.members[0].candidate = None;
    let mut d = d;
    restore_landing(&mut d, row);
    assert_eq!(words(&d, 0, LandingNews::Proving), None, "a member with no prefix proves nothing yet");
}

#[test]
fn a_member_hears_where_it_landed_or_why_it_left() {
    let mut d = train(3);
    assert_eq!(words(&d, 0, LandingNews::Landed), None, "nothing landed yet");
    let mut row = d.landing(TASK).expect("landing").clone();
    row.landing.members[0].landed = Some(commit(0x10));
    row.landing.members[1].left = Some(policy::Leave::Cancelled);
    row.landing.members[2].left = Some(policy::Leave::HeadMoved { head: commit(0x77) });
    restore_landing(&mut d, row);
    assert_eq!(words(&d, 0, LandingNews::Landed), Some(format!("landing 61: change 7 landed at {}", text(0x10))));
    assert_eq!(words(&d, 1, LandingNews::Left), Some("landing 61: change 8 left: cancelled".into()));
    assert_eq!(
        words(&d, 2, LandingNews::Left),
        Some(format!("landing 61: change 9 left: head moved to {}", text(0x77)))
    );
    assert_eq!(words(&d, 0, LandingNews::Left), None, "a member that did not leave has no reason");
}

#[test]
fn the_landing_reports_each_members_prefix_or_why_it_left() {
    let mut d = train(3);
    let mut row = d.landing(TASK).expect("landing").clone();
    row.landing.members[0].landed = Some(commit(0x10));
    row.landing.members[1].left = Some(policy::Leave::Cancelled);
    row.landing.members[2].left = Some(policy::Leave::HeadMoved { head: commit(0x77) });
    restore_landing(&mut d, row);
    let report = d.landing_result_words(TASK, 4096);
    let expected = format!(
        "org/repo {}\norg/repo change 8 left: cancelled\norg/repo change 9 left: head moved to {}\n",
        text(0x10),
        text(0x77)
    );
    assert_eq!(String::from_utf8_lossy(&report), expected);
}
