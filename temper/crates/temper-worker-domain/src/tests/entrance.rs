//! What the root refuses or answers at the entrance, and how a start comes
//! back decoded.

use super::fixtures::{ACCOUNT, ACCOUNT_RESET, assignment, fields, items, refused};
use super::harness::Harness;
use crate::{Event, Request, agent, host, translate};
use alloc::boxed::Box;
use skein_lib::Duration;

#[test]
fn workspace_items_that_did_not_decode_are_refused_naming_them() {
    let mut h = Harness::new();
    let assign =
        Event::Assign { assignment: assignment(true, Box::new([])), items: Err(crate::wire::ItemsRefusal::Invalid) };
    assert_eq!(&*h.step(assign), [refused(b"workspace items")]);
    assert_eq!(h.domain.host().hosted(), 0);
}

#[test]
fn workspace_items_are_refused_naming_the_item_or_carry_their_program_to_checkout() {
    let mut bound = Box::new([b'x'; 4096]);
    *bound.first_mut().expect("nonempty program") = b'/';
    let mut long = Box::new([b'x'; 4097]);
    *long.first_mut().expect("nonempty program") = b'/';
    for (row, program, duplicate, why) in [
        ("duplicate", None, true, Some(b"repository named twice".as_slice())),
        ("relative", Some(b"git".as_slice()), false, Some(b"repository git".as_slice())),
        ("past bound", Some(long.as_slice()), false, Some(b"repository git".as_slice())),
        ("NUL", Some(b"/bin/g\0it".as_slice()), false, Some(b"repository git".as_slice())),
        ("absolute", Some(b"/opt/fake/git".as_slice()), false, None),
        ("at bound", Some(bound.as_slice()), false, None),
        ("none", None, false, None),
    ] {
        let mut h = Harness::new();
        let mut workspace = if duplicate { items(&[b"app", b"app"]) } else { items(&[b"app"]) };
        let crate::wire::CheckoutAddress::Resolved(address) = &mut workspace.repositories[0].address else {
            panic!("a resolved address in the fixture");
        };
        address.git = match program {
            Some(program) => Some(Box::from(program)),
            None => None,
        };
        if let Some(why) = why {
            let assign = Event::Assign { assignment: assignment(true, Box::new([])), items: Ok(workspace) };
            assert_eq!(&*h.step(assign), [refused(why)], "{row}");
            assert_eq!(h.domain.host().hosted(), 0, "{row}");
        } else {
            assert_eq!(crate::assignment::check(&workspace, &h.env.limits), Ok(()), "{row}");
            let spec = translate::spec(7, 7, 1, workspace);
            assert_eq!(
                spec.repositories.first().expect("one repository").git.as_deref(),
                program,
                "{row}: program reaches checkout"
            );
        }
    }
}

#[test]
fn directly_assigned_checkout_references_are_refused_before_preparation() {
    use crate::wire::{CheckoutAddress, DocumentsItem};

    let reference =
        CheckoutAddress::Forge { forge: 1, owner: b"acme".as_slice().into(), repository: b"app".as_slice().into() };
    for (documents, why) in [(false, b"remote".as_slice()), (true, b"documents remote".as_slice())] {
        let mut h = Harness::new();
        let mut workspace = items(&[b"app"]);
        if documents {
            workspace.documents = Some(DocumentsItem {
                tag: 1,
                name: b"documents".as_slice().into(),
                address: reference.clone(),
                identity: 1,
                account: None,
                reference: b"refs/temper/documents/1".as_slice().into(),
                start: None,
                writable: false,
                destination: None,
            });
        } else {
            workspace.repositories[0].address = reference.clone();
        }
        let assign = Event::Assign { assignment: assignment(true, Box::new([])), items: Ok(workspace) };
        assert_eq!(&*h.step(assign), [refused(why)]);
        assert_eq!(h.domain.host().hosted(), 0);
        assert_eq!(h.domain.workspaces(), 0);
    }
}

#[test]
fn workspace_items_refuse_a_pin_beside_a_landing_branch() {
    for (pin, landing, why) in [
        (Some([8; 32]), Some(b"main".as_slice()), Some(b"repository pin and landing".as_slice())),
        (Some([8; 32]), None, None),
        (None, Some(b"main".as_slice()), None),
    ] {
        let mut h = Harness::new();
        let mut workspace = items(&[b"app"]);
        workspace.repositories.first_mut().expect("one repository").access = crate::wire::Access::Writable {
            offer: None,
            push: b"change/7".as_slice().into(),
            expected: None,
            delivered: None,
            landing: match landing {
                Some(branch) => Some(Box::from(branch)),
                None => None,
            },
            pin,
        };
        if let Some(why) = why {
            let assign = Event::Assign { assignment: assignment(true, Box::new([])), items: Ok(workspace) };
            assert_eq!(&*h.step(assign), [refused(why)]);
            assert_eq!(h.domain.host().hosted(), 0);
        } else {
            assert_eq!(crate::assignment::check(&workspace, &h.env.limits), Ok(()));
        }
    }
}

