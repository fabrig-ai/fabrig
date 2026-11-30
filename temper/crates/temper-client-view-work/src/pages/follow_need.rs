//! The web card of a follow's owner ask (temper/docs/design/client/forge/README.md, 4.2).
use super::ask;
use crate::{
    bindings::Bindings,
    look,
    words::{TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract::ObjectKey;
use skein_lib::{Decimal, bytes::concat};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_domain::{Address, forge::approvals::FollowNeed, pages::Act, pages::needs};
pub(crate) use temper_client_view_parts::common::follow_need::question;

pub(super) fn when(row: &FollowNeed, w: &Words, times: &mut Times) -> Box<[u8]> {
    concat(&[
        &w.say(Word::FollowNeedKind, &[]),
        &w.say(Word::ToolSeparator, &[]),
        &times.say(w, TimeForm::Span, row.since),
    ])
}

pub(super) fn context(b: &mut Builder, row: &FollowNeed, w: &Words) {
    let result = if row.words.ends_with(b".") { row.words.clone() } else { concat(&[&row.words, b"."]) };
    ask::text(b, Role::Paragraph, &w.say(Word::FollowNeedEnded, &[Hole::Name(result)]), look::ASK_CONTEXT);
    let others = match row.others {
        0 => None,
        1 => Some(w.say(Word::FollowNeedOneMore, &[])),
        count => Some(w.say(Word::FollowNeedMore, &[Hole::Number(u64::from(count))])),
    };
    if let Some(words) = others {
        ask::text(b, Role::Paragraph, &words, look::ASK_CONTEXT);
    }
    let tail = concat(&[
        b" --project ",
        Decimal::of(u64::from(row.project)).as_bytes(),
        b" ",
        Decimal::of(u64::from(row.follow)).as_bytes(),
        b" ",
        &temper_client_view_parts::common::follow_need::commit(row),
    ]);
    let start = concat(&[b"temper ctl follow start", &tail]);
    let skip = concat(&[b"temper ctl follow skip", &tail, b" --reason TEXT"]);
    ask::text(
        b,
        Role::Paragraph,
        &w.say(Word::FollowNeedCommands, &[Hole::Name(start), Hole::Name(skip)]),
        look::ASK_CONTEXT,
    );
}

pub(super) fn acts(b: &mut Builder, row: &FollowNeed, w: &Words, bindings: &mut Bindings) {
    if let Some(task) = row.change.or(row.task) {
        ask::button(
            b,
            bindings,
            &w.say(Word::HomeOpen, &[]),
            Act::Go { address: Address::Task { task } },
            look::ASK_QUIET,
        );
    }
    if let Some(task) = row.task {
        ask::button(
            b,
            bindings,
            &w.say(Word::NeedsLater, &[]),
            Act::Needs(needs::Act::Later { object: ObjectKey::Task(task) }),
            look::ASK_QUIET,
        );
    }
}
