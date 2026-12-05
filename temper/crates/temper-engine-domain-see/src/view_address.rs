//! View addresses use ASCII spaces (temper/docs/design/client/pages/chat/conversation.md, 3).
use crate::address::{natural, small};
use crate::{Address as SeeAddress, address as see_address};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::Proposer;
use skein_lib::{List, bytes};

/// One address from a chat reply's `view` block.
#[derive(Debug)]
pub enum ViewAddress {
    Way { name: Box<[u8]>, task: Option<u64> },
    Path { repository: Box<[u8]>, branch: Option<Box<[u8]>>, revision: Option<u32> },
    Proposal { proposer: Proposer, number: u64 },
    Charter { number: u32, revision: Option<u32> },
    Rule { kind: u32, number: u32 },
    Roles,
    Unknown,
}

fn way(words: &[&[u8]]) -> ViewAddress {
    match words {
        [name] => ViewAddress::Way { name: (*name).into(), task: None },
        [name, [b't', number @ ..]] => match natural(number) {
            Some(task) => ViewAddress::Way { name: (*name).into(), task: Some(task) },
            None => ViewAddress::Unknown,
        },
        _ => ViewAddress::Unknown,
    }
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
    // A way takes a task, never the `@revision` suffix.
    if let [b"way", rest @ ..] = words {
        return way(rest);
    }
    let mut revision = None;
    if let [rest @ .., b"@revision", number] = words {
        let Some(number) = small(number) else { return ViewAddress::Unknown };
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
        [b"charter", number] => match small(number) {
            Some(number) => ViewAddress::Charter { number, revision },
            None => ViewAddress::Unknown,
        },
        [b"rule", word] if revision.is_none() => {
            let Some(at) = bytes::find(word, b"/") else { return ViewAddress::Unknown };
            let after = at.checked_add(1).expect("rule address offset");
            let kind = small(word.get(..at).expect("rule kind"));
            let number = small(word.get(after..).expect("rule number"));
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

#[cfg(test)]
mod tests {
    use super::{ViewAddress, view_address};

    const COPY_TASK: u64 = 12;

    #[test]
    fn way_addresses_name_the_project_or_a_chat_copy() {
        for (line, name, task) in [
            (b"way change".as_slice(), b"change".as_slice(), None),
            (b"way change t12", b"change", Some(COPY_TASK)),
            (b"way @revision", b"@revision", None),
            (b"way change t18446744073709551615", b"change", Some(u64::MAX)),
        ] {
            let ViewAddress::Way { name: read_name, task: read_task } = view_address(line) else {
                panic!("expected a way address: {line:?}");
            };
            assert_eq!((read_name.as_ref(), read_task), (name, task), "{line:?}");
        }
    }

    #[test]
    fn malformed_way_lines_are_not_view_addresses() {
        for line in [
            b"way You approve".as_slice(),
            b"way change t0",
            b"way change tx",
            b"way change t",
            b"way change t12 extra",
            b"way",
            b"way change @revision 2",
            b"way change t18446744073709551616",
        ] {
            let ViewAddress::Unknown = view_address(line) else {
                panic!("expected an unknown view address: {line:?}");
            };
        }
    }
}
