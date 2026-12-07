//! Area 5's common, bounded account projection; no selection or catalogue inference.
use super::{Cut, Limits, Text};
use crate::jig::digest::Digest;
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_json::writer::Encoder;

#[derive(Clone, Copy, Debug)]
pub struct Accounts<'a> {
    pub viewer: Option<u64>,
    pub party: Option<&'a c::Accounts>,
    pub deployment: Option<&'a c::Deployment>,
    pub models: Option<(&'a c::Me, Option<u32>, skein_lib::Wall)>,
    pub outcome: Option<(bool, &'a [u8])>,
    pub current: bool,
}
impl Accounts<'_> {
    pub fn digest(self, limits: &Limits) -> Digest {
        Digest::of(&self.bytes(limits, false))
    }
    fn bytes(self, limits: &Limits, printed: bool) -> Box<[u8]> {
        let bounds = skein_json::writer::Limits { depth: 32, length: u32::MAX };
        let mut measure = Encoder::measure(&bounds);
        encode(self, limits, printed, &mut measure);
        let mut out = Encoder::write(measure.measured().expect("bounded account projection"), &bounds);
        encode(self, limits, printed, &mut out);
        out.finish()
    }
}
// client/ctl/bounds.md, 1: the result is 80 KiB and each account list has at most 32
// rows. Reserve 1 KiB for the envelope, 128 B for digest/wait, and 128 B
// per row in each readiness list. Split the rest equally: structural takes
// charge their JSON field/number costs; text reserves six escaped bytes per
// input byte. Nested sources, hosts, programs and offers spend bytes, not
// the account list's row count.
pub(super) struct Window {
    pub(super) left: u32,
    pub(super) cut: bool,
}
impl Window {
    pub(super) fn take(&mut self, bytes: u32) -> bool {
        if let Some(left) = self.left.checked_sub(bytes) {
            self.left = left;
            true
        } else {
            self.cut = true;
            false
        }
    }
}
pub(super) fn encode(value: Accounts<'_>, limits: &Limits, printed: bool, out: &mut Encoder) {
    let room = limits.text.saturating_sub(128);
    let readiness = super::offers::readiness_rows(limits);
    let room = room.saturating_sub(1024).saturating_sub(readiness.saturating_mul(2).saturating_mul(128));
    let mut window = Window { left: room / 2, cut: false };
    let mut cut =
        Cut { room: usize::try_from(room / 12).expect("text fits"), left: 0, turn: None, subject: false, digest: None };
    out.object_start();
    if let Some((me, project, _)) = value.models {
        models(me, project, out, &mut cut, &mut window);
    }
    out.key(b"current");
    out.boolean(value.current);
    out.key(b"accounts");
    match value.party {
        None => out.null(),
        Some(party) => party_fields(party, value.deployment, limits, out, &mut cut, &mut window),
    }
    number(b"bytes_left", cut.left, out);
    out.key(b"cut");
    out.boolean(window.cut || cut.left > 0);
    if printed {
        out.key(b"digest");
        out.string(&value.digest(limits).hex());
        if let Some((met, why)) = value.outcome {
            if !met {
                out.key(b"why");
                out.string(why);
            }
            out.key(b"met");
            out.boolean(met);
        }
    }
    out.object_end();
}
fn party_fields(
    party: &c::Accounts,
    extra: Option<&c::Deployment>,
    limits: &Limits,
    out: &mut Encoder,
    cut: &mut Cut,
    window: &mut Window,
) {
    out.object_start();
    for (key, flag) in [(b"usable".as_slice(), party.usable), (b"settled", party.settled)] {
        out.key(key);
        out.boolean(flag);
    }
    out.key(b"party");
    out.array_start();
    for (index, row) in party.accounts.as_slice().iter().enumerate() {
        if index >= usize::try_from(limits.rows).expect("rows fit") {
            window.cut = true;
            break;
        }
        if !window.take(512) {
            break;
        }
        out.object_start();
        line(
            row.number,
            row.place,
            row.provider,
            row.provider_name.as_ref(),
            row.manage_usage.as_deref(),
            row.plan,
            &row.display,
            row.email(),
            row.holder,
            row.uses.as_ref(),
            &row.sources,
            row.cut,
            out,
            cut,
            window,
        );
        // The party document supplies no account activity lists.
        out.key(b"runs");
        out.null();
        out.key(b"waiting");
        out.null();
        out.object_end();
    }
    out.array_end();
    out.key(b"signing");
    out.array_start();
    for signing in &party.signing {
        if !window.take(128) {
            break;
        }
        out.object_start();
        number(b"source", u64::from(signing.source), out);
        number(b"provider", u64::from(signing.provider), out);
        out.key(b"holder");
        holder(signing.holder, out);
        out.object_end();
    }
    out.array_end();
    out.key(b"last_end");
    match &party.last_end {
        None => out.null(),
        Some(last) => {
            out.object_start();
            number(b"source", u64::from(last.source), out);
            out.key(b"end");
            end(last.end, out);
            out.object_end();
        }
    }
    super::account_programs::hosts(&party.program_hosts, out, cut, window);
    super::offers::readiness(&party.readiness, party.readiness_cut, limits, out, window);
    deployment(extra, limits, out, cut, window);
    out.key(b"deployment_facts");
    match extra {
        None => out.null(),
        Some(extra) => {
            out.object_start();
            super::offers::fields(&extra.providers, extra.providers_cut, extra.key_bytes, out, cut, window);
            super::offers::readiness(&extra.readiness, extra.readiness_cut, limits, out, window);
            super::account_programs::deployment_hosts(extra, out, cut, window);
            out.object_end();
        }
    }
    window.cut |= party.cut;
    out.key(b"cut");
    out.boolean(window.cut || cut.left > 0);
    out.object_end();
}
fn deployment(
    deployment: Option<&c::Deployment>,
    limits: &Limits,
    out: &mut Encoder,
    cut: &mut Cut,
    window: &mut Window,
) {
    out.key(b"deployment");
    out.array_start();
    if let Some(deployment) = deployment {
        window.cut |= deployment.cut;
        for (index, row) in deployment.accounts.as_slice().iter().enumerate() {
            if index >= usize::try_from(limits.rows).expect("rows fit") {
                window.cut = true;
                break;
            }
            if !window.take(768) {
                break;
            }
            out.object_start();
            line(
                row.number,
                row.place,
                row.provider,
                row.provider_name.as_ref(),
                row.manage_usage.as_deref(),
                row.plan,
                &row.display,
                row.email(),
                row.holder,
                row.uses.as_ref(),
                &row.sources,
                row.cut,
                out,
                cut,
                window,
            );
            optional(b"generation", row.generation, out);
            out.key(b"state");
            state(row.state, out);
            flags(row.usable, row.expiring, row.attention, row.spent_until, out);
            for (key, chips) in [(b"runs".as_slice(), &row.runs), (b"waiting", &row.waiting)] {
                out.key(key);
                out.array_start();
                for chip in chips {
                    if !window.take(32) {
                        break;
                    }
                    out.unsigned(chip.task);
                }
                out.array_end();
            }
            out.object_end();
        }
    }
    out.array_end();
}
#[expect(clippy::too_many_arguments, reason = "party and deployment share these supplied fields")]
fn line(
    number_: u32,
    place: u32,
    supplied_provider: Option<u32>,
    provider_name: Option<&c::DocumentText>,
    manage_usage: Option<&[u8]>,
    plan: bool,
    display: &c::DocumentText,
    email: Option<&[u8]>,
    held: c::AccountHolder,
    uses: Option<&skein_lib::List<c::AccountUse>>,
    sources: &skein_lib::List<c::AccountSource>,
    lost: bool,
    out: &mut Encoder,
    cut: &mut Cut,
    window: &mut Window,
) {
    number(b"number", u64::from(number_), out);
    number(b"place", u64::from(place), out);
    provider(supplied_provider, out);
    window.cut |= display.cut;
    out.key(b"provider_name");
    match provider_name {
        Some(name) => {
            super::encode_document_text(name, out, cut);
            window.cut |= name.cut;
        }
        None => out.null(),
    }
    out.key(b"manage_usage");
    match manage_usage {
        Some(uri) => super::offers::whole(uri, out, cut, window),
        None => out.null(),
    }

    out.key(b"plan");
    out.boolean(plan);
    out.key(b"display");
    super::encode_document_text(display, out, cut);
    out.key(b"email");
    match email {
        Some(email) => super::offers::whole(email, out, cut, window),
        None => out.null(),
    }
    out.key(b"holder");
    holder(held, out);
    out.key(b"uses");
    match uses {
        None => out.null(),
        Some(uses) => {
            out.array_start();
            for payer in uses {
                if !window.take(64) {
                    break;
                }
                out.object_start();
                match payer {
                    c::AccountUse::Party(n) => number(b"party", *n, out),
                    c::AccountUse::Project(n) => number(b"project", u64::from(*n), out),
                }
                out.object_end();
            }
            out.array_end();
        }
    }
    out.key(b"sources");
    out.array_start();
    for source in sources {
        if !window.take(256) {
            break;
        }
        out.object_start();
        number(b"number", u64::from(source.number), out);
        number(b"place", u64::from(source.place), out);
        out.key(b"name");
        match &source.name {
            Some(name) => super::offers::whole(name, out, cut, window),
            None => out.null(),
        }
        out.key(b"kind");
        out.string(match source.kind {
            c::AccountKind::SignIn => b"sign_in",
            c::AccountKind::Key => b"key",
            c::AccountKind::Program => b"program",
            c::AccountKind::None => b"none",
        });
        out.key(b"state");
        state(source.state, out);
        flags(source.usable, source.expiring, source.attention, source.spent_until, out);
        out.object_end();
    }
    out.array_end();
    window.cut |= lost;
    out.key(b"cut");
    out.boolean(lost || window.cut);
}
fn flags(usable: bool, expiring: bool, attention: bool, until: Option<skein_lib::Wall>, out: &mut Encoder) {
    for (key, flag) in [(b"usable".as_slice(), usable), (b"expiring", expiring), (b"attention", attention)] {
        out.key(key);
        out.boolean(flag);
    }
    wall(b"spent_until", until, out);
}
fn number(key: &[u8], value: u64, out: &mut Encoder) {
    out.key(key);
    out.unsigned(value);
}
fn optional(key: &[u8], value: Option<u64>, out: &mut Encoder) {
    out.key(key);
    match value {
        Some(n) => out.unsigned(n),
        None => out.null(),
    }
}
fn holder(value: c::AccountHolder, out: &mut Encoder) {
    out.object_start();
    match value {
        c::AccountHolder::Party(n) => number(b"party", n, out),
        c::AccountHolder::Deployment => {
            out.key(b"deployment");
            out.boolean(true);
        }
    }
    out.object_end();
}
pub(super) fn unloaded(at: c::AccountPlace, why: c::AccountUnread, out: &mut Encoder) {
    out.key(b"at");
    out.string(match at {
        c::AccountPlace::Directory => b"directory",
        c::AccountPlace::File => b"file",
    });
    out.key(b"why");
    out.string(match why {
        c::AccountUnread::Unreadable => b"unreadable",
        c::AccountUnread::Refused => b"refused",
        c::AccountUnread::Failed => b"failed",
        c::AccountUnread::Stalled => b"stalled",
        c::AccountUnread::TooLarge => b"too_large",
    });
}
fn state(value: c::AccountState, out: &mut Encoder) {
    use c::AccountState as S;
    out.object_start();
    out.key(b"kind");
    out.string(match value {
        S::Moving => b"moving",
        S::Asking => b"asking",
        S::Granted => b"granted",
        S::Later { .. } => b"later",
        S::SignInAgain => b"sign_in_again",
        S::Misconfigured => b"misconfigured",
        S::Unloaded { .. } => b"unloaded",
        S::Cancelled => b"cancelled",
        S::Closing => b"closing",
    });
    match value {
        S::Later { until } => wall(b"until", until, out),
        S::Unloaded { at, why } => unloaded(at, why, out),
        S::Moving | S::Asking | S::Granted | S::SignInAgain | S::Misconfigured | S::Cancelled | S::Closing => {}
    }
    out.object_end();
}
fn end(value: c::AccountEnd, out: &mut Encoder) {
    use c::{AccountEnd as E, AccountFailure as F, AccountRefusal as R};
    out.object_start();
    match value {
        E::Made { account, declined } => made(b"made", account, declined, out),
        E::Renewed { account, declined } => made(b"renewed", account, declined, out),
        E::Failed { failure } => {
            out.key(b"failed");
            out.string(match failure {
                F::Later { .. } => b"later",
                F::SignInAgain => b"sign_in_again",
                F::MissingScope { .. } => b"missing_scope",
                F::Misconfigured => b"misconfigured",
                F::Unloaded { .. } => b"unloaded",
                F::Cancelled => b"cancelled",
            });
            match failure {
                F::Later { after } => {
                    out.key(b"after");
                    match after {
                        Some(span) => out.unsigned(span.as_nanos()),
                        None => out.null(),
                    }
                }
                F::MissingScope { scope } => number(b"scope", u64::from(scope), out),
                F::Unloaded { at, why } => unloaded(at, why, out),
                F::SignInAgain | F::Misconfigured | F::Cancelled => {}
            }
        }
        E::Refused { refusal } => {
            out.key(b"refused");
            out.string(match refusal {
                R::NotSignedIn => b"not_signed_in",
                R::NotOurs => b"not_ours",
                R::Cancelled => b"cancelled",
                R::Moving => b"moving",
                R::NotLimited => b"not_limited",
                R::Uses => b"uses",
                R::ProgramNameReserved => b"program_name_reserved",
                R::NotKept { .. } => b"not_kept",
                R::Limit { .. } => b"limit",
                R::Held { .. } => b"held",
                R::Provider { .. } => b"provider",
                R::Subject => b"subject",
                R::Unknown => b"unknown",
                R::Numbers => b"numbers",
                R::Kind { .. } => b"kind",
                R::Closing => b"closing",
                R::NotStarted => b"not_started",
            });
            match refusal {
                R::Held { provider } | R::Provider { provider } => number(b"provider", u64::from(provider), out),
                R::NotKept { why } => key_failure(why, out),
                R::Limit { bound } => {
                    out.key(b"bound");
                    out.string(match bound {
                        c::AccountBound::Accounts => b"accounts",
                        c::AccountBound::HolderAccounts => b"holder_accounts",
                        c::AccountBound::Sources => b"sources",
                        c::AccountBound::SignIns => b"sign_ins",
                    });
                }
                R::Kind { kind } => {
                    out.key(b"kind");
                    out.string(match kind {
                        c::AccountKind::SignIn => b"sign_in",
                        c::AccountKind::Key => b"key",
                        c::AccountKind::Program => b"program",
                        c::AccountKind::None => b"none",
                    });
                }
                R::NotSignedIn
                | R::NotOurs
                | R::Cancelled
                | R::Moving
                | R::NotLimited
                | R::ProgramNameReserved
                | R::Uses
                | R::Subject
                | R::Unknown
                | R::Numbers
                | R::Closing
                | R::NotStarted => {}
            }
        }
    }
    out.object_end();
}
fn key_failure(why: c::AccountKeyFailure, out: &mut Encoder) {
    out.key(b"why");
    match why {
        c::AccountKeyFailure::TooLong => out.string(b"too_long"),
        c::AccountKeyFailure::NotStored => out.string(b"not_stored"),
        c::AccountKeyFailure::Full(full) => {
            let name = jig_client::words::full_table_phrase(full.table);
            let figure = skein_lib::Decimal::of(u64::from(full.figure));
            out.string_parts(&[b"full: ", name.as_bytes(), b", at most ", figure.as_bytes()]);
        }
    }
}

