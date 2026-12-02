//! Set or remove one holding from the project roster (temper/docs/design/client/ctl/tools-acts.md, 1).
use crate::{
    jig::{argv::Usage, rows},
    tests::fixtures as f,
};
use jig_client::contract as c;
use skein_lib::List;

pub(in crate::tests) use temper_fixtures::tool_calls::PROJECT_ROLE_CALL as GIVE;
const REMOVE_KEY: &str = "remove-role";
const REMOVE: &[&str] = &["project", "role", "5", "12", "none", "--key", REMOVE_KEY];
const REMOVE_OWNER: &[&str] = &["project", "role", "5", "1", "none", "--key", REMOVE_KEY];
pub(super) const PROJECT: u32 = 5;
const ROSTER: &[(u64, c::HeldRole)] = &[(1, c::HeldRole::Owner), (9, c::HeldRole::Member)];
const ROSTER_WITH_OBSERVER: &[(u64, c::HeldRole)] =
    &[(1, c::HeldRole::Owner), (9, c::HeldRole::Member), (12, c::HeldRole::Observer)];
const ROLES_SET_JSON: &[u8] =
    br#"{"operation":"set-roles","outcome":{"done":{"document":{"roles_set":{"project":5}}}},"task":null,"to":null}"#;
// SetRoles.holdings in client-v45.
const WIRE_HOLDINGS: u32 = 32;

fn signed_in(party: u64, role: c::HeldRole) -> f::Harness {
    let mut root = f::signed_in(party);
    let mut me = f::chat_me(f::CHAT_BUDGET);
    me.party.number = party;
    let project = me.projects.get_mut(0).expect("fixture project");
    project.project = PROJECT;
    project.role = role;
    root.deliver(c::Delivery::Me(Box::new(me)));
    root
}

fn read(root: &mut f::Harness, argv: &[&str], project: c::Project) -> u32 {
    let call = root.submit(argv);
    assert!(root.sends.is_empty(), "wait for the roster before sending");
    assert_eq!(root.reads.len(), 1);
    assert_eq!(root.reads[&call].1, c::Read::Project { project: PROJECT });
    root.serve(call, c::ReadResult::Value(c::ReadValue::Project(Box::new(project))));
    assert!(root.reads.is_empty(), "read the roster once");
    call
}

fn roster(rows: &[(u64, c::HeldRole)]) -> c::Project {
    let mut project = super::projects::project();
    project.number = PROJECT;
    project.members = List::with_capacity(rows.len().try_into().unwrap());
    for &(party, role) in rows {
        project.members.push(member(party, role)).unwrap();
    }
    project
}

// A replay reads the roster after the first request has installed the holding.
pub(super) fn replay_roster(given: bool) -> c::ReadResult {
    use c::HeldRole::{Member, Owner};
    let rows = if given { &[(1, Owner), (9, Member), (12, Owner)] } else { ROSTER };
    c::ReadResult::Value(c::ReadValue::Project(Box::new(roster(rows))))
}

fn member(party: u64, role: c::HeldRole) -> c::ProjectMember {
    c::ProjectMember {
        party,
        role,
        kind: c::PartyKind::Person,
        login: f::document_text(b"login"),
        name: f::document_text(b"name"),
    }
}

fn sent<'a>(root: &'a f::Harness, call: u32, key: &str) -> &'a [c::Holding] {
    assert_eq!(root.sends.len(), 1);
    assert_eq!(root.sent_name(call), Some(f::named(key)));
    let c::Ask::SetRoles { project, holdings } = f::act_ask(root, call) else { panic!("set roles") };
    assert_eq!(*project, PROJECT);
    holdings.as_slice()
}

#[test]
fn project_role_sends_the_whole_roster_in_read_order() {
    use c::HeldRole::{Maintainer, Member, Owner, Policy};
    for (selector, party, role, before, after) in [
        ("5", "12", "owner", ROSTER, &[(1, Owner), (9, Member), (12, Owner)][..]),
        ("shop", "9", "maintainer", ROSTER, &[(1, Owner), (9, Maintainer)]),
        (
            "shop",
            "9",
            "maintainer",
            &[(9, Member), (1, Owner), (4, Policy { role: 7 })],
            &[(9, Maintainer), (1, Owner), (4, Policy { role: 7 })],
        ),
    ] {
        let mut root = signed_in(1, Owner);
        let call = read(&mut root, &["project", "role", selector, party, role, "--key", "give-role"], roster(before));
        let holdings = sent(&root, call, "give-role");
        assert_holdings(holdings, after);
    }
}

fn assert_holdings(holdings: &[c::Holding], expected: &[(u64, c::HeldRole)]) {
    assert_eq!(holdings.len(), expected.len());
    for (&holding, &(party, role)) in holdings.iter().zip(expected) {
        assert_eq!(holding, c::Holding { party, role });
    }
}

