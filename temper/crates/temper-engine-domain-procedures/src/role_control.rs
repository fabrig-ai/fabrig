//! Standing-role amendments before root admission.
use crate::work_tools;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_lib::bytes;
use temper_protocol_ways::GrantValue;

#[must_use]
pub fn amendment(
    role: &tasks::RunContext,
    target: Option<&tasks::RunContext>,
    edit: &tasks::Amendment,
) -> Option<Box<[u8]>> {
    if !work_tools::role(role) {
        return None;
    }
    let row = target?;
    // Leave access to unrelated tasks for jig to decide, without inspecting their work's values.
    if !in_subtree(row, role.task) || row.recipes.is_none() {
        return None;
    }
    let priority = match edit.tracked {
        Some(tasks::Tracking::Tracked { priority }) => row.tracked != Some(priority),
        Some(tasks::Tracking::Untracked) => row.tracked.is_some(),
        None => false,
    };
    let deadline = if let Some(authority) = &edit.authority {
        authority.budget.deadline != row.authority.budget.deadline
    } else {
        false
    };
    let llm = edit.llm.is_some();
    if !llm && !priority && !deadline {
        return None;
    }
    let grant = match work_tools::role_grant(role) {
        Ok(grant) => grant,
        Err(faults) => return Some(work_tools::grant_fault(&faults)),
    };
    for (sets, value, name) in [
        (llm, GrantValue::Llm, b"llm".as_slice()),
        (priority, GrantValue::Priority, b"priority"),
        (deadline, GrantValue::Deadline, b"deadline"),
    ] {
        if !sets {
            continue;
        }
        if let Some(grant) = &grant
            && grant.gives(value).is_some()
        {
            continue;
        }
        return Some(bytes::concat(&[
            name,
            b": the standing role's grant does not give this value; its person may set it or accept it proposed",
        ]));
    }
    None
}

fn in_subtree(row: &tasks::RunContext, root: u64) -> bool {
    if row.task == root {
        return true;
    }
    for ancestor in &row.lineage {
        if ancestor.task == root {
            return true;
        }
    }
    false
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
mod tests {
    use super::amendment;
    use jig_domain_core_vocabulary::tasks;
    use skein_lib::Wall;
    use temper_engine_step_kit::goal_hold;

    const ROLE: u64 = 10;
    const TARGET: u64 = 11;
    const WORDS: &str = "Watch\n\nWays: deliver\nMay set: llm\n";
    const ASK: &str = "; its person may set it or accept it proposed";

    fn role(words: &str) -> tasks::RunContext {
        let mut row = goal_hold::holder(Box::new([]));
        row.task = ROLE;
        row.ended_by = tasks::EndedBy::Standing;
        row.spec.words = words.as_bytes().into();
        row
    }

    /// A task of the role's work, tracked at priority 4.
    fn work(of: u64) -> tasks::RunContext {
        let mut row = goal_hold::holder(Box::new([]));
        row.task = TARGET;
        row.tracked = Some(4);
        let ancestor = |task| jig_domain_contract::ops::AncestorContext {
            task,
            executor: row.executor,
            contract: row.contract.clone(),
            requester: row.requester,
            work: None,
            flags: row.flags,
        };
        row.lineage = Box::new([ancestor(of)]);
        row
    }

    fn edit() -> tasks::Amendment {
        tasks::Amendment {
            wake_mark: None,
            cadence: None,
            name: None,
            tracked: None,
            addressed: None,
            instructions: None,
            release: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: None,
            llm: None,
            reason: b"Amend".as_slice().into(),
        }
    }

    fn llm() -> tasks::LlmChoice {
        tasks::LlmChoice {
            main: Some(tasks::ModelEffort { model: 0, effort: Some(0), speed: None }),
            later: None,
            account: None,
            subagents: Some(Box::new([])),
        }
    }

    fn priority(priority: u32) -> tasks::Amendment {
        tasks::Amendment { tracked: Some(tasks::Tracking::Tracked { priority }), ..edit() }
    }

    fn deadline(target: &tasks::RunContext) -> tasks::Amendment {
        let mut authority = target.authority.clone();
        authority.budget.deadline = Some(Wall::from_nanos(9));
        tasks::Amendment { authority: Some(authority), ..edit() }
    }

    #[test]
    fn a_role_amends_only_the_values_of_its_work_that_its_grant_gives() {
        let target = work(ROLE);
        let mut no_work = work(ROLE);
        no_work.recipes = None;
        let refusal = |name: &str| Some(format!("{name}: the standing role's grant does not give this value{ASK}"));
        for (what, caller, target, edit, expected) in vec![
            (
                "a grant that sets the model",
                role(WORDS),
                Some(&target),
                tasks::Amendment { llm: Some(llm()), ..edit() },
                None,
            ),
            (
                "no grant: the model is the person's",
                role("Watch without a grant"),
                Some(&target),
                tasks::Amendment { llm: Some(llm()), ..edit() },
                refusal("llm"),
            ),
            ("a grant that names no priority", role(WORDS), Some(&target), priority(5), refusal("priority")),
            ("a priority it already holds is no change", role(WORDS), Some(&target), priority(4), None),
            (
                "losing the priority is a change",
                role(WORDS),
                Some(&target),
                tasks::Amendment { tracked: Some(tasks::Tracking::Untracked), ..edit() },
                refusal("priority"),
            ),
            ("a grant that names no deadline", role(WORDS), Some(&target), deadline(&target), refusal("deadline")),
            (
                "words alone are the role's to change",
                role(WORDS),
                Some(&target),
                tasks::Amendment { reason: b"Clarify".as_slice().into(), ..edit() },
                None,
            ),
            (
                "a grant that does not read: where",
                role("Watch\n\nMay set: llm\n"),
                Some(&target),
                tasks::Amendment { llm: Some(llm()), ..edit() },
                Some("line 3: `May set:` needs a `Ways:` line".to_owned()),
            ),
            ("work outside the role's subtree is jig's to judge", role(WORDS), Some(&work(99)), priority(5), None),
            ("a task of no work is jig's to judge", role(WORDS), Some(&no_work), priority(5), None),
            ("no such task is jig's to judge", role(WORDS), None, priority(5), None),
            (
                "a caller that is no role is jig's to judge",
                goal_hold::holder(Box::new([])),
                Some(&target),
                priority(5),
                None,
            ),
        ] {
            let got = amendment(&caller, target, &edit).map(|words| String::from_utf8_lossy(&words).into_owned());
            assert_eq!(got, expected, "{what}");
        }
    }
}
