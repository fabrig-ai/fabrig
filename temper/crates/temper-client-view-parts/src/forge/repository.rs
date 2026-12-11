//! A repository's link to its page on its forge (temper/docs/design/client/forge/deployment.md).
use crate::{
    forge_sign_in::Forges,
    words::{Shell, Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{Decimal, Writer};
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{
    forge::forges::{Kind, Mode, Row, State},
    pages::work::pull::PullRequest,
};

pub(crate) fn address(row: &Row, sign_in: &Forges, owner: &[u8], name: &[u8]) -> Option<Box<[u8]>> {
    let address = if row.kind == Kind::Forgejo
        && let Some(forge) = sign_in.number(row.number)
    {
        forge.open_repository(owner, name)
    } else {
        web_address(row.web.as_deref()?, owner, name)
    }?;
    if skein_ui::markdown::safe_url(&address) { Some(address) } else { None }
}
/// Opens no node of its own: the link, or the words, in the node the caller holds open.
pub fn name(b: &mut Builder, w: &Words, row: Option<&Row>, sign_in: &Forges, owner: &[u8], name: &[u8]) {
    if w.shell == Shell::Browser
        && let Some(row) = row
        && row.mode != Mode::Fake
        && let Some(address) = address(row, sign_in, owner, name)
    {
        let label = w.say(Word::RepositoryLink, &[Hole::Name(owner.into()), Hole::Name(name.into())]);
        b.open(Role::Link);
        b.style(crate::look::REPOSITORY_LINK);
        b.name(&label);
        b.external(&address);
        b.text(Run::Plain, &label);
        b.close();
    } else {
        w.text(b, Word::SwitcherRepository, &[Hole::Name(owner.into()), Hole::Name(name.into())]);
    }
}
/// The pull goes to the same public forge as the repository, not to the stored clone-side address.
pub fn pull(
    b: &mut Builder,
    w: &Words,
    forges: &State,
    sign_in: &Forges,
    pull: &PullRequest,
    style: Option<skein_ui::Style>,
) {
    let target = match (w.shell, forges) {
        (Shell::Browser, State::Rows(rows)) => pull_address(rows, sign_in, pull),
        (Shell::Browser, State::Unknown | State::Ended)
        | (Shell::Terminal, State::Unknown | State::Ended | State::Rows(_)) => None,
    };
    if let Some(address) = target {
        b.open(Role::Link);
        if let Some(style) = style {
            b.style(style);
        }
        b.name(&w.say(
            Word::PullRequestNewTab,
            &[Hole::Number(pull.number), Hole::Name(pull.owner.clone()), Hole::Name(pull.name.clone())],
        ));
        b.external(&address);
        w.text(b, Word::PullRequestLink, &[Hole::Number(pull.number)]);
        b.close();
    } else {
        b.open(Role::Text);
        if let Some(style) = style {
            b.style(style);
        }
        b.run(Run::Plain, &w.say(Word::PullRequest, &[Hole::Number(pull.number)]));
        b.close();
    }
}

fn pull_address(rows: &[Row], sign_in: &Forges, pull: &PullRequest) -> Option<Box<[u8]>> {
    for row in rows {
        if row.number != pull.forge {
            continue;
        }
        if row.mode == Mode::Fake {
            return None;
        }
        let number = Decimal::of(pull.number);
        let prefix: &[u8] = match row.kind {
            Kind::Forgejo => b"/pulls/",
            Kind::GitHub => b"/pull/",
        };
        let tail = [prefix, number.as_bytes()];
        let url = if row.kind == Kind::Forgejo
            && let Some(forge) = sign_in.number(row.number)
        {
            forge.open_path(&web_tail(b"", &pull.owner, &pull.name, &tail)?)?
        } else {
            let web = row.web.as_deref()?;
            if !skein_ui::markdown::safe_url(web) || web.contains(&b'?') || web.contains(&b'#') || web.contains(&b'\\')
            {
                return None;
            }
            web_tail(web, &pull.owner, &pull.name, &tail)?
        };
        return skein_ui::markdown::safe_url(&url).then_some(url);
    }
    None
}

pub(crate) fn web_address(web: &[u8], owner: &[u8], name: &[u8]) -> Option<Box<[u8]>> {
    web_tail(web, owner, name, &[])
}
fn web_tail(web: &[u8], owner: &[u8], name: &[u8], tail: &[&[u8]]) -> Option<Box<[u8]>> {
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    let mut web = web;
    for _ in 0..web.len() {
        let Some(prefix) = web.strip_suffix(b"/") else { break };
        web = prefix;
    }
    let owner = encoded(owner, true)?;
    let name = encoded(name, true)?;
    let mut bytes = web.len().checked_add(owner.len())?.checked_add(name.len())?.checked_add(2)?;
    for piece in tail {
        bytes = bytes.checked_add(piece.len())?;
    }
    if bytes > usize::try_from(temper_client_domain::forge::change::ADDRESS_BYTES).ok()? {
        return None;
    }
    let mut out = Writer::new(bytes);
    for part in [web, b"/", &owner, b"/", &name] {
        out.put(part).ok()?;
    }
    for piece in tail {
        out.put(piece).ok()?;
    }
    Some(out.finish())
}
pub(crate) fn encoded(value: &[u8], segment: bool) -> Option<Box<[u8]>> {
    // Browsers normalize percent-encoded dot segments too; quote their escapes.
    if segment && value == b"." {
        return Some(b"%252E".as_slice().into());
    }
    if segment && value == b".." {
        return Some(b"%252E%252E".as_slice().into());
    }
    let mut bytes = 0_usize;
    for byte in value {
        bytes = bytes.checked_add(if kept(*byte) { 1 } else { 3 })?;
    }
    if bytes > usize::try_from(temper_client_domain::forge::change::ADDRESS_BYTES).ok()? {
        return None;
    }
    let mut out = Writer::new(bytes);
    for byte in value {
        if kept(*byte) {
            out.put(&[*byte]).ok()?;
        } else {
            let hex = b"0123456789ABCDEF";
            out.put(&[b'%', *hex.get(usize::from(*byte >> 4_u8))?, *hex.get(usize::from(*byte & 15))?]).ok()?;
        }
    }
    Some(out.finish())
}
fn kept(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-_~".contains(&byte) || byte == b'.'
}
