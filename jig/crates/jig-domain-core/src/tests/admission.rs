//! Admission tests.
pub(in crate::tests) mod account_admission;
pub(in crate::tests) mod escalation_holder;
pub(in crate::tests) mod goal_of;
pub(in crate::tests) mod last_batch;
pub(in crate::tests) mod projects;
pub(in crate::tests) mod role_models;

mod deletion;
mod named_people;

mod visibility;

#[test]
fn asking_calls_require_the_asking_family() {
    use crate::tests::*;

    // The asking and read bits.
    const ASK: u64 = 2048;
    const READ: u64 = 512;
    const TASK: u64 = 1;
    for (tools, expected) in [
        (ASK, None),
        (
            READ,
            Some(CallPart::ToolDenied {
                answer: authority::Answer::Propose,
                findings: Box::new([authority::Finding::Tool]),
            }),
        ),
    ] {
        let (mut core, limits) = core();
        let mut rules = core.authority.rules().clone();
        rules.ceiling.tools = authority::Tools(ASK | READ);
        let mut policy = core.authority.policy(1).unwrap().clone();
        policy.ceiling.tools = authority::Tools(ASK | READ);
        policy.roles[0].authority.tools = authority::Tools(tools);
        core.authority = authority::Domain::new(rules, limits.authority).unwrap();
        let mut out = Queue::uncapped();
        authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut out);
        make_task(&mut core, &limits, TASK);
        assert_eq!(
            core.authorize_tool(CallKey { task: TASK, attempt: 1, completion: 1, position: 0 }, ToolKind::Ask),
            expected,
            "task tools = {tools}"
        );
    }
}

#[test]
fn note_and_recall_calls_require_their_families() {
    use crate::tests::*;

    const TASK: u64 = 1;
    let denied = Some(CallPart::ToolDenied {
        answer: authority::Answer::Propose,
        findings: Box::new([authority::Finding::Tool]),
    });
    for (note, granted, expected) in
        [(true, true, None), (true, false, denied.clone()), (false, true, None), (false, false, denied)]
    {
        let (mut core, limits) = core();
        let families = core.settings.configured().tools;
        let (family, other) =
            if note { (families.note.0, families.recall.0) } else { (families.recall.0, families.note.0) };
        let mut rules = core.authority.rules().clone();
        rules.ceiling.tools = authority::Tools(family | other);
        rules.ceiling.notes = authority::Scopes(7);
        let mut policy = core.authority.policy(1).unwrap().clone();
        policy.ceiling.tools = authority::Tools(family | other);
        policy.ceiling.notes = authority::Scopes(7);
        policy.roles[0].authority.tools = authority::Tools(if granted { family | other } else { other });
        policy.roles[0].authority.notes = authority::Scopes(7);
        core.authority = authority::Domain::new(rules, limits.authority).unwrap();
        let mut out = Queue::uncapped();
        authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut out);
        make_task(&mut core, &limits, TASK);
        let kind = if note {
            ToolKind::Note { scope: notes::Scope::Project { project: 1 } }
        } else {
            ToolKind::Recall { by: notes::Recall::Name { name: 9 } }
        };
        assert_eq!(
            core.authorize_tool(CallKey { task: TASK, attempt: 1, completion: 1, position: 0 }, kind),
            expected,
            "a {} call, its family granted: {granted}",
            if note { "note" } else { "recall" }
        );
    }
}
