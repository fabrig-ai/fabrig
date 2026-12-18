//! A deployment proposal's inbox row names the projects it reaches and says when it is overdue
//! (an asking chat's proposal waits for the deployment's owners).
use crate::tests::fixtures;
use jig_client::contract as c;

#[test]
fn a_deployment_proposals_row_names_its_projects_and_how_long_it_is_overdue() {
    let key = c::ProposalKey { proposer: c::Proposer::Task(41), number: 8 };
    let mut row = crate::tests::documents::entry(c::ObjectKey::Proposal(key), 0, 0, skein_lib::Wall::EPOCH, None);
    row.project = Some(0);
    row.projects = skein_lib::List::from_boxed(Box::new([1, 2]));
    row.bound = Some(c::waits::Bound::At { at: skein_lib::Wall::EPOCH, then: c::waits::AtBound::Overdue });
    let mut rows = skein_lib::List::with_capacity(1);
    rows.push(row).expect("one proposal row");
    let page = c::InboxPage { cut: false, rows, before: None, after: None, selection: None };
    let (mut root, call) = fixtures::read_call(&["inbox", "--kind", "proposals"]);
    root.serve(call, c::ReadResult::Value(c::ReadValue::Inbox(Box::new(page))));
    let c::ReadValue::Proposal(mut proposal) = fixtures::proposal(c::Proposer::Task(41), &[]) else {
        panic!("proposal fixture")
    };
    proposal.key.number = 8;
    proposal.reason = fixtures::document_text(b"Give chats more time to wait\nThe review follows");
    root.serve(call, c::ReadResult::Value(c::ReadValue::Proposal(proposal)));
    let answer = root.answer(call).expect("inbox answered");
    assert_eq!(answer.status, 0);
    let row = "t41/8 · proposal · Give chats more time to wait · projects: 1, 2 · since 1970-01-01 00:00 UTC · overdue since 1970-01-01 00:00 UTC\n";
    assert!(answer.stdout.starts_with(row.as_bytes()), "{answer:?}");
}
