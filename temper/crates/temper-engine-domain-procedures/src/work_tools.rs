//! Work tool flags, standing-role grants and the admitted delegate choice.
use crate::change::ChangeRefused;
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core_vocabulary::{people, tasks};
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_boundary::{ChangeCall, ChangeLlm, RoleWork, StartWork as Start};
use temper_engine_domain_ways::WorkDeadline;
use temper_engine_domain_ways::work::{Refusal, offers};
use temper_protocol_ways::{Fault, Grant, GrantValue, read_grant};

mod brief;
pub use brief::start_brief;

#[must_use]
pub fn role(task: &tasks::RunContext) -> bool {
    task.ended_by == tasks::EndedBy::Standing
}

/// A chat keeps a copy recipe, but is no work.
#[must_use]
pub fn work_recipes(task: &tasks::RunContext) -> Option<&tasks::Recipes> {
    let recipes = task.recipes.as_deref()?;
    if recipes.name.as_ref() == b"chat" { None } else { Some(recipes) }
}

/// Read the calling role's live words, never its run's opening brief or its delegates' words.
pub fn role_grant(task: &tasks::RunContext) -> Result<Option<Grant>, Box<[Fault]>> {
    if !role(task) {
        return Ok(None);
    }
    read_grant(&task.spec.words)
}

pub fn grant(task: &tasks::RunContext) -> Result<Option<Grant>, ChangeRefused> {
    match role_grant(task) {
        Ok(grant) => Ok(grant),
        Err(faults) => Err(ask_person(&[&grant_fault(&faults)])),
    }
}

#[must_use]
pub fn grant_fault(faults: &[Fault]) -> Box<[u8]> {
    let fault = faults.first().expect("a grant reader error has a fault");
    let line = Decimal::of(u64::from(fault.line));
    bytes::concat(&[b"line ", line.as_bytes(), b": ", &fault.why])
}

/// A run outside work cannot make a batch member that would be work.
#[must_use]
pub fn outside_work(inputs: crate::work_members::Inputs<'_>, project: u32, tool: &[u8]) -> Box<[u8]> {
    let digits = Decimal::of(u64::from(project));
    let project_name = inputs.settings.project_name(project).unwrap_or(digits.as_bytes());
    let listing = match offers::catalog(inputs.forge.home(project), inputs.forge.temper_in_force(project)) {
        Ok(catalog) => bytes::concat(&[project_name, b" offers ", &offers::start_names(&catalog)]),
        Err(why) => bytes::concat(&[project_name, b": ", &temper_engine_domain_ways::work::tool_refusal_words(why)]),
    };
    bytes::concat(&[tool, b": task 1 would be work, which starts in a way; ", &listing])
}

#[must_use]
fn member(work: &RoleWork) -> Option<&'static [u8]> {
    if work.way.is_some() {
        Some(b"way")
    } else if work.into.is_some() {
        Some(b"into")
    } else if work.ci.is_some() {
        Some(b"ci")
    } else if work.up_to_date.is_some() {
        Some(b"up_to_date")
    } else if work.approvals.is_some() {
        Some(b"approvals")
    } else if work.priority.is_some() {
        Some(b"priority")
    } else if work.deadline.is_some() {
        Some(b"deadline")
    } else {
        None
    }
}

pub fn outside(work: &RoleWork) -> Result<(), ChangeRefused> {
    if let Some(name) = member(work) {
        return Err(ChangeRefused::Words(bytes::concat(&[
            name,
            b": a standing role starts a way with this member; a person starts one with temper ctl",
        ])));
    }
    Ok(())
}

pub fn check_grant(
    grant: Option<&Grant>,
    work: &RoleWork,
    recipe: bool,
    change: Option<&ChangeCall>,
) -> Result<(), ChangeRefused> {
    if work.way.is_some() && grant.is_none() {
        return Err(ask_person(&[b"way: this standing role has no grant"]));
    }
    for (present, value, name) in [
        (work.ci.is_some(), GrantValue::Ci, b"ci".as_slice()),
        (work.up_to_date.is_some(), GrantValue::UpToDate, b"up_to_date"),
        (work.approvals.is_some(), GrantValue::Approvals, b"approvals"),
        (work.priority.is_some(), GrantValue::Priority, b"priority"),
        (work.deadline.is_some(), GrantValue::Deadline, b"deadline"),
    ] {
        if present {
            check_value(grant, value, name)?;
        }
    }
    if let Some(change) = change {
        if change.producer.is_some() {
            check_value(grant, GrantValue::Producer, b"producer")?;
        }
        if change.llm_present || change.llm != ChangeLlm::default() {
            check_value(grant, GrantValue::Llm, b"llm")?;
        }
    }
    if recipe {
        return Err(ask_person(&[b"recipe: a standing role is in no work; omit recipe and use way"]));
    }
    Ok(())
}

