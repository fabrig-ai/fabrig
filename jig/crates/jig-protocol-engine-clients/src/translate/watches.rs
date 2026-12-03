//! Watches retain their whole subject and stream record (protocol/client/README.md, 5).
use super::{chips, cursor, deployment, inbox, live, objects, task, w};
use crate::generated::client as mapped;
use alloc::boxed::Box;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::views;
use jig_domain_core_vocabulary::{self as core, documents as d};
use skein_lib::{List, Reader, Token, Writer};

pub(crate) fn watch(
    watcher: Token,
    sign_in: u64,
    value: w::Subject,
    rows: u32,
) -> Option<jig_domain_core_vocabulary::engine::party::In> {
    if let w::Subject::Run(value) = value {
        let turn = match value.turn {
            Some(value) => Some(mapped::provisional_turn_name_to_domain(value)),
            None => None,
        };
        return Some(jig_domain_core_vocabulary::engine::party::In::WatchRun {
            watcher,
            sign_in,
            task: value.task,
            turn,
            offset: value.offset,
        });
    }
    let (subject, rows) = match value {
        w::Subject::Me => (d::Watched::Frame, rows),
        w::Subject::Inbox(value) => {
            (d::Watched::Inbox { project: value.project, parts: super::parts::asks(value.parts) }, value.window)
        }
        w::Subject::Task(value) => (d::Watched::Task { task: value.task }, rows),
        w::Subject::Tree(value) => (d::Watched::Tree { task: value.task }, value.window),
        w::Subject::Chips(value) => (d::Watched::Chips { tasks: value.tasks }, rows),
        w::Subject::Tasks(value) => (d::Watched::Query { query: super::queries::query(value.query)? }, value.window),
        w::Subject::Accounts => (d::Watched::Accounts, rows),
        w::Subject::Deployment => (d::Watched::Deployment, rows),
        w::Subject::Settings => (d::Watched::Settings, rows),
        w::Subject::Terminal(value) => (d::Watched::Terminal { terminal: value.terminal }, rows),
        w::Subject::Summary(value) => (d::Watched::Summary { project: value.project }, rows),
        w::Subject::Run(_) => return None,
    };
    Some(jig_domain_core_vocabulary::engine::party::In::Watch {
        watcher,
        sign_in,
        subject,
        window: d::Window { rows, after: None },
    })
}
pub(crate) fn decode(bytes: &[u8], limits: &w::Limits) -> Option<w::Subject> {
    let mut reader = Reader::new(bytes);
    let value = w::Subject::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    Some(value)
}
pub(crate) fn ended(why: views::End) -> w::WatchEnd {
    match why {
        views::End::Unwatched => w::WatchEnd::Closed,
        views::End::Gone => w::WatchEnd::SubjectEnded,
        views::End::NotAllowed => w::WatchEnd::NotAllowed,
        views::End::SignedOut => w::WatchEnd::SignedOut,
        views::End::Stopping => w::WatchEnd::Stopping,
    }
}
pub(crate) fn refused(why: core::WatchRefusal) -> w::WatchRefusal {
    mapped::watch_refusal_to_record(&why)
}
pub(crate) fn hello(name: [u8; 16], settings: &crate::Settings) -> w::Hello {
    w::Hello { stream: name, served: crate::served::wire_ranges(settings), heartbeat: settings.heartbeat }
}
pub(crate) fn layouts(settings: &crate::Settings) -> List<w::Layout> {
    let mut layouts = List::with_capacity(settings.served.len());
    for served in &settings.served {
        if served.family.is_none() {
            layouts.push(w::Layout { owner: w::Owner::Jig, layout: served.layout }).expect("served layouts fit");
        }
    }
    for served in &settings.served {
        if let Some(number) = served.family {
            layouts
                .push(w::Layout { owner: w::Owner::Family(w::Family { number }), layout: served.layout })
                .expect("served layouts fit");
        }
    }
    layouts
}
pub(crate) fn delivery(
    value: &d::Document,
    rows: u32,
    models: &[crate::Model],
    slots: &List<super::parts::Slot>,
    limits: &w::Limits,
) -> Result<w::DeliveryValue, w::Problem> {
    Ok(match value {
        d::Document::Terminal { login } => w::DeliveryValue::Terminal(super::accounts::terminal(login.as_ref())),
        d::Document::Task(value) => w::DeliveryValue::Task(Box::new(task::document(value, models, limits)?)),
        d::Document::Tree(value) => {
            let next = match &value.next {
                Some(next) => Some(w::Cursor {
                    value: cursor::encode_tree(next, value.root.number, rows, limits.cursor_value)
                        .ok_or(super::problem(skein_codec::Reason::Bound))?,
                }),
                None => None,
            };
            w::DeliveryValue::Tree(live::tree(value, next, limits)?)
        }
        d::Document::Chips(value) => {
            let mut rows = List::with_capacity(value.len());
            for chip in value {
                rows.push(chips::chip(chip, limits)?).expect("supplied chips fit");
            }
            let mut pieces = List::with_capacity(rows.len());
            for row in rows.into_boxed() {
                let mut bytes = Writer::new(skein_lib::length::usize_of(row.measure(limits)?));
                row.write(limits, &mut bytes).expect("measured chip");
                pieces.push(bytes.finish()).expect("chip pieces fit");
            }
            let rows = super::pieces(&pieces, limits.chips_rows, w::paths::CHIPS_ROWS)?;
            w::DeliveryValue::Chips(w::Chips { rows })
        }
        d::Document::Inbox(value) => w::DeliveryValue::Inbox(inbox::document(value, models, limits)?),
        d::Document::Summary(value) => w::DeliveryValue::Summary(mapped::project_summary_to_record(value)),
        d::Document::Lines(value) => w::DeliveryValue::Tasks(super::queries::lines(value, slots, limits)?),
        d::Document::Run(value) => w::DeliveryValue::RunState(live::run(value)?),
        d::Document::Accounts(value) => w::DeliveryValue::Accounts(super::accounts::document(value, limits)?),
        d::Document::Settings(value) => w::DeliveryValue::Settings(super::settings::document(value)?),
        d::Document::Deployment(value) => w::DeliveryValue::Deployment(deployment::document(value, limits)?),
        d::Document::Proposal(value) => w::DeliveryValue::Proposal(objects::proposal(models, value, limits)?),
        // The component translates me with the watching sign-in's expiry.
        d::Document::Frame(_)
        | d::Document::Escalation(_)
        | d::Document::Words(_)
        | d::Document::Question(_)
        | d::Document::PersonTask(_)
        | d::Document::Result(_)
        | d::Document::Project(_)
        | d::Document::Note(_) => return Err(super::problem(skein_codec::Reason::Tag)),
    })
}
pub(crate) fn owned(value: w::DeliveryValue, version: u32, limits: &w::Limits) -> Result<w::Owned, w::Problem> {
    let mut record = Writer::new(skein_lib::length::usize_of(value.measure(limits)?));
    value.write(limits, &mut record).expect("measured delivery");
    Ok(w::Owned { owner: w::Owner::Jig, version, record: record.finish() })
}
pub(crate) fn packet(value: &w::StreamEvent) -> Box<[u8]> {
    let mut record =
        Writer::new(skein_lib::length::usize_of(value.measure(&w::CEILINGS).expect("bounded client record")));
    value.write(&w::CEILINGS, &mut record).expect("measured stream record");
    record.finish()
}

