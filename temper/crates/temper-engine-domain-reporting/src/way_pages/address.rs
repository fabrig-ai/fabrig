//! View addresses use ASCII spaces (temper/docs/design/client/pages/chat/conversation.md, 3).
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::Proposer;
use skein_lib::{List, bytes};

#[derive(Debug)]
pub enum Address {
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

#[must_use]
pub fn parse(line: &[u8]) -> Address {
    for byte in line {
        if byte.is_ascii_whitespace() && *byte != b' ' {
            return Address::Unknown;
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
            return Address::Unknown;
        }
        let mut name = Box::from(b"".as_slice());
        for word in names {
            name = bytes::concat(&[&name, if name.is_empty() { b"" } else { b" " }, word]);
        }
        return Address::Way(name);
    }
    let mut revision = None;
    if let [rest @ .., b"@revision", number] = words {
        let Some(number) = natural(number) else { return Address::Unknown };
        revision = Some(number);
        words = rest;
    }
    match words {
        [word] if revision.is_none() && word.eq_ignore_ascii_case(b"roles") => Address::Roles,
        [b"path", repository] if repository_name(repository) => {
            Address::Path { repository: (*repository).into(), branch: None, revision }
        }
        [b"path", repository, branch] if repository_name(repository) && *branch != b"@revision" => {
            Address::Path { repository: (*repository).into(), branch: Some((*branch).into()), revision }
        }
        [b"charter", number] => match natural(number) {
            Some(number) => Address::Charter { number, revision },
            None => Address::Unknown,
        },
        [b"rule", word] if revision.is_none() => {
            let Some(at) = bytes::find(word, b"/") else { return Address::Unknown };
            let after = at.checked_add(1).expect("rule address offset");
            let kind = natural(word.get(..at).expect("rule kind"));
            let number = natural(word.get(after..).expect("rule number"));
            match (kind, number) {
                (Some(kind @ (1 | 2)), Some(number)) => Address::Rule { kind, number },
                _ => Address::Unknown,
            }
        }
        [b"proposal", ..] if revision.is_none() => match temper_engine_domain_see::address(line, 0) {
            temper_engine_domain_see::Address::Proposal { proposer, number } => Address::Proposal { proposer, number },
            temper_engine_domain_see::Address::Ways
            | temper_engine_domain_see::Address::Inventory
            | temper_engine_domain_see::Address::Setting(_)
            | temper_engine_domain_see::Address::Landing
            | temper_engine_domain_see::Address::Gates { .. }
            | temper_engine_domain_see::Address::Revisions
            | temper_engine_domain_see::Address::Revision { .. }
            | temper_engine_domain_see::Address::Page { .. }
            | temper_engine_domain_see::Address::Search { .. }
            | temper_engine_domain_see::Address::File { .. }
            | temper_engine_domain_see::Address::Me
            | temper_engine_domain_see::Address::Project
            | temper_engine_domain_see::Address::Goals { .. }
            | temper_engine_domain_see::Address::Tasks
            | temper_engine_domain_see::Address::Task { .. }
            | temper_engine_domain_see::Address::Tree { .. }
            | temper_engine_domain_see::Address::Activity { .. }
            | temper_engine_domain_see::Address::Turn { .. }
            | temper_engine_domain_see::Address::Change { .. }
            | temper_engine_domain_see::Address::Changes
            | temper_engine_domain_see::Address::Inbox
            | temper_engine_domain_see::Address::Unknown => Address::Unknown,
        },
        _ => Address::Unknown,
    }
}