#[test]
fn workspace_items_without_a_workstream_are_refused_as_an_invalid_start() {
    let mut h = Harness::new();
    let assign = Event::Assign { assignment: assignment(false, Box::new([])), items: Ok(items(&[b"app"])) };
    assert_eq!(&*h.step(assign), [refused(b"workstream")]);
}

#[test]
fn an_undecodable_call_name_refuses_the_start_as_invalid_naming_it() {
    let mut h = Harness::new();
    let (agent, _) = h.decode(Box::new([]));
    let rows = h.step(Event::Decoded { agent, start: Err(host::Undecoded::CallName), endpoints: Box::new([]) });
    assert!(rows.contains(&refused(b"call name")));
}

#[test]
fn undecodable_delivery_evidence_refuses_the_start_as_invalid_naming_it() {
    let mut h = Harness::new();
    let (agent, _) = h.decode(Box::new([]));
    let rows = h.step(Event::Decoded { agent, start: Err(host::Undecoded::Evidence), endpoints: Box::new([]) });
    assert!(rows.contains(&refused(b"delivery evidence")));
}

#[test]
fn a_start_refused_as_invalid_frees_its_slot_unacknowledged() {
    let mut h = Harness::new();
    let (agent, _) = h.decode(Box::new([]));
    h.step(Event::Decoded { agent, start: Err(host::Undecoded::Charter), endpoints: Box::new([]) });
    assert_eq!(h.domain.host().hosted(), 0);
}

#[test]
fn an_assignment_hosted_already_is_a_wire_retry_and_dropped() {
    let mut h = Harness::new();
    h.decode(Box::new([]));
    let again = Event::Link(host::LinkDown::Assign { assignment: assignment(false, Box::new([])) });
    assert!(h.step(again).is_empty());
}

#[test]
fn a_worker_shutting_down_refuses_assignments_as_busy() {
    let mut h = Harness::new();
    h.step(Event::Shutdown { drain: true });
    let rows = h.step(Event::Link(host::LinkDown::Assign { assignment: assignment(false, Box::new([])) }));
    let [Request::Answer { answer, .. }] = &*rows else { panic!("one answer: {rows:?}") };
    assert_eq!(answer.ending, host::Ending::Refused(host::Refusal::Busy));
}

#[test]
fn a_worker_shutting_down_still_says_its_slots() {
    let mut h = Harness::new();
    h.step(Event::Shutdown { drain: true });
    let rows = h.step(Event::Ready);
    let [Request::Hello { hello, .. }, Request::Link(host::LinkUp::Draining)] = &*rows else {
        panic!("hello and draining: {rows:?}");
    };
    assert_eq!(hello.slots, 2);
}

#[test]
fn the_hello_states_the_configured_stop_bound_whole() {
    let mut h = Harness::new();
    let rows = h.step(Event::Ready);
    let [Request::Hello { hello, .. }] = &*rows else { panic!("one hello: {rows:?}") };
    assert_eq!(hello.stop_bound, Duration::from_secs(20));
}

#[test]
fn a_worker_told_to_shut_down_with_nothing_left_says_stop_once() {
    let mut h = Harness::new();
    assert_eq!(&*h.step(Event::Shutdown { drain: true }), [Request::Link(host::LinkUp::Draining), Request::Stop]);
    assert!(h.step(Event::Lost).is_empty());
}

#[test]
fn an_exhausted_account_stays_a_failure_of_its_own() {
    let exhausted = agent::ModelFault::Limited { account: ACCOUNT, reset: Some(ACCOUNT_RESET) };
    assert_eq!(
        translate::run_failure(&agent::RunFailure::Model(exhausted)),
        host::RunFailure::Limited { account: ACCOUNT, reset: Some(ACCOUNT_RESET) }
    );
}

#[test]
fn a_delivery_is_exactly_a_title_and_a_body() {
    let both = fields(&[(b"title", b"a title"), (b"body", b"a body")]);
    let delivered = crate::smith_delivery::fields(both, 512).expect("a commit message");
    assert_eq!((&*delivered.title, &*delivered.body), (&b"a title"[..], &b"a body"[..]));
}

