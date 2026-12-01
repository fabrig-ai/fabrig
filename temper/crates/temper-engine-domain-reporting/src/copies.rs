//! Copy reads join an admitted holder with its forge view (domain/copies/README.md, 6).
use alloc::boxed::Box;
use jig_domain_contract::parts::{PhaseLine, PriorPhase};
use jig_domain_core::{documents, reads::ApplicationFacts};
use jig_domain_core_vocabulary::{Model, tasks};
use skein_lib::{Decimal, Env, List, Writer, bytes};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_settings::work::WorkSettings;
use temper_engine_domain_ways::work::{
    change,
    offers::{self, exits},
};
use temper_protocol_temper_dir::{ExitKind, Take};

#[expect(clippy::match_like_matches_macro, reason = "step code matches copy phases without the macro")]
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches the current copy link without a closure")]
pub fn view(
    forge: &forge::Domain,
    settings: &WorkSettings,
    models: &[Model],
    env: &Env<Limits>,
    holder: &documents::Task,
    root: u64,
    raw: Option<&[u8]>,
) -> Option<(Box<forge::CopyView>, Option<u64>)> {
    let task = holder.chip.number;
    let copy = forge.copy(task)?;
    let mut view = forge.copy_view(copy, holder.project, root, env.limits.forge.name_bytes)?;
    view.exits = read_exits(forge, holder.project);
    if let Some(offer) = &mut view.offer
        && offer.way.is_none()
        && offer.prompt.is_none()
        && let Some(context) = forge.holding_context(task)
        && let Some(text) = legacy_change_text(context)
        && let Some(recorded) = change::read(
            temper_engine_domain_settings::work::policy(settings, forge, models, context, (task, None)),
            context,
            text,
            None,
            forge.charters().review,
        )
    {
        offer.prompt = Some(landing_waits(&recorded.way.landing));
    }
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
    let Ok(catalogue) = offers::catalog(forge.home(project), forge.temper_revision(project)) else {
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

#[must_use]
pub fn landing_waits(rule: &forge::change_way::WayRequirements) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    write_waits(rule, &mut measure);
    let mut out = Writer::new(measure.written());
    write_waits(rule, &mut out);
    out.finish()
}

fn write_waits(rule: &forge::change_way::WayRequirements, out: &mut Writer) {
    let mut separator = b"".as_slice();
    for (required, words) in [(rule.ci, b"lands after CI".as_slice()), (rule.up_to_date, b"once up to date")] {
        if required {
            out.put(separator).expect("measured waits");
            out.put(words).expect("measured waits");
            separator = b", ";
        }
    }
    for approval in &rule.approvals {
        out.put(separator).expect("measured waits");
        out.put(b"after ").expect("measured waits");
        out.put(Decimal::of(u64::from(approval.people)).as_bytes()).expect("measured waits");
        out.put(b" approvals").expect("measured waits");
        separator = b", ";
    }
    if separator.is_empty() {
        out.put(b"lands at once").expect("measured waits");
    }
}

fn legacy_change_text(holder: &tasks::RunContext) -> Option<&[u8]> {
    let recipe = change::offer_recipe(holder)?;
    change::change_text(&recipe.parameters, temper_engine_domain_ways::RECIPE_CHANGE)
}

#[cfg(test)]
mod tests;
