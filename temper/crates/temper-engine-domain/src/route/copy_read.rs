//! A holder's readable copy (temper/docs/design/domain/copies/README.md, 6; offers.md, 7).
use super::{Decision, Delivery, Domain, Limits, Work, emit, forge, people, tasks};
use alloc::boxed::Box;
use jig_domain_contract::parts::{PhaseLine, PriorPhase};
use jig_domain_core::{
    self as core, documents,
    reads::{Answer, ApplicationFacts, Reader},
};
use jig_domain_core_vocabulary::views::End;
use skein_lib::{Decimal, Env, List, ReplyTo, Token, Writer, bytes};
use temper_engine_domain_ways::work::{change, offers::exits};
use temper_protocol_temper_dir::{ExitKind, Take};

#[derive(Debug, Hash)]
pub(super) enum Destination {
    Copy(Token),
    Details { reply: Token, details: Box<crate::TaskDetails> },
    Panel { watcher: Token, connector: u16, subject: Token },
}

#[derive(Debug, Hash)]
pub(crate) struct Pending {
    to: Destination,
    party: u64,
    scope: people::ApplicationScope,
    task: u64,
    holder: Option<Box<forge::CopyView>>,
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: Option<u64>,
    scope: people::ApplicationScope,
    task: u64,
    to: Destination,
) {
    let Some(party) = party else { return deliver(domain, env, decision, to, Err(End::NotAllowed)) };
    issue(domain, env, decision, Pending { to, party, scope, task, holder: None });
}

fn issue(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, pending: Pending) {
    if domain.copy_reads.len() == domain.copy_reads.capacity() {
        return deliver(domain, env, decision, pending.to, Err(End::Gone));
    }
    let token = domain.fresh_part();
    let reader = Reader::Application { reply: ReplyTo::new(token), party: pending.party };
    let read = core::reads::Read::Task { task: pending.task };
    domain.copy_reads.insert(token, pending).expect("bounded copy reads");
    domain.work.push(Work::Engine(core::Event::Party(core::engine::party::In::Read { reader, read })));
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    pending: Pending,
    answer: Answer,
    facts: Option<Box<ApplicationFacts>>,
) {
    if let Some(mut view) = pending.holder {
        if let Answer::Document(document) = answer
            && let documents::Document::Task(row) = document.as_ref()
            && let people::ApplicationScope::Project(project) = pending.scope
            && row.project == project
            && let Some(ask) = ask(row, hold_words(facts.as_deref()))
        {
            let mut asks = List::with_capacity(2);
            for previous in view.asks {
                asks.push(previous).expect("at most one holder ask");
            }
            asks.push(ask).expect("one linked change ask");
            view.asks = asks.into_boxed();
            if view.state != forge::CopyState::Closed {
                view.state = forge::CopyState::AsksYou;
            }
        }
        return deliver(domain, env, decision, pending.to, Ok(Some(view)));
    }
    let Answer::Document(document) = answer else {
        let why = if let Answer::None(_) = answer
            && domain.forge.copy(pending.task).is_some()
        {
            End::NotAllowed
        } else {
            End::Gone
        };
        return deliver(domain, env, decision, pending.to, Err(why));
    };
    let documents::Document::Task(row) = document.as_ref() else { unreachable!("task read returns a task") };
    match pending.scope {
        people::ApplicationScope::Project(project) if project == row.project => {}
        people::ApplicationScope::Deployment => {}
        people::ApplicationScope::Own | people::ApplicationScope::Project(_) => {
            return deliver(domain, env, decision, pending.to, Err(End::NotAllowed));
        }
    }
    let Some(ApplicationFacts::Task(facts)) = facts.as_deref() else {
        return deliver(domain, env, decision, pending.to, Err(End::Gone));
    };
    let Some(root) = facts.root else { return deliver(domain, env, decision, pending.to, Err(End::Gone)) };
    let Some((view, change)) = view(domain, env, row, root, facts.hold_words.as_deref()) else {
        return deliver(domain, env, decision, pending.to, Ok(None));
    };
    if let Some(task) = change {
        issue(
            domain,
            env,
            decision,
            Pending { task, scope: people::ApplicationScope::Project(row.project), holder: Some(view), ..pending },
        );
    } else {
        deliver(domain, env, decision, pending.to, Ok(Some(view)));
    }
}

fn deliver(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: Destination,
    result: Result<Option<Box<forge::CopyView>>, End>,
) {
    match to {
        Destination::Copy(reply) => emit(
            decision,
            &env.limits,
            Delivery::ForgeRead {
                reply: ReplyTo::new(reply),
                answer: crate::ForgeReadAnswer::Copy(result.ok().flatten()),
            },
        ),
        Destination::Details { reply, mut details } => {
            details.copy = result.ok().flatten();
            emit(
                decision,
                &env.limits,
                Delivery::ForgeRead {
                    reply: ReplyTo::new(reply),
                    answer: crate::ForgeReadAnswer::TaskDetails(details),
                },
            );
        }
        Destination::Panel { watcher, connector, subject } => {
            let document = match result {
                Ok(copy) => Ok(forge::Document::Copy(copy)),
                Err(why) => Err(why),
            };
            super::panels::completed(domain, env, decision, watcher, connector, subject, document);
        }
    }
}

#[expect(clippy::match_like_matches_macro, reason = "step code matches copy phases without the macro")]
fn view(
    domain: &Domain,
    env: &Env<Limits>,
    holder: &documents::Task,
    root: u64,
    raw: Option<&[u8]>,
) -> Option<(Box<forge::CopyView>, Option<u64>)> {
    let task = holder.chip.number;
    let copy = domain.forge.copy(task)?;
    let mut view = domain.forge.copy_view(copy, holder.project, root, env.limits.forge.name_bytes)?;
    view.exits = read_exits(domain, holder.project);
    if let Some(offer) = &mut view.offer
        && offer.way.is_none()
        && offer.prompt.is_none()
        && let Some(context) = domain.forge.holding_context(task)
        && let Some(text) = super::land_offer::legacy_change_text(context)
        && let Some(recorded) = change::read(
            super::work_settings::policy(domain, context, (task, None)),
            context,
            text,
            None,
            domain.forge.charters().review,
        )
    {
        offer.prompt = Some(landing_waits(&recorded.way.landing));
    }
    let mut asks = List::with_capacity(1);
    if let Some(ask) = ask(holder, raw) {
        asks.push(ask).expect("one hold on the holder");
    }
    let closed = if let PhaseLine::Closing(_) | PhaseLine::Ended = holder.chip.phase {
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

fn read_exits(domain: &Domain, project: u32) -> Box<[forge::CopyExitView]> {
    let Ok(catalogue) = super::work::catalog(domain, project) else { return Box::default() };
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

fn hold_words(facts: Option<&ApplicationFacts>) -> Option<&[u8]> {
    if let Some(ApplicationFacts::Task(task)) = facts {
        return task.hold_words.as_deref();
    }
    None
}

fn ask(row: &documents::Task, raw: Option<&[u8]>) -> Option<forge::CopyAsk> {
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

fn state(copy: &forge::CopyRecord, closed: bool, running: bool, asks: bool) -> forge::CopyState {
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

fn landing_waits(rule: &forge::change_way::WayRequirements) -> Box<[u8]> {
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

#[cfg(test)]
mod tests;
