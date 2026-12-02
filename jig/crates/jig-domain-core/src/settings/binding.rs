//! Resolve a creation's requested charter before checking its effective executor
//! (jig/docs/design/domain/engine/project-charters.md, 4 and 6).
use super::{Overlay, overlays::instruction_join, preview::Preview};
use crate::{Charter, Core, Limits, ProjectCharter};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::settings::project_charters::composed_name;
use jig_domain_tasks::{self as tasks, CharterRef};
use skein_lib::{List, len_u64, usize_of};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BindingFault {
    NotOffered,
    Project { name: Box<[u8]>, settings: Box<[u8]>, revision: u64, bound: Option<Bound> },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    Parts(u32),
    RunBytes(u32),
}

impl Core {
    /// The current recipes of the work that contains this live task.
    #[must_use]
    pub fn work(&self, task: u64) -> Option<&tasks::Recipes> {
        self.tasks.work(task)
    }

    pub(crate) fn bind_charter(
        &self,
        limits: &Limits,
        project: u32,
        executor: tasks::Executor,
        scope: tasks::CharterScope,
    ) -> Result<Option<tasks::CharterBinding>, BindingFault> {
        self.bind_from_set(limits, project, executor, scope, None, self.project_charters(project))
    }

    #[expect(clippy::too_many_arguments, reason = "binding reads the offered executor and its work recipe")]
    pub(crate) fn bind_recipe_member(
        &self,
        limits: &Limits,
        project: u32,
        executor: tasks::Executor,
        scope: tasks::CharterScope,
        reference: Option<&CharterRef>,
        creator: Option<u64>,
        recipe: Option<&[u8]>,
        recipes: Option<&tasks::Recipes>,
    ) -> Result<Option<tasks::CharterBinding>, BindingFault> {
        let (work, revision) = if let Some(creator) = creator
            && recipes.is_none()
        {
            (self.tasks.work(creator), self.tasks.work_charters(creator))
        } else {
            (None, None)
        };
        let revision = revision.unwrap_or(self.project_charters(project));
        if let (Some(recipes), Some(recipe)) = (work.or(recipes), recipe)
            && let Some(recipe) = recipes.named(recipe)
        {
            if let Some(recipe_ref) = recipe.charter_ref(&recipes.name) {
                return self.bind_from_set(limits, project, executor, scope, Some(&recipe_ref), revision);
            }
            match recipe.template.executor {
                tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(_)) => {
                    return self.bind_from_set(limits, project, executor, tasks::CharterScope::Project, None, revision);
                }
                tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Project(_) | tasks::RecipeCharter::Composed)
                | tasks::RecipeExecutor::Procedure { .. }
                | tasks::RecipeExecutor::Person(_) => {}
            }
        }
        self.bind_from_set(limits, project, executor, scope, reference, revision)
    }

    fn bind_from_set(
        &self,
        limits: &Limits,
        project: u32,
        executor: tasks::Executor,
        scope: tasks::CharterScope,
        reference: Option<&CharterRef>,
        revision: u64,
    ) -> Result<Option<tasks::CharterBinding>, BindingFault> {
        let number = match executor {
            tasks::Executor::Agent { charter } => charter,
            tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) | tasks::Executor::Job { .. } => {
                return if reference.is_none() { Ok(None) } else { Err(BindingFault::NotOffered) };
            }
        };
        if let Some(reference) = reference {
            let (settings, instructions, parts) = match reference {
                CharterRef::Project(name) => {
                    let words = self.project_charter_words(project, revision, name).ok_or(BindingFault::NotOffered)?;
                    (words.settings.as_ref(), words.instructions.as_ref(), words.parts.as_ref())
                }
                CharterRef::Composed { way, recipe } => {
                    let set = self.project_charter_set(project, revision).ok_or(BindingFault::NotOffered)?;
                    let words = set.composed_named(way, recipe).ok_or(BindingFault::NotOffered)?;
                    (words.settings.as_ref(), words.instructions.as_ref(), words.parts.as_ref())
                }
            };
            let charter = match self.words_executor(limits, settings, instructions, parts) {
                Ok(charter) => charter,
                Err(bound) => {
                    return Err(BindingFault::Project {
                        name: reference_name(reference),
                        settings: Box::from(settings),
                        revision,
                        bound,
                    });
                }
            };
            return Ok(Some(tasks::CharterBinding { charter, scope: reference.clone() }));
        }
        let requested = self.charter(number).ok_or(BindingFault::NotOffered)?;
        if scope == tasks::CharterScope::Deployment || revision == 0 {
            return Ok(None);
        }
        let Some(name) = requested.name.as_deref() else { return Ok(None) };
        let Some(words) = self.project_charter_words(project, revision, name) else { return Ok(None) };
        let charter = match self.words_executor(limits, &words.settings, &words.instructions, &words.parts) {
            Ok(charter) => charter,
            Err(bound) => {
                return Err(BindingFault::Project {
                    name: words.name.clone(),
                    settings: words.settings.clone(),
                    revision,
                    bound,
                });
            }
        };
        Ok(Some(tasks::CharterBinding { charter, scope: CharterRef::Project(words.name.clone()) }))
    }

    fn words_executor(
        &self,
        limits: &Limits,
        settings: &[u8],
        instructions: &[u8],
        parts: &[crate::CharterPart],
    ) -> Result<u32, Option<Bound>> {
        let charter = self.charter_named(settings).ok_or(None)?;
        let effective = self.charter(charter).expect("named charter offered");
        let overlay = self.overlay_at(charter, self.settings.current.newest());
        // The advertised project-word room does not reserve space for catalogue-only models.
        let named = if effective.rest {
            Preview::new(self.settings.current()).charter_for_room(charter, &[], limits)
        } else {
            None
        };
        if let Some(bound) = composed_bound(limits, instructions, parts, named.as_ref().unwrap_or(effective), overlay) {
            return Err(Some(bound));
        }
        Ok(charter)
    }

    #[expect(clippy::result_large_err, reason = "task admission retains the member's problem")]
    pub(crate) fn bind_batch(
        &self,
        limits: &Limits,
        creator: Option<u64>,
        batch: &[tasks::New],
        checked: Option<&[tasks::Executor]>,
    ) -> Result<Box<[Option<tasks::CharterBinding>]>, tasks::Problem> {
        let size = u32::try_from(batch.len()).unwrap_or(u32::MAX);
        if size > limits.tasks.batch {
            return Err(tasks::Problem::new(None, tasks::Refusal::Batch));
        }
        let mut bindings = None;
        for (at, member) in batch.iter().enumerate() {
            let Ok(binding) = self.bind_recipe_member(
                limits,
                member.project,
                member.executor,
                member.charter_scope,
                member.charter.as_ref(),
                creator,
                member.recipe.as_deref(),
                member.recipes.as_deref(),
            ) else {
                return Err(tasks::Problem::new(Some(member.number), tasks::Refusal::Executor));
            };
            let effective = executor(member.executor, binding.as_ref());
            if let Some(checked) = checked
                && checked.get(at) != Some(&effective)
            {
                return Err(tasks::Problem::new(Some(member.number), tasks::Refusal::Executor));
            }
            if binding.is_some() && bindings.is_none() {
                let mut slots = List::with_capacity(size);
                for _ in 0..at {
                    slots.push(None).expect("earlier unbound member");
                }
                bindings = Some(slots);
            }
            if let Some(slots) = &mut bindings {
                slots.push(binding).expect("one binding per batch member");
            }
        }
        Ok(match bindings {
            Some(bindings) => bindings.into_boxed(),
            None => Box::new([]),
        })
    }

    pub(crate) fn project_charter_words(&self, project: u32, revision: u64, name: &[u8]) -> Option<&ProjectCharter> {
        self.project_charter_set(project, revision)?.named(name)
    }
}

