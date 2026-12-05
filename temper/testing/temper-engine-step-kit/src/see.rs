//! Scripted typed read answers for the host's `see` tool.
use jig_domain_core::{documents as d, reads::Answer};
use jig_domain_people::Proposer;
use skein_lib::List;

/// A needs page with two question rows and a proposal, in order.
#[must_use]
pub fn question_page() -> Answer {
    let mut rows = List::uncapped();
    for (task, object) in [
        (41, d::InboxObject::Question { message: 9 }),
        (41, d::InboxObject::Proposal { proposer: Proposer::Task(41), number: 1 }),
        (42, d::InboxObject::Question { message: 3 }),
    ] {
        rows.push(jig_domain_core::reads::PageRow::Inbox(d::InboxEntry {
            parts: List::with_capacity(0),
            card: None,
            reply: None,
            task: d::TaskLink::Stored { number: task, status: None },
            project: Some(7),
            object,
            activity: None,
            at: Some(skein_lib::Wall::EPOCH),
            bound: None,
            unread: None,
            cursor: d::Cursor::Inbox { task, object, at: Some(skein_lib::Wall::EPOCH) },
            projects: List::uncapped(),
        }))
        .expect("one fixture row per entry");
    }
    Answer::Page(Box::new(jig_domain_core::reads::Page {
        rows,
        before: None,
        next: None,
        cut: false,
        inbox_selection: None,
    }))
}
