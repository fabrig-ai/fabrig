//! A change's branch, authority and model terms recorded by a held work recipe.
use crate::change::{self, ChangeRefused};
use alloc::boxed::Box;
use jig_domain_contract::procedures::Delegate;
use jig_domain_core_vocabulary::{Model, tasks};
use skein_lib::{Env, List};
use temper_engine_domain_boundary::{ChangeCall, ChangeLlm};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_settings::work::WorkSettings;
use temper_engine_domain_translate::change_llm;
use temper_engine_domain_ways::work::models::filter_change_choice;
use temper_protocol_temper_dir as dir;
const BAD_CHANGE: ChangeRefused = ChangeRefused::Refusal(tasks::Refusal::Spec);
const LANDING: &[u8] = b"landing: the recipe decides where this change lands; omit landing or name that branch";
const MINE: &[u8] = b"branch mine: in a way the goal's closer lands its held branch whole";
#[derive(Debug)]
pub struct Binding<'a> {
    pub project: u32,
    pub way: &'a [u8],
    pub revision: u64,
}

#[derive(Debug)]
pub struct Setup<'a> {
    pub task: u64,
    pub context: &'a tasks::DelegationContext,
    pub change: &'a ChangeCall,
    pub repository: &'a forge::Repository,
    pub base: Box<[u8]>,
    pub text: Option<Box<[u8]>>,
    pub llm: ChangeLlm,
    pub direct: bool,
}

pub fn prepare(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    member: &mut Delegate,
    setup: Setup<'_>,
) -> Result<(), ChangeRefused> {
    let Setup { task, context, change, repository, base, text, llm, direct } = setup;
    if change.branch.is_some() {
        return Err(ChangeRefused::Words(MINE.into()));
    }
    if let Some(landing) = &change.landing
        && change::change_landing(forge, env, task, repository, Some(landing))? != base
    {
        return Err(ChangeRefused::Words(LANDING.into()));
    }
    if change.merge.is_some()
        && !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::MERGE_KIND))
    {
        return Err(ChangeRefused::Words(
            b"change's merge: its authority does not delegate to the merge job.".as_slice().into(),
        ));
    }
    change::change_repairs(forge, env, change, repository, &base)?;
    let authority = &mut member.authority;
    authority.grants = match change::change_grants(connector, env, repository, &authority.grants, false, false) {
        Ok(grants) => grants,
        Err(why) => return Err(ChangeRefused::Refusal(why)),
    };
    authority.delegation.tasks =
        authority.delegation.tasks.min(change::change_task_limit(env)).min(context.tasks_left.saturating_sub(1));
    authority.delegation.depth = authority.delegation.depth.min(2);
    authority.notes = tasks::Scopes(0);
    authority.note_resources = Box::new([]);
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    temper_engine_domain_ways::work::change::rebase_parameters(
        core::mem::replace(&mut member.spec.parameters, Box::new([])),
        &mut parameters,
        &base,
        text.as_ref(),
    )
    .or(Err(BAD_CHANGE))?;
    if llm != ChangeLlm::default() {
        parameters
            .push(tasks::Parameter::Bytes { name: 11, value: change_llm::spell(None, &llm) })
            .or(Err(BAD_CHANGE))?;
    }
    if let Err(why) = change::add_change_options(&mut parameters, change) {
        return Err(ChangeRefused::Refusal(why));
    }
    member.spec.parameters = parameters.into_boxed();
    if let tasks::Contract::Change { kind, .. } = &mut member.contract {
        let way = temper_engine_domain_ways::work::change::change_text(&member.spec.parameters, forge::WAY_CHANGE);
        *kind = if direct {
            temper_engine_domain_translate::change_plan::change_result_kind(forge, repository, &base, way)
        } else {
            1
        };
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "the change keeps its caller and recipe values with the selected charter facts"
)]
pub fn tool_values(
    forge: &forge::Domain,
    kept: &WorkSettings,
    models: &[Model],
    binding: Binding<'_>,
    context: &tasks::DelegationContext,
    change: &ChangeCall,
    recipe: &mut dir::WayChange,
    ignored: &mut List<Box<[u8]>>,
) -> Result<ChangeLlm, ChangeRefused> {
    if let Some(number) = change.producer {
        let Some(charter) = kept.offered(number) else {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
        };
        let Some(name) = charter.name() else {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
        };
        if !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Charter(number)) {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
        }
        recipe.producer = Some(dir::GateCharter { name: name.into(), scope: dir::CharterScope::Deployment });
    }
    let mut llm = change.llm.clone();
    let charters = forge.charters();
    let producing = if llm.producer.is_some() {
        producer(forge, kept, binding, recipe.producer.as_ref())?
    } else {
        charters.change
    };
    model_hints(kept, models, (producing, charters.review), context.authority.models, &mut llm, ignored);
    Ok(llm)
}