fn models(me: &c::Me, project: Option<u32>, out: &mut Encoder, cut: &mut Cut, window: &mut Window) {
    window.cut |= me.cut || me.providers_cut;
    out.key(b"models");
    out.array_start();
    for held in &me.projects {
        if let Some(project) = project
            && project != held.project
        {
            continue;
        }
        if !window.take(64) {
            break;
        }
        out.object_start();
        number(b"project", u64::from(held.project), out);
        out.key(b"providers");
        out.array_start();
        for offer in &me.providers {
            if !window.take(128) {
                break;
            }
            out.object_start();
            provider(Some(offer.provider), out);
            out.key(b"provider_name");
            super::encode_document_text(&offer.name, out, cut);
            window.cut |= offer.name.cut;
            model_rows(held, Some(offer.provider), out, cut, window);
            out.object_end();
        }
        for model in &held.models {
            if model.provider.is_none() {
                if !window.take(128) {
                    break;
                }
                out.object_start();
                provider(None, out);
                out.key(b"provider_name");
                out.null();
                model_rows(held, None, out, cut, window);
                out.object_end();
                break;
            }
        }
        out.array_end();
        out.object_end();
    }
    out.array_end();
}
fn model_rows(held: &c::MeProject, provider: Option<u32>, out: &mut Encoder, cut: &mut Cut, window: &mut Window) {
    out.key(b"models");
    out.array_start();
    for item in &held.models {
        if item.provider != provider {
            continue;
        }
        if !window.take(512) {
            break;
        }
        out.object_start();
        out.key(b"name");
        cut.words(item.name.bytes(), out);
        out.key(b"shown");
        match &item.shown {
            Some(shown) => cut.words(shown.bytes(), out),
            None => out.null(),
        }
        wall(b"new_until", item.new_until, out);
        number(b"window", u64::from(item.window), out);
        number(b"output", u64::from(item.output), out);
        out.key(b"description");
        match &item.description {
            Some(description) => cut.words(description.bytes(), out),
            None => out.null(),
        }
        out.key(b"prices");
        out.object_start();
        number(b"input", item.prices.input, out);
        number(b"cached", item.prices.cached, out);
        // jig prices cache writes at input when no separate price is configured.
        number(b"cache_write", item.prices.cache_write.unwrap_or(item.prices.input), out);
        number(b"output", item.prices.output, out);
        number(b"unit", u64::from(item.prices.unit), out);
        out.object_end();
        out.key(b"efforts");
        out.array_start();
        for effort in &item.efforts {
            if !window.take(32) {
                break;
            }
            cut.words(effort.bytes(), out);
        }
        out.array_end();
        out.key(b"effort");
        match &item.effort {
            Some(effort) => cut.words(effort.bytes(), out),
            None => out.null(),
        }
        out.key(b"speeds");
        out.array_start();
        for speed in &item.speeds {
            if !window.take(32) {
                break;
            }
            cut.words(speed.name.bytes(), out);
        }
        out.array_end();
        out.key(b"speed");
        match &item.speed {
            Some(speed) => cut.words(speed.bytes(), out),
            None => out.null(),
        }
        out.key(b"accounts");
        out.array_start();
        for account in &item.accounts {
            if !window.take(32) {
                break;
            }
            out.unsigned(u64::from(*account));
        }
        out.array_end();
        out.key(b"picker");
        out.boolean(item.picker);
        out.object_end();
    }
    out.array_end();
}
pub(super) fn text(value: Accounts<'_>, limits: &Limits, parts: &dyn super::super::Parts, out: &mut Text) {
    let bytes = value.bytes(limits, false);
    if let Some((_, _, now)) = value.models {
        super::account_lines::text(&bytes, now, parts, out);
    } else {
        super::account_text::text(&bytes, value.viewer, parts, out);
    }
    out.put(b"\ndigest: ");
    out.put(if value.models.is_some() { b"models" } else { b"accounts" });
    out.put(b" ");
    out.put(&value.digest(limits).hex());
    out.put(b"\n");
    if let Some((met, why)) = value.outcome {
        if met {
            out.put(b"met\n");
        } else {
            out.put(b"not met: ");
            out.put(why);
            out.put(b"\n");
        }
    }
}

