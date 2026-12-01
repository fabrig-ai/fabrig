//! The compact needs on a project's Home (temper/docs/design/client/pages/home.md, 1.1).
use super::super::{approval, ask, findings, inbox, needs};
use crate::{
    bindings::Bindings,
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract::{ActKind, Admission};
use skein_lib::{List, Wall};
use skein_ui::{Builder, Role, Run, State};
use temper_client_domain::{
    Domain, acts,
    pages::{findings as f, needs as n},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum First {
    Full,
    None,
    Choice(usize),
    Release,
    Review,
    Backlog,
    Answer,
}
impl First {
    pub(super) fn choice(self) -> Option<usize> {
        match self {
            Self::Choice(index) => Some(index),
            Self::Full | Self::None | Self::Release | Self::Review | Self::Backlog | Self::Answer => None,
        }
    }
}

struct Line {
    text: Box<[u8]>,
    kind: Word,
    since: Option<Wall>,
    first: First,
}

pub(crate) fn compact(
    b: &mut Builder,
    root: &Domain,
    open: &[f::Need<'_>],
    total: u32,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
) {
    const SHOWN: u32 = 6;
    let mut shown = List::with_capacity(SHOWN);
    for need in open {
        if shown.len() == SHOWN {
            break;
        }
        if need.ready(root) {
            shown.push(*need).expect("six previews at most");
        }
    }
    if let Some(first) = shown.get(0) {
        match first {
            f::Need::Existing(need) => super::existing(b, root, &[*need], false, w, bindings, times, true, true),
            f::Need::Finding(card) => findings::preview(b, root, card, w, bindings, times, false, true),
            f::Need::Row(_) => {}
        }
    }
    let lines = shown.as_slice().get(1..).unwrap_or(&[]);
    let shared = shared_why(root, lines);
    if !lines.is_empty() {
        b.open(if w.shell == Shell::Browser { Role::List } else { Role::Slot });
        b.style(look::HOME_LINES);
        for need in lines {
            draw(
                b,
                root,
                *need,
                w,
                bindings,
                times,
                match &shared {
                    Some((_, why)) => Some(why),
                    None => None,
                },
            );
        }
        b.close();
    }
    let more = usize::try_from(total).expect("needs fit usize").max(open.len()).saturating_sub(shown.as_slice().len());
    if more > 0 {
        b.open(Role::Paragraph);
        b.style(look::HOME_MORE);
        if w.shell == Shell::Terminal {
            b.state(State::InlineActs);
        }
        super::more_link(b, root, false, w, bindings, more);
        b.close();
    }
    if let Some((first, why)) = shared {
        reason(b, root, first, &why, true, w, bindings);
    }
}

fn shared_why<'a>(root: &Domain, lines: &[f::Need<'a>]) -> Option<(f::Need<'a>, n::Why)> {
    for (index, need) in lines.iter().enumerate() {
        if let Some(why) = f::why(root, *need) {
            for other in lines.iter().skip(index.checked_add(1).expect("line index fits")) {
                if f::why(root, *other).as_ref() == Some(&why) {
                    return Some((*need, why));
                }
            }
        }
    }
    None
}

fn reason(
    b: &mut Builder,
    root: &Domain,
    need: f::Need<'_>,
    why: &n::Why,
    plural: bool,
    w: &Words,
    bindings: &mut Bindings,
) {
    let Some(line) = crate::shared::why_words(root, w, why, plural) else { return };
    match need {
        f::Need::Existing(need) => needs::reason_line(b, root, w, bindings, need, needs::WhyForm::Short, &line),
        f::Need::Finding(_) => ask::text(b, Role::Paragraph, &line, look::WHY),
        f::Need::Row(_) => {}
    }
}

fn line(root: &Domain, need: f::Need<'_>, w: &Words) -> Option<Line> {
    match need {
        f::Need::Existing(n::Need::Card(card)) => {
            let asked = ask::read(card, w);
            let first = if card.key.is_some() || card.outcome.is_some() {
                First::Answer
            } else {
                match asked.kind {
                    ask::Kind::Question => recommended(&asked),
                    ask::Kind::Held | ask::Kind::Funds { .. } if can_release(card) => First::Release,
                    ask::Kind::Words
                    | ask::Kind::Held
                    | ask::Kind::Funds { .. }
                    | ask::Kind::Proposal
                    | ask::Kind::PersonTask => First::Answer,
                }
            };
            let text = match asked.kind {
                ask::Kind::Held | ask::Kind::Funds { .. } => ask::question(&asked, w).unwrap_or(asked.short),
                ask::Kind::PersonTask => crate::common::chat::row_title(&asked.title),
                ask::Kind::Words | ask::Kind::Question | ask::Kind::Proposal => asked.short,
            };
            let since = match root.pages().needs().findings().group(need) {
                Some(group) => Some(group.oldest()),
                None => inbox::card_since(card, None),
            };
            Some(Line { text, kind: ask::when_kind(card), since, first })
        }
        f::Need::Existing(n::Need::Approval(row)) => Some(Line {
            text: approval::question(row, w),
            kind: Word::ApprovalKind,
            since: Some(row.since),
            first: if super::can_review(row) { First::Review } else { First::Answer },
        }),
        f::Need::Existing(n::Need::Follow { row, .. }) => Some(Line {
            text: super::follow_need::question(row, w),
            kind: Word::FollowNeedKind,
            since: Some(row.since),
            first: First::None,
        }),
        f::Need::Finding(card) => Some(Line {
            text: card.row.title.clone(),
            kind: findings::kind_word(&card.row),
            since: Some(Wall::from_nanos(card.row.at)),
            first: First::Backlog,
        }),
        f::Need::Row(_) => None,
    }
}

fn can_release(card: &temper_client_domain::pages::inbox::Card) -> bool {
    let Some(page) = &card.page else { return false };
    if let Some(Admission::Allowed | Admission::Bounded { .. }) =
        jig_client::facts::offer(acts::offers(page), ActKind::Release)
    {
        return true;
    }
    false
}

fn recommended(asked: &ask::Asked<'_>) -> First {
    if let Some(parsed) = &asked.parsed {
        for (index, choice) in parsed.choices.iter().enumerate() {
            if choice.recommended {
                return First::Choice(index);
            }
        }
    }
    First::Answer
}

fn draw(
    b: &mut Builder,
    root: &Domain,
    need: f::Need<'_>,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    shared: Option<&n::Why>,
) {
    let Some(line) = line(root, need, w) else { return };
    let severity = need.severity(root.pages().needs().findings());
    let text = super::super::home::first_sentence(&line.text);
    let refusal = if let f::Need::Existing(n::Need::Card(card)) = need
        && let Some(outcome) = root.pages().needs().refused(card.object)
    {
        Some(crate::shared::answer_feedback(outcome, w).words())
    } else {
        None
    };
    let age = match line.since {
        Some(since) => Some(times.say(w, TimeForm::Span, since)),
        None => None,
    };
    b.open(if w.shell == Shell::Browser { Role::Item } else { Role::Paragraph });
    b.style(look::HOME_LINE);
    if w.shell == Shell::Terminal {
        b.state(State::InlineActs);
        if let Some(severity) = severity {
            b.text(Run::Plain, &w.say(findings::severity_word(&severity), &[]));
            b.text(Run::Plain, &w.say(Word::ToolSeparator, &[]));
        }
        link(b, bindings, need, text);
        if let Some(refusal) = &refusal {
            refusal_text(b, refusal, false);
        }
        if let Some(age) = age {
            b.text(Run::Plain, &w.say(Word::ToolSeparator, &[]));
            b.text(Run::Plain, &age);
        }
        if line.first != First::Answer && line.first != First::None {
            b.text(Run::Plain, b" ");
            first_act(b, root, need, line.first, w, bindings);
        }
    } else {
        b.open(Role::Text);
        b.style(look::HOME_LINE_GLYPH);
        if let Some(severity) = severity {
            findings::severity(b, w, severity);
        }
        b.close();
        b.open(Role::Disclosure);
        b.open(Role::Text);
        b.state(State::ShownFolded);
        b.hint(&w.say(line.kind, &[]));
        b.text(Run::Plain, text);
        b.close();
        if let Some(refusal) = &refusal {
            refusal_text(b, refusal, true);
        }
        b.open(Role::Slot);
        b.style(look::HOME_LINE_DETAIL);
        if let Some(why) = f::why(root, need)
            && Some(&why) != shared
        {
            reason(b, root, need, &why, false, w, bindings);
        }
        b.open(Role::Slot);
        b.style(look::NEED_ACTS);
        match need {
            f::Need::Existing(need) => super::existing_acts(b, root, need, w, bindings, true, line.first),
            f::Need::Finding(card) => findings::acts(b, root, card, w, bindings, line.first != First::Backlog),
            f::Need::Row(_) => {}
        }
        b.close();
        b.close();
        b.close();
        ask::text(b, Role::Text, age.as_deref().unwrap_or(&[]), look::HOME_LINE_AGE);
        first_act(b, root, need, line.first, w, bindings);
    }
    b.close();
}

fn refusal_text(b: &mut Builder, refusal: &[u8], folded: bool) {
    b.open(Role::Text);
    b.style(look::REFUSAL);
    if folded {
        b.state(State::ShownFolded);
    }
    b.run(Run::Plain, b" ");
    b.run(Run::Plain, refusal);
    b.close();
}

fn link(b: &mut Builder, bindings: &mut Bindings, need: f::Need<'_>, label: &[u8]) {
    crate::bindings::link(b, label, bindings.insert(need.open()));
    b.text(Run::Plain, label);
    b.close();
}

fn first_act(b: &mut Builder, root: &Domain, need: f::Need<'_>, first: First, w: &Words, bindings: &mut Bindings) {
    match first {
        First::Choice(index) => {
            if let f::Need::Existing(n::Need::Card(card)) = need
                && let Some(parsed) = ask::read(card, w).parsed
                && let Some(choice) = parsed.choices.get(index)
            {
                needs::draw_choice(b, card.object, choice, true, w, bindings);
            }
        }
        First::Release => {
            if let f::Need::Existing(n::Need::Card(card)) = need {
                crate::confirm::needs_release(b, root, card, w, bindings, true);
            }
        }
        First::Review => {
            if let f::Need::Existing(n::Need::Approval(row)) = need {
                super::review(b, row, w);
            }
        }
        First::Backlog => {
            if let f::Need::Finding(card) = need {
                findings::backlog(b, card, w, bindings);
            }
        }
        First::Answer => link(b, bindings, need, &w.say(Word::Answer, &[])),
        First::Full | First::None => {}
    }
}
