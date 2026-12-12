//! Route row-part loads and deliveries (temper/docs/design/client/forge/parts.md, 4).
use super::{Decision, Delivery, Domain, Env, Limits, Work, core, emit};
use crate::{Key, Record, boundary::Read, loads};
use alloc::boxed::Box;
use jig_domain_contract::{
    Connector, Up,
    parts::{self, ExecutorKind},
};
use jig_domain_core::PartFailure;
use jig_domain_core_vocabulary::{
    engine::application::{Facts, Read as FactRead},
    tasks,
};
use skein_lib::{Id, List, Map, Token};
use temper_client_protocol_wire::{self as wire, v1::NeedNode};
use temper_engine_domain_views::parts::{self as view, Flight, Full, Inputs, Next};
use temper_engine_domain_ways::RECIPE_DOING;

#[cfg(test)]
mod tests;

pub(super) use view::note_projects;

pub(super) fn ask(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    connector: u16,
    ask: core::PartsAsk,
) {
    let full = pools_full(domain);
    let inputs = Inputs { card_paths: card_paths(domain, env, &ask), recipe_words: recipe_words(domain, env, &ask) };
    let next = view::ask(&mut domain.parts, &domain.forge, domain.config.forge_connector, connector, ask, inputs, full);
    route(domain, env, decision, None, next);
}

fn card_paths(domain: &mut Domain, env: &Env<Limits>, ask: &core::PartsAsk) -> Map<u64, List<NeedNode>> {
    let mut paths = Map::with_capacity(ask.rows.len());
    if !asks_part(&ask.kinds, wire::NEED_PART) {
        return paths;
    }
    for row in &ask.rows {
        if let Some(path) = card_path(domain, env, row.project, row.chip.number, row.requester) {
            paths.insert(row.chip.number, path).expect("one path per card row");
        }
    }
    paths
}

pub(super) fn card_path(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    task: u64,
    requester: tasks::Party,
) -> Option<List<NeedNode>> {
    let tasks::Party::Task(chat) = requester else { return None };
    let asker = domain.forge.chat_card(chat, task)?.asker;
    let Facts::TaskContext(Some(source)) =
        super::application::facts(domain, env, FactRead::TaskContext { task: asker })
    else {
        return None;
    };
    if source.project != project {
        return None;
    }
    view::card_path(&domain.forge, chat, &source)
}

// Read only the recorded text for the row's recipe (temper/docs/design/domain/ways/doing.md, 4).
fn recipe_words(domain: &mut Domain, env: &Env<Limits>, ask: &core::PartsAsk) -> Map<u64, Box<[u8]>> {
    let mut words = Map::with_capacity(ask.rows.len());
    if !asks_part(&ask.kinds, wire::CHANGE_PART) {
        return words;
    }
    for row in &ask.rows {
        match row.chip.executor {
            ExecutorKind::Agent | ExecutorKind::Person => {}
            ExecutorKind::Job | ExecutorKind::Procedure => continue,
        }
        if let Some(recipe) = row.recipe.as_ref()
            && let Facts::RecipeParameter(Some(text)) = super::application::facts(
                domain,
                env,
                FactRead::RecipeParameter {
                    project: row.project,
                    work: row.work,
                    recipe: recipe.clone(),
                    parameter: RECIPE_DOING,
                },
            )
            && let Some(word) = temper_protocol_temper_dir::read_doing(&text)
        {
            words.insert(row.chip.number, word).expect("one word per row");
        }
    }
    words
}

fn asks_part(kinds: &List<parts::PartAsk>, part: u32) -> bool {
    for kind in kinds {
        if kind.owner == wire::FORGE && kind.kind == part && kind.version == wire::CLIENT_VERSION {
            return true;
        }
    }
    false
}

fn pools_full(domain: &Domain) -> Full {
    Full { archive: domain.archive_reads.is_full(), loads: !domain.loads.has_room() }
}

pub(crate) fn reclaimed(domain: &mut Domain) {
    let full = pools_full(domain);
    if domain.parts.reclaimed(full) {
        super::forge_up(domain, Up::Parts(parts::Up::Freed));
    }
}

fn hold(domain: &mut Domain, waiter: Option<Token>, flight: Box<Flight>) -> Token {
    let id = match waiter {
        Some(token) => Id::from_token(token),
        None => domain.archive_reads.insert(None).expect("admitted part read"),
    };
    *domain.archive_reads.get_mut(id).expect("part read slot") = Some(Read::Parts(flight));
    id.token()
}

fn route(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, waiter: Option<Token>, next: Next) {
    match next {
        Next::Load { flight, range } => {
            let waiter = hold(domain, waiter, flight);
            emit(decision, &env.limits, Delivery::Load { waiter, range, after: None });
        }
        Next::Lines { connector, token, parts } => {
            if let Some(waiter) = waiter {
                domain.archive_reads.retire(Id::from_token(waiter));
            }
            domain.work.push(Work::Connector(Connector(connector), Up::Parts(parts::Up::Lines { token, parts })));
        }
    }
}

pub(crate) fn failed(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, waiter: Token, why: PartFailure) {
    let Some(Read::Parts(flight)) = crate::archive::take_read(domain, waiter) else { return };
    let next = view::failed(&mut domain.parts, &domain.forge, domain.config.forge_connector, flight, why);
    route(domain, env, decision, Some(waiter), next);
}

pub(crate) fn loaded(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    waiter: Token,
    rows: Box<[Record]>,
    next: Option<Key>,
    cut: Option<loads::Cut>,
) {
    let Some(Read::Parts(flight)) = crate::archive::take_read(domain, waiter) else { return };
    let next = view::loaded(
        &mut domain.parts,
        &domain.forge,
        domain.config.forge_connector,
        &domain.limits.notes,
        flight,
        rows,
        next,
        cut,
    );
    route(domain, env, decision, Some(waiter), next);
}

pub(super) fn marked(domain: &mut Domain, task: u64) {
    let mut tasks = List::with_capacity(1);
    tasks.push(task).expect("one row mark");
    marked_tasks(domain, tasks);
}

pub(super) fn marked_tasks(domain: &mut Domain, tasks: List<u64>) {
    super::forge_up(domain, Up::Parts(parts::Up::Marked { tasks }));
}
