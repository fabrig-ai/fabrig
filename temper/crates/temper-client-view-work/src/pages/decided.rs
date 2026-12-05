//! The shared decided region (temper/docs/design/client/pages/home-decisions.md, 1).
use crate::{
    accounts::words::join,
    bindings::{self, Bindings},
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use skein_lib::Wall;
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    address::{Filter, InboxDetail},
    pages::{
        Act,
        decided::{DecisionLine, DecisionTask, Shown},
    },
};

fn region_heading(w: &Words, shown: &Shown, times: &mut Times) -> Box<[u8]> {
    times.next = [times.next, Some(shown.expires)].into_iter().flatten().min();
    w.say(
        if shown.more { Word::DecidedCountMore } else { Word::HomeDecidedCount },
        &[Hole::Number(u64::from(shown.showing))],
    )
}

pub(crate) fn main(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    project: Option<u32>,
    shown: &Shown,
    times: &mut Times,
) {
    let heading = region_heading(w, shown, times);
    b.open(Role::Region);
    b.name(&heading);
    b.open(Role::Slot);
    b.style(look::DECIDED_HEAD);
    if w.shell == Shell::Browser
        && let Address::Inbox { .. } = root.pages().address()
    {
        b.style(look::WORK_SECTION_HEAD);
    }
    text(b, Role::Heading { level: 2 }, &heading, None);
    if w.shell == Shell::Browser {
        let limits = w.say(Word::DecidedLimits, &[]);
        let act = if let Some(project) = project {
            Act::Decided(temper_client_domain::pages::decided::Act::Limits { project })
        } else {
            Act::Go { address: Address::Limits }
        };
        bindings::link(b, &limits, bindings.insert(act));
        b.text(Run::Plain, &limits);
        b.close();
    } else if let Some(project) = project {
        b.open(Role::Button);
        b.name(&w.say(Word::DecidedLimits, &[]));
        b.bind(bindings.insert(Act::Decided(temper_client_domain::pages::decided::Act::Limits { project })));
        b.close();
    } else {
        text(b, Role::Text, &w.say(Word::NeedsDecidedLifetime, &[]), None);
    }
    b.close();
    b.open(Role::Slot);
    b.style(look::DECIDED);
    let filter = root.pages().address().inbox_filter().unwrap_or(Filter::ALL);
    for row in &shown.rows {
        if w.shell == Shell::Browser {
            linked_row(b, w, bindings, row, times, filter);
            continue;
        }
        let name = if project.is_none() { Some(project_name(root, w, row.project)) } else { None };
        decision(
            b,
            w,
            bindings,
            row,
            times,
            name.as_deref(),
            root.pages().overturn_busy(),
            crate::shared::budgets(root),
        );
    }
    b.close();
    b.close();
}
pub(super) fn linked_row(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    row: &DecisionLine,
    times: &mut Times,
    filter: Filter,
) {
    let project = if filter.project.is_none() { Some(row.project) } else { None };
    let address = Address::InboxDetail { filter, detail: InboxDetail::Decided { number: row.number, project } };
    bindings::link(b, &row.question, bindings.insert(Act::Go { address }));
    b.style(look::DECISION_ROW);
    text(b, Role::Text, &times.say(w, TimeForm::Clock, row.at), Some(look::DECISION_TIME));
    b.open(Role::Slot);
    b.style(look::DECISION_WORDS);
    text(b, Role::Text, &row.question, Some(look::DECISION_QUESTION));
    text(b, Role::Text, &row.took, Some(look::DECISION_TOOK));
    b.close();
    let status = if row.overturned {
        Some((Word::DecisionRowOverturned, false))
    } else if let DecisionTask::Done(_) = row.state {
        Some((Word::DecisionRowLanded, true))
    } else {
        None
    };
    if let Some((word, landed)) = status {
        let words = w.say(word, &[]);
        b.open(Role::Text);
        b.style(look::DECISION_STATUS);
        if landed {
            b.style(look::DECISION_LANDED);
        }
        b.name(&words);
        b.text(Run::Plain, &words);
        b.close();
    }
    b.close();
}

