//! Moving live agent tasks to the newest settings (domain/engine/settings.md, 4).
use crate::domain::{Domain, task_mut};
use crate::{CharterModels, Executor, Limits, Request, Stored, TaskRecord};
use alloc::boxed::Box;
use jig_domain_contract::ModelMoves;
use skein_lib::{Env, List, Map, Queue};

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
    main: crate::ModelEffort,
    subagents: &[crate::ModelEffort],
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

fn takes_choice(
    version: &CharterModels,
    models: &[u8],
    choice: crate::ModelEffort,
    moves: Option<&ModelMoves>,
) -> bool {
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
        if !mapping.returning_task(&mut task.record) {
            continue;
        }
        if moving && selected(&task.record, None, newest) && may(&task.record, newest, &domain.charters, None) {
            // Its destination already takes this choice. The old version can have been
            // dropped from the new table; MoveToNewest publishes the final row once.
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

fn trim_speed(choice: &mut crate::ModelEffort, version: &CharterModels, moves: &ModelMoves) {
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
