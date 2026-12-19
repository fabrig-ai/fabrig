//! A change naming a landing branch other than its recipe's is refused in the recipe's words.
use super::super::tasks;
use jig_domain_contract::procedures::Delegate;
use jig_domain_core::test_access;
use temper_engine_domain_procedures::{change::ChangeRefused, recipe_terms};

const REFUSED: &[u8] = b"landing: the recipe decides where this change lands; omit landing or name that branch";

#[test]
fn a_change_naming_another_landing_than_its_recipes_is_refused_in_the_recipes_words() {
    const BASE: &[u8] = b"temper/8/g8";
    let (domain, env, context) = super::change_start_fixture();
    let delegation = test_access::core(&domain.engine).tasks.delegation(context.task).expect("fixture delegation");
    let repository = domain.forge.home(context.project).expect("home repository").clone();
    // (the landing a change names, whether the recipe's words refuse it)
    for (landing, refused) in [
        (Some(crate::ChangeLanding::Branch(b"temper/9/g9".as_slice().into())), true),
        (Some(crate::ChangeLanding::Branch(b"main".as_slice().into())), true),
        (Some(crate::ChangeLanding::Branch(BASE.into())), false),
    ] {
        let change =
            crate::ChangeCall { landing: landing.clone(), ..crate::ChangeCall::words(b"Fix".as_slice().into(), None) };
        let mut member = Delegate {
            charter: None,
            recipe: None,
            recipes: None,
            executor: tasks::Executor::Procedure { connector: 0, code: super::super::CHANGE_CODE },
            charter_scope: tasks::CharterScope::Project,
            spec: tasks::Spec {
                words: Box::new([]),
                parameters: Box::new([]),
                inputs: Box::new([]),
                asks: false,
                job: None,
            },
            contract: tasks::Contract::Report { words: 100 },
            authority: delegation.authority.clone(),
            deadline: tasks::Deadline::Named,
            llm: None,
            symbolic_grants: Box::new([]),
            dependencies: Box::new([]),
            wake: None,
            wake_mark: false,
            tracked: None,
            label: 0,
            flags: tasks::Flags::PLAIN,
            budget: jig_domain_people::Budget::Named,
        };
        let setup = recipe_terms::Setup {
            task: context.task,
            context: &delegation,
            change: &change,
            repository: &repository,
            base: BASE.into(),
            text: None,
            llm: crate::ChangeLlm::default(),
            direct: false,
        };
        let result = recipe_terms::prepare(&domain.forge, domain.config.forge_connector, &env, &mut member, setup);
        let words = match &result {
            Err(ChangeRefused::Words(words)) => Some(words.as_ref()),
            Err(ChangeRefused::Refusal(_)) | Ok(()) => None,
        };
        assert_eq!(words == Some(REFUSED), refused, "{landing:?}: {result:?}");
    }
}