#[test]
fn a_landed_receipt_says_pushed_at_which_head_on_which_branch() {
    let delivery = crate::smith_delivery::landings(
        &[crate::checkout::Landing::Landed { commit: crate::checkout::git::Commit::new([0xab; 32]) }],
        &[Some(Box::from(b"topic".as_slice()))],
        false,
    );
    let agent::Delivery::Delivered(delivered) = delivery else { panic!("landed delivery: {delivery:?}") };
    assert_eq!(delivered.receipts().len(), 1);
    assert_eq!(delivered.receipts()[0].directory(), 0);
    assert_eq!(
        delivered.receipts()[0].text(),
        b"pushed abababababababababababababababababababababababababababababababab to branch topic; your checkout stays detached, as expected"
    );
}

const OFFER_COMMIT: crate::checkout::git::Commit = crate::checkout::git::Commit::new([0xab; 32]);
const OFFER_HEX: &[u8] = b"abababababababababababababababababababababababababababababababab";
const DETACHED: &[u8] = b"; your checkout stays detached, as expected";

fn named_offer(number: u32, way: &[u8]) -> crate::checkout::Offer {
    crate::checkout::Offer { number, way: Some(way.into()) }
}

#[test]
fn a_copy_receipt_names_the_new_offer_whether_or_not_the_copy_moved() {
    use crate::checkout::Landing;
    for (number, way, copy_moved, expected) in [
        (
            1,
            b"milestone".as_slice(),
            false,
            skein_lib::bytes::concat(&[b"offer 1, way `milestone`, at ".as_slice(), OFFER_HEX, DETACHED]),
        ),
        (
            2,
            b"milestone",
            false,
            skein_lib::bytes::concat(&[b"offer 2, way `milestone`, at ".as_slice(), OFFER_HEX, DETACHED]),
        ),
        (
            7,
            b"land",
            true,
            skein_lib::bytes::concat(&[
                b"pushed ".as_slice(),
                OFFER_HEX,
                b" to branch copy; offer 7, way `land`",
                DETACHED,
            ]),
        ),
    ] {
        let answer = crate::smith_delivery::landings(
            &[Landing::Offered { commit: OFFER_COMMIT, offer: named_offer(number, way), copy_moved }],
            &[Some(b"copy".as_slice().into())],
            false,
        );
        let agent::Delivery::Delivered(delivered) = answer else { panic!("a new offer delivers: {answer:?}") };
        let [receipt] = delivered.receipts() else { panic!("one copy receipt") };
        assert_eq!((receipt.directory(), receipt.text()), (0, expected.as_ref()));
    }
}

#[test]
fn a_documents_only_change_delivers_the_copy_offer_as_well_as_the_documents() {
    use crate::checkout::{Landing, documents::Saved, git::Commit};
    let documents = Saved::Landing(Box::new(Landing::Landed { commit: Commit::new([0xcd; 32]) }));
    let answer = crate::smith_delivery::landings_with_documents(
        &[Landing::Offered { commit: OFFER_COMMIT, offer: named_offer(7, b"milestone"), copy_moved: false }],
        &[Some(b"copy".as_slice().into())],
        false,
        Some((&documents, b"refs/temper/docs")),
    );
    let agent::Delivery::Delivered(delivered) = answer else { panic!("the checked copy and its documents deliver") };
    let [copy, docs] = delivered.receipts() else { panic!("one receipt per delivered directory") };
    assert_eq!(
        (copy.directory(), copy.text()),
        (0, skein_lib::bytes::concat(&[b"offer 7, way `milestone`, at ".as_slice(), OFFER_HEX, DETACHED]).as_ref())
    );
    assert_eq!((docs.directory(), docs.text()), (1, b"pushed cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd to branch refs/temper/docs; your checkout stays detached, as expected".as_slice()));
}

#[test]
fn a_standing_offer_answers_nothing_with_its_number_way_and_commit() {
    use crate::checkout::{Landing, documents::Saved};
    let documents = Saved::Landing(Box::new(Landing::Unchanged));
    let answer = crate::smith_delivery::landings_with_documents(
        &[Landing::OfferStanding { commit: OFFER_COMMIT, offer: named_offer(7, b"milestone") }],
        &[Some(b"copy".as_slice().into())],
        false,
        Some((&documents, b"refs/temper/docs")),
    );
    let agent::Delivery::Nothing(Some(why)) = answer else { panic!("no receipt for a matching offer: {answer:?}") };
    assert_eq!(
        why.explanation(),
        skein_lib::bytes::concat(&[
            b"offer 7, way `milestone`, already stands at ".as_slice(),
            OFFER_HEX,
            b" with these documents: nothing new was offered"
        ])
        .as_ref()
    );
}

