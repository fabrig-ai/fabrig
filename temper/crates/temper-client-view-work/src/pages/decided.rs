//! The shared decided region (temper/docs/design/client/pages/README.md, Decided for you).
use crate::{
    bindings::Bindings,
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Domain,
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
    text(b, Role::Heading { level: 2 }, &heading, None);
    if let Some(project) = project {
        b.open(Role::Button);
        b.name(&w.say(Word::AwayLimits, &[]));
        b.bind(bindings.insert(Act::Away(temper_client_domain::pages::away::Act::Limits { project })));
        b.close();
    } else {
        text(b, Role::Text, &w.say(Word::NeedsDecidedLifetime, &[]), None);
    }
    b.close();
    b.open(Role::Slot);
    b.style(look::DECIDED);
    for row in &shown.rows {
        let name = if project.is_none() {
            Some(
                super::project_name(root.pages().me(root.client()), row.project)
                    .unwrap_or(w.say(Word::Project, &[Hole::Number(u64::from(row.project))])),
            )
        } else {
            None
        };
        decision(b, Some(root), w, bindings, row, times, name.as_deref(), root.pages().overturn_busy());
    }
    b.close();
    b.close();
}
/// Home's newest three, from the same rows and expiry as the full region.
pub(crate) fn home(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
    shown: &Shown,
    times: &mut Times,
) {
    let heading = region_heading(w, shown, times);
    b.open(Role::Region);
    b.name(&heading);
    super::home::section_head(
        b,
        w,
        bindings,
        &heading,
        Some((&w.say(Word::HomeAllDecided, &[]), super::home::inbox_address(project))),
        None,
    );
    b.open(Role::Slot);
    b.style(look::HOME_DECIDED);
    for row in shown.rows.iter().skip(shown.rows.len().saturating_sub(3)) {
        home_line(b, root, w, bindings, row, times);
    }
    b.close();
    b.close();
}

fn home_line(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    row: &DecisionLine,
    times: &mut Times,
) {
    let browser = w.shell == Shell::Browser;
    let at = times.say(w, TimeForm::Clock, row.at);
    let fallback = w.say(Word::Task, &[Hole::Number(row.task)]);
    let title = crate::common::chat::row_title(row.milestone.as_deref().or(row.title.as_deref()).unwrap_or(&fallback));
    b.open(if browser { Role::Slot } else { Role::Paragraph });
    b.style(look::HOME_DECIDED_LINE);
    if !browser {
        b.state(State::InlineActs);
    }
    if row.overturned {
        b.style(look::DECISION_OVERTURNED);
    }
    if browser {
        b.open(Role::Disclosure);
        b.open(Role::Text);
        b.state(State::ShownFolded);
    }
    text(b, Role::Text, &at, Some(look::HOME_LINE_AGE));
    if !browser {
        b.text(Run::Plain, b" ");
    }
    b.open(Role::Text);
    text(b, Role::Text, super::home::first_sentence(&row.took), Some(look::DECISION_TOOK));
    if let Some(title) = row.goal_title.as_deref()
        && row.goal.is_some()
    {
        let goal = skein_lib::bytes::concat(&[b": ", title]);
        text(b, Role::Text, &goal, Some(look::HOME_DECIDED_GOAL_TITLE));
    }
    let work = skein_lib::bytes::concat(&[&w.say(Word::ToolSeparator, &[]), &title]);
    text(b, Role::Text, &work, Some(look::HOME_DECIDED_WORK));
    b.close();
    if browser {
        b.close();
    }
    home_detail(b, root, w, row, times);
    if browser {
        b.close();
    } else if can_overturn(row) {
        b.text(Run::Plain, b" ");
    }
    overturn(b, w, bindings, row, root.pages().overturn_busy(), look::HOME_QUIET);
    b.close();
}