#[test]
fn project_role_removes_only_that_holding_in_read_order() {
    use c::HeldRole::{Member, Observer, Owner, Policy};
    for (argv, before, after) in [
        (REMOVE, ROSTER_WITH_OBSERVER, ROSTER),
        (
            REMOVE,
            &[(1, Owner), (9, Member), (12, Observer), (4, Policy { role: 7 })],
            &[(1, Owner), (9, Member), (4, Policy { role: 7 })],
        ),
        (REMOVE_OWNER, &[(1, Owner), (9, Owner)], &[(9, Owner)]),
    ] {
        let mut root = signed_in(1, Owner);
        let call = read(&mut root, argv, roster(before));
        assert_holdings(sent(&root, call, REMOVE_KEY), after);
    }
}

#[test]
fn project_role_prints_removal_after_the_durable_answer() {
    for (flags, expected) in
        [(&[][..], b"party 12: removed from project 5\n".as_slice()), (&["--json"], ROLES_SET_JSON)]
    {
        let mut root = signed_in(1, c::HeldRole::Owner);
        let args = f::extended(REMOVE, flags);
        let call = read(&mut root, args.as_slice(), roster(ROSTER_WITH_OBSERVER));
        assert!(root.answer(call).is_none(), "wait for the durable answer");
        root.done(call, c::Outcome::Document(c::DocumentOutcome::RolesSet { project: PROJECT }));
        let printed = root.answer(call).expect("removal answered");
        assert_eq!(printed.status, 0);
        assert_eq!(printed.stdout.as_ref(), expected);
        assert!(printed.stderr.is_empty());
    }
}

fn assert_refusal(root: &mut f::Harness, call: u32, why: &[u8]) {
    assert!(root.sends.is_empty());
    let printed = root.answer(call).expect("roster refused");
    assert_eq!(printed.status, 2);
    assert_eq!(printed.stderr.as_ref(), why);
    assert!(printed.stdout.is_empty());
}

#[test]
fn project_role_cannot_remove_a_party_without_a_role() {
    let mut root = signed_in(1, c::HeldRole::Owner);
    let call = read(&mut root, REMOVE, roster(ROSTER));
    assert_refusal(&mut root, call, b"project role: party 12 holds no role in project 5\n");
}

#[test]
fn project_role_cannot_remove_the_only_owner() {
    let mut root = signed_in(1, c::HeldRole::Owner);
    let call = read(&mut root, REMOVE_OWNER, roster(ROSTER));
    assert_refusal(
        &mut root,
        call,
        b"project role: party 1 is project 5's only owner; make another party owner first\n",
    );
}

#[test]
fn project_role_cannot_remove_from_a_cut_roster() {
    for before in [ROSTER_WITH_OBSERVER, ROSTER] {
        let mut root = signed_in(1, c::HeldRole::Owner);
        let mut project = roster(before);
        project.cut = true;
        let call = read(&mut root, REMOVE, project);
        assert_refusal(&mut root, call, b"project role: the project read is cut; cannot set its whole roster\n");
    }
}

#[test]
fn project_role_allows_removal_that_brings_a_roster_within_the_limit() {
    let mut root = signed_in(1, c::HeldRole::Owner);
    let call = read(&mut root, REMOVE, large_roster(WIRE_HOLDINGS + 1, 12));
    assert_eq!(sent(&root, call, REMOVE_KEY).len(), usize::try_from(WIRE_HOLDINGS).unwrap());
}

#[test]
fn project_role_refuses_a_roster_still_over_the_limit_after_removal() {
    let mut root = signed_in(1, c::HeldRole::Owner);
    let call = read(&mut root, REMOVE, large_roster(WIRE_HOLDINGS + 2, 12));
    assert_refusal(&mut root, call, b"project role: a roster can have at most 32 holdings\n");
}

fn large_roster(count: u32, first_member: u64) -> c::Project {
    use c::HeldRole::{Member, Owner};
    let mut project = roster(&[]);
    project.members = List::with_capacity(count);
    project.members.push(member(1, Owner)).unwrap();
    project.members.push(member(first_member, Member)).unwrap();
    for number in 2..count {
        project.members.push(member(100 + u64::from(number), Member)).unwrap();
    }
    project
}

#[test]
fn project_role_prints_the_durable_answer_even_for_an_unchanged_holding() {
    use c::HeldRole::{Member, Owner};
    for before in [ROSTER, &[(1, Owner), (9, Member), (12, Owner)]] {
        for json in [false, true] {
            let mut root = signed_in(1, Owner);
            let args = f::extended(GIVE, if json { &["--json"] } else { &[] });
            let call = read(&mut root, args.as_slice(), roster(before));
            assert_eq!(sent(&root, call, "give-role").last(), Some(&c::Holding { party: 12, role: Owner }));
            assert!(root.answer(call).is_none(), "wait for the durable answer");
            root.done(call, c::Outcome::Document(c::DocumentOutcome::RolesSet { project: PROJECT }));
            let printed = root.answer(call).expect("role answered");
            let expected = if json { ROLES_SET_JSON } else { b"party 12: owner in project 5\n" };
            assert_eq!(printed.status, 0);
            assert_eq!(printed.stdout.as_ref(), expected);
            assert!(printed.stderr.is_empty());
        }
    }
}