#[test]
fn a_goals_refusal_explains_why_with_no_offer_receipt() {
    use crate::checkout::{Landing, documents::Saved};
    let documents = Saved::Landing(Box::new(Landing::Landed { commit: OFFER_COMMIT }));
    let words =
        b"temper did not admit the push to offer: documents/goals.md:3: a goal begins with a line `## NAME: TITLE`";
    let answer = crate::smith_delivery::landings_with_documents(
        &[Landing::Unadmitted { words: words.as_slice().into() }],
        &[Some(b"copy".as_slice().into())],
        false,
        Some((&documents, b"refs/temper/docs")),
    );
    assert_eq!(
        answer,
        agent::Delivery::Refused(agent::DeliveryRefusal::new(None, words.as_slice().into()).expect("bounded refusal"))
    );
}

#[test]
fn an_unnamed_offer_omits_the_way_and_a_long_branch_is_dropped_before_the_offer() {
    use crate::checkout::{Landing, Offer};
    let without_branch = skein_lib::bytes::concat(&[b"pushed ".as_slice(), OFFER_HEX, b"; offer 4294967294", DETACHED]);
    let room = agent::Receipt::CAPACITY - without_branch.len() - b" to branch ".len();
    for (length, fits) in [(room, true), (room + 1, false)] {
        let branch = "x".repeat(length);
        let answer = crate::smith_delivery::landings(
            &[Landing::Offered {
                commit: OFFER_COMMIT,
                offer: Offer { number: u32::MAX - 1, way: None },
                copy_moved: true,
            }],
            &[Some(branch.as_bytes().into())],
            false,
        );
        let agent::Delivery::Delivered(delivered) = answer else { panic!("unnamed offer delivers") };
        let [receipt] = delivered.receipts() else { panic!("one copy receipt") };
        let expected = if fits {
            skein_lib::bytes::concat(&[
                b"pushed ".as_slice(),
                OFFER_HEX,
                b" to branch ",
                branch.as_bytes(),
                b"; offer 4294967294",
                DETACHED,
            ])
        } else {
            without_branch.clone()
        };
        assert_eq!(receipt.text(), expected.as_ref());
    }
}

#[test]
fn a_sha1_receipt_spells_the_head_in_40_digits() {
    let mut commit = [0; 32];
    commit[..20].fill(0xab);
    let delivery = crate::smith_delivery::landings(
        &[crate::checkout::Landing::Landed { commit: crate::checkout::git::Commit::new(commit) }],
        &[Some(Box::from(b"topic".as_slice()))],
        false,
    );
    let agent::Delivery::Delivered(delivered) = delivery else { panic!("landed delivery: {delivery:?}") };
    assert_eq!(
        delivered.receipts()[0].text(),
        b"pushed abababababababababababababababababababab to branch topic; your checkout stays detached, as expected"
    );
}

#[test]
fn a_branch_past_the_receipts_bound_leaves_its_words_out() {
    const SHA256: &str = "abababababababababababababababababababababababababababababababab";
    const SHA1: &str = "abababababababababababababababababababab";
    const DETACHED: &str = "; your checkout stays detached, as expected";
    let mut sha1 = [0; 32];
    sha1[..20].fill(0xab);
    let sha256_room =
        agent::Receipt::CAPACITY - b"pushed ".len() - SHA256.len() - DETACHED.len() - b" to branch ".len();
    let sha1_room = sha256_room + 24; // SHA-1 leaves out twelve padding bytes, or 24 digits.
    for (commit, digits, length, included) in [
        ([0xab; 32], SHA256, sha256_room, true),
        ([0xab; 32], SHA256, sha256_room + 1, false),
        (sha1, SHA1, sha1_room, true),
        (sha1, SHA1, sha1_room + 1, false),
    ] {
        let branch = "b".repeat(length);
        let delivery = crate::smith_delivery::landings(
            &[crate::checkout::Landing::Landed { commit: crate::checkout::git::Commit::new(commit) }],
            &[Some(Box::from(branch.as_bytes()))],
            false,
        );
        let agent::Delivery::Delivered(delivered) = delivery else { panic!("landed delivery: {delivery:?}") };
        let len = if included { agent::Receipt::CAPACITY } else { b"pushed ".len() + digits.len() + DETACHED.len() };
        let mut expected = skein_lib::Writer::new(len);
        expected.put(b"pushed ").expect("receipt prefix");
        expected.put(digits.as_bytes()).expect("head digits");
        if included {
            expected.put(b" to branch ").expect("branch prefix");
            expected.put(branch.as_bytes()).expect("branch at bound");
        }
        expected.put(DETACHED.as_bytes()).expect("receipt suffix");
        assert_eq!(
            delivered.receipts()[0].text(),
            expected.finish().as_ref(),
            "head digits: {}; branch bytes: {length}",
            digits.len()
        );
    }
}