/// The two optional choices name models the selected charters and caller allow.
pub fn model_hints(
    kept: &WorkSettings,
    models: &[Model],
    (producer, review): (u32, u32),
    allowed: tasks::Models,
    llm: &mut ChangeLlm,
    ignored: &mut List<Box<[u8]>>,
) {
    for (number, role, choice) in
        [(producer, b"producer".as_slice(), &mut llm.producer), (review, b"review", &mut llm.review)]
    {
        filter_change_choice(kept.offered(number), models, allowed, role, choice, ignored);
    }
}

#[expect(clippy::manual_map, reason = "step code matches composed charter settings without closures")]
fn producer(
    forge: &forge::Domain,
    kept: &WorkSettings,
    binding: Binding<'_>,
    producer: Option<&dir::GateCharter>,
) -> Result<u32, ChangeRefused> {
    let Some(choice) = producer else { return Ok(forge.charters().change) };
    let reference = match choice.scope {
        dir::CharterScope::Deployment => {
            return kept.offered_named(&choice.name).ok_or(ChangeRefused::Refusal(tasks::Refusal::Executor));
        }
        dir::CharterScope::Project => tasks::CharterRef::Project(choice.name.clone()),
        dir::CharterScope::Composed => {
            tasks::CharterRef::Composed { way: binding.way.into(), recipe: choice.name.clone() }
        }
    };
    let refused = ChangeRefused::Refusal(tasks::Refusal::Executor);
    let Some(set) = kept.set(binding.project, binding.revision) else { return Err(refused) };
    let settings = match reference {
        tasks::CharterRef::Project(name) => {
            let mut found = None;
            for charter in &set.charters {
                if charter.name == name {
                    found = Some(charter.settings.as_ref());
                    break;
                }
            }
            found
        }
        tasks::CharterRef::Composed { way, recipe } => match set.composed_named(&way, &recipe) {
            Some(charter) => Some(charter.settings.as_ref()),
            None => None,
        },
    };
    let Some(settings) = settings else { return Err(refused) };
    kept.offered_named(settings).ok_or(refused)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "tests build fixtures and compare texts with strings"
)]
mod tests {
    use super::*;
    use crate::work_members::tests::member;
    use alloc::string::String;
    use jig_domain_core_vocabulary::tasks::{AuthorityExecutor, Parameter};
    use skein_lib::{Time, Wall};
    use temper_engine_domain_boundary::{ChangeBranch, ChangeLanding};
    use temper_engine_step_kit::{goal_hold, project_charters::owned_repository, start::limits};

    const MERGE: [u8; 32] = [0xab; 32];

    /// What `prepare` made of a change held for `base` in the recipe's way, or the words it refused in.
    fn prepared(change: &ChangeCall, merges: bool, llm: ChangeLlm) -> Result<Box<[Parameter]>, String> {
        let forge = change::tests::adopted();
        let mut limits = limits();
        limits.authority.segments = 8;
        limits.tasks.parameters = 8;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let holder = goal_hold::holder(Box::new([]));
        let mut context = crate::delegates::delegation(&holder);
        if merges {
            context.authority.delegation.kinds = Box::new([AuthorityExecutor::Job(forge::MERGE_KIND)]);
        }
        let mut delegate = member(tasks::Deadline::Named, None);
        delegate.spec.parameters = Box::new([
            Parameter::Bytes { name: 2, value: b"the held branch".as_slice().into() },
            Parameter::Bytes { name: forge::WAY_CHANGE, value: b"the recipe's change text".as_slice().into() },
        ]);
        let repository = owned_repository(1);
        let setup = Setup {
            task: goal_hold::HOLDER,
            context: &context,
            change,
            repository: &repository,
            base: b"main".as_slice().into(),
            text: None,
            llm,
            direct: false,
        };
        match prepare(&forge, 0, &env, &mut delegate, setup) {
            Ok(()) => Ok(delegate.spec.parameters),
            Err(ChangeRefused::Words(words)) => Err(String::from_utf8_lossy(&words).into_owned()),
            Err(other) => panic!("a refusal in words: {other:?}"),
        }
    }

    fn call() -> ChangeCall {
        ChangeCall::words(b"Change the first example".as_slice().into(), None)
    }

    fn bytes(parameters: &[Parameter], number: u32) -> Option<&[u8]> {
        parameters.iter().find_map(|parameter| match parameter {
            Parameter::Bytes { name, value } if *name == number => Some(value.as_ref()),
            Parameter::Bytes { .. } | Parameter::Number { .. } | Parameter::Resource { .. } => None,
        })
    }

    fn numbered(parameters: &[Parameter], number: u32) -> bool {
        parameters.iter().any(|parameter| match parameter {
            Parameter::Number { name, .. } => *name == number,
            Parameter::Bytes { .. } | Parameter::Resource { .. } => false,
        })
    }