pub(crate) fn prepared(
    document: &d::Document,
    watch: &crate::stream::Watch,
    models: &[crate::Model],
    limits: &w::Limits,
) -> Result<crate::digest::Prepared, w::Problem> {
    if !watch.parts.is_empty() {
        match document {
            d::Document::Lines(lines) => {
                return super::queries::digested_lines(lines, &watch.parts, limits, watch.version, &watch.digest);
            }
            d::Document::Inbox(inbox) => return inbox::digested(inbox, watch, models, limits),
            d::Document::Frame(_)
            | d::Document::Chips(_)
            | d::Document::Summary(_)
            | d::Document::Run(_)
            | d::Document::Task(_)
            | d::Document::Tree(_)
            | d::Document::Proposal(_)
            | d::Document::Escalation(_)
            | d::Document::Words(_)
            | d::Document::Question(_)
            | d::Document::PersonTask(_)
            | d::Document::Result(_)
            | d::Document::Note(_)
            | d::Document::Accounts(_)
            | d::Document::Terminal { .. }
            | d::Document::Project(_)
            | d::Document::Deployment(_)
            | d::Document::Settings(_) => (),
        }
    }
    let value = delivery(document, watch.rows, models, &watch.parts, limits)?;
    let document = owned(value, watch.version, limits)?;
    Ok(watch.digest.whole(document))
}
pub(crate) fn text_packet(writing: &views::Writing, watch: u64) -> Result<w::StreamEvent, w::Problem> {
    let value = live::writing(writing)?;
    Ok(w::StreamEvent::Text(w::StreamText { watch, value }))
}
pub(crate) fn end_packet(why: views::End, watch: u64) -> w::StreamEvent {
    w::StreamEvent::Ended(w::WatchEnded { watch, why: ended(why) })
}