#[test]
fn a_delivery_not_made_never_says_pushed() {
    for (fault, reason, output) in [
        (
            crate::checkout::git::Fault::Refused,
            agent::DeliveryReason::RefusedByTarget,
            b"pre-receive hook declined\n".as_slice(),
        ),
        (crate::checkout::git::Fault::Broken, agent::DeliveryReason::Broken, b"failed to update ref\n"),
    ] {
        let landing = crate::checkout::Landing::Explained {
            fault,
            diagnostic: crate::checkout::git::PushDiagnostic::new(output, 9),
        };
        assert_eq!(
            crate::smith_delivery::landings(&[landing], &[None], false),
            agent::Delivery::Failed(agent::DeliveryFailure {
                directory: 0,
                reason,
                diagnostic: agent::Diagnostic::new(output, 9)
            },)
        );
    }
    for (landing, expected) in [
        (crate::checkout::Landing::Moved, agent::Delivery::Stale),
        (crate::checkout::Landing::Unchanged, agent::Delivery::Nothing(None)),
        (
            crate::checkout::Landing::Failed,
            agent::Delivery::Failed(agent::DeliveryFailure {
                directory: 0,
                reason: agent::DeliveryReason::Unknown,
                diagnostic: agent::Diagnostic::empty(),
            }),
        ),
    ] {
        assert_eq!(crate::smith_delivery::landings(&[landing], &[None], false), expected);
    }
}

#[test]
fn a_workflow_delivery_failure_keeps_the_advice_and_the_start_of_gits_diagnostic() {
    use crate::checkout::{
        Landing,
        git::{Fault, PushDiagnostic},
    };
    use smith_domain::run::Returned;
    const ADVICE: &[u8] = b"GitHub refused the push: this change edits `.github/workflows/`, and temper's App on this installation lacks the Workflows permission. Grant it on the App's page on GitHub, or leave the workflow change out.";
    const REASON: &[u8] = b"refusing to allow a GitHub App to create or update workflow `.github/workflows/ci.yml` without `workflows` permission";
    const STDERR: &[u8] = b"error: failed to push some refs to 'https://forge.example.test/acme/app.git'";
    const ROOM: usize = agent::Diagnostic::CAPACITY - ADVICE.len() - 1;
    let short = skein_lib::bytes::concat(&[REASON, b"\n", STDERR]);
    let long = skein_lib::bytes::concat(&[REASON, b"\n", &[b'x'; PushDiagnostic::CAPACITY - REASON.len() - 1]]);
    for (git_output, kept, earlier_cut, cut) in
        [(&*short, &*short, 0, 0), (&*long, &long[..ROOM], 11, 11 + u64::try_from(ADVICE.len() + 1).unwrap())]
    {
        let delivery = crate::smith_delivery::landings(
            &[
                Landing::Unchanged,
                Landing::Explained {
                    fault: Fault::Workflows,
                    diagnostic: PushDiagnostic::new(git_output, earlier_cut),
                },
            ],
            &[None, None],
            false,
        );
        let agent::Delivery::Failed(failure) = delivery else { panic!("workflow delivery failed: {delivery:?}") };
        assert_eq!(failure.directory, 1);
        assert_eq!(failure.reason, agent::DeliveryReason::RefusedByTarget);
        assert_eq!(failure.diagnostic.cut(), cut);
        assert_eq!(failure.diagnostic.output(), &*skein_lib::bytes::concat(&[ADVICE, b"\n", kept]));
        if earlier_cut == 0 {
            let feedback = smith_domain::feedback(Returned::DeliveryFailed { failure }, 1024).unwrap();
            let expected = skein_lib::bytes::concat(&[
                b"delivery-failed directory=1 reason=refused-by-target cut=0 tail=\"",
                ADVICE,
                br"\x0a",
                REASON,
                br"\x0a",
                STDERR,
                b"\"",
            ]);
            assert!(feedback.error);
            assert_eq!(feedback.text, expected);
        }
    }
}

#[test]
fn a_delivery_with_a_field_beyond_its_title_and_body_is_refused() {
    let extra = fields(&[(b"title", b"t"), (b"body", b"b"), (b"tag", b"x")]);
    assert_eq!(crate::smith_delivery::fields(extra, 512).unwrap_err(), b"delivery needs bounded title and body");
}

#[test]
fn a_delivery_with_an_empty_title_is_refused() {
    let empty = fields(&[(b"title", b""), (b"body", b"b")]);
    assert_eq!(crate::smith_delivery::fields(empty, 512).unwrap_err(), b"delivery needs bounded title and body");
}