fn check_value(grant: Option<&Grant>, value: GrantValue, name: &[u8]) -> Result<(), ChangeRefused> {
    if let Some(grant) = grant
        && grant.gives(value).is_some()
    {
        return Ok(());
    }
    Err(ask_person(&[name, b": the grant does not give this value"]))
}

#[must_use]
pub fn allowed(grant: Option<&Grant>, name: &[u8]) -> bool {
    let Some(grant) = grant else { return true };
    for granted in &grant.ways {
        if granted.as_ref() == name {
            return true;
        }
    }
    false
}

#[must_use]
pub fn disallowed(grant: Option<&Grant>, name: &[u8]) -> ChangeRefused {
    let grant = grant.expect("only a grant can exclude a way");
    let mut granted: List<&[u8]> = List::uncapped();
    for name in &grant.ways {
        if !granted.is_empty() {
            granted.push(b", ").expect("one separator per granted way");
        }
        granted.push(name).expect("one entry per granted way");
    }
    ask_person(&[b"way `", name, b"` is not in the grant; granted ways: ", &bytes::concat(granted.as_slice())])
}

#[must_use]
pub fn ask_person(parts: &[&[u8]]) -> ChangeRefused {
    ChangeRefused::Words(bytes::concat(&[
        &bytes::concat(parts),
        b"; the standing role asks its person to decide or start the work",
    ]))
}

pub use temper_engine_domain_ways::work::creation;

#[expect(clippy::manual_map, reason = "step code matches an optional deadline without closures")]
pub fn apply(call: &mut Start, work: &RoleWork) {
    call.way.clone_from(&work.way);
    call.values.ci = work.ci;
    call.values.up_to_date = work.up_to_date;
    call.values.approvals.clone_from(&work.approvals);
    call.values.priority = work.priority;
    call.values.deadline = match work.deadline {
        Some(span) => Some(WorkDeadline::Span(span)),
        None => None,
    };
}

#[must_use]
pub fn task_member(mut delegate: core::Delegate, spend: u64) -> core::Delegate {
    // A given budget uses the tool's ordinary allocation, not a way value
    // chosen by the role. A recipe's own amount is left to jig's admission.
    if let people::Budget::AsAllowed { cap } = delegate.budget {
        delegate.authority.budget.spend = spend.min(cap.unwrap_or(u64::MAX));
        delegate.budget = people::Budget::Named;
    }
    delegate
}

#[must_use]
pub fn role_refused(why: Refusal) -> ChangeRefused {
    ask_person(&[&temper_engine_domain_ways::work::tool_refusal_words(why)])
}

