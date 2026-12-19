//! A goal in a project's own way, asked to start a goal or a change with a member only a standing role names (a
//! way, CI, up-to-date, approvals), is refused in words that name the member, and makes no task.
//! A port of `use_tools.rs`'s `a_goal_in_a_way_cannot_supply_a_roles_start_members`.
//!
//! The port drops the member the rule keeps beside them (`into`, `priority`, `deadline`), which the procedures
//! crate's `a_start_member_only_a_role_may_name_is_refused_in_its_own_words` tells with the order they are judged
//! in; it keeps that each of both tools asks the rule at all.
use temper_engine_kit::{Act, Ask, D, RoleMember, Way, Who, deploy};

const NEST: &str = r#"
headline = "Nested goals"
start = "outer"
[tasks.outer]
executor = { agent = "goal" }
tracked = true
holds = ["branch"]
delegates = { inner = { at_most = 1 }, change = {} }
[tasks.inner]
executor = { agent = "careful" }
tracked = true
holds = ["branch"]
into = "parent"
[tasks.change]
executor = "change"
into = "parent"
producer = "build"
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;

#[test]
fn a_goal_in_a_way_cannot_name_what_only_a_standing_role_may() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", b"offer = ['nest']\ndefault = 'nest'\n"),
        (b".temper/ways/nest.toml", NEST.as_bytes()),
        (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPlan and delegate.\n"),
        (b".temper/charters/implementer.md", b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n"),
        (b".temper/charters/careful.md", b"+++\nsettings = 'goal'\n+++\nRead the brief, then name the risk.\n"),
    ]);
    let outer = d.work(&Way::project("nest"), Ask::words("Improve the examples"));
    d.next(Who::Task(outer), Act::Wait);
    d.run_until_quiet();
    for (member, named) in [
        (RoleMember::Way("nested"), "way"),
        (RoleMember::Ci, "ci"),
        (RoleMember::UpToDate, "up_to_date"),
        (RoleMember::Approvals, "approvals"),
    ] {
        for (tool, what) in [
            (D::starts_goal("Read the first example", None, false), "a goal"),
            (D::makes_changes(&[("first", "Read the first example", &[])]), "a change"),
        ] {
            let words = d.refused_call_from(outer, D::naming(member, tool));
            assert!(
                words.starts_with(&format!("{named}: a standing role starts a way")),
                "{what} naming {named}: {words}"
            );
        }
    }
    assert!(d.children(outer).is_empty(), "no task was made");
}