#[test]
fn landing_branch_is_bounded_and_translated_to_checkout() {
    for length in [0, 32, 33] {
        let mut h = Harness::new();
        let mut workspace = items(&[b"app"]);
        workspace.repositories[0].access = crate::wire::Access::Writable {
            offer: None,
            push: Box::from(&b"topic"[..]),
            expected: Some([1; 32]),
            landing: Some(skein_lib::bytes::zeroed(length)),
            delivered: None,
            pin: None,
        };
        if length == 32 {
            assert_eq!(crate::assignment::check(&workspace, &h.env.limits), Ok(()));
            let spec = translate::spec(7, 7, 1, workspace);
            assert_eq!(spec.repositories[0].landing.as_ref().unwrap().len(), length);
            assert_eq!(spec.repositories[0].expected.unwrap().raw(), [1; 32]);
        } else {
            let assign = Event::Assign { assignment: assignment(true, Box::new([])), items: Ok(workspace) };
            assert_eq!(&*h.step(assign), [refused(b"landing branch")]);
        }
    }
}

#[test]
fn merged_heads_are_bounded_at_the_workers_entrance_and_keep_their_order() {
    use crate::wire;
    const HEADS: usize = 64;
    let mut h = Harness::new();
    h.env.limits.checkout.conflicts = 1;
    h.env.limits.checkout.path_bytes = 32;
    for heads in [&[][..], &[[3; 32]; HEADS + 1][..]] {
        let mut workspace = items(&[b"app"]);
        workspace.repositories[0].start =
            wire::Start::Merged { branch: b"main".as_slice().into(), heads: heads.into() };
        assert_eq!(crate::assignment::check(&workspace, &h.env.limits), Err(b"merged heads".as_slice()));
    }
    let mut workspace = items(&[b"app"]);
    let mut heads = Box::new([[3; 32]; HEADS]);
    heads[HEADS - 1] = [4; 32];
    workspace.repositories[0].start = wire::Start::Merged { branch: b"main".as_slice().into(), heads };
    assert_eq!(crate::assignment::check(&workspace, &h.env.limits), Ok(()));
    let spec = translate::spec(7, 7, 1, workspace);
    let crate::checkout::Start::Merged { branch, heads } = &spec.repositories[0].start else { panic!("merged start") };
    assert_eq!(branch.as_ref(), b"main");
    assert_eq!(heads.len(), HEADS);
    assert_eq!(heads[0].raw(), [3; 32]);
    assert_eq!(heads[HEADS - 1].raw(), [4; 32]);
}

#[test]
fn an_unchecked_receipt_names_the_saved_head_branch_and_missing_checks() {
    for branch in [b"topic".as_slice(), &[b'x'; 512]] {
        let delivery = crate::smith_delivery::landings(
            &[crate::checkout::Landing::Landed { commit: crate::checkout::git::Commit::new([1; 32]) }],
            &[Some(branch.into())],
            true,
        );
        let agent::Delivery::Delivered(delivered) = delivery else { panic!("landed save") };
        let text = delivered.receipts()[0].text();
        assert!(text.starts_with(b"saved 01010101"));
        assert!(text.ends_with(b", unchecked: no check ran; your checkout stays detached, as expected"));
        assert_eq!(skein_lib::bytes::find(text, b" to branch topic").is_some(), branch == b"topic");
        assert!(text.len() <= agent::Receipt::CAPACITY);
    }
}

#[test]
fn a_design_receipt_names_the_tip_it_merged_first() {
    let delivery = crate::smith_delivery::landings(
        &[crate::checkout::Landing::DesignMerged {
            commit: crate::checkout::git::Commit::new([0xab; 32]),
            tip: crate::checkout::git::Commit::new([0xcd; 32]),
        }],
        &[Some(b"g".as_slice().into())],
        false,
    );
    let agent::Delivery::Delivered(delivered) = delivery else { panic!("landed design") };
    assert_eq!(delivered.receipts()[0].text(), b"pushed abababababababababababababababababababababababababababababababab to branch g, merging its tip cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd first; your checkout stays detached, as expected");
}

#[test]
fn design_refusals_keep_the_run_going_and_name_the_offending_path() {
    use crate::checkout::Landing;
    for (landing, path, words) in [
        (
            Landing::DesignCode { path: b"src/lib.rs".as_slice().into(), goal_plan: None },
            Some(b"src/lib.rs".as_slice()),
            b"a delivery to the goal branch carries Markdown only; code goes through a change".as_slice(),
        ),
        (
            Landing::DesignConflict { files: Box::new([b"docs/a.md".as_slice().into()]) },
            Some(b"docs/a.md".as_slice()),
            b"settle the files in conflict and deliver again".as_slice(),
        ),
        (Landing::DesignMoving, None, b"the goal branch kept moving; deliver again".as_slice()),
        (Landing::DesignUnchecked, None, b"the goal branch takes checked deliveries alone; deliver instead".as_slice()),
    ] {
        let delivered = crate::smith_delivery::landings(&[landing], &[Some(b"g".as_slice().into())], false);
        let expected = agent::Delivery::Refused(
            agent::DeliveryRefusal::new(
                match path {
                    Some(path) => Some(agent::Marker::new(0, path.into()).expect("path")),
                    None => None,
                },
                words.into(),
            )
            .expect("bounded refusal"),
        );
        assert_eq!(delivered, expected);
    }
}

