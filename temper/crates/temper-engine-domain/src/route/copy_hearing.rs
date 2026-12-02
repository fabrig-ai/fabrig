//! News and quiet holdings from a copy's work (temper/docs/design/domain/copies/following.md, 3;
//! temper/docs/design/domain/copies/holdings.md, 2–5).
use super::{Domain, Env, Limits, Up, forge, forge_up, tasks};
use crate::RedCall;
use alloc::boxed::Box;
use jig_domain_contract::topics::{self, HoldingNews};
use skein_forge::api::Commit;
use skein_lib::{Decimal, Queue, bytes};
use temper_engine_domain_translate::copy_news::{self, Notice};

pub(super) const WORK_LINE: &[u8] = b"work line ";
const GENERATION: u64 = 1;
const LINE_BYTES: usize = 256;

pub(super) fn landed(
    domain: &mut Domain,
    env: &Env<Limits>,
    change: u64,
    merge: Commit,
    out: &mut Queue<forge::Request>,
) {
    if let Some(notice) = copy_news::landed(&domain.forge, env.limits.tasks.message_bytes, change, merge) {
        keep(domain, notice, out);
    }
}

pub(super) fn red(domain: &Domain, env: &Env<Limits>, goal: u64, call: &RedCall) -> Option<Notice> {
    copy_news::red(&domain.forge, env.limits.tasks.message_bytes, goal, call)
}

pub(super) fn keep(domain: &mut Domain, notice: Notice, out: &mut Queue<forge::Request>) {
    if let Some(number) = domain.forge.number_work_line(notice.chat, out) {
        let subject = bytes::concat(&[WORK_LINE, Decimal::of(number).as_bytes()]);
        let line = forge::text::fit(&notice.words, LINE_BYTES, b"");
        forge_up(
            domain,
            Up::Topics(topics::Up::Hold { task: notice.chat, subject, generation: GENERATION, line, wakes: false }),
        );
    }
    forge_up(
        domain,
        Up::Topics(topics::Up::News {
            task: notice.chat,
            subscription: notice.subscription,
            topic: notice.subscription,
            class: tasks::NewsClass::Kept,
            each: true,
            words: notice.words,
        }),
    );
}

pub(super) fn holding_notice(
    domain: &mut Domain,
    (task, subject, generation): (u64, Box<[u8]>, u64),
    news: HoldingNews,
) {
    if generation != GENERATION {
        return;
    }
    match news {
        HoldingNews::Heard { .. } | HoldingNews::Deferred { .. } => {
            forge_up(domain, Up::Topics(topics::Up::Settle { task, subject, generation }));
        }
        HoldingNews::Refused
        | HoldingNews::Ended
        | HoldingNews::DeferRefused { .. }
        | HoldingNews::DeferralEnded { .. } => {}
    }
}
