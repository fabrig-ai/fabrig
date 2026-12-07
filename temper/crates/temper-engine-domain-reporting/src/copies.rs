//! Copy reads join an admitted holder with its forge view (domain/copies/README.md, 6).
use alloc::boxed::Box;
use jig_domain_contract::parts::{PhaseLine, PriorPhase};
use jig_domain_core::{documents, reads::ApplicationFacts};
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List, bytes};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_ways::work::offers::{self, exits};
use temper_protocol_temper_dir::{ExitKind, Take};

#[expect(clippy::match_like_matches_macro, reason = "step code matches copy phases without the macro")]
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches the current copy link without a closure")]
pub fn view(
    forge: &forge::Domain,
    env: &Env<Limits>,
    holder: &documents::Task,
    root: u64,
    raw: Option<&[u8]>,
) -> Option<(Box<forge::CopyView>, Option<u64>)> {
    let task = holder.chip.number;
    let copy = forge.copy(task)?;
    let mut view = forge.copy_view(copy, holder.project, root, env.limits.forge.name_bytes)?;
    view.exits = read_exits(forge, holder.project);
    let mut asks = List::with_capacity(1);
    if let Some(ask) = ask(holder, raw) {
        asks.push(ask).expect("one hold on the holder");
    }
    let in_grace = if let Some(context) = forge.holding_task_context(task) { context.in_grace } else { false };
    let closed = in_grace
        || if let PhaseLine::Closing(_) | PhaseLine::Ended = holder.chip.phase {
            true
        } else if let Some(hold) = &holder.hold {
            if let PriorPhase::Closing(_) = hold.before { true } else { false }
        } else {
            false
        };
    let running = if let PhaseLine::Active(tasks::Active::Running { .. }) = holder.chip.phase { true } else { false };
    view.state = state(copy, closed, running, !asks.is_empty());
    view.asks = asks.into_boxed();
    let change = match copy.change {
        Some(link) => Some(link.task),
        None => None,
    };
    Some((Box::new(view), change))
}

fn read_exits(forge: &forge::Domain, project: u32) -> Box<[forge::CopyExitView]> {
    let Ok(catalogue) = offers::catalog(forge.home(project), forge.temper_in_force(project)) else {
        return Box::default();
    };
    let Ok(exits) = exits(&catalogue) else { return Box::default() };
    let mut view = List::with_capacity(u32::try_from(exits.len()).expect("bounded exits"));
    for exit in exits {
        let kind = match exit.kind {
            ExitKind::Landing => forge::CopyExitKind::Landing,
            ExitKind::Delegate => forge::CopyExitKind::Delegate,
        };
        let mut takes = List::with_capacity(4);
        for take in exit.takes {
            let take = match take {
                Take::Diff => forge::CopyExitTake::Diff,
                Take::Branch => forge::CopyExitTake::Branch,
                Take::Words => forge::CopyExitTake::Words,
                Take::Documents => forge::CopyExitTake::Documents,
            };
            takes.push(take).expect("one of four inputs");
        }
        view.push(forge::CopyExitView {
            name: exit.name,
            kind,
            headline: exit.headline,
            line: exit.line,
            takes: takes.into_boxed(),
        })
        .expect("one row per exit");
    }
    view.into_boxed()
}

#[must_use]
pub fn hold_words(facts: Option<&ApplicationFacts>) -> Option<&[u8]> {
    if let Some(ApplicationFacts::Task(task)) = facts {
        return task.hold_words.as_deref();
    }
    None
}

#[must_use]
pub fn ask(row: &documents::Task, raw: Option<&[u8]>) -> Option<forge::CopyAsk> {
    let hold = row.hold.as_ref()?;
    if hold.reason == tasks::Hold::Circle {
        return None;
    }
    let words = if let Some(raw) = raw {
        let text = bytes::utf8_replaced(raw);
        bytes::copy_of(bytes::utf8_prefix(&text, tasks::HOLD_WORDS))
    } else {
        hold.words.as_ref()?.bytes.clone()
    };
    Some(forge::CopyAsk { task: row.chip.number, revision: hold.revision, words })
}

#[must_use]
pub fn state(copy: &forge::CopyRecord, closed: bool, running: bool, asks: bool) -> forge::CopyState {
    use forge::CopyState;
    if closed {
        return CopyState::Closed;
    }
    if asks {
        return CopyState::AsksYou;
    }
    if running {
        return CopyState::Pairing;
    }
    let Some(change) = copy.change else { return CopyState::Paused };
    if !change.landed {
        return CopyState::Landing;
    }
    if let Some(forge::CopyDue::Replay { .. }) = copy.due {
        match copy.turn {
            Some(turn) if turn.start == copy.due => {}
            Some(_) | None => return CopyState::Landed,
        }
    }
    CopyState::Paused
}

#[cfg(test)]
mod tests;