#[test]
fn project_role_rejects_an_unknown_role_at_usage() {
    let why = Usage::Kind { tool: rows::PROJECT_ROLE_AT, form: 0, argument: 2 };
    assert_eq!(f::parse(&["project", "role", "5", "12", "editor", "--key", "give-role"]), Err(why));
    assert_eq!(
        f::json(br#"{"tool":"project role","arguments":{"project":5,"party":12,"role":"editor","key":"give-role"}}"#),
        Err(why),
    );
    assert_eq!(f::parse(&["project", "role", "5", "12", "owner"]), Err(Usage::Key));
}

#[test]
fn project_role_prints_jigs_refusal_without_overriding_its_decision() {
    use c::HeldRole::{Member, Owner};
    for (party, role, refusal, words) in [
        (
            1,
            Owner,
            c::Refusal::NotAPerson { party: 12 },
            "project role: party 12 isn't a person who can hold a role here\n",
        ),
        (
            9,
            Member,
            c::Refusal::Role { held: Some(Member) },
            "project role: The held role does not permit this action\n",
        ),
        (1, Owner, c::Refusal::Unknown, "project role: No visible object with that name\n"),
    ] {
        let mut root = signed_in(party, role);
        let call = read(&mut root, GIVE, roster(ROSTER));
        assert_eq!(sent(&root, call, "give-role").len(), 3, "jig decides whether to set the roster");
        root.answered(call, c::Answer::Refused { refusal, at: None });
        let printed = root.answer(call).expect("refused role");
        assert_eq!(printed.status, 2);
        assert_eq!(printed.stderr.as_ref(), words.as_bytes());
        assert!(printed.stdout.is_empty());
    }
}

#[test]
fn project_role_cannot_send_for_an_unknown_project() {
    for selector in ["unknown", "5"] {
        let mut root = signed_in(1, c::HeldRole::Owner);
        let call = root.submit(&["project", "role", selector, "12", "owner", "--key", "give-role"]);
        if selector == "5" {
            assert_eq!(root.reads[&call].1, c::Read::Project { project: PROJECT });
            root.serve(call, c::ReadResult::None(c::ReadNone::Unknown));
        }
        assert!(root.reads.is_empty());
        assert!(root.sends.is_empty());
        let printed = root.answer(call).expect("unknown project");
        assert_eq!(printed.status, 2);
        assert_eq!(printed.stderr.as_ref(), b"project role: unknown project\n");
        assert!(printed.stdout.is_empty());
    }
}

#[test]
fn project_role_never_sends_a_partial_or_oversized_roster() {
    use c::HeldRole::{Observer, Owner};
    // 32 is allowed after adding a party or changing a holding; 33 never fits.
    for (count, party, cut, expected) in [
        (WIRE_HOLDINGS - 1, "12", false, None),
        (WIRE_HOLDINGS, "101", false, None),
        (WIRE_HOLDINGS, "12", false, Some("project role: a roster can have at most 32 holdings\n")),
        (WIRE_HOLDINGS + 1, "101", false, Some("project role: a roster can have at most 32 holdings\n")),
        (WIRE_HOLDINGS - 1, "12", true, Some("project role: the project read is cut; cannot set its whole roster\n")),
    ] {
        let mut root = signed_in(1, Owner);
        let mut project = large_roster(count, 101);
        project.cut = cut;
        let call = read(&mut root, &["project", "role", "5", party, "observer", "--key", "give-role"], project);
        if let Some(expected) = expected {
            assert!(root.sends.is_empty());
            let printed = root.answer(call).expect("roster refused");
            assert_eq!(printed.status, 2);
            assert_eq!(printed.stderr.as_ref(), expected.as_bytes());
            assert!(printed.stdout.is_empty());
        } else {
            let holdings = sent(&root, call, "give-role");
            assert_eq!(holdings.len(), usize::try_from(WIRE_HOLDINGS).unwrap());
            let party = if count == WIRE_HOLDINGS { 101 } else { 12 };
            assert!(holdings.contains(&c::Holding { party, role: Observer }));
        }
    }
}

#[test]
fn project_role_help_names_the_key_role_words_and_whole_roster() {
    let call = f::call(&["help", "project", "role"]);
    assert_eq!(crate::help::selection(&call), Some(crate::help::Selection::Tool(rows::PROJECT_ROLE_AT)));
    let help = f::help(Some(rows::PROJECT_ROLE_AT));
    assert!(help.starts_with(b"project role PROJECT PARTY owner|maintainer|member|observer|none --key KEY\n"));
    for phrase in [
        b"one of owner, maintainer, member, observer or none".as_slice(),
        b"Reads the roster as project show does and sends it whole",
        b"`party N: ROLE in project P`",
    ] {
        assert!(skein_lib::bytes::find(&help, phrase).is_some(), "help should contain {phrase:?}");
    }
}
