#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "printed commands are checked with ordinary test collections; testing-strategy.md, step tests"
)]
//! A hold's printed way out and the hints to a long spec and a forge's connection name commands ctl takes.
use super::fixtures as f;
use crate::jig::call::Parsed;
use temper_client_protocol_wire::v1 as w;
use temper_client_view_words::words::{Shell, Word, Words};
use temper_engine_domain_forge_change::{AuthorityHold, AuthorityLack, AuthorityRecovery, authority_words};

const FORGE: u16 = 1;
const TASK: u64 = 2;

#[track_caller]
fn parses(command: &str) {
    let words = f::substitute(command);
    let argv: Vec<&str> = words.iter().map(String::as_str).collect();
    match f::parse(&argv) {
        Ok(Parsed::Call { .. }) => {}
        parsed @ (Ok(Parsed::File { .. }) | Err(_)) => panic!("{command}: {parsed:?}"),
    }
}

fn held_line(released: bool) -> String {
    let reason = authority_words(AuthorityHold {
        recovery: AuthorityRecovery { task: TASK, spec: 3, hold: 9, tasks: 6 },
        lack: AuthorityLack::Tasks,
        had: 6,
        released,
    });
    let mut panel = super::change::panel(w::Step::Gating);
    panel.hold = Some(w::Hold::Authority(w::AuthorityHold { reason }));
    let printed = crate::change::print(
        Some(&panel),
        false,
        None,
        b"",
        &f::limits_root(),
        &crate::change::Holds::new(),
        &crate::root::SHELL_PARTS,
    );
    assert_eq!(printed.status, 0);
    let text = core::str::from_utf8(&printed.stdout).expect("change text");
    text.lines().find_map(|line| line.strip_prefix("held: ")).expect("the held line").to_owned()
}

#[test]
fn a_changes_authority_hold_offers_commands_ctl_takes() {
    for released in [false, true] {
        let reason = held_line(released);
        let (cancel, rest) = reason
            .split_once("; cancel: ")
            .expect("cancel command")
            .1
            .split_once("; grant more tasks: ")
            .expect("amend command");
        let (amend, rest) = rest.split_once("; then release it: ").expect("release command");
        let (release, _) =
            rest.split_once("; or ask afresh; bare release holds again").expect("the release's consequence");
        assert_eq!(released, reason.contains("released without more tasks"), "{reason}");
        for command in [cancel, amend, release] {
            parses(command);
        }
        assert_eq!(reason.matches("task ").count(), 3, "every offered command is checked: {reason}");
    }
}

#[test]
fn the_long_specs_amend_hint_and_forge_connect_hint_parse() {
    let words = Words::english(FORGE, 256, Shell::Terminal).expect("English fits");
    let hint = words.say(Word::SpecTooLong, &[]);
    let hint = core::str::from_utf8(&hint).expect("spec hint");
    let command = hint.split_once("`temper ctl DIR ").expect("ctl command").1.split('`').next().expect("command");
    let forge = temper_client_domain_forge::forge::words::app_terminal(1);
    let forge = core::str::from_utf8(&forge).expect("forge hint");
    let connect = forge.split_once("temper ctl DIR ").expect("ctl command").1.split(',').next().expect("command");
    for command in [command, connect] {
        parses(command);
    }
}