#[test]
fn goal_plan_refusals_render_the_path_and_exact_reason_without_ending_stale() {
    use crate::checkout::{Landing, goal_plan::Why};
    for (why, name, words) in [
        (Why::Link, b".goal/link.md".as_slice(), b"a link".as_slice()),
        (Why::Submodule, b".goal/sub.md", b"a submodule"),
        (Why::Directory, b".goal/notes/a.md", b"in a directory"),
        (Why::Name, b".goal/long.md", b"a name past 128 bytes"),
        (Why::FileBytes, b".goal/big.md", b"past 65,536 bytes"),
        (Why::Files, b".goal/33.md", b"past 32 files"),
        (Why::TotalBytes, b".goal/05.md", b"past 262,144 bytes in all"),
    ] {
        let got = crate::smith_delivery::landings(
            &[Landing::DesignCode { path: name.into(), goal_plan: Some(why) }],
            &[Some(b"g".as_slice().into())],
            false,
        );
        let agent::Delivery::Refused(refusal) = got else { panic!("correctable refusal, not stale: {got:?}") };
        assert_eq!(refusal.marker().expect("named path").path(), name);
        let rest = refusal
            .explanation()
            .strip_prefix(b"a goal's .goal/ holds regular Markdown files at its top level, within bounds: ")
            .expect("exact prefix")
            .strip_prefix(name)
            .expect("exact path");
        assert_eq!(rest.strip_prefix(b": "), Some(words));
    }
}

#[test]
fn merged_receipts_keep_both_heads_within_the_512_byte_bound() {
    let mut sha1 = [0; 32];
    sha1.get_mut(..20).expect("SHA-1 bytes").fill(0xab);
    for (commit, tip, head_bytes, tip_bytes) in [
        (sha1, sha1, 40_usize, 40_usize),
        (sha1, [0xcd; 32], 40, 64),
        ([0xab; 32], sha1, 64, 40),
        ([0xab; 32], [0xcd; 32], 64, 64),
    ] {
        let words = b"pushed , merging its tip  first; your checkout stays detached, as expected".len();
        let base = words.checked_add(head_bytes).expect("fixed head").checked_add(tip_bytes).expect("fixed tip");
        let room = agent::Receipt::CAPACITY
            .checked_sub(base)
            .expect("fixed words fit")
            .checked_sub(b" to branch ".len())
            .expect("branch prefix fits");
        for (length, included) in [(room, true), (room.checked_add(1).expect("past bound"), false)] {
            let mut branch = skein_lib::bytes::zeroed(length);
            branch.fill(b'b');
            let delivery = crate::smith_delivery::landings(
                &[crate::checkout::Landing::DesignMerged {
                    commit: crate::checkout::git::Commit::new(commit),
                    tip: crate::checkout::git::Commit::new(tip),
                }],
                &[Some(branch)],
                false,
            );
            let agent::Delivery::Delivered(delivered) = delivery else { panic!("landed design") };
            let text = delivered.receipts()[0].text();
            assert_eq!(text.len(), if included { agent::Receipt::CAPACITY } else { base });
            assert_eq!(skein_lib::bytes::find(text, b" to branch ").is_some(), included);
            assert!(skein_lib::bytes::find(text, b", merging its tip ").is_some());
            assert!(text.ends_with(b" first; your checkout stays detached, as expected"));
        }
    }
}

#[test]
fn version_refusals_cross_the_root_without_an_agent_or_a_kept_slot() {
    for items in [false, true] {
        let mut h = Harness::new();
        let mismatch = host::Mismatch { wire: b"smith-charter".as_slice().into(), version: 5, worker_version: 4 };
        let rows = if items {
            h.step(Event::Assign {
                assignment: assignment(true, Box::new([])),
                items: Err(crate::wire::ItemsRefusal::Version(mismatch.clone())),
            })
        } else {
            let (agent, _) = h.decode(Box::new([]));
            h.step(Event::Decoded {
                agent,
                start: Err(host::Undecoded::Version(mismatch.clone())),
                endpoints: Box::new([]),
            })
        };
        let mut answered = false;
        for row in &rows {
            if let Request::Answer { answer, .. } = row {
                assert_eq!(answer.ending, host::Ending::Refused(host::Refusal::Version(mismatch.clone())));
                answered = true;
            }
        }
        assert!(answered, "{rows:?}");
        assert_eq!(h.domain.host().hosted(), 0);
    }
}

