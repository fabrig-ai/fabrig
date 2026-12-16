//! Checked push admissions over a fork from the landing pin (domain/finding-proofs.md, 3–4, 6).
use super::{Case, World, heads_spec, prepare_single, release_heads, translate};
use skein_lib::Token;
use temper_fake_checkout::git::Remote;
use temper_worker_domain_checkout::{
    Admission, AdmitClaims, ClaimLine, Event, Landing, Message, Outcome, Request, Start,
};

const REMOTE: &[u8] = b"forge/temper";
const DESTINATION: &[u8] = b"topic/claims";
const PIN: &[u8] = b"landing/claims";
const REVERT: &[u8] = b"This reverts commit abcdabcdabcdabcdabcdabcdabcdabcdabcdabcd.";

fn history(world: &mut World, parent: u64, message: &[u8]) -> u64 {
    let tree = world.forge.tree(parent);
    world.forge.store(parent, None, true, tree, message).expect("message commit")
}

fn ready(earlier: &[u8]) -> (World, Token, u64, u64) {
    let mut world = World::new(73, Case::Clean, 64);
    let base = world.base;
    let fork = history(&mut world, base, b"In both branches\n\nFixes-finding: 9");
    let pin = history(&mut world, fork, b"On the landing branch\n\nFixes-finding: 8");
    let started = history(&mut world, fork, earlier);
    world.forge.push_new(REMOTE, PIN, pin).expect("branch to pin");
    world.forge.push_new(REMOTE, DESTINATION, started).expect("delivery branch");
    let mut spec = heads_spec(&[]);
    let repository = &mut spec.repositories[0];
    repository.admit = true;
    repository.start = Start::Branch { branch: DESTINATION.into() };
    repository.push = Some(DESTINATION.into());
    repository.landing = Some(PIN.into());
    let (_, at) = prepare_single(&mut world, spec);
    world.disk.write(&[at.as_slice(), b"/claim"].concat(), b"change\n");
    let hold = world.hold.expect("prepared hold");
    (world, hold, started, fork)
}

fn message(body: &[u8]) -> Message {
    Message { title: b"Checked claim".as_slice().into(), body: body.into() }
}

/// The claims of a checked delivery, as seen by the worker's admission router.
#[must_use]
pub fn proposed_claims(earlier: &[u8], body: &[u8]) -> AdmitClaims {
    let (mut world, hold, started, fork) = ready(earlier);
    let ask = world.finish(Event::Push { hold, way: None, message: message(body) }, false);
    let Request::AdmitPush {
        admission: Admission::Checked { claims, merge_base, finish_hook },
        expected: Some(expected),
        branch,
        ..
    } = ask
    else {
        panic!("expected a checked admission: {ask:?}");
    };
    assert_eq!(branch.as_ref(), DESTINATION);
    assert_eq!(expected, translate::commit(started));
    assert_eq!(merge_base, translate::commit(fork));
    assert!(!finish_hook);
    assert_eq!(world.push_attempts, 0);
    let denied = world.finish(Event::PushAdmission { hold, answer: Err(b"denied".as_slice().into()) }, false);
    refusal(denied, b"temper did not admit the push to topic/claims: denied");
    assert_eq!(world.forge.branch(REMOTE, DESTINATION), Some(started));
    assert_eq!(world.push_attempts, 0);
    release_heads(&mut world);
    claims
}

pub fn checked_delivery() {
    let earlier = [
        b"Earlier\n\nFixes-finding: 7\nThis is not a trailer paragraph.\n".as_slice(),
        REVERT,
        b"\n\nFinding-test: 4 T\nFinding-test: 4 T",
    ]
    .concat();
    let claims = proposed_claims(&earlier, b"Fixes-finding: 4\r\nFixes-finding: 4\n");
    assert_eq!(
        claims.lines.as_ref(),
        [ClaimLine { finding: 4, test: None }, ClaimLine { finding: 4, test: Some(b"T".as_slice().into()) }]
    );
    let reverted = temper_worker_protocol_git::invocation::object(b"abcdabcdabcdabcdabcdabcdabcdabcdabcdabcd")
        .expect("a SHA-1 object");
    assert_eq!(claims.reverts.as_ref(), [reverted.raw()]);
}

pub fn other_pushes() {
    for save in [true, false] {
        let (mut world, hold, _, _) = ready(b"Earlier\n\nFixes-finding: 4");
        let message = message(b"Fixes-finding: 4");
        let push = if save { Event::Save { hold, message } } else { Event::PushJob { hold, message } };
        let ask = world.finish(push, false);
        assert!(matches!(ask, Request::AdmitPush { admission: Admission::Ordinary, .. }), "{ask:?}");
        let denied = world.finish(Event::PushAdmission { hold, answer: Err(b"denied".as_slice().into()) }, false);
        assert!(matches!(denied, Request::Saved { .. } | Request::Pushed { .. }), "{denied:?}");
        assert_eq!(world.push_attempts, 0);
        release_heads(&mut world);
    }
}

pub fn refused_bounds() {
    let mut too_many_lines = b"Earlier\n\n".to_vec();
    // Long, ordinary trailers must not hide claim lines after the member's squash-message cap.
    for number in 1..=65 {
        too_many_lines.extend(format!("Note: {}\nFixes-finding: {number}\n", "x".repeat(64)).bytes());
    }
    let mut too_many_reverts = b"Earlier\n\n".to_vec();
    for number in 1..=17 {
        too_many_reverts.extend(format!("This reverts commit {number:040x}.\n").bytes());
    }
    for (earlier, why) in [
        (too_many_lines, "more than 64 finding lines in its commits"),
        (too_many_reverts, "more than 16 reverted commits"),
    ] {
        let (mut world, hold, started, _) = ready(&earlier);
        let rejected = world.finish(Event::Push { hold, way: None, message: message(b"") }, false);
        refusal(
            rejected,
            format!("temper did not admit the push to topic/claims: the change's claims: {why}").as_bytes(),
        );
        assert_eq!(world.forge.branch(REMOTE, DESTINATION), Some(started));
        assert_eq!(world.push_attempts, 0);
        release_heads(&mut world);
    }
}

fn refusal(answer: Request, why: &[u8]) {
    let Request::Pushed { outcome: Outcome::Pushed { landings, .. }, .. } = answer else {
        panic!("expected a delivery refusal: {answer:?}");
    };
    assert_eq!(landings.as_ref(), [Landing::Unadmitted { words: why.into() }]);
}
