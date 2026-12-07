//! Forge's parts of the inbox read (temper/docs/design/domain/copies/following.md, 7).
use crate::{
    attention,
    jig::{render::Text, runner::inbox::Inbox},
};
use jig_client::Family;
use skein_json::writer::Encoder;
use temper_client_protocol_wire::v1 as w;

#[must_use]
pub fn delivery(record: &Family, inbox: &mut Inbox) -> bool {
    let Some(offers) = attention::decode_offers(record, &w::CEILINGS) else { return false };
    inbox.record_offers(record, offers.rows.len());
    for row in &offers.rows {
        if !row.attended {
            inbox.offer_chat(row.chat);
        }
    }
    true
}

pub fn offers_text(inbox: &Inbox, out: &mut Text) {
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

pub fn offers_json(inbox: &Inbox, out: &mut Encoder) {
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