    #[test]
    fn a_way_changes_model_is_checked_against_the_replacement_producer() {
        const REPLACEMENT: u32 = 3;
        const REPLACEMENT_NAME: &[u8] = b"reviewer";
        const OFFERED: u8 = 0;
        const UNOFFERED: u8 = 1;
        let forge = change::tests::adopted();
        let mut config = jig_test_profile::start_values::core_config(1, 1);
        let mut replacement = jig_test_profile::start_values::charter();
        replacement.number = REPLACEMENT;
        replacement.name = Some(REPLACEMENT_NAME.into());
        let catalogue = [replacement.policy.model.clone()];
        config.defaults.charters = Box::new([replacement]);
        let settings = WorkSettings::new(&config.defaults);
        let holder = goal_hold::holder(Box::new([]));
        let mut context = crate::delegates::delegation(&holder);
        context.authority.models = tasks::Models::ALL;
        context.authority.delegation.kinds = Box::new([AuthorityExecutor::Charter(REPLACEMENT)]);
        let terms = dir::WayChange {
            into: dir::Into::Base,
            producer: None,
            producer_recipe: None,
            handed: false,
            producer_llm: None,
            producer_doing: None,
            questions: dir::Questions::Up,
            landing: dir::ResolvedLanding { ci: false, up_to_date: false, approvals: Box::new([]) },
            gates: Box::new([]),
            rules: Box::new([]),
            priority: None,
            share: None,
            catch_up: dir::CatchUp::WhenNeeded,
        };
        for (model, expected, warning) in [
            (OFFERED, Some(OFFERED), None),
            (
                UNOFFERED,
                None,
                Some(b"Ignored producer llm: model 1 is not offered by its charter or authority.".as_slice()),
            ),
        ] {
            let binding = Binding { project: holder.project, way: b"nest", revision: 1 };
            let mut terms = terms.clone();
            let pick = tasks::ModelEffort { model, effort: None, speed: None };
            let producer =
                tasks::LlmChoice { main: Some(pick), later: None, subagents: Some(Box::new([])), account: None };
            let change = ChangeCall {
                producer: Some(REPLACEMENT),
                llm: ChangeLlm { producer: Some(producer), review: None },
                ..call()
            };
            let mut ignored = List::with_capacity(1);
            let choices =
                tool_values(&forge, &settings, &catalogue, binding, &context, &change, &mut terms, &mut ignored)
                    .expect("the caller can choose this producer");
            let choice = choices.producer.and_then(|choice| choice.main).map(|choice| choice.model);
            assert_eq!(choice, expected, "model {model}");
            assert!(ignored.as_slice().iter().map(Box::as_ref).eq(warning), "model {model}: {ignored:?}");
        }
    }

    #[test]
    fn a_change_in_a_way_cannot_choose_its_branch_or_landing_and_a_merge_needs_its_authority() {
        const LANDING: &str = "landing: the recipe decides where this change lands; omit landing or name that branch";
        const MINE: &str = "branch mine: in a way the goal's closer lands its held branch whole";
        const MERGING: &str = "change's merge: its authority does not delegate to the merge job.";
        let elsewhere = ChangeCall { landing: Some(ChangeLanding::Branch(b"another".as_slice().into())), ..call() };
        let mine = ChangeCall { branch: Some(ChangeBranch::Mine), ..call() };
        let merge = ChangeCall { merge: Some(MERGE), ..call() };
        for (what, change, merges, expected) in [
            ("another landing branch", &elsewhere, true, LANDING),
            ("its goal's branch whole", &mine, true, MINE),
            ("a merge without the merge job", &merge, false, MERGING),
        ] {
            assert_eq!(prepared(change, merges, ChangeLlm::default()).err().as_deref(), Some(expected), "{what}");
        }
    }

    #[test]
    fn a_change_keeps_its_recipes_branch_and_text_and_records_a_merge_and_the_models_it_was_given() {
        let named = ChangeCall { landing: Some(ChangeLanding::Branch(b"main".as_slice().into())), ..call() };
        let parameters = prepared(&named, true, ChangeLlm::default()).expect("the recipe's own branch is no choice");
        assert_eq!(bytes(&parameters, 2), Some(b"main".as_slice()), "the destination replaces the recipe's own");
        assert_eq!(bytes(&parameters, forge::WAY_CHANGE), Some(b"the recipe's change text".as_slice()));
        assert_eq!(bytes(&parameters, 11), None, "no models were asked");
        assert_eq!(bytes(&parameters, 16), None, "no merge was asked");
        assert!(!numbered(&parameters, 14), "nothing but a catch-up marks its change");
        let review = tasks::LlmChoice {
            main: Some(tasks::ModelEffort { model: 0, effort: Some(0), speed: None }),
            later: None,
            account: None,
            subagents: Some(Box::new([])),
        };
        let merging = ChangeCall { merge: Some(MERGE), ..call() };
        let parameters = prepared(&merging, true, ChangeLlm { producer: None, review: Some(review) }).expect("a merge");
        assert_eq!(bytes(&parameters, 16), Some(forge::commit_text(&MERGE).as_ref()));
        assert_eq!(bytes(&parameters, 11), Some(b";;0.0".as_slice()), "only the review's choice is spelled");
    }
}