pub(crate) fn executor(requested: tasks::Executor, binding: Option<&tasks::CharterBinding>) -> tasks::Executor {
    match binding {
        Some(binding) => tasks::Executor::Agent { charter: binding.charter },
        None => requested,
    }
}

pub(crate) fn executors(batch: &[tasks::New], bindings: &[Option<tasks::CharterBinding>]) -> Box<[tasks::Executor]> {
    let mut checked = List::with_capacity(u32::try_from(batch.len()).expect("bounded batch"));
    for (at, member) in batch.iter().enumerate() {
        checked.push(tasks::bound_executor(member.executor, bindings, at)).expect("one executor per member");
    }
    checked.into_boxed()
}

fn reference_name(reference: &CharterRef) -> Box<[u8]> {
    match reference {
        CharterRef::Project(name) => name.clone(),
        CharterRef::Composed { way, recipe } => composed_name(way, recipe),
    }
}

pub(super) fn composed_bound(
    limits: &Limits,
    instructions: &[u8],
    parts: &[crate::CharterPart],
    charter: &Charter,
    overlay: Option<&Overlay>,
) -> Option<Bound> {
    let (added, more) = match overlay {
        Some(overlay) => (overlay.instructions.as_ref(), overlay.parts.as_ref()),
        None => (&[][..], &[][..]),
    };
    if parts.len().saturating_add(more.len()) > usize_of(limits.tasks.charter_parts) {
        return Some(Bound::Parts(limits.tasks.charter_parts));
    }
    match composed_bytes(instructions, parts, charter, added, more) {
        Some(bytes) if bytes <= u64::from(limits.run_bytes) => None,
        Some(_) | None => Some(Bound::RunBytes(limits.run_bytes)),
    }
}

fn composed_bytes(
    instructions: &[u8],
    parts: &[crate::CharterPart],
    charter: &Charter,
    added: &[u8],
    more: &[crate::CharterPart],
) -> Option<u64> {
    jig_domain_core_vocabulary::policy_owned_bytes(&charter.policy)?
        .checked_sub(len_u64(charter.policy.instructions.len()))?
        .checked_add(len_u64(instructions.len()))?
        .checked_add(len_u64(instruction_join(instructions, added).len()))?
        .checked_add(len_u64(added.len()))?
        .checked_add(jig_domain_core_vocabulary::parts_owned_bytes(parts)?)?
        .checked_add(jig_domain_core_vocabulary::parts_owned_bytes(more)?)
}

#[must_use]
pub(crate) const fn creator_task(creator: tasks::Party) -> Option<u64> {
    match creator {
        tasks::Party::Task(task) => Some(task),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    }
}
