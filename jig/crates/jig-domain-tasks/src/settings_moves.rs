//! Moving live agent tasks to the newest settings (domain/engine/settings.md, 4).
use crate::domain::{Domain, task_mut};
use crate::{
    CharterModels, Executor, Limits, LlmChoice, LlmLater, ModelEffort, Request, SAVED_EFFORTS, SavedEffort, Stored,
    TaskRecord,
};
use alloc::boxed::Box;
use jig_domain_contract::{ModelMoves, ops::LlmGroup};
use skein_lib::{Env, List, Map, Name, Queue};

fn may(task: &TaskRecord, newest: u32, charters: &[CharterModels], moves: Option<&ModelMoves>) -> bool {
    let Executor::Agent { charter } = task.executor() else { return false };
    let Some(version) = crate::llm::version(charters, charter, newest) else { return false };
    let Some(models) = version.models.as_deref() else { return false };
    let Some(choice) = task.llm() else {
        let allowed = match moves {
            Some(moves) => moves.models(task.authority.models),
            None => task.authority.models,
        };
        return crate::llm::any_allowed(models, allowed);
    };
    if !takes_choices(version, models, choice.main, &choice.subagents, moves) {
        return false;
    }
    match &choice.later {
        Some(later) => takes_choices(version, models, later.main, &later.subagents, moves),
        None => true,
    }
}

fn takes_choices(
    version: &CharterModels,
    models: &[u8],
    main: ModelEffort,
    subagents: &[ModelEffort],
    moves: Option<&ModelMoves>,
) -> bool {
    if !takes_choice(version, models, main, moves) {
        return false;
    }
    for subagent in subagents {
        if !takes_choice(version, models, *subagent, moves) {
            return false;
        }
    }
    true
}

fn takes_choice(version: &CharterModels, models: &[u8], choice: ModelEffort, moves: Option<&ModelMoves>) -> bool {
    let choice = match moves {
        Some(moves) => moves.choice(choice),
        None => choice,
    };
    models.contains(&choice.model) && version.takes_speed(choice)
}

fn selected(task: &TaskRecord, from: Option<u32>, newest: u32) -> bool {
    task.settings.task < newest
        && match from {
            Some(revision) => task.settings.task == revision,
            None => true,
        }
}

impl Domain {
    /// Whether the newest offers this live agent task's charter and allows its LLM choice.
    #[must_use]
    pub fn may_move(&self, task: u64) -> bool {
        match self.task(task) {
            Some(task) => may(task, self.newest(), &self.charters, None),
            None => false,
        }
    }

    /// Revisions besides `newest` still held after the selected moves. The caller
    /// supplies room for `revisions + 1` names, the prospective charter view and any return's model moves.
    pub fn held_after_moves(
        &self,
        from: Option<u32>,
        newest: u32,
        charters: &[CharterModels],
        moves: Option<&ModelMoves>,
        into: &mut Map<u32, ()>,
    ) {
        while let Some((&revision, ())) = into.first() {
            into.remove(&revision);
        }
        for (&number, _) in &self.names {
            let task = self.task(number).expect("live task name");
            let Executor::Agent { .. } = task.executor() else { continue };
            if task.settings.task != newest && !(selected(task, from, newest) && may(task, newest, charters, moves)) {
                into.insert(task.settings.task, ()).expect("bounded held revisions");
            }
            if let Some(run) = task.settings.run
                && run != newest
            {
                into.insert(run, ()).expect("bounded held revisions");
            }
        }
    }
}

/// A number's return changes choices in the live part. Authorities in cold rows
/// already follow their name when read, as do authorities in stored project policies.
pub(crate) fn models_moved(
    domain: &mut Domain,
    env: &Env<Limits>,
    moves: Box<ModelMoves>,
    moving: bool,
    out: &mut Queue<Request>,
) {
    use crate::stored::models::Mapping;
    let newest = domain.newest();
    let mapping = Mapping::Returning(moves);
    let Mapping::Returning(moves) = &mapping else { unreachable!("returning mapping") };
    for (_, &id) in &domain.names {
        let task = domain.tasks.get_mut(id).expect("live task name");
        // Use the existing move judgement. It reads model membership and
        // speed; selecting the returned effort by name does not change it.
        let going =
            moving && selected(&task.record, None, newest) && may(&task.record, newest, &domain.charters, Some(moves));
        let changed = mapping.returning_task(&mut task.record)
            | return_task_choice(&mut task.record, &domain.efforts, &domain.charters, moves, going);
        if !changed || going {
            // MoveToNewest publishes the final row once for a task that moves.
            continue;
        }
        trim_speeds(&mut task.record, &domain.charters, moves);
        crate::changed::observe(task, env.wall);
        out.push(Request::Save { record: Stored::Live(Box::new(task.record.clone())) });
    }
    let mut proposals = List::with_capacity(domain.person_proposals.len());
    for (&number, _) in &domain.person_proposals {
        proposals.push(number).expect("bounded person proposals");
    }
    for &number in &proposals {
        let proposal = domain.person_proposals.get_mut(&number).expect("live person proposal");
        if mapping.returning_person(proposal) {
            out.push(Request::Save { record: Stored::PersonProposal(Box::new(proposal.clone())) });
        }
    }
}

fn return_task_choice(
    record: &mut TaskRecord,
    stock: &[Box<[Name<32>]>],
    charters: &[CharterModels],
    moves: &ModelMoves,
    going: bool,
) -> bool {
    let revision = record.settings.task;
    let Some(agent) = record.agent_mut() else { return false };
    let Some(choice) = &agent.llm else { return false };
    let held = if going { None } else { crate::llm::version(charters, agent.charter, revision) };
    let names = agent.effort_names.as_deref().expect("admitted live choice is bound");
    let Some(returned) = returned_choice(choice, names, stock, moves, held) else { return false };
    agent.llm = Some(returned.choice);
    agent.effort_names = Some(returned.names);
    true
}

