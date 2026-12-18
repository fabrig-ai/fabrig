//! Each party's looks keep their own sitting: a member's look changes nothing of the owner's sitting, and the
//! owner's look nothing of the member's.
//! A port of `status.rs`'s `a_look_reaches_another_device_of_the_party`.
//!
//! The port drops the devices: a party's document is read from its row whichever device watches it, and
//! `temper-engine-domain-world`'s `a_status_document_is_the_watchers_own` tells it for the watcher.
use temper_engine_kit::{Duration, Role, deploy_with};

#[test]
fn a_look_marks_only_its_own_partys_sitting() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    let member = d.sign_in_person("member");
    d.give_role(member, Role::Member);
    d.look();
    d.pass(Duration::from_secs(60));
    d.look_as(member);
    assert_eq!((d.sitting().previous, d.sitting_of(member).previous), (None, None), "two first looks");
    d.pass(Duration::from_secs(31 * 60));
    d.look_as(member);
    let theirs = d.sitting_of(member);
    assert!(theirs.previous.is_some(), "the member's second sitting");
    // The owner's document projects the sitting its own first look began; the member's look did not write the row.
    let mine = d.sitting_of(owner);
    assert!(mine.previous.is_some(), "the owner's second sitting begins at their own first look");
    d.look();
    assert_eq!(d.sitting_of(owner), mine, "the owner's look keeps their sitting");
    assert_eq!(d.sitting_of(member), theirs, "the owner's look changes no other party's row");
}