/// The decision page uses the record's facts, without opening the task or a Needs card.
#[expect(clippy::too_many_arguments, reason = "the detail shares the view context and the address's fields")]
pub fn detail(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    filter: Filter,
    project: Option<u32>,
    number: u32,
) {
    let row = root.pages().decision_at(filter, project, number, times.now);
    let waiting = row.is_none() && root.pages().decision_waiting(filter, project, number, times.now);
    b.open(Role::Main);
    if waiting {
        b.state(State::Busy);
    }
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    b.style(look::TASKS_DETAIL);
    b.open(Role::Slot);
    b.style(look::TASKS_DETAIL_BODY);
    let kicker = if let Some(project) = filter.project {
        w.say(Word::NeedsProject, &[Hole::Name(project_name(root, w, project))])
    } else {
        w.say(Word::NeedsAcross, &[])
    };
    bindings::link(b, &kicker, bindings.insert(Act::Go { address: Address::Inbox { filter } }));
    b.style(look::WORK_KICKER);
    b.text(Run::Plain, &kicker);
    b.close();
    if let Some(row) = row {
        let expires = row.expires_at();
        times.next = [times.next, Some(expires)].into_iter().flatten().min();
        let task = w.say(Word::Task, &[Hole::Number(row.task)]);
        text(b, Role::Text, &w.say(Word::DecisionKind, &[Hole::Name(task)]), Some(look::DECISION_DETAIL_KIND));
        text(b, Role::Heading { level: 1 }, &row.question, Some(look::TASKS_DETAIL_TITLE));
        facts(b, root, w, bindings, times, filter, &row);
        if row.overturned {
            text(b, Role::Status, &w.say(Word::DecisionOverturned, &[]), Some(look::WORK_BYLINE));
        } else if can_overturn(&row) {
            b.open(Role::Slot);
            b.style(look::DECISION_ACT);
            overturn(b, w, bindings, &row, root.pages().overturn_busy(), look::HOME_SMALL);
            text(b, Role::Text, &w.say(Word::DecisionOverturnNote, &[]), None);
            b.close();
        }
    } else {
        let word = if waiting { Word::DecisionReading } else { Word::DecisionUnavailable };
        text(b, Role::Status, &w.say(word, &[]), Some(look::WORK_BYLINE));
    }
    b.close();
    b.close();
}

fn facts(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    filter: Filter,
    row: &DecisionLine,
) {
    b.open(Role::Group);
    b.style(look::TASKS_DETAIL_FACTS);
    fact(b, w, Word::DecisionTook, &row.took);
    if let Some(task) = row.goal {
        let name = match &row.goal_title {
            Some(title) => crate::common::chat::row_title(title),
            None => w.say(Word::PublicGoal, &[Hole::Name(skein_lib::Decimal::of(task).as_bytes().into())]),
        };
        fact_label(b, w, Word::DecisionStarted);
        super::ask::link(b, bindings, &name, Address::Task { task });
        b.close();
    }
    let asker = asker_title(w, row);
    let asker = if filter.project.is_some() {
        asker
    } else {
        join(&[&project_name(root, w, row.project), &w.say(Word::ToolSeparator, &[]), &asker])
    };
    fact(b, w, Word::TasksAskedBy, &asker);
    fact(b, w, Word::DecisionWhen, &detail_time(w, times, row.at));
    if let DecisionTask::Done(at) = row.state {
        fact(b, w, Word::Landed, &detail_time(w, times, at));
    }
    if let Some(reach) = &row.reach
        && let Some(value) = crate::shared::allowed_value(w, reach, crate::shared::budgets(root))
    {
        fact_label(b, w, Word::DecisionAllowed);
        b.style(look::DECISION_FACT_WIDE);
        text(b, Role::Text, &value, None);
        b.close();
    }
    b.close();
}

fn detail_time(w: &Words, times: &mut Times, at: Wall) -> Box<[u8]> {
    let clock = times.say(w, TimeForm::Clock, at);
    if w.calendar_day(at) == w.calendar_day(times.now) {
        w.say(Word::DecisionToday, &[Hole::Name(clock)])
    } else {
        clock
    }
}

fn fact(b: &mut Builder, w: &Words, label: Word, value: &[u8]) {
    fact_label(b, w, label);
    text(b, Role::Text, value, None);
    b.close();
}

fn fact_label(b: &mut Builder, w: &Words, label: Word) {
    b.open(Role::Paragraph);
    b.style(look::TASKS_FACT);
    text(b, Role::Text, &w.say(label, &[]), Some(look::TASKS_FACT_LABEL));
}

fn project_name(root: &Domain, w: &Words, project: u32) -> Box<[u8]> {
    match super::project_name(root.pages().me(root.client()), project) {
        Some(name) => name,
        None => w.say(Word::Project, &[Hole::Number(u64::from(project))]),
    }
}

