//! The stock's owner notice (temper/docs/design/client/pages/needs-you.md, 1).
use super::ask;
use crate::{
    bindings::Bindings,
    common::stock_need,
    look,
    words::{TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{Wall, bytes::concat};
use skein_ui::{Builder, Role};
use temper_client_domain::{Address, Domain, forge::approvals::StockNeed, pages::Act};

pub(super) fn when(row: &StockNeed, w: &Words, times: &mut Times) -> Box<[u8]> {
    concat(&[
        &w.say(Word::StockNeedKind, &[]),
        &w.say(Word::ToolSeparator, &[]),
        &times.say(w, TimeForm::Span, Wall::from_nanos(row.since)),
    ])
}

pub(super) fn from(b: &mut Builder, root: &Domain, row: &StockNeed, w: &Words, times: &mut Times) {
    let name = stock_need::name(root, w, row.project);
    let words = concat(&[&name, &w.say(Word::ToolSeparator, &[]), &when(row, w, times)]);
    ask::text(b, Role::Paragraph, &words, look::NEED_FROM);
}

pub(super) fn context(b: &mut Builder, root: &Domain, row: &StockNeed, w: &Words) {
    let name = stock_need::name(root, w, row.project);
    ask::text(b, Role::Paragraph, &stock_need::line(w, &name, Some(&row.commit), &row.words), look::ASK_CONTEXT);
}

pub(super) fn open(b: &mut Builder, row: &StockNeed, w: &Words, bindings: &mut Bindings) {
    ask::button(
        b,
        bindings,
        &w.say(Word::HomeOpen, &[]),
        Act::Go { address: Address::Settings { project: row.project } },
        look::RECOMMENDED,
    );
}
