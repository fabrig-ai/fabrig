//! Moving live agent tasks to the newest settings (domain/engine/settings.md, 4).
use crate::domain::{Domain, task_mut};
use crate::{
    CharterModels, Executor, Limits, LlmChoice, LlmLater, ModelEffort, Request, SAVED_EFFORTS, SavedEffort, Stored,
    TaskRecord, stored::models::Mapping,
};
use alloc::boxed::Box;
use jig_domain_contract::{ModelMoves, ops::LlmGroup};
use skein_lib::{Env, List, Map, Name, Queue};

pub(crate) fn may(task: &TaskRecord, newest: u32, charters: &[CharterModels], moves: Option<&ModelMoves>) -> bool {
    let Executor::Agent { charter } = task.executor() else { return false };
    let Some(version) = crate::llm::version(charters, charter, newest) else { return false };
    if version.models.is_none() {
        return false;
    }
    let allowed = match moves {
        Some(moves) => moves.models(task.authority.models),
        None => task.authority.models,
    };
    if version.denied_main(allowed, task.llm()).is_some() {
        return false;
    }
    let Some(choice) = task.llm() else { return true };
    let Some(names) = task.effort_names() else { return false };
    for group in choice.groups().into_iter().flatten() {
        for chosen in group.selections() {
            let name = effort_name(SavedEffort::entry(names, chosen));
            let movement = match moves {
                Some(moves) => moves.returning(chosen.model),
                None => None,
            };
            let (chosen, name) = match movement {
                Some(movement) => movement.bound_choice(chosen, name),
                None => (chosen, name),
            };
            let Some(levels) = version.efforts_for(chosen.model) else { return false };
            // A held-default marker permits only the held record's own effort,
            // not a move to a destination that cannot take the saved selection.
            if !crate::llm::takes_name(levels, name) || !version.takes_speed(chosen) {
                return false;
            }
        }
    }
    true
}

