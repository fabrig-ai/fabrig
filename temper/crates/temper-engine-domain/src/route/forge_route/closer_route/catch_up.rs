//! A closer's catch-up belongs to the close request that found the goal outdated
//! (temper/docs/design/domain/forge/branches-closer.md, 1).
use super::super::{ChangeBuildRefused, ChangeOrigin, chat_change};
use super::{Domain, Env, Limits, c, forge, view};
use forge::closer_words;
#[cfg(test)]
pub(super) use view::catch_up::lack;

pub(super) fn delegate(
    domain: &Domain,
    env: &Env<Limits>,
    origin: &ChangeOrigin,
    repository: &forge::Repository,
    close: &forge::ChangeRow,
    subject: c::Subject,
    spend: u64,
) -> Result<super::super::super::Delegate, ChangeBuildRefused> {
    let at = close.close_at.expect("an outdated close read its landing tip");
    let mut change = super::questions_up(closer_words::catch_up(
        subject,
        &view::catch_up::source(&domain.forge, &env.limits.forge, close),
        &at.landing,
    ));
    change.merge = Some(at.landing);
    chat_change(domain, env, origin, &change, repository, close.base.clone(), None, spend)
}
