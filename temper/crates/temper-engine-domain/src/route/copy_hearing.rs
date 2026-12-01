//! Route news from a copy's work to its chat (temper/docs/design/domain/copies/following.md, 2 and 3).
use super::{Domain, Env, Limits, Up, forge_up, tasks};
use crate::RedCall;
use skein_forge::api::Commit;
use temper_engine_domain_translate::copy_news::{self, Notice};

pub(super) fn landed(domain: &mut Domain, env: &Env<Limits>, change: u64, merge: Commit) {
    if let Some(notice) =
        copy_news::landed(domain.tasks(), &domain.forge, env.limits.tasks.message_bytes, change, merge)
    {
        keep(domain, notice);
    }
}

pub(super) fn red(domain: &Domain, env: &Env<Limits>, goal: u64, call: &RedCall) -> Option<Notice> {
    copy_news::red(domain.tasks(), &domain.forge, env.limits.tasks.message_bytes, goal, call)
}

pub(super) fn keep(domain: &mut Domain, notice: Notice) {
    forge_up(
        domain,
        Up::Topics(jig_domain_contract::topics::Up::News {
            task: notice.chat,
            subscription: notice.subscription,
            topic: notice.subscription,
            class: tasks::NewsClass::Kept,
            each: true,
            words: notice.words,
        }),
    );
}