fn home_detail(b: &mut Builder, root: &Domain, w: &Words, row: &DecisionLine, times: &mut Times) {
    let browser = w.shell == Shell::Browser;
    if browser {
        b.open(Role::Paragraph);
        b.style(look::HOME_LINE_DETAIL);
    }
    if !browser {
        b.text(Run::Plain, b" ");
    }
    b.text(Run::Plain, &row.question);
    if let Some(reach) = &row.reach {
        let allowed = crate::shared::allowed(w, reach, root.forge().classes(row.project));
        if !allowed.is_empty() {
            b.text(Run::Plain, b" ");
            b.text(Run::Plain, &allowed);
        }
    }
    let end = match row.state {
        DecisionTask::Done(at) => Some((Word::HomeDecisionWorkLanded, at)),
        DecisionTask::Ended(at) => Some((Word::HomeDecisionWorkEnded, at)),
        DecisionTask::Live | DecisionTask::Unknown => None,
    };
    if let Some((word, at)) = end {
        b.text(Run::Plain, b" ");
        b.text(Run::Plain, &w.say(word, &[Hole::Name(times.say(w, TimeForm::Clock, at))]));
    } else if row.overturned {
        b.text(Run::Plain, b" ");
        b.text(Run::Plain, &w.say(Word::HomeDecisionAskedAgain, &[]));
    }
    if browser {
        b.close();
    }
}

#[expect(clippy::too_many_arguments, reason = "shared rows carry optional live facts and a project label")]
pub(crate) fn decision(
    b: &mut Builder,
    root: Option<&Domain>,
    w: &Words,
    bindings: &mut Bindings,
    row: &DecisionLine,
    times: &mut Times,
    name: Option<&[u8]>,
    busy: bool,
) {
    b.open(Role::Slot);
    b.style(look::DECISION);
    if row.overturned {
        b.style(look::DECISION_OVERTURNED);
    }
    b.open(if w.shell == Shell::Terminal { Role::Paragraph } else { Role::Slot });
    let fallback = w.say(Word::Task, &[Hole::Number(row.task)]);
    let title = crate::common::chat::row_title(row.title.as_deref().unwrap_or(&fallback));
    let at = times.say(w, TimeForm::Clock, row.at);
    let title = match &row.milestone {
        Some(milestone) => {
            let milestone = crate::common::chat::row_title(milestone);
            crate::accounts::words::join(&[&milestone, " › ".as_bytes(), &title])
        }
        None => title,
    };
    let title = crate::accounts::words::join(&[&title, &w.say(Word::ToolSeparator, &[]), &at]);
    let title = match name {
        Some(name) => crate::accounts::words::join(&[name, &w.say(Word::ToolSeparator, &[]), &title]),
        None => title,
    };
    text(b, Role::Text, &title, None);
    if w.shell == Shell::Terminal {
        b.text(Run::Plain, b" ");
    }
    text(b, Role::Text, &row.question, None);
    if w.shell == Shell::Terminal {
        b.text(Run::Plain, b" ");
    }
    text(b, Role::Text, &row.took, Some(look::DECISION_TOOK));
    if let Some(goal) = row.goal {
        if w.shell == Shell::Terminal {
            b.text(Run::Plain, b" ");
        }
        let number = skein_lib::Decimal::of(goal);
        let label = skein_lib::bytes::concat(&[&w.say(Word::ChatRowGoal, &[]), number.as_bytes()]);
        text(b, Role::Text, &label, None);
    }
    if let Some(reach) = &row.reach
        && let Some(root) = root
    {
        let allowed = crate::shared::allowed(w, reach, root.forge().classes(row.project));
        if !allowed.is_empty() {
            if w.shell == Shell::Terminal {
                b.text(Run::Plain, b" ");
            }
            text(b, Role::Text, &allowed, Some(look::DECISION_ALLOWED));
        }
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
    if w.shell == Shell::Browser {
        b.close();
    }
    if let Some(late) = late {
        if w.shell == Shell::Terminal {
            b.text(Run::Plain, b" ");
        }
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
    if w.shell == Shell::Terminal {
        b.close();
    }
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
            Act::Away(temper_client_domain::pages::away::Act::Overturn { project: row.project, number: row.number }),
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
