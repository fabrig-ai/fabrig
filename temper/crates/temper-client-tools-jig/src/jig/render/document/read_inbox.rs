//! Integer JSON for supplied read facts.
use crate::jig::runner::inbox::Inbox;
use skein_json::writer::Encoder;
use skein_lib::Wall;

pub(super) fn encode_owner_inbox_cursor(
    value: &jig_client::contract::InboxCursor,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    match value {
        jig_client::contract::InboxCursor::Number { number } => {
            out.object_start();
            out.key(b"number");
            out.object_start();
            out.key(b"number");
            out.unsigned(*(number));
            out.object_end();
            out.object_end();
        }
        jig_client::contract::InboxCursor::Inbox { task, object, at } => {
            out.object_start();
            out.key(b"inbox");
            out.object_start();
            out.key(b"task");
            out.unsigned(*(task));
            out.key(b"object");
            encode_owner_inbox_object(object, out, budget);
            out.key(b"at");
            match at {
                Some(item_1) => {
                    out.unsigned((item_1).as_nanos());
                }
                None => out.null(),
            }
            out.object_end();
            out.object_end();
        }
    }
}

pub(super) fn encode_owner_inbox_entry(
    value: &jig_client::contract::InboxEntry,
    inbox: Option<&Inbox>,
    wall: Option<Wall>,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    out.object_start();
    out.key(b"reply");
    match &value.reply {
        Some(item_1) => {
            super::encode_task_line(item_1, out, budget);
        }
        None => out.null(),
    }
    out.key(b"task");
    super::encode_owner_task_link(&value.task, out, budget);
    out.key(b"project");
    match &value.project {
        Some(item_2) => {
            out.unsigned(u64::from(*(item_2)));
        }
        None => out.null(),
    }
    out.key(b"projects");
    out.array_start();
    for project in &value.projects {
        out.unsigned(u64::from(*project));
    }
    out.array_end();
    out.key(b"object");
    encode_owner_inbox_object(&value.object, out, budget);
    out.key(b"activity");
    match &value.activity {
        Some(item_3) => {
            out.unsigned(*(item_3));
        }
        None => out.null(),
    }
    out.key(b"at");
    match &value.at {
        Some(item_4) => {
            out.unsigned((item_4).as_nanos());
        }
        None => out.null(),
    }
    let bound =
        if jig_client::contract::InboxReadGroup::of(value.group()) == jig_client::contract::InboxReadGroup::Updates {
            None
        } else {
            value.bound
        };
    // The watch's canonical subject includes supplied facts, never a clock's judgement.
    if wall.is_some() || bound.is_some() {
        out.key(b"bound");
        match bound {
            Some(bound) => super::waits::encode_bound(bound, out),
            None => out.null(),
        }
    }
    if let Some(wall) = wall {
        out.key(b"overdue");
        out.boolean(match bound {
            Some(bound) => super::waits::overdue(bound, wall),
            None => false,
        });
    }
    out.key(b"unread");
    match &value.unread {
        Some(item_5) => {
            out.boolean(*(item_5));
        }
        None => out.null(),
    }
    if !budget.subject {
        out.key(b"cursor");
        encode_owner_inbox_cursor(&value.cursor, out, budget);
    }
    if let Some(inbox) = inbox
        && let Some(suggestion) = inbox.suggestion(value)
    {
        out.key(b"suggestion");
        if let Some(suggestion) = suggestion {
            out.object_start();
            out.key(b"chat");
            out.unsigned(suggestion.chat);
            out.key(b"took");
            out.string(&skein_lib::bytes::utf8_replaced(&suggestion.took));
            out.key(b"why");
            out.string(&skein_lib::bytes::utf8_replaced(&suggestion.why));
            out.object_end();
        } else {
            out.null();
        }
    }
    out.object_end();
}

pub(super) fn encode_owner_inbox_object(
    value: &jig_client::contract::InboxObject,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    match value {
        jig_client::contract::InboxObject::Words { message } => {
            out.object_start();
            out.key(b"words");
            out.object_start();
            out.key(b"message");
            out.unsigned(*(message));
            out.object_end();
            out.object_end();
        }
        jig_client::contract::InboxObject::Question { message } => {
            out.object_start();
            out.key(b"question");
            out.object_start();
            out.key(b"message");
            out.unsigned(*(message));
            out.object_end();
            out.object_end();
        }
        jig_client::contract::InboxObject::Proposal { proposer, number } => {
            out.object_start();
            out.key(b"proposal");
            out.object_start();
            out.key(b"proposer");
            super::encode_proposer(proposer, out, budget);
            out.key(b"number");
            out.unsigned(*(number));
            out.object_end();
            out.object_end();
        }
        jig_client::contract::InboxObject::Escalation { revision } => {
            out.object_start();
            out.key(b"escalation");
            out.object_start();
            out.key(b"revision");
            out.unsigned(*(revision));
            out.object_end();
            out.object_end();
        }
        jig_client::contract::InboxObject::PersonTask => out.string(b"person_task"),
        jig_client::contract::InboxObject::Reply { message } => {
            out.object_start();
            out.key(b"reply");
            out.object_start();
            out.key(b"message");
            out.unsigned(*(message));
            out.object_end();
            out.object_end();
        }
        jig_client::contract::InboxObject::Result { position } => {
            out.object_start();
            out.key(b"result");
            out.object_start();
            out.key(b"position");
            out.unsigned(*(position));
            out.object_end();
            out.object_end();
        }
    }
}

pub(super) fn encode_owner_inbox_page(
    value: &jig_client::contract::InboxPage,
    inbox: &Inbox,
    wall: Wall,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    out.object_start();
    out.key(b"selection");
    match &value.selection {
        Some(item_1) => {
            out.array_start();
            for item_2 in item_1 {
                encode_owner_inbox_selection(item_2, out, budget);
            }
            out.array_end();
        }
        None => out.null(),
    }
    out.key(b"cut");
    out.boolean(value.cut);
    out.key(b"rows");
    out.array_start();
    for item_3 in &value.rows {
        encode_owner_inbox_entry(item_3, Some(inbox), Some(wall), out, budget);
    }
    out.array_end();
    out.key(b"before");
    match &value.before {
        Some(item_4) => {
            super::encode_cursor(item_4, out, budget);
        }
        None => out.null(),
    }
    out.key(b"after");
    match &value.after {
        Some(item_5) => {
            super::encode_cursor(item_5, out, budget);
        }
        None => out.null(),
    }
    out.object_end();
}

pub(super) fn encode_owner_inbox_selection(
    value: &jig_client::contract::InboxSelection,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    out.object_start();
    if !budget.subject {
        out.key(b"cursor");
        encode_owner_inbox_cursor(&value.cursor, out, budget);
    }
    out.key(b"goals");
    out.array_start();
    for item_1 in &value.goals {
        out.unsigned(*(item_1));
    }
    out.array_end();
    out.object_end();
}
