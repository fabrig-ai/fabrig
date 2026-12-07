//! Cards on All projects (temper/docs/design/client/pages/home-across-projects.md, 1).

use super::{ask, follow_need};
use crate::{
    bindings::Bindings,
    look,
    words::{Shell, Times, Word, Words},
};
use jig_client::contract::ReadValue;
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    address::Filter,
    pages::{Act, findings, needs},
};

pub fn cards(
    b: &mut Builder,
    root: &Domain,
    needs: &[needs::Need<'_>],
    across: bool,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
) {
    let mut open = skein_lib::List::with_capacity(u32::try_from(needs.len()).expect("bounded needs"));
    for need in needs {
        open.push(findings::Need::Existing(*need)).expect("bounded needs");
    }
    all(b, root, open.as_slice(), across, w, bindings, times);
}
#[expect(
    clippy::too_many_arguments,
    reason = "card placement shares question acts and reasons with groups and keeps the first approval's context"
)]
fn existing(
    b: &mut Builder,
    root: &Domain,
    needs: &[needs::Need<'_>],
    across: bool,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    own_reason: bool,
    first: bool,
) {
    let budgets = crate::shared::budgets(root);
    for need in needs {
        if !needs::ready(root, *need) {
            continue;
        }
        let group = root.pages().needs().findings().group(findings::Need::Existing(*need));
        b.open(Role::Slot);
        b.style(look::NEED_CARD);
        if let Some(group) = &group {
            b.style(look::GROUP_CARD);
            b.open(Role::Paragraph);
            b.style(look::NEED_FROM);
            super::findings::group_from(b, root, group, w, times, across);
            if root.pages().needs().need_later(*need) {
                b.text(Run::Plain, &w.say(Word::NeedsLaterMeta, &[]));
            }
            b.close();
        } else {
            from(b, root, *need, across, w, bindings, times);
        }
        let question = match need {
            needs::Need::Card(card) => ask::question(&ask::read(card, w, budgets), w),
            needs::Need::Approval(_) | needs::Need::Follow { .. } | needs::Need::Stock(_) => {
                Some(super::home::need_words(root, need, w, budgets).1)
            }
        };
        if let Some(question) = question {
            ask::text(b, Role::Paragraph, &question, look::ASK_QUESTION);
        }
        if let needs::Need::Card(card) = need {
            if let Some(ReadValue::Escalation(held)) = &card.page {
                task_words(b, &held.task.spec.specification.words, held.task.chip.title.bytes(), w);
            } else if let Some(ReadValue::PersonTask(task)) = &card.page
                && crate::common::ask::person_in_words(card).is_none()
            {
                task_words(b, &task.spec.specification.words, task.task.title.bytes(), w);
            }
        }
        super::needs::path_line(b, root, w, *need);
        if let needs::Need::Card(card) = need
            && let Some(outcome) = root.pages().needs().refused(card.object)
        {
            crate::confirm::answer_refusal(b, w, outcome);
        }
        if let Some(group) = &group {
            super::findings::group_rows(b, group, w, bindings, times);
            if let needs::Need::Card(card) = need {
                super::findings::group_context(b, &ask::read(card, w, budgets));
            }
        }
        if group.is_none() {
            super::findings::group_refused(b, root, w, findings::Need::Existing(*need));
        }
        match need {
            needs::Need::Card(card) => {
                if own_reason {
                    super::needs::why_line(b, root, w, needs::Need::Card(card));
                }
            }
            needs::Need::Approval(row) => super::approval::size(b, row, w),
            needs::Need::Follow { row, .. } => {
                if first {
                    follow_need::context(b, row, w);
                }
            }
            needs::Need::Stock(row) => {
                if first {
                    super::stock_need::context(b, root, row, w);
                }
            }
        }
        if first && let needs::Need::Approval(row) = need {
            for line in &super::approval::sentences(row, super::approval::viewer(root), w) {
                ask::text(b, Role::Paragraph, line, look::ASK_CONTEXT);
            }
        }
        b.open(Role::Slot);
        b.style(look::NEED_ACTS);
        let detail = if let needs::Need::Stock(_) = need {
            None
        } else {
            detail_address(root, across, findings::Need::Existing(*need))
        };
        existing_acts(b, root, *need, w, bindings, detail.as_ref(), group.is_some());
        b.close();
        if w.shell == Shell::Browser
            && let Some(address) = detail
        {
            super::needs::link(b, bindings, &w.say(Word::HomeCardMore, &[]), address, look::NEED_MORE);
        }
        if let needs::Need::Card(card) = need {
            ask::held_output(b, card, w, bindings);
        }
        b.close();
    }
}

fn task_words(b: &mut Builder, text: &jig_client::contract::DocumentText, title: &[u8], w: &Words) {
    let body = crate::shared::after_title(text, title);
    if !body.is_empty() || text.cut {
        b.open(Role::Slot);
        b.style(look::ASK_CONTEXT);
        crate::cards::specification_words(b, text, body, w);
        b.close();
    }
}

fn existing_acts(
    b: &mut Builder,
    root: &Domain,
    need: needs::Need<'_>,
    w: &Words,
    bindings: &mut Bindings,
    detail: Option<&Address>,
    group: bool,
) {
    match &need {
        needs::Need::Card(card) => {
            let mut asked = ask::read(card, w, crate::shared::budgets(root));
            ask::primary_first(&mut asked);
            if card.key.is_some() || card.outcome.is_some() {
                crate::confirm::card_controls(b, root, card, w, bindings);
            } else {
                match asked.kind {
                    ask::Kind::Question => super::needs::choices(b, &asked, w, bindings),
                    ask::Kind::Words
                    | ask::Kind::Proposal
                    | ask::Kind::Held
                    | ask::Kind::Funds { .. }
                    | ask::Kind::PersonTask => {
                        crate::confirm::needs_controls(b, root, card, w, bindings);
                    }
                }
                match asked.kind {
                    ask::Kind::PersonTask => person_task(b, asked.source, w, bindings),
                    ask::Kind::Question => tell(
                        b,
                        &need,
                        w,
                        bindings,
                        match &asked.parsed {
                            Some(parsed) => parsed.choices.is_empty(),
                            None => true,
                        },
                        detail,
                        group,
                    ),
                    ask::Kind::Words | ask::Kind::Proposal | ask::Kind::Held | ask::Kind::Funds { .. } => {}
                }
            }
        }
        needs::Need::Approval(row) => {
            review(b, row, w);
            tell(b, &need, w, bindings, false, detail, group);
        }
        needs::Need::Follow { row, .. } => follow_need::acts(b, row, w, bindings),
        needs::Need::Stock(row) => super::stock_need::open(b, row, w, bindings),
    }
}

fn can_review(row: &temper_client_domain::forge::approvals::Row) -> bool {
    row.yours == temper_client_domain::forge::approvals::Yours::Counts && skein_ui::markdown::safe_url(&row.address)
}

fn review(b: &mut Builder, row: &temper_client_domain::forge::approvals::Row, w: &Words) {
    if can_review(row) {
        let label = super::approval::review_words(row, w);
        b.open(Role::Link);
        b.style(look::RECOMMENDED);
        b.name(&label);
        b.external(&row.address);
        b.text(Run::Plain, &label);
        b.close();
    }
}

fn person_task(b: &mut Builder, source: Option<u64>, w: &Words, bindings: &mut Bindings) {
    if let Some(task) = source {
        ask::button(
            b,
            bindings,
            &w.say(Word::HomeOpen, &[]),
            Act::Go { address: Address::Task { task } },
            look::RECOMMENDED,
        );
    }
}
pub(super) fn detail_address(root: &Domain, across: bool, need: findings::Need<'_>) -> Option<Address> {
    let project = if across { None } else { root.pages().project() };
    super::needs::address(Filter { project, ..Filter::ALL }, need)
}

fn tell(
    b: &mut Builder,
    need: &needs::Need<'_>,
    w: &Words,
    bindings: &mut Bindings,
    primary: bool,
    detail: Option<&Address>,
    group: bool,
) {
    let label = w.say(Word::HomeCardTell, &[]);
    let style = if primary { look::RECOMMENDED } else { look::ASK_QUIET };
    if w.shell == Shell::Browser
        && let Some(address) = detail
    {
        super::needs::link(b, bindings, &label, address.clone(), style);
    } else {
        let Some(object) = need.object() else { return };
        let act = Act::Needs(needs::Act::Open { object });
        if group {
            crate::bindings::link(b, &label, bindings.insert(act));
            b.style(style);
            b.text(Run::Plain, &label);
            b.close();
        } else {
            ask::button(b, bindings, &label, act, style);
        }
    }
}

fn from(
    b: &mut Builder,
    root: &Domain,
    need: needs::Need<'_>,
    across: bool,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
) {
    let (title, source, project, when) = match need {
        needs::Need::Card(card) => {
            let budgets = crate::shared::budgets(root);
            let asked = ask::read(card, w, budgets);
            (asked.title, asked.source, card.project, ask::need_when(card, w, times, budgets))
        }
        needs::Need::Approval(row) => {
            (row.title.clone(), Some(row.task), Some(row.project), super::approval::when(row, w, times))
        }
        needs::Need::Follow { row, .. } => {
            (row.title.clone(), row.task, Some(row.project), follow_need::when(row, w, times))
        }
        needs::Need::Stock(row) => {
            super::stock_need::from(b, root, row, w, times);
            return;
        }
    };
    b.open(Role::Paragraph);
    b.style(look::NEED_FROM);
    if across
        && let Some(project) = project
        && let Some(name) = super::project_name(root.pages().me(root.client()), project)
    {
        ask::text(b, Role::Text, &name, look::CHIP);
        b.text(Run::Plain, b" ");
    }
    ask::from_title(b, need, &title, source, bindings, true);
    b.text(Run::Plain, &w.say(Word::ToolSeparator, &[]));
    b.text(Run::Plain, &when);
    if root.pages().needs().need_later(need) {
        b.text(Run::Plain, &w.say(Word::NeedsLaterMeta, &[]));
    }
    b.close();
}

/// Both wide Homes close with the same question field (client/pages/README.md).
pub(crate) fn ask_line(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings) {
    if w.shell == Shell::Terminal {
        return;
    }
    b.open(Role::Slot);
    b.style(look::ASK_LINE);
    b.open(Role::TextField);
    b.name(&w.say(Word::AskTitle, &[]));
    b.placeholder(&w.say(Word::HomeAskPlaceholder, &[]));
    b.value(root.pages().ask_line(), temper_client_domain::pages::shown(root.pages()));
    b.state(State::SubmitsOnEnter);
    b.bind(bindings.insert(Act::AskLine { words: root.pages().ask_line().into() }));
    b.close();
    ask::button(
        b,
        bindings,
        &w.say(Word::HomeAsk, &[]),
        Act::AskWith { words: root.pages().ask_line().into() },
        look::ASK_QUIET,
    );
    b.close();
}

/// The first three open cards, with a shared reason only when every drawn reason agrees.
pub(crate) fn all(
    b: &mut Builder,
    root: &Domain,
    open: &[findings::Need<'_>],
    across: bool,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
) {
    // Home previews read cards only; Needs you also lists unread rows.
    let mut cards = skein_lib::List::with_capacity(u32::try_from(open.len()).expect("bounded needs"));
    for need in open {
        match need {
            findings::Need::Existing(_) | findings::Need::Finding(_) => cards.push(*need).expect("cards fit"),
            findings::Need::Row(_) => {}
        }
    }
    let open = cards.as_slice();
    let mut drawn = skein_lib::List::with_capacity(3);
    for need in open.iter().take(3) {
        if need.ready(root) {
            drawn.push(*need).expect("three cards");
        }
    }
    let mut shared = match drawn.get(0) {
        Some(need) if drawn.len() >= 2 => findings::why(root, *need),
        Some(_) | None => None,
    };
    for need in &drawn {
        if findings::why(root, *need) != shared {
            shared = None;
        }
    }
    for (index, need) in drawn.iter().enumerate() {
        match need {
            findings::Need::Existing(need) => {
                existing(b, root, &[*need], across, w, bindings, times, shared.is_none(), index == 0);
            }
            findings::Need::Finding(card) => {
                super::findings::preview(b, root, card, w, bindings, times, across, shared.is_none());
            }
            findings::Need::Row(_) => {}
        }
    }
    more(b, root, open, across, w, bindings, times);
    if let Some(why) = shared
        && let Some(line) = crate::shared::why_words(root, w, &why, true)
    {
        ask::text(b, Role::Paragraph, &line, look::WHY);
    }
}
fn more(
    b: &mut Builder,
    root: &Domain,
    open: &[findings::Need<'_>],
    across: bool,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
) {
    let more = open.len().saturating_sub(3);
    if more == 0 {
        return;
    }
    b.open(Role::Paragraph);
    b.style(look::HOME_MORE);
    more_link(b, root, across, w, bindings, more);
    if more == 1
        && let Some(need) = open.get(3)
    {
        b.text(Run::Plain, if w.shell == Shell::Terminal { b": " } else { b" " });
        match need {
            findings::Need::Row(_) => {}
            findings::Need::Finding(card) => {
                super::findings::severity(b, w, card.row.severity.clone());
                b.text(Run::Plain, &super::findings::short(card, w, times, true));
            }
            findings::Need::Existing(need) => {
                if let Some(group) = root.pages().needs().findings().group(findings::Need::Existing(*need)) {
                    super::findings::group_short(b, &group, w, times);
                    b.close();
                    return;
                }
                let budgets = crate::shared::budgets(root);
                let (_, short, _) = super::home::need_words(root, need, w, budgets);
                b.text(Run::Plain, &short);
                b.text(Run::Plain, &w.say(Word::ToolSeparator, &[]));
                let when = match need {
                    needs::Need::Card(card) => ask::need_when(card, w, times, budgets),
                    needs::Need::Approval(row) => super::approval::when(row, w, times),
                    needs::Need::Follow { row, .. } => follow_need::when(row, w, times),
                    needs::Need::Stock(row) => super::stock_need::when(row, w, times),
                };
                b.text(Run::Plain, &when);
            }
        }
    }
    b.close();
}

fn more_link(b: &mut Builder, root: &Domain, across: bool, w: &Words, bindings: &mut Bindings, more: usize) {
    let label = if more == 1 {
        w.say(Word::HomeCardsOneMore, &[])
    } else if let Some(number) = super::home::number_word(u32::try_from(more).expect("bounded needs")) {
        w.say(Word::HomeCardsNumberMore, &[Hole::Name(w.say(number, &[]))])
    } else {
        w.say(Word::HomeCardsMore, &[Hole::Number(u64::try_from(more).expect("bounded needs"))])
    };
    ask::link(
        b,
        bindings,
        &label,
        Address::Inbox {
            filter: Filter { project: if across { None } else { root.pages().project() }, ..Filter::ALL },
        },
    );
}
