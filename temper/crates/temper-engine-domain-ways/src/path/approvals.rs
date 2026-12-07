//! One sign-off per role (temper/docs/design/domain/forge/change/branch-path.md, step 5 and An approval's card).
use super::{
    Card, Inputs, Opens, Role, WORDS,
    cards::{card, number, text},
    rules::opens_rule,
    scopes::{Coverage, by_path},
    way::Landing,
};
use alloc::boxed::Box;
use skein_lib::{List, bytes};
use temper_engine_domain_forge_vocabulary::settings::Held;
use temper_protocol_temper_dir::Approval as RecipeApproval;

pub(super) fn count_words(count: u32) -> Box<[u8]> {
    match count {
        1 => b"one".as_slice().into(),
        2 => b"two".as_slice().into(),
        3 => b"three".as_slice().into(),
        4 => b"four".as_slice().into(),
        5 => b"five".as_slice().into(),
        6 => b"six".as_slice().into(),
        7 => b"seven".as_slice().into(),
        8 => b"eight".as_slice().into(),
        9 => b"nine".as_slice().into(),
        10 => b"ten".as_slice().into(),
        0 | 11.. => number(count),
    }
}

/// A role's sign-off words, shared by the path and rule card (branch-path.md, step 5).
#[must_use]
pub fn approval_words(role: &Role, count: u32, conditional: bool) -> Box<[u8]> {
    sign_words(role, count, conditional, true)
}
pub(super) fn sign_words(role: &Role, count: u32, conditional: bool, approve: bool) -> Box<[u8]> {
    if role.yours && role.holders > 1 {
        return text(&bytes::concat(&[&count_words(count), b" of you"]), WORDS);
    }
    let mut words = if role.yours {
        if conditional || !approve { b"you".as_slice().into() } else { b"you approve".as_slice().into() }
    } else {
        let article = match role.name.first() {
            Some(b'a' | b'e' | b'i' | b'o' | b'u' | b'A' | b'E' | b'I' | b'O' | b'U') => b"an ".as_slice(),
            Some(_) | None => b"a ".as_slice(),
        };
        bytes::concat(&[article, &role.name, if approve { b" approves" } else { b"" }])
    };
    if count > 1 {
        words = bytes::concat(&[&words, " ×".as_bytes(), &number(count)]);
    }
    text(&words, WORDS)
}

pub(super) fn role(inputs: &Inputs, number_: u32) -> Role {
    for role in &inputs.roles {
        if role.number == number_ {
            return role.clone();
        }
    }
    Role { number: number_, name: bytes::concat(&[b"role ", &number(number_)]), yours: false, holders: 0 }
}

#[derive(Debug)]
pub(super) struct Approval {
    pub role: Role,
    pub count: u32,
    pub every: u32,
    pub coverage: Coverage,
    pub opens: Opens,
    pub way: bool,
}
pub(super) fn collect(inputs: &Inputs, held: &[Held], row: bool, landings: &[Landing]) -> List<Approval> {
    let mut approvals: List<Approval> = List::uncapped();
    for held in held {
        if !held.rule.enforce {
            continue;
        }
        for ask in &held.rule.approvals {
            let mut present = false;
            for approval in approvals.iter_mut() {
                if approval.role.number == ask.role {
                    approval.count = approval.count.max(ask.people);
                    if !by_path(&held.rule, &inputs.sets) {
                        approval.every = approval.every.max(ask.people);
                    }
                    approval.coverage.add(inputs, &held.rule);
                    present = true;
                    break;
                }
            }
            if !present {
                let mut coverage = Coverage::new();
                coverage.add(inputs, &held.rule);
                approvals
                    .push(Approval {
                        role: role(inputs, ask.role),
                        count: ask.people,
                        every: if coverage.all { ask.people } else { 0 },
                        coverage,
                        opens: opens_rule(held),
                        way: false,
                    })
                    .expect("role approvals fit memory");
            }
        }
    }
    for landing in landings {
        add_way(inputs, &mut approvals, landing, &landing.change.landing.approvals, false);
        for rule in &landing.change.rules {
            add_way(inputs, &mut approvals, landing, &rule.approvals, true);
        }
    }
    for approval in approvals.iter_mut() {
        if approval.coverage.all && !row && !approval.way {
            approval.count = approval.every;
        }
    }
    approvals
}

fn add_way(inputs: &Inputs, approvals: &mut List<Approval>, landing: &Landing, asks: &[RecipeApproval], by_path: bool) {
    for ask in asks {
        let mut present = false;
        for approval in approvals.iter_mut() {
            if approval.role.number == ask.role {
                approval.way = true;
                approval.count = approval.count.max(ask.people);
                approval.coverage.add_way(by_path);
                present = true;
                break;
            }
        }
        if !present {
            let mut coverage = Coverage::new();
            coverage.add_way(by_path);
            approvals
                .push(Approval {
                    role: role(inputs, ask.role),
                    count: ask.people,
                    every: 0,
                    coverage,
                    opens: landing.opens(),
                    way: true,
                })
                .expect("role approvals fit memory");
        }
    }
}

pub(super) fn approval_card(approval: &Approval) -> Card {
    let role = &approval.role.name;
    let subject = sign_words(&Role { yours: false, ..approval.role.clone() }, approval.count, false, false);
    if approval.count == 1 {
        let who = bytes::concat(&["a person · ".as_bytes(), &subject, b" decides whether it lands"]);
        let line = bytes::concat(&[b"Nothing lands until ", &subject, b" approves it."]);
        card(&who, role, Box::default(), &line)
    } else {
        let who = "people · decide whether it lands".as_bytes();
        let line = bytes::concat(&[
            b"It lands only after ",
            &count_words(approval.count),
            b" people in this role approve it.",
        ]);
        card(who, role, Box::default(), &line)
    }
}
