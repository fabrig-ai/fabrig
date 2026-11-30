//! Calls share one chip watch for their named tasks, independently of immutable
//! object reads and the page header's task watch. See client/domain/objects.md, 10.
use crate::{Request, Ui};
use jig_client::contract::{Limit, ObjectKey, Subject};
use skein_lib::{Env, List, Queue};

/// Changes membership after closing the previous watch obligation.
/// A final unavailable subject waits until the named set changes.
pub(crate) fn sync(domain: &mut Ui, env: &Env<crate::Config>, out: &mut Queue<Request>, lent: &jig_client::Client) {
    match domain.page {
        crate::state::page::Page::Work { .. } => {}
        crate::state::page::Page::Elsewhere => {
            if !domain.shows(
                crate::state::page::Section::Task {
                    task: domain.conversation.task,
                    section: crate::state::address::TaskSection::Activity,
                },
                lent,
            ) {
                return;
            }
        }
        crate::state::page::Page::Starting
        | crate::state::page::Page::SigningIn
        | crate::state::page::Page::Missing
        | crate::state::page::Page::OutOfDate
        | crate::state::page::Page::SomeoneElse => return,
    }
    let keys = domain.borrow(lent).conversation().names(env.limits.objects);
    let mut tasks = List::with_capacity(lent.domain_limits().rows);
    for key in keys.into_boxed() {
        match key {
            ObjectKey::Task(task) => {
                if task != domain.conversation.task && tasks.push(task).is_err() {
                    crate::state::page::routing::refuse(domain, Limit::Objects);
                    break;
                }
            }
            ObjectKey::Proposal(_)
            | ObjectKey::Escalation(_)
            | ObjectKey::Words { .. }
            | ObjectKey::Question { .. }
            | ObjectKey::PersonTask(_)
            | ObjectKey::Result(_)
            | ObjectKey::Note { .. } => {}
        }
    }
    let mut same = tasks.len() == domain.conversation.chips.len();
    for task in &tasks {
        if !domain.conversation.chips.as_slice().contains(task) {
            same = false;
        }
    }
    if !same {
        if let Some(id) = domain.conversation.chips_watch {
            domain.release(id, out);
        }
        domain.conversation.chips = tasks;
        domain.conversation.chips_pending = true;
    }
    if let Some(id) = domain.conversation.chips_watch
        && domain.handles.watches.get(&id).is_none()
    {
        domain.conversation.chips_watch = None;
    }
    if domain.conversation.chips_watch.is_some() || !domain.conversation.chips_pending {
        return;
    }
    if domain.conversation.chips.is_empty() {
        domain.conversation.chips_pending = false;
        return;
    }
    if domain.handles.watches.len() == domain.handles.watches.capacity() {
        return;
    }
    let subject = Subject::Chips { tasks: domain.conversation.chips.clone() };
    let owner = crate::state::page::shown::owner(domain);
    if let Some(id) = domain.hold_watch(subject, owner, out) {
        domain.conversation.chips_watch = Some(id);
        domain.conversation.chips_pending = false;
    }
}
