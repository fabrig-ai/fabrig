//! A change that takes main's commit into a goal's branch (its `merge`) is refused where its caller cannot make it.
use super::super::{ChangeRefused, forge, tasks};
use super::{SHA1, adopted, change_choice_world};
use alloc::boxed::Box;
use jig_domain_core::test_access;
use temper_engine_domain_procedures::recipe_terms::{self, Setup};

const MERGE_WORDS: &[u8] =
    b"change's merge is a plan's: this task's authority lacks the control family (amend, cancel, release).";
const PLAN_WORDS: &[u8] = b"change's landing, branch, name, after, repairs, changes, producer and llm are a plan's: this task's authority lacks the control family (amend, cancel, release).";
const KIND_WORDS: &[u8] = b"change's merge: its authority does not delegate to the merge job.";

fn call(merge: bool, repairs: bool) -> crate::ChangeCall {
    crate::ChangeCall {
        merge: merge.then_some(SHA1),
        repairs: repairs.then_some(SHA1),
        ..crate::ChangeCall::words(b"Catch up".as_slice().into(), None)
    }
}

#[test]
fn a_merge_or_another_plan_member_without_control_is_refused_in_the_words_of_its_member() {
    let (domain, _, task) = crate::tests::live_task(None, tasks::Executor::Procedure { connector: 0, code: 1 });
    let core = test_access::core(&domain.engine);
    let row = core.tasks.run_context(task).expect("fixture run context");
    let mut context = core.tasks.delegation(task).expect("fixture delegation context");
    let control = jig_domain_core::ToolFamilies::JIG.control.0;
    // Control or not, a lone change asking none of a plan's members is no plan's.
    for (held, merge, repairs, expected) in [
        (false, true, false, Some(MERGE_WORDS)),
        (false, true, true, Some(MERGE_WORDS)),
        (false, false, true, Some(PLAN_WORDS)),
        (false, false, false, None),
        (true, true, false, None),
        (true, false, true, None),
    ] {
        context.authority.tools.0 =
            if held { context.authority.tools.0 | control } else { context.authority.tools.0 & !control };
        let outcome =
            temper_engine_domain_procedures::change::change_plan_authority(&row, &context, &[call(merge, repairs)]);
        match (outcome, expected) {
            (Ok(()), None) => {}
            (Err(ChangeRefused::Words(words)), Some(expected)) => {
                assert_eq!(words.as_ref(), expected, "control {held}, merge {merge}, repairs {repairs}");
            }
            (outcome, expected) => {
                panic!("control {held}, merge {merge}, repairs {repairs}: {outcome:?}, expected {expected:?}")
            }
        }
    }
}

fn member(context: &tasks::DelegationContext) -> crate::route::Delegate {
    crate::route::Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Procedure { connector: 0, code: 2 },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Change { connector: 0, kind: 2, words: 512, choices: Box::new([]) },
        authority: context.authority.clone(),
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: jig_domain_core_vocabulary::people::Budget::Named,
    }
}

#[test]
fn a_merge_is_refused_where_the_authority_does_not_delegate_to_the_merge_job() {
    let (domain, env, mut context) = change_choice_world();
    let repository = adopted(1);
    let merge = tasks::AuthorityExecutor::Job(forge::MERGE_KIND);
    for (kinds, refused) in [(&[][..], true), (&[merge][..], false)] {
        context.authority.delegation.kinds = kinds.into();
        let change = call(true, false);
        let outcome = recipe_terms::prepare(
            &domain.forge,
            domain.config.forge_connector,
            &env,
            &mut member(&context),
            Setup {
                task: 7,
                context: &context,
                change: &change,
                repository: &repository,
                base: b"main".as_slice().into(),
                text: None,
                llm: crate::ChangeLlm::default(),
                direct: false,
            },
        );
        let words = match &outcome {
            Err(ChangeRefused::Words(words)) => Some(words.as_ref()),
            Ok(()) | Err(ChangeRefused::Refusal(_)) => None,
        };
        assert_eq!(words == Some(KIND_WORDS), refused, "{outcome:?}");
    }
}