fn asker_title(w: &Words, row: &DecisionLine) -> Box<[u8]> {
    let fallback = w.say(Word::Task, &[Hole::Number(row.task)]);
    let title = crate::common::chat::row_title(row.title.as_deref().unwrap_or(&fallback));
    match &row.milestone {
        Some(milestone) => {
            let milestone = crate::common::chat::row_title(milestone);
            join(&[&milestone, " › ".as_bytes(), &title])
        }
        None => title,
    }
}

#[expect(clippy::too_many_arguments, reason = "a decision row keeps its view context and budget visibility")]
pub(crate) fn decision(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    row: &DecisionLine,
    times: &mut Times,
    name: Option<&[u8]>,
    busy: bool,
    budgets: jig_client::contract::Budgets,
) {
    b.open(Role::Slot);
    b.style(look::DECISION);
    if row.overturned {
        b.style(look::DECISION_OVERTURNED);
    }
    b.open(Role::Paragraph);
    let title = asker_title(w, row);
    let at = times.say(w, TimeForm::Clock, row.at);
    let title = join(&[&title, &w.say(Word::ToolSeparator, &[]), &at]);
    let title = match name {
        Some(name) => join(&[name, &w.say(Word::ToolSeparator, &[]), &title]),
        None => title,
    };
    text(b, Role::Text, &title, None);
    b.text(Run::Plain, b" ");
    text(b, Role::Text, &row.question, None);
    b.text(Run::Plain, b" ");
    text(b, Role::Text, &row.took, Some(look::DECISION_TOOK));
    if let Some(goal) = row.goal {
        b.text(Run::Plain, b" ");
        let number = skein_lib::Decimal::of(goal);
        let label = skein_lib::bytes::concat(&[&w.say(Word::ChatRowGoal, &[]), number.as_bytes()]);
        text(b, Role::Text, &label, None);
    }
    if let Some(reach) = &row.reach
        && let Some(allowed) = crate::shared::allowed(w, reach, budgets)
    {
        b.text(Run::Plain, b" ");
        text(b, Role::Text, &allowed, Some(look::DECISION_ALLOWED));
    }
    let late = match row.state {
        DecisionTask::Done(at) => {
            Some(w.say(Word::HomeDecisionLanded, &[Hole::Name(times.say(w, TimeForm::Clock, at))]))
        }
        DecisionTask::Ended(at) => {
            Some(w.say(Word::HomeDecisionEnded, &[Hole::Name(times.say(w, TimeForm::Clock, at))]))
        }
        DecisionTask::Live => {
            if row.overturned {
                Some(w.say(Word::HomeDecisionOverturned, &[]))
            } else {
                None
            }
        }
        DecisionTask::Unknown => None,
    };
    if let Some(late) = late {
        b.text(Run::Plain, b" ");
        b.open(Role::Text);
        b.style(look::DECISION_LATE);
        match row.state {
            DecisionTask::Done(_) => b.style(look::DECISION_LANDED),
            DecisionTask::Ended(_) | DecisionTask::Live | DecisionTask::Unknown => {}
        }
        b.name(&late);
        b.text(Run::Plain, &late);
        b.close();
    }
    overturn(b, w, bindings, row, busy, look::HOME_SMALL);
    b.close();
    b.close();
}
fn can_overturn(row: &DecisionLine) -> bool {
    row.state == DecisionTask::Live && !row.overturned
}
fn overturn(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    row: &DecisionLine,
    busy: bool,
    style: skein_ui::Style,
) {
    if can_overturn(row) {
        button(
            b,
            bindings,
            &w.say(Word::Overturn, &[]),
            Act::Decided(temper_client_domain::pages::decided::Act::Overturn {
                project: row.project,
                number: row.number,
            }),
            style,
            busy,
        );
    }
}
fn text(b: &mut Builder, role: Role, words: &[u8], style: Option<skein_ui::Style>) {
    b.open(role);
    if let Some(style) = style {
        b.style(style);
    }
    b.name(words);
    b.text(Run::Plain, words);
    b.close();
}
fn button(b: &mut Builder, bindings: &mut Bindings, label: &[u8], act: Act, style: skein_ui::Style, disabled: bool) {
    b.open(Role::Button);
    b.style(style);
    b.name(label);
    if disabled {
        b.state(State::Disabled);
    }
    b.bind(bindings.insert(act));
    b.close();
}
