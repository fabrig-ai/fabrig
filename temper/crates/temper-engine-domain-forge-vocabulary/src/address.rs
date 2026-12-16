//! Forge addresses for pulls, comparisons and charter files (temper/docs/design/client/forge/served.md, 2; records.md, 7).
use alloc::boxed::Box;
use skein_lib::{Decimal, Writer};

/// A missing or oversized address leaves the pull request's words alone.
pub const PULL_ADDRESS_BYTES: u32 = 2048;

/// Build a pull address from public configuration, independent of wire or records.
#[must_use]
pub fn pull_address(
    kind: crate::Kind,
    git: &[u8],
    web: Option<&[u8]>,
    owner: &[u8],
    name: &[u8],
    number: u64,
) -> Option<Box<[u8]>> {
    let base = base(kind, git, web)?;
    let route = match kind {
        crate::Kind::GitHub => b"/pull/".as_slice(),
        crate::Kind::Forgejo => b"/pulls/".as_slice(),
    };
    let digits = Decimal::of(number);
    bounded_address(&[base, b"/", owner, b"/", name, route, digits.as_bytes()])
}

/// Build a comparison address at two pinned commits.
#[must_use]
pub fn compare_address(
    kind: crate::Kind,
    git: &[u8],
    web: Option<&[u8]>,
    repository: (&[u8], &[u8]),
    before: skein_forge::api::Commit,
    after: skein_forge::api::Commit,
) -> Option<Box<[u8]>> {
    let base = base(kind, git, web.or(Some(b"https://github.com")))?;
    bounded_address(&[
        base,
        b"/",
        repository.0,
        b"/",
        repository.1,
        b"/compare/",
        &crate::commit_text(&before),
        b"...",
        &crate::commit_text(&after),
    ])
}

/// The project's charter file at the commit that supplied the role.
#[must_use]
pub fn charter_address(
    kind: crate::Kind,
    git: &[u8],
    web: Option<&[u8]>,
    repository: (&[u8], &[u8]),
    commit: skein_forge::api::Commit,
    charter: &[u8],
) -> Option<Box<[u8]>> {
    let base = base(kind, git, web)?;
    let route = match kind {
        crate::Kind::GitHub => b"/blob/".as_slice(),
        crate::Kind::Forgejo => b"/src/commit/".as_slice(),
    };
    bounded_address(&[
        base,
        b"/",
        repository.0,
        b"/",
        repository.1,
        route,
        &crate::commit_text(&commit),
        b"/.temper/charters/",
        charter,
        b".md",
    ])
}

fn base<'a>(kind: crate::Kind, git: &'a [u8], web: Option<&'a [u8]>) -> Option<&'a [u8]> {
    let mut base = match kind {
        crate::Kind::GitHub => web?,
        crate::Kind::Forgejo => git,
    };
    while let Some(trimmed) = base.strip_suffix(b"/") {
        base = trimmed;
    }
    if base.is_empty() { None } else { Some(base) }
}

fn bounded_address(parts: &[&[u8]]) -> Option<Box<[u8]>> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len())?;
    }
    if length > skein_lib::usize_of(PULL_ADDRESS_BYTES) {
        return None;
    }
    let mut writer = Writer::new(length);
    for part in parts {
        writer.put(part).ok()?;
    }
    Some(writer.finish())
}

/// Keep the git authority used by repository resource names, including its port
/// (temper/docs/design/protocol/configuration/settings.md, 6).
#[must_use]
pub fn host(git: &[u8]) -> Box<[u8]> {
    let Some(start) = skein_lib::bytes::find(git, b"://") else { return Box::default() };
    let rest = git.get(start.checked_add(3).expect("URL separator")..).expect("separator within URL");
    let mut first = 0;
    let mut end = rest.len();
    for (index, byte) in rest.iter().enumerate() {
        if *byte == b'/' || *byte == b'?' || *byte == b'#' {
            end = index;
            break;
        }
        if *byte == b'@' {
            first = index.checked_add(1).expect("URL authority separator");
        }
    }
    rest.get(first..end).expect("host within URL authority").into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charter_addresses_use_the_forges_route_and_omit_missing_or_large_bases() {
        use crate::Kind::{Forgejo, GitHub};
        let commit = [0xab; 32];
        let hex = b"abababababababababababababababababababababababababababababababab";
        let repository = (b"acme".as_slice(), b"proto".as_slice());
        let cases = [
            (
                GitHub,
                b"unused".as_slice(),
                Some(b"https://github.com".as_slice()),
                b"https://github.com/acme/proto/blob/".as_slice(),
            ),
            (
                Forgejo,
                b"https://forge.example/".as_slice(),
                Some(b"unused".as_slice()),
                b"https://forge.example/acme/proto/src/commit/".as_slice(),
            ),
        ];
        for (kind, git, web, prefix) in cases {
            let expected = skein_lib::bytes::concat(&[prefix, hex, b"/.temper/charters/checks.md"]);
            assert_eq!(charter_address(kind, git, web, repository, commit, b"checks"), Some(expected));
        }
        assert_eq!(charter_address(GitHub, b"https://github.com", None, repository, commit, b"checks"), None);
        assert_eq!(charter_address(Forgejo, b"", None, repository, commit, b"checks"), None);
        assert_eq!(charter_address(GitHub, b"unused", Some(b"///"), repository, commit, b"checks"), None);
        let suffix = b"/acme/proto/blob/".len() + hex.len() + b"/.temper/charters/checks.md".len();
        let longest = usize::try_from(PULL_ADDRESS_BYTES).unwrap() - suffix;
        let base = alloc::vec![b'a'; longest + 1];
        assert_eq!(
            charter_address(GitHub, b"unused", Some(&base[..longest]), repository, commit, b"checks").unwrap().len(),
            longest + suffix
        );
        assert_eq!(charter_address(GitHub, b"unused", Some(&base), repository, commit, b"checks"), None);
    }
}
