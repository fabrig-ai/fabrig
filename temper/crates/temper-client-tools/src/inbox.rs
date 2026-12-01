//! Forge's parts of the inbox read (temper/docs/design/domain/copies/following.md, 7).
use crate::{
    attention,
    jig::{
        render::Text,
        runner::inbox::{Inbox, Subject, Suggestion},
    },
};
use jig_client::{Family, Watchable, contract as c};
use skein_json::writer::Encoder;
use temper_client_protocol_wire::{self as wire, v1 as w};

pub(super) fn watch(subject: Subject) -> Watchable {
    match subject {
        Subject::Offers => attention::offers_watch(),
        Subject::Decided(project) => Watchable::Family {
            scope: c::Scope::Project(project),
            window: c::Window { rows: 0, after: None },
            record: Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::watching(&w::Watching { watch: w::Watch::Decided(w::DecidedSubject { project }) }),
            },
        },
    }
}

pub(super) fn delivery(subject: Subject, record: &Family, inbox: &mut Inbox) -> bool {
    match subject {
        Subject::Offers => {
            let Some(offers) = attention::decode_offers(record, &w::CEILINGS) else { return false };
            inbox.record_offers(record, offers.rows.len());
            for row in &offers.rows {
                if !row.attended {
                    inbox.offer_chat(row.chat);
                }
            }
            true
        }
        Subject::Decided(project) => decided(project, record, inbox),
    }
}

fn decided(project: u32, record: &Family, inbox: &mut Inbox) -> bool {
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return false;
    }
    let Some(document) = wire::decode_decisions(&record.bytes, &w::CEILINGS) else { return false };
    if document.project != project {
        return false;
    }
    for asked in document.asked.into_boxed() {
        let Some(answered) = asked.answered else { continue };
        let suggestion = match asked.suggestion {
            Some(suggestion) => {
                let Some(took) = suggestion.options.get(u32::from(suggestion.took)) else { continue };
                Some(Suggestion { chat: asked.task, took: took.clone(), why: suggestion.why })
            }
            None => None,
        };
        inbox.record_suggestion(project, answered.asker, answered.question, suggestion);
    }
    true
}

pub(super) fn offers_text(inbox: &Inbox, out: &mut Text) {
    let Some(offers) = offers(inbox) else { return };
    let mut any = false;
    for row in &offers.rows {
        if !shown(inbox, row) {
            continue;
        }
        if !any {
            out.put(b"standing offers:\n");
            any = true;
        }
        attention::offer_row_text(row, out);
        out.put(b"  accept: temper ctl task accept ");
        out.number(row.chat);
        out.put(b" ");
        out.number(u64::from(row.number));
        out.put(b" --budget AMOUNT\n");
    }
    if offers.cut {
        out.put(b"more offers: temper ctl offer list\n");
    }
}

pub(super) fn offers_json(inbox: &Inbox, out: &mut Encoder) {
    let offers = offers(inbox);
    if !inbox.offers_only() && !any_shown(inbox, offers.as_ref()) {
        return;
    }
    out.key(b"offers");
    out.array_start();
    if let Some(offers) = offers {
        for row in &offers.rows {
            if shown(inbox, row) {
                attention::offer_row_json(row, out);
            }
        }
    }
    out.array_end();
}

fn offers(inbox: &Inbox) -> Option<w::Offers> {
    attention::decode_offers(inbox.offers()?, &w::CEILINGS)
}

fn shown(inbox: &Inbox, row: &w::StandingOfferRow) -> bool {
    !row.attended && inbox.includes(row.chat)
}

fn any_shown(inbox: &Inbox, offers: Option<&w::Offers>) -> bool {
    let Some(offers) = offers else { return false };
    for row in &offers.rows {
        if shown(inbox, row) {
            return true;
        }
    }
    false
}
