//! A chat opens the shared goal sheet with its document (client/pages/README.md, client/pages/goal.md, 3).
use crate::{
    Limits,
    pages::{self, Act, Event, Request, home},
};
use alloc::boxed::Box;
use skein_lib::{Env, Queue, Writer};
use temper_client_protocol_wire::{GOAL_AGREED, GOAL_SCOPE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WayKind {
    LandWhole,
    TaskByTask,
    Agreed,
}

/// The snapshot's instructions without provenance.
#[must_use]
pub fn words(name: &[u8], slug: &[u8], body: &[u8], kind: WayKind) -> Box<[u8]> {
    let path = path(slug);
    let agreement: &[u8] = if kind == WayKind::Agreed { b"\n" } else { b"" };
    let agreed = if kind == WayKind::Agreed { GOAL_AGREED } else { b"" };
    super::super::start_goal::with_words(
        name,
        None,
        None,
        &[COMMIT_DRAFT, &path, b".\n\n", body, b"\n\n", GOAL_SCOPE, agreement, agreed],
        false,
    )
}

const COMMIT_DRAFT: &[u8] = b"Implement this draft. First commit it, as it stands, at ";

#[must_use]
pub fn path(slug: &[u8]) -> Box<[u8]> {
    let size = b"docs/design/draft/"
        .len()
        .checked_add(slug.len())
        .expect("draft prefix fits")
        .checked_add(3)
        .expect("draft path fits");
    let mut path = Writer::new(size);
    for part in [b"docs/design/draft/".as_slice(), slug, b".md"] {
        path.put(part).expect("measured draft path");
    }
    path.finish()
}

pub(crate) fn snapshot(name: &[u8], path: &[u8], body: &[u8], chat: Option<u64>) -> Box<[u8]> {
    super::super::start_goal::with_words(
        name,
        Some(path),
        chat,
        &[COMMIT_DRAFT, path, b".\n\n", body, b"\n\n", GOAL_SCOPE],
        false,
    )
}

/// Supply the shared sheet's project facts at its page boundary.
pub fn step(root: &mut dyn pages::Routing, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    if let Event::Act { act: Act::Needs(act) } = event {
        let parts = root.parts();
        pages::needs::act(parts.pages, env, parts.client, parts.forge.approvals(), act, out);
        root.pages_mut().shown = root.pages().shown.checked_add(1).expect("pages shown count fits");
        return;
    }
    if let Event::Act { act: Act::AddDraft } = &event
        && let Some(chat) = root.pages().chat()
        && let Some(task) = chat.task(root.client())
        && !pages::chat_offers_draft(&*root, task)
    {
        return;
    }
    let mut event = event;
    let mut landed_run = false;
    let landed_opening = if let Event::Act { act: Act::OpenLanded { start, .. } } = &mut event {
        landed_run = *start;
        *start = false;
        root.pages().start().is_none()
    } else {
        false
    };
    let opening = if let Event::Act { act: Act::OpenStart { chat: Some(number), .. } } = &event {
        if let Some(chat) = root.pages().chat() {
            let Some(task) = chat.task(root.client()) else { return };
            let Some(draft) = &chat.draft else { return };
            if *number != chat.task || draft.body.is_empty() || chat.goal_from(&*root).is_some() {
                return;
            }
            let home::Repository::In { .. } = home::repository(&*root, task.project) else { return };
        }
        root.pages().start().is_none()
    } else {
        false
    };
    let parts = root.parts();
    pages::step_with_approvals(parts.pages, env, parts.client, parts.forge.approvals(), event, out);
    let me = parts.pages.me(parts.client);
    if (opening || landed_opening)
        && let Some(start) = &mut parts.pages.start
        && let Some(me) = me
    {
        let configured = match parts.forge.ways(start.project) {
            Some(ways) => Some(ways.way),
            None => None,
        };
        start.way = pages::start_goal::preferred_way(me, start.project, configured);
        start.default = start.way;
        if landed_opening && landed_run {
            start.send(env, Some(me), &mut parts.pages.serial, out);
        }
    }
    pages::chats::refresh(root, out);
    let parts = root.parts();
    if let Some(chat) = &mut parts.pages.chat {
        chat.goal_watch(parts.client, parts.forge, out);
    }
}
