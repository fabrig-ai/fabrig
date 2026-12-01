//! View addresses use ASCII spaces (temper/docs/design/client/pages/chat/conversation.md, 3).
use crate::{Address as SeeAddress, address as see_address};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::Proposer;
use skein_lib::{List, bytes};

/// One address from a chat reply's `view` block.
#[derive(Debug)]
pub enum ViewAddress {
    Way(Box<[u8]>),
    Path { repository: Box<[u8]>, branch: Option<Box<[u8]>>, revision: Option<u32> },
    Proposal { proposer: Proposer, number: u64 },
    Charter { number: u32, revision: Option<u32> },
    Rule { kind: u32, number: u32 },
    Roles,
    Unknown,
}

fn natural(word: &[u8]) -> Option<u32> {
    if word.is_empty() {
        return None;
    }
    let mut number = 0_u32;
    for byte in word {
        if !byte.is_ascii_digit() {
            return None;
        }
        number = number.checked_mul(10)?.checked_add(u32::from(byte.checked_sub(b'0')?))?;
    }
    if number == 0 { None } else { Some(number) }
}

fn repository_name(name: &[u8]) -> bool {
    let Some(at) = bytes::find(name, b"/") else { return false };
    let after = at.checked_add(1).expect("address offset");
    let owner = name.get(..at).expect("repository owner");
    let tail = name.get(after..).expect("repository name");
    !owner.is_empty() && !tail.is_empty() && bytes::find(tail, b"/").is_none()
}

/// Parse a view address, using the `see` grammar for proposal addresses.
#[must_use]
pub fn view_address(line: &[u8]) -> ViewAddress {
    for byte in line {
        if byte.is_ascii_whitespace() && *byte != b' ' {
            return ViewAddress::Unknown;
        }
    }
    let mut words = List::uncapped();
    let mut from = 0;
    for (at, byte) in line.iter().enumerate() {
        if *byte == b' ' {
            if from < at {
                words.push(line.get(from..at).expect("address word")).expect("bounded address");
            }
            from = at.checked_add(1).expect("bounded address offset");
        }
    }
    if from < line.len() {
        words.push(line.get(from..).expect("address word")).expect("bounded address");
    }
    let mut words = words.as_slice();
    if let Some((first, names)) = words.split_first()
        && *first == b"way"
    {
        if names.is_empty() {
            return ViewAddress::Unknown;
        }
        let mut name = Box::from(b"".as_slice());
        for word in names {
            name = bytes::concat(&[&name, if name.is_empty() { b"" } else { b" " }, word]);
        }
        return ViewAddress::Way(name);
    }
    let mut revision = None;
    if let [rest @ .., b"@revision", number] = words {
        let Some(number) = natural(number) else { return ViewAddress::Unknown };
        revision = Some(number);
        words = rest;
    }
    match words {
        [word] if revision.is_none() && word.eq_ignore_ascii_case(b"roles") => ViewAddress::Roles,
        [b"path", repository] if repository_name(repository) => {
            ViewAddress::Path { repository: (*repository).into(), branch: None, revision }
        }
        [b"path", repository, branch] if repository_name(repository) && *branch != b"@revision" => {
            ViewAddress::Path { repository: (*repository).into(), branch: Some((*branch).into()), revision }
        }
        [b"charter", number] => match natural(number) {
            Some(number) => ViewAddress::Charter { number, revision },
            None => ViewAddress::Unknown,
        },
        [b"rule", word] if revision.is_none() => {
            let Some(at) = bytes::find(word, b"/") else { return ViewAddress::Unknown };
            let after = at.checked_add(1).expect("rule address offset");
            let kind = natural(word.get(..at).expect("rule kind"));
            let number = natural(word.get(after..).expect("rule number"));
            match (kind, number) {
                (Some(kind @ (1 | 2)), Some(number)) => ViewAddress::Rule { kind, number },
                _ => ViewAddress::Unknown,
            }
        }
        [b"proposal", ..] if revision.is_none() => match see_address(line, 0) {
            SeeAddress::Proposal { proposer, number } => ViewAddress::Proposal { proposer, number },
            SeeAddress::Ways
            | SeeAddress::Inventory
            | SeeAddress::Setting(_)
            | SeeAddress::Landing
            | SeeAddress::Gates { .. }
            | SeeAddress::Revisions
            | SeeAddress::Revision { .. }
            | SeeAddress::Page { .. }
            | SeeAddress::Search { .. }
            | SeeAddress::File { .. }
            | SeeAddress::Me
            | SeeAddress::Project
            | SeeAddress::Goals { .. }
            | SeeAddress::Tasks
            | SeeAddress::Task { .. }
            | SeeAddress::Tree { .. }
            | SeeAddress::Activity { .. }
            | SeeAddress::Turn { .. }
            | SeeAddress::Change { .. }
            | SeeAddress::Changes
            | SeeAddress::Inbox
            | SeeAddress::Unknown => ViewAddress::Unknown,
        },
        _ => ViewAddress::Unknown,
    }
}
