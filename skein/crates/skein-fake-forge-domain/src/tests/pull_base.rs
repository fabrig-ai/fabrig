//! The reported pull base can differ from the tip used for comparisons and writes.
use super::*;

const FEATURE: &[u8] = b"feature";

fn fixture(pull_base_at_push: bool) -> (Harness, u64, u64) {
    let mut setup = setup();
    setup.checks.contexts = Box::new([]);
    let config = Config { pull_base_at_push, settle_min: Duration::ZERO, settle_max: Duration::ZERO, ..calm() };
    let mut h = Harness::with(config, setup);
    let head = h.commit(FIRST, &[(b"feature", b"one")]);
    h.push(ENGINE, FEATURE, head).expect("push feature");
    let Answer::Created(number) = h.open(FEATURE).expect("open feature pull") else { unreachable!("opened pull") };
    (h, number, head)
}

#[test]
fn pull_base_tracks_head_moves_only_when_configured() {
    for captured in [true, false] {
        let (mut h, number, head) = fixture(captured);
        let opened = h.pull(number);
        assert_eq!(opened.base_commit, Some(FIRST));
        assert!(opened.mergeable);
        assert_eq!(opened.size.files, 1);

        // The base already contains the head; comparing with FIRST would still show a change.
        let main = h.commit(head, &[(b"base", b"two")]);
        h.push(ENGINE, MAIN, main).expect("push base");
        let pull = h.pull(number);
        assert_eq!(pull.base_commit, Some(if captured { FIRST } else { main }));
        assert!(!pull.checking && !pull.mergeable);
        assert_eq!(pull.merge_base, Some(head));
        assert_eq!(pull.size.files, 0);
        assert_eq!(
            h.inspect(&Read::PullFiles { number, page: 1, limit: 0 }),
            Ok(Answer::PullFiles { head, files: Box::new([]), more: false })
        );

        let sibling = h.commit(main, &[(b"README", b"sibling")]);
        h.push(ENGINE, b"sibling", sibling).expect("push sibling");
        let Answer::Created(other) = h.open(b"sibling").expect("open sibling pull") else {
            unreachable!("opened sibling")
        };
        let Answer::Merged(landed) = h.ok(ENGINE, merge(other, sibling)) else { unreachable!("merged sibling") };
        assert_eq!(h.branch(MAIN), Some(landed));
        assert_eq!(h.pull(number).base_commit, Some(if captured { FIRST } else { landed }));

        let moved = h.commit(head, &[(b"feature", b"two")]);
        h.push(ENGINE, FEATURE, moved).expect("move feature");
        assert_eq!(h.pull(number).base_commit, Some(landed));
        crate::scenario::retarget_pull(&mut h.domain, &h.env, REPOSITORY, number, b"sibling", ENGINE)
            .expect("retarget to sibling");
        let retargeted = h.pull(number);
        assert_eq!((&*retargeted.base, retargeted.base_commit), (b"sibling".as_slice(), Some(sibling)));
    }
}

#[test]
fn reopened_pull_captures_the_base_only_if_its_head_moved() {
    let (mut h, number, head) = fixture(true);
    h.ok(ENGINE, write(Write::Close { number }));
    let main = h.commit(FIRST, &[(b"base", b"two")]);
    h.push(ENGINE, MAIN, main).expect("push base");
    h.ok(ENGINE, write(Write::Reopen { number }));
    assert_eq!(h.pull(number).base_commit, Some(FIRST));

    h.ok(ENGINE, write(Write::Close { number }));
    let moved = h.commit(head, &[(b"feature", b"two")]);
    h.push(ENGINE, FEATURE, moved).expect("move feature");
    assert_eq!(h.pull(number).base_commit, Some(FIRST));
    h.ok(ENGINE, write(Write::Reopen { number }));
    assert_eq!((h.pull(number).commit, h.pull(number).base_commit), (moved, Some(main)));
}

#[test]
fn lagging_pull_views_keep_the_pre_write_captured_base() {
    use crate::{Fault, Lag};

    for fault in [Fault::HeadBehind, Fault::BaseBehind, Fault::MergeLate] {
        let (mut h, number, head) = fixture(true);
        let main = h.commit(FIRST, &[(b"base", b"two")]);
        h.push(ENGINE, MAIN, main).expect("push base");
        let before = h.pull(number);
        assert_eq!(before.base_commit, Some(FIRST));

        let span = Duration::from_secs(10);
        crate::lag(&mut h.domain, Lag { chance: 1000, min: span, max: span });
        let at = h.env.now;
        let after = if fault == Fault::HeadBehind {
            let moved = h.commit(head, &[(b"feature", b"two")]);
            h.push(ENGINE, FEATURE, moved).expect("move feature");
            main
        } else {
            if fault == Fault::BaseBehind {
                let moved = h.commit(main, &[(b"base", b"three")]);
                h.push(ENGINE, MAIN, moved).expect("move base");
            } else {
                h.ok(ENGINE, merge(number, head));
            }
            FIRST
        };
        assert_eq!(h.domain.pop_fell().expect("recorded lag fault").fault, fault);
        assert_eq!(h.pull(number), before);
        h.until(at.saturating_add(span));
        h.ok(PERSON, read(Read::Locate));
        assert_eq!(h.pull(number).base_commit, Some(after));
    }
}

#[test]
fn pull_base_survives_an_image_and_legacy_images_capture_the_tip() {
    let (mut h, number, _) = fixture(true);
    let main = h.commit(FIRST, &[(b"base", b"two")]);
    h.push(ENGINE, MAIN, main).expect("push base");
    let image = h.domain.image().expect("settled image");
    h.domain = Domain::from_image(&h.env.limits, &image).expect("restore image");
    assert_eq!(h.pull(number).base_commit, Some(FIRST));

    // Write the previous form: the image's job table followed the repository
    // and timer data directly, with no pull-base section in between.
    let at = skein_lib::bytes::find(&image, b"PULLBASE").expect("pull-base section");
    let (before, section) = image.split_at_checked(at).expect("section in the image");
    // Header, one repository count, one item number and optional commit.
    let (_, after) = section.split_at_checked(29).expect("one pull-base override");
    assert!(after.starts_with(b"JOBST001"));
    let legacy = skein_lib::bytes::concat(&[before, after]);
    h.domain = Domain::from_image(&h.env.limits, &legacy).expect("restore legacy image");
    assert_eq!(h.pull(number).base_commit, Some(main));
    let moved = h.commit(main, &[(b"base", b"three")]);
    h.push(ENGINE, MAIN, moved).expect("move base");
    assert_eq!(h.pull(number).base_commit, Some(main), "the migration captures the tip once, at restore");
}