const fn effort_name(saved: Option<&SavedEffort>) -> Option<Name<32>> {
    match saved {
        Some(saved) => saved.name,
        None => None,
    }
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

/// A stock return rekeys live choices and advances eligible tasks in one step.
/// Authorities in cold rows and stored project policies already follow their name on read.
pub(crate) fn models_moved(
    domain: &mut Domain,
    env: &Env<Limits>,
    moves: Box<ModelMoves>,
    moving: bool,
    out: &mut Queue<Request>,
) {
    let mapping = Mapping::Returning(moves);
    apply_moves(domain, env, None, moving, Some(&mapping), out);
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

fn return_task_choice(record: &mut TaskRecord, charters: &[CharterModels], moves: &ModelMoves, going: bool) -> bool {
    let revision = record.settings.task;
    let Some(agent) = record.agent_mut() else { return false };
    let Some(choice) = &agent.llm else { return false };
    let held = if going { None } else { crate::llm::version(charters, agent.charter, revision) };
    let names = agent.effort_names.as_deref().expect("admitted live choice is bound");
    let Some(returned) = returned_choice(choice, names, moves, held) else { return false };
    if returned.choice == *choice && returned.names.as_ref() == names {
        return false;
    }
    agent.llm = Some(returned.choice);
    agent.effort_names = Some(returned.names);
    true
}

struct ReturnedChoice {
    choice: LlmChoice,
    names: Box<[SavedEffort]>,
}

/// Rekey only the returned selections, taking their admitted names where stock
/// declares them. With no staying version, there is no held fallback to mark.
fn returned_choice(
    choice: &LlmChoice,
    names: &[SavedEffort],
    moves: &ModelMoves,
    held: Option<&CharterModels>,
) -> Option<ReturnedChoice> {
    if !crate::stored::models::names_move(choice, moves, false) {
        return None;
    }
    let [first, later] = choice.groups();
    let selection = ReturnSelection { names, moves, held };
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
    moves: &'a ModelMoves,
    held: Option<&'a CharterModels>,
}

impl ReturnSelection<'_> {
    fn group(&self, group: LlmGroup<'_>, names: &mut List<SavedEffort>) -> LlmLater {
        let main = match group.main {
            Some(main) => Some(self.select(main, names)),
            None => None,
        };
        LlmLater { main, subagents: self.subagents(group.subagents, names) }
    }

    fn subagents(
        &self,
        subagents: Option<&[ModelEffort]>,
        names: &mut List<SavedEffort>,
    ) -> Option<Box<[ModelEffort]>> {
        let subagents = subagents?;
        let mut selected = List::with_capacity(u32::try_from(subagents.len()).expect("bounded subagents"));
        for chosen in subagents {
            selected.push(self.select(*chosen, names)).expect("one per selection");
        }
        Some(selected.into_boxed())
    }

    fn select(&self, chosen: ModelEffort, names: &mut List<SavedEffort>) -> ModelEffort {
        let saved = SavedEffort::entry(self.names, chosen);
        if let Some(movement) = self.moves.returning(chosen.model) {
            let (mut stock, name) = movement.bound_choice(chosen, effort_name(saved));
            let mut held_default = false;
            if let Some(version) = self.held {
                if !version.takes_speed(stock) {
                    stock.speed = None;
                }
                if let Some(levels) = version.efforts_for(stock.model) {
                    held_default = !crate::llm::takes_name(levels, name);
                }
            }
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

pub(crate) fn move_tasks(domain: &mut Domain, env: &Env<Limits>, from: Option<u32>, out: &mut Queue<Request>) {
    apply_moves(domain, env, from, true, None, out);
}

fn apply_moves(
    domain: &mut Domain,
    env: &Env<Limits>,
    from: Option<u32>,
    moving: bool,
    mapping: Option<&Mapping>,
    out: &mut Queue<Request>,
) {
    let newest = domain.newest();
    let returning = match mapping {
        Some(Mapping::Returning(moves)) => Some(moves.as_ref()),
        Some(Mapping::Stored(_)) => unreachable!("stock return mapping"),
        None => None,
    };
    let mut moved = List::with_capacity(if moving { env.limits.tasks } else { 0 });
    let mut stayed = 0_u32;
    for (&number, &id) in &domain.names {
        let task = domain.tasks.get_mut(id).expect("live task name");
        let candidate = moving && matches_agent(&task.record) && selected(&task.record, from, newest);
        let going = candidate && may(&task.record, newest, &domain.charters, returning);
        // Decide before installing any held-only fallback or dropping a speed
        // that the staying charter cannot take.
        let changed = if let Some(mapping) = mapping
            && let Some(returning) = returning
        {
            let mut changed = mapping.returning_task(&mut task.record);
            changed |= return_task_choice(&mut task.record, &domain.charters, returning, going);
            changed
        } else {
            false
        };
        if going {
            advance(&mut task.record, newest, env, out);
            moved.push(number).expect("bounded live tasks");
        } else {
            if candidate {
                stayed = stayed.checked_add(1).expect("bounded live tasks");
            }
            if changed {
                save(task, env, out);
            }
        }
    }
    if moving {
        crate::settings::recount(domain);
        for &number in &moved {
            crate::stuck::refresh(domain, number);
            save(task_mut(domain, number).expect("moved task"), env, out);
        }
        out.push(Request::MovedToNewest { moved: moved.len(), stayed });
    }
}

fn matches_agent(task: &TaskRecord) -> bool {
    match task.executor() {
        Executor::Agent { .. } => true,
        Executor::Procedure { .. } | Executor::Person(_) | Executor::Job { .. } => false,
    }
}

fn save(task: &mut crate::domain::Task, env: &Env<Limits>, out: &mut Queue<Request>) {
    crate::changed::observe(task, env.wall);
    out.push(Request::Save { record: Stored::Live(Box::new(task.record.clone())) });
}

/// The selected destination takes every saved name or absence. Only the task's
/// choice and revision advance; an in-flight preparation keeps its selection.
pub(crate) fn advance(record: &mut TaskRecord, newest: u32, env: &Env<Limits>, out: &mut Queue<Request>) {
    crate::session::end(record, env.wall, crate::SessionEnd::Rules, out);
    record.settings.task = newest;
    if let Some(agent) = record.agent_mut()
        && let Some(names) = &mut agent.effort_names
    {
        clear_fallbacks(names);
    }
}

fn clear_fallbacks(names: &mut Box<[SavedEffort]>) {
    let mut omissions = 0_u32;
    for saved in names.as_mut() {
        if saved.name.is_some() {
            saved.held_default = false;
        } else {
            omissions = omissions.checked_add(1).expect("bounded saved efforts");
        }
    }
    if omissions != 0 {
        let count = u32::try_from(names.len()).expect("bounded saved efforts");
        let mut kept = List::with_capacity(count.checked_sub(omissions).expect("omissions counted"));
        for saved in names.as_ref() {
            if saved.name.is_some() {
                kept.push(*saved).expect("counted named efforts");
            }
        }
        *names = kept.into_boxed();
    }
}