#[test]
fn a_dependency_catch_up_refuses_at_no_path_or_its_first_conflict() {
    use crate::checkout::Landing;
    let cases = [
        (Landing::CaughtUp { tip: crate::checkout::git::Commit::new([2; 32]) }, None,
            b"a dependency you started from landed; its landing branch is merged into your checkout: deliver again".as_slice()),
        (Landing::CaughtUpConflict { files: Box::new([b"src/a.rs".as_slice().into(), b"src/b.rs".as_slice().into()]) },
            Some(b"src/a.rs".as_slice()),
            b"a dependency you started from landed; settle the files in conflict with its landing branch and deliver again".as_slice()),
    ];
    for (landing, path, words) in cases {
        let delivery = crate::smith_delivery::landings(&[landing], &[Some(b"topic".as_slice().into())], false);
        let agent::Delivery::Refused(refusal) = delivery else { panic!("catch-up is refused, never stale") };
        let marker = match path {
            Some(path) => Some(agent::Marker::new(0, path.into()).expect("validated conflict path")),
            None => None,
        };
        assert_eq!(refusal, agent::DeliveryRefusal::new(marker, words.into()).expect("bounded catch-up words"));
    }
}

#[test]
fn a_caught_up_save_receipt_names_its_commit_and_the_landing_tip() {
    let delivery = crate::smith_delivery::landings(
        &[crate::checkout::Landing::CaughtUpSaved {
            commit: crate::checkout::git::Commit::new([1; 32]),
            tip: crate::checkout::git::Commit::new([2; 32]),
        }],
        &[Some(b"topic".as_slice().into())],
        true,
    );
    let agent::Delivery::Delivered(delivered) = delivery else { panic!("caught-up save landed") };
    let text = delivered.receipts()[0].text();
    assert_eq!(text, b"saved 0101010101010101010101010101010101010101010101010101010101010101 to branch topic, merging the landing tip 0202020202020202020202020202020202020202020202020202020202020202 first, unchecked: no check ran; your checkout stays detached, as expected");
}

#[test]
fn delivery_does_not_put_raised_lines_in_the_commit_message() {
    let input = fields(&[(b"title", b"Fix"), (b"body", b"Done."), (b"raised", b"Review the new rule")]);
    let message = crate::smith_delivery::fields(input, 8).expect("only title and body count toward the message");
    assert_eq!(message.title.as_ref(), b"Fix");
    assert_eq!(message.body.as_ref(), b"Done.");
}

#[test]
fn delivery_accepts_only_one_bounded_way_beside_the_message() {
    let way = [b'w'; 32];
    let message = fields(&[(b"title", b"a title"), (b"way", &way), (b"body", b"a body")]);
    let delivery = crate::smith_delivery::fields(message, 13).expect("a bounded exit does not count as message text");
    assert_eq!(delivery.way.as_deref(), Some(way.as_slice()));
    let message = fields(&[(b"title", b"a title"), (b"body", b"a body")]);
    let delivery = crate::smith_delivery::fields(message, 13).unwrap();
    assert_eq!((delivery.way, delivery.wake), (None, false));
    for (value, wake) in [(b"yes".as_slice(), true), (b"no", false)] {
        let message = fields(&[(b"title", b"a title"), (b"body", b"a body"), (b"wake", value)]);
        assert_eq!(crate::smith_delivery::fields(message, 13).unwrap().wake, wake);
    }
    let refusal = b"deliver: `wake` is `yes` or `no`; leave it out for no";
    for value in [b"true".as_slice(), b"", b"Yes", b"yes ", b"0"] {
        let message = fields(&[(b"title", b"a title"), (b"body", b"a body"), (b"wake", value)]);
        assert_eq!(crate::smith_delivery::fields(message, 13).unwrap_err(), refusal);
    }
    let message = fields(&[(b"title", b"a title"), (b"body", b"a body"), (b"wake", b"no"), (b"wake", b"yes")]);
    assert_eq!(crate::smith_delivery::fields(message, 13).unwrap_err(), refusal);
    for way in [b"".as_slice(), &[b'w'; 33]] {
        let message = fields(&[(b"title", b"a title"), (b"body", b"a body"), (b"way", way)]);
        assert_eq!(crate::smith_delivery::fields(message, 13).unwrap_err(), b"delivery needs bounded title and body");
    }
    let message = fields(&[(b"title", b"a title"), (b"body", b"a body"), (b"way", b"land"), (b"way", b"other")]);
    assert_eq!(crate::smith_delivery::fields(message, 13).unwrap_err(), b"delivery needs bounded title and body");
}
