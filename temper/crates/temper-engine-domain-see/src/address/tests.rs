//! Address grammar in the chat's project (domain/agent/ask-temper.md, 1).
use super::{Address, address};
use jig_domain_core::settings::Setting;
use jig_domain_people::Proposer;

#[test]
#[expect(clippy::too_many_lines, reason = "one table checks each address grammar production")]
fn addresses_parse_in_the_chats_project() {
    for (line, expected) in [
        ("settings", Address::Inventory),
        ("settings charter 1", Address::Setting(Setting::Charter(1))),
        ("settings template 5", Address::Setting(Setting::Template(5))),
        ("settings policy 1", Address::Setting(Setting::Policy(1))),
        ("settings model 1", Address::Setting(Setting::Model(1))),
        ("settings worker 1", Address::Setting(Setting::Worker(1))),
        ("settings provider 3", Address::Setting(Setting::Provider(3))),
        ("settings rules", Address::Setting(Setting::Rules)),
        ("settings run-confinement", Address::Setting(Setting::Application { kind: 24, scope: 0, number: 1 })),
        ("settings run-confinement 1", Address::Unknown),
        ("settings landing-rule 1", Address::Setting(Setting::Application { kind: 1, scope: 0, number: 1 })),
        ("settings landing-rule 3 project", Address::Setting(Setting::Application { kind: 2, scope: 7, number: 3 })),
        ("settings forge-charter 1", Address::Setting(Setting::Application { kind: 3, scope: 0, number: 1 })),
        ("settings project-areas", Address::Setting(Setting::Application { kind: 14, scope: 7, number: 1 })),
        ("settings project-triager", Address::Setting(Setting::Application { kind: 15, scope: 7, number: 1 })),
        ("settings project-status-agent", Address::Setting(Setting::Application { kind: 23, scope: 7, number: 1 })),
        ("settings project-status-agent 1", Address::Unknown),
        ("settings template-goal 4", Address::Setting(Setting::Application { kind: 11, scope: 0, number: 4 })),
        ("settings project-ways", Address::Unknown),
        ("settings project-classes", Address::Unknown),
        ("settings project-words", Address::Unknown),
        ("settings project-questions", Address::Unknown),
        ("settings landing", Address::Landing),
        ("settings gates qa/pilot", Address::Gates { repository: b"qa/pilot".as_slice().into() }),
        ("revisions", Address::Revisions),
        ("revision 2", Address::Revision { number: 2 }),
        ("proposal t4/12", Address::Proposal { proposer: Proposer::Task(4), number: 12 }),
        ("proposal p2/9", Address::Proposal { proposer: Proposer::Party(2), number: 9 }),
        ("help", Address::Page { name: b"index".as_slice().into() }),
        ("help settings", Address::Page { name: b"settings".as_slice().into() }),
        ("help search landing  rule", Address::Search { words: b"landing rule".as_slice().into() }),
        (
            "file qa/pilot README.md",
            Address::File {
                repository: b"qa/pilot".as_slice().into(),
                path: b"README.md".as_slice().into(),
                branch: None,
            },
        ),
        (
            "file qa/pilot README.md main",
            Address::File {
                repository: b"qa/pilot".as_slice().into(),
                path: b"README.md".as_slice().into(),
                branch: Some(b"main".as_slice().into()),
            },
        ),
        (" \tsettings  charter 1\n", Address::Setting(Setting::Charter(1))),
        ("me", Address::Me),
        ("project", Address::Project),
        ("goals", Address::Goals { ended: false }),
        ("goals ended", Address::Goals { ended: true }),
        ("tasks", Address::Tasks),
        ("task 41", Address::Task { number: 41 }),
        ("task 41 tree", Address::Tree { number: 41 }),
        ("task 41 activity", Address::Activity { number: 41 }),
        ("task 41 turn 1.2", Address::Turn { number: 41, attempt: 1, turn: 2 }),
        ("change 1", Address::Change { number: 1 }),
        ("changes", Address::Changes),
        ("inbox", Address::Inbox),
        ("ways", Address::Ways),
        ("Settings", Address::Unknown),
        ("settings charter", Address::Unknown),
        ("settings charter 0", Address::Unknown),
        ("settings charter x", Address::Unknown),
        ("settings charter 4294967296", Address::Unknown),
        ("revision", Address::Unknown),
        ("revision 0", Address::Unknown),
        ("help Bad_Name", Address::Unknown),
        ("help search", Address::Unknown),
        ("file qa/pilot", Address::Unknown),
        ("file qapilot README.md", Address::Unknown),
        ("file a/b/c x", Address::Unknown),
        ("proposal x4/12", Address::Unknown),
        ("proposal t0/12", Address::Unknown),
        ("proposal p2/0", Address::Unknown),
        ("more a@1", Address::Unknown),
        ("task 0", Address::Unknown),
        ("task x", Address::Unknown),
        ("task 41 turn 1", Address::Unknown),
        ("task 41 turn 0.2", Address::Unknown),
        ("task 41 turn 1.0", Address::Unknown),
        ("task 41 turn 1.2.3", Address::Unknown),
        ("task 41 tree now", Address::Unknown),
        ("goals done", Address::Unknown),
        ("tasks 3", Address::Unknown),
        ("me now", Address::Unknown),
        ("change 18446744073709551616", Address::Unknown),
        ("inbox all", Address::Unknown),
        ("task 18446744073709551616", Address::Unknown),
        ("task 41 turn 18446744073709551616.1", Address::Unknown),
        ("task 41 turn 1.4294967296", Address::Unknown),
        ("change 0", Address::Unknown),
        ("change", Address::Unknown),
        ("task", Address::Unknown),
        ("task 41 turn", Address::Unknown),
        ("task 41 turn 1.x", Address::Unknown),
        ("", Address::Unknown),
        (" \t\n", Address::Unknown),
        ("change 4294967296", Address::Change { number: 4_294_967_296 }),
        ("change 18446744073709551615", Address::Change { number: u64::MAX }),
        ("task 18446744073709551615", Address::Task { number: u64::MAX }),
        (
            "task 41 turn 18446744073709551615.4294967295",
            Address::Turn { number: 41, attempt: u64::MAX, turn: u32::MAX },
        ),
    ] {
        assert_eq!(address(line.as_bytes(), 7), expected, "{line}");
    }
}

#[test]
fn limit_addresses_are_unnumbered_and_deployment_scoped() {
    assert_eq!(address(b"settings limits", 7), Address::Setting(Setting::Limits));
    assert_eq!(
        address(b"settings temper-limits", 7),
        Address::Setting(Setting::Application { kind: 22, scope: 0, number: 1 })
    );
    assert_eq!(address(b"settings limits 1", 7), Address::Unknown);
    assert_eq!(address(b"settings temper-limits project", 7), Address::Unknown);
}