pub(crate) struct ReturnedChoice {
    pub(crate) choice: LlmChoice,
    pub(crate) names: Box<[SavedEffort]>,
}

/// Rekey only the returned selections, taking their admitted names where stock
/// declares them. With no staying version, there is no held fallback to mark.
pub(crate) fn returned_choice(
    choice: &LlmChoice,
    names: &[SavedEffort],
    stock: &[Box<[Name<32>]>],
    moves: &ModelMoves,
    held: Option<&CharterModels>,
) -> Option<ReturnedChoice> {
    if !crate::stored::models::names_move(choice, moves) {
        return None;
    }
    let [first, later] = choice.groups();
    let selection = ReturnSelection { names, stock, moves, held };
    let mut names = List::with_capacity(SAVED_EFFORTS);
    let first = selection.group(first.expect("choice has a first group"), &mut names);
    let mut next = None;
    if let Some(later) = later {
        next = Some(selection.group(later, &mut names));
    }
    Some(ReturnedChoice {
        choice: LlmChoice { main: first.main, subagents: first.subagents, later: next, account: choice.account },
        names: names.into_boxed(),
    })
}

struct ReturnSelection<'a> {
    names: &'a [SavedEffort],
    stock: &'a [Box<[Name<32>]>],
    moves: &'a ModelMoves,
    held: Option<&'a CharterModels>,
}

impl ReturnSelection<'_> {
    fn group(&self, group: LlmGroup<'_>, names: &mut List<SavedEffort>) -> LlmLater {
        let main = self.select(group.main, names);
        let mut subagents = List::with_capacity(u32::try_from(group.subagents.len()).expect("bounded subagents"));
        for chosen in group.subagents {
            subagents.push(self.select(*chosen, names)).expect("one per selection");
        }
        LlmLater { main, subagents: subagents.into_boxed() }
    }

    fn select(&self, chosen: ModelEffort, names: &mut List<SavedEffort>) -> ModelEffort {
        let saved = SavedEffort::entry(self.names, chosen);
        for movement in &self.moves.moves {
            if chosen.model != movement.from {
                continue;
            }
            // Read only the movement's model, unset effort, and speed rule.
            let mut stock = self.moves.choice(ModelEffort { effort: None, ..chosen });
            let levels = self.stock.get(usize::from(stock.model)).expect("returned stock is configured");
            if let Some(SavedEffort { name: Some(name), .. }) = saved {
                for (at, level) in levels.iter().enumerate() {
                    if level == name {
                        stock.effort = Some(u8::try_from(at).expect("bounded stock effort position"));
                        break;
                    }
                }
            }
            let name = match stock.effort {
                Some(at) => Some(*levels.get(usize::from(at)).expect("declared stock effort")),
                None => None,
            };
            let held = match self.held {
                Some(version) => version.efforts_for(stock.model),
                None => None,
            };
            let held_default = match held {
                Some(levels) => !crate::llm::takes_name(levels, name),
                None => false,
            };
            if name.is_some() || held_default {
                crate::llm::remember(
                    names,
                    stock,
                    SavedEffort { model: stock.model, position: stock.effort, name, held_default },
                );
            }
            return stock;
        }
        if let Some(saved) = saved {
            crate::llm::remember(names, chosen, *saved);
        }
        chosen
    }
}

fn trim_speeds(record: &mut TaskRecord, charters: &[CharterModels], moves: &ModelMoves) {
    let revision = record.settings.task;
    let Some(agent) = record.agent_mut() else { return };
    let Some(choice) = &mut agent.llm else { return };
    let version = crate::llm::version(charters, agent.charter, revision).expect("staying task holds its version");
    trim_speed(&mut choice.main, version, moves);
    for subagent in &mut choice.subagents {
        trim_speed(subagent, version, moves);
    }
    if let Some(later) = &mut choice.later {
        trim_speed(&mut later.main, version, moves);
        for subagent in &mut later.subagents {
            trim_speed(subagent, version, moves);
        }
    }
}

fn trim_speed(choice: &mut ModelEffort, version: &CharterModels, moves: &ModelMoves) {
    for movement in &moves.moves {
        if movement.to == choice.model && !version.takes_speed(*choice) {
            choice.speed = None;
            return;
        }
    }
}

pub(crate) fn move_tasks(domain: &mut Domain, env: &Env<Limits>, from: Option<u32>, out: &mut Queue<Request>) {
    let mut moving = List::with_capacity(env.limits.tasks);
    let mut stayed = 0_u32;
    for (&number, _) in &domain.names {
        let task = domain.task(number).expect("live task name");
        let Executor::Agent { .. } = task.executor() else { continue };
        if !selected(task, from, domain.newest()) {
            continue;
        }
        if domain.may_move(number) {
            moving.push(number).expect("bounded live tasks");
        } else {
            stayed = stayed.checked_add(1).expect("bounded live tasks");
        }
    }
    let newest = domain.newest();
    for &number in &moving {
        let task = task_mut(domain, number).expect("moving task");
        crate::session::end(&mut task.record, env.wall, crate::SessionEnd::Rules, out);
        task.record.settings.task = newest;
    }
    crate::settings::recount(domain);
    for &number in &moving {
        crate::stuck::refresh(domain, number);
        let task = task_mut(domain, number).expect("moving task");
        crate::changed::observe(task, env.wall);
        out.push(Request::Save { record: Stored::Live(Box::new(task.record.clone())) });
    }
    out.push(Request::MovedToNewest { moved: moving.len(), stayed });
}