#[must_use]
pub fn refused(why: Refusal) -> ChangeRefused {
    ChangeRefused::Words(temper_engine_domain_ways::work::tool_refusal_words(why))
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
mod tests {
    use super::{allowed, apply, check_grant, creation, disallowed, grant as role_grant, outside, work_recipes};
    use crate::change::ChangeRefused;
    use alloc::string::String;
    use temper_engine_domain_boundary::{ChangeCall, RoleWork};
    use temper_engine_domain_ways::WorkDeadline;
    use temper_protocol_ways::{Grant, read_grant};

    const ASK: &str = "; the standing role asks its person to decide or start the work";
    const RECIPE: &str = "recipe: a standing role is in no work; omit recipe and use way";

    fn grant(words: &[u8]) -> Option<Grant> {
        read_grant(words).expect("a valid grant")
    }

    fn refusal(refused: Result<(), ChangeRefused>) -> Option<String> {
        match refused {
            Ok(()) => None,
            Err(ChangeRefused::Words(words)) => Some(String::from_utf8_lossy(&words).into_owned()),
            Err(other) => panic!("a refusal in words: {other:?}"),
        }
    }

    fn named(way: &[u8]) -> RoleWork {
        RoleWork { way: Some(way.into()), ..RoleWork::default() }
    }

    #[test]
    fn a_role_names_its_grant_before_anything_else_it_asked() {
        let given = grant(b"Watch\n\nWays: fast, deliver\nMay set: ci, priority, producer\n");
        let change = || ChangeCall::words(b"Fix".as_slice().into(), None);
        let producer = ChangeCall { producer: Some(1), ..change() };
        let llm = ChangeCall { llm_present: true, ..change() };
        let both = RoleWork { ci: Some(true), up_to_date: Some(true), ..named(b"fast") };
        for (what, grant, work, recipe, call, expected) in [
            ("a way and no grant", None, named(b"fast"), false, None, Some("way: this standing role has no grant")),
            (
                "no grant: the way is named before its values",
                None,
                both.clone(),
                false,
                None,
                Some("way: this standing role has no grant"),
            ),
            (
                "a value no grant gives",
                None,
                RoleWork { ci: Some(true), ..RoleWork::default() },
                false,
                None,
                Some("ci: the grant does not give this value"),
            ),
            (
                "values in their own order",
                given.clone(),
                both,
                false,
                None,
                Some("up_to_date: the grant does not give this value"),
            ),
            ("a given value", given.clone(), RoleWork { ci: Some(true), ..named(b"fast") }, false, None, None),
            (
                "a value a grant of ways lacks",
                grant(b"Watch\n\nWays: fast, deliver, missing, gather\nMay set: producer\n"),
                RoleWork { ci: Some(true), ..named(b"fast") },
                false,
                None,
                Some("ci: the grant does not give this value"),
            ),
            (
                "no grant: a producer",
                None,
                RoleWork::default(),
                false,
                Some(&producer),
                Some("producer: the grant does not give this value"),
            ),
            (
                "no grant: a model choice",
                None,
                RoleWork::default(),
                false,
                Some(&llm),
                Some("llm: the grant does not give this value"),
            ),
            (
                "a model choice a grant gives",
                grant(b"Watch\n\nWays: fast\nMay set: llm\n"),
                named(b"fast"),
                false,
                Some(&llm),
                None,
            ),
            ("no grant: a recipe", None, RoleWork::default(), true, None, Some(RECIPE)),
            ("a producer the grant gives", given.clone(), named(b"fast"), false, Some(&producer), None),
            (
                "a producer a grant lacks",
                grant(b"Watch\n\nWays: fast\nMay set: ci\n"),
                named(b"fast"),
                false,
                Some(&producer),
                Some("producer: the grant does not give this value"),
            ),
            (
                "a recipe after the values",
                given.clone(),
                RoleWork { deadline: Some(skein_lib::Duration::from_secs(5)), ..named(b"fast") },
                true,
                None,
                Some("deadline: the grant does not give this value"),
            ),
            ("a recipe", given, named(b"fast"), true, None, Some(RECIPE)),
        ] {
            let expected = expected.map(|words| alloc::format!("{words}{ASK}"));
            assert_eq!(refusal(check_grant(grant.as_ref(), &work, recipe, call)), expected, "{what}");
        }
    }

    #[test]
    fn a_grant_lists_its_ways_in_order_when_it_refuses_another() {
        let given = grant(b"Watch\n\nWays: fast, deliver, missing, gather\n");
        for (name, expected) in [(b"fast".as_slice(), true), (b"missing", true), (b"change", false)] {
            assert_eq!(allowed(given.as_ref(), name), expected, "{name:?}");
        }
        assert!(allowed(None, b"anything"), "no grant restricts no way");
        let words = refusal(Err(disallowed(given.as_ref(), b"change"))).expect("a refusal");
        assert_eq!(
            words,
            alloc::format!("way `change` is not in the grant; granted ways: fast, deliver, missing, gather{ASK}")
        );
    }

    #[test]
    fn a_chats_copy_recipe_is_no_work_and_any_other_kept_recipe_is() {
        let mut run = temper_engine_step_kit::goal_hold::holder(Box::new([]));
        for (name, work) in [(b"goal".as_slice(), true), (b"chat", false), (b"chats", true)] {
            run.recipes.as_mut().expect("the fixture keeps recipes").name = name.into();
            assert_eq!(work_recipes(&run).is_some(), work, "{name:?}");
        }
        run.recipes = None;
        assert!(work_recipes(&run).is_none(), "a run with no recipes has no work's");
    }

    #[test]
    fn the_galleries_standing_triage_grants_change_and_milestone_and_refuses_the_other_ways() {
        let entry = temper_protocol_ways::gallery().iter().find(|entry| entry.name == b"standing-triage").unwrap();
        let text = entry.files.iter().find(|file| file.path == b"grant").expect("the gallery's grant").text;
        let given = grant(&[b"Triage the project's findings.\n\n".as_slice(), text].concat());
        for (name, expected) in [(b"change".as_slice(), true), (b"milestone", true), (b"careful-newcomer", false)] {
            assert_eq!(allowed(given.as_ref(), name), expected, "{}", String::from_utf8_lossy(name));
        }
        let words = refusal(Err(disallowed(given.as_ref(), b"careful-newcomer"))).expect("a refusal");
        assert!(
            words.starts_with("way `careful-newcomer` is not in the grant; granted ways: change, milestone;"),
            "{words}"
        );
    }

    #[test]
    fn a_start_member_only_a_role_may_name_is_refused_in_its_own_words() {
        let approvals = Some(Box::<[_]>::default());
        for (what, work, expected) in [
            ("a way", named(b"nested"), Some("way")),
            ("an into", RoleWork { into: Some(7), ..RoleWork::default() }, Some("into")),
            ("a ci", RoleWork { ci: Some(false), ..RoleWork::default() }, Some("ci")),
            ("an up_to_date", RoleWork { up_to_date: Some(true), ..RoleWork::default() }, Some("up_to_date")),
            ("approvals", RoleWork { approvals, ..RoleWork::default() }, Some("approvals")),
            ("a priority", RoleWork { priority: Some(1), ..RoleWork::default() }, Some("priority")),
            (
                "a deadline",
                RoleWork { deadline: Some(skein_lib::Duration::from_secs(5)), ..RoleWork::default() },
                Some("deadline"),
            ),
            ("the way before any value", RoleWork { ci: Some(true), ..named(b"nested") }, Some("way")),
            ("no member", RoleWork::default(), None),
        ] {
            let expected = expected.map(|member| {
                alloc::format!(
                    "{member}: a standing role starts a way with this member; a person starts one with temper ctl"
                )
            });
            assert_eq!(refusal(outside(&work)), expected, "{what}");
        }
    }

    /// A standing role's run, its grant the words it was given.
    fn standing(words: &[u8]) -> jig_domain_core_vocabulary::tasks::RunContext {
        let mut row = temper_engine_step_kit::goal_hold::holder(Box::new([]));
        row.ended_by = jig_domain_core_vocabulary::tasks::EndedBy::Standing;
        row.spec.words = words.into();
        row
    }

    #[test]
    fn a_grant_that_does_not_read_is_refused_by_its_line_before_any_way_is_checked() {
        let row = standing(b"Watch\n\nWays: missing\nMay tighten: llm\n");
        let fault = alloc::format!("line 4: `May tighten:` names `llm`, which only `May set:` gives{ASK}");
        assert_eq!(refusal(role_grant(&row).map(|_| ())), Some(fault.clone()));
        let context = crate::delegates::delegation(&row);
        let batch = Box::new([temper_engine_domain_boundary::StartCall {
            wake_mark: false,
            call: ChangeCall { work: named(b"missing"), ..ChangeCall::words(b"Fix".as_slice().into(), None) },
            advisor: None,
            agree: None,
        }]);
        let refused = crate::start_work::role_starts(&row, &context, batch);
        assert_eq!(refusal(refused.map(|_| ())), Some(fault));
        assert!(role_grant(&standing(b"Watch")).expect("no grant reads").is_none(), "a role without a grant is fine");
    }

    #[test]
    fn a_roles_values_become_the_starts_values_and_a_span_stays_a_span() {
        let mut call = creation(1, b"Improve the first example".as_slice().into());
        let work = RoleWork {
            way: Some(b"change".as_slice().into()),
            ci: Some(false),
            up_to_date: Some(true),
            priority: Some(17),
            deadline: Some(skein_lib::Duration::from_secs(300)),
            ..RoleWork::default()
        };
        apply(&mut call, &work);
        assert_eq!(call.way.as_deref(), Some(b"change".as_slice()));
        let values = &call.values;
        assert_eq!((values.ci, values.up_to_date, values.priority), (Some(false), Some(true), Some(17)));
        assert_eq!(values.deadline, Some(WorkDeadline::Span(skein_lib::Duration::from_secs(300))));
        assert_eq!(values.approvals, None);
        apply(&mut call, &RoleWork::default());
        assert_eq!(call.way, None);
        let values = &call.values;
        assert_eq!((values.ci, values.up_to_date, values.priority, values.deadline), (None, None, None, None));
    }
}