fn made(kind: &[u8], account: u32, declined: bool, out: &mut Encoder) {
    out.key(b"kind");
    out.string(kind);
    number(b"account", u64::from(account), out);
    out.key(b"declined");
    out.boolean(declined);
}
fn provider(value: Option<u32>, out: &mut Encoder) {
    out.key(b"provider");
    match value {
        Some(n) => out.unsigned(u64::from(n)),
        None => out.null(),
    }
}
fn wall(key: &[u8], value: Option<skein_lib::Wall>, out: &mut Encoder) {
    out.key(key);
    match value {
        Some(wall) => out.unsigned(wall.as_nanos()),
        None => out.null(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Encoder, c, end};

    #[test]
    fn an_account_refusal_names_the_full_key_table() {
        // Figure sent by the accounts component (jig/docs/design/protocol/llm.md, 5.1).
        const DRIVER_ACCOUNTS: u32 = 16;
        let full = jig_client::TableFull { table: jig_client::FullTable::KeySources, figure: DRIVER_ACCOUNTS };
        let refusal = c::AccountRefusal::NotKept { why: c::AccountKeyFailure::Full(full) };
        let value = c::AccountEnd::Refused { refusal };
        let bounds = skein_json::writer::Limits { depth: 32, length: u32::MAX };
        let mut measure = Encoder::measure(&bounds);
        end(value, &mut measure);
        let mut out = Encoder::write(measure.measured().expect("bounded terminal result"), &bounds);
        end(value, &mut out);
        assert_eq!(out.finish().as_ref(), br#"{"refused":"not_kept","why":"full: the key sources, at most 16"}"#);
    }
}
