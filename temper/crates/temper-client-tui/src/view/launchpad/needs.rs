//! Needs you's list and count (temper/docs/design/client/tui/pages/launchpad.md, 5).
use super::{Entry, Launchpad, add_tick, cut, item, push, refused_lines, span, tail_row};
use crate::{
    Row, Tab, look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::bytes::{concat, copy_of};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_domain::{Domain, pages::home};
use temper_client_view_parts::{
    common::home::needs_sentence,
    shared::{self, NeedMark},
};
use temper_client_view_words::words::{TimeForm, Word as Shared};

#[derive(Debug)]
pub(crate) struct NeedRow {
    pub object: c::ObjectKey,
    pub mark: NeedMark,
    pub words: Box<[u8]>,
    pub asked: Box<[u8]>,
    pub overdue: bool,
}

pub(super) fn read(part: &mut Launchpad, root: &Domain, me: &c::Me, project: u32, count: home::Needs, words: &Words) {
    part.needs_count = root.pages().needs().count(root.client(), root.forge().approvals(), project);
    for prompt in shared::need_prompts(root, words.view()) {
        if prompt.project != Some(project) {
            continue;
        }
        let overdue = match prompt.overdue {
            Some(at) if part.wall < at => {
                add_tick(&mut part.tick, Some(at));
                false
            }
            Some(_) => true,
            None => false,
        };
        part.overdue |= overdue;
        if part.tab != Some(Tab::Needs) {
            continue;
        }
        let asked = match prompt.since {
            Some(since) => {
                let (ago, tick) = words.view().time(TimeForm::Ago, since, part.wall);
                add_tick(&mut part.tick, tick);
                words.say(Word::Asked, &[Hole::Name(ago)])
            }
            None => Box::default(),
        };
        let row = NeedRow { object: prompt.object, mark: prompt.mark, words: prompt.line.words, asked, overdue };
        part.entries.push(Entry::Need(row)).expect("launchpad needs");
    }
    if part.tab != Some(Tab::Needs) {
        return;
    }
    let refused = match root.pages().inbox() {
        Some(inbox) => inbox.too_large(root.client()),
        None => None,
    };
    if let Some(refused) = refused {
        refused_lines(&mut part.before, words, &words.view().say(Shared::NeedsYou, &[]), refused);
    } else if part.entries.is_empty() && count != home::Needs::Unknown {
        let line = needs_sentence(words.view(), count, part.project.as_deref().unwrap_or_default());
        push(&mut part.before, Role::Paragraph, &line, None);
    }
    if (count != home::Needs::Unknown || refused.is_some())
        && let Some(line) = other_needs(root, me, project, !part.entries.is_empty(), words)
    {
        push(&mut part.after, Role::Paragraph, b"", None);
        let (line, _) = cut(&line, part.room(), words);
        push(&mut part.after, Role::Paragraph, &concat(&[b"  ", &line]), Some(look::HINT));
    }
}

pub(super) fn draw(b: &mut Builder, row: &NeedRow, part: &Launchpad, words: &Words) {
    let picked = part.picks(Row::Need { object: row.object });
    item(b, picked);
    let (mark, style) = match row.mark {
        NeedMark::Question => (Word::Question, look::NEED_QUESTION),
        NeedMark::Money => (Word::MoneyNeed, look::NEED_MONEY),
        NeedMark::SignOff => (Word::SignOffNeed, look::NEED_SIGN_OFF),
        NeedMark::Other => (Word::OtherNeed, look::NEED_OTHER),
    };
    span(b, &words.say(mark, &[]), Some(style));
    span(b, b" ", None);
    let overdue = if row.overdue {
        let overdue = words.view().say(Shared::NeedOverdue, &[]);
        if row.asked.is_empty() { overdue } else { concat(&[&words.say(Word::Separator, &[]), &overdue]) }
    } else {
        Box::default()
    };
    tail_row(b, &row.words, &row.asked, &overdue, part.room().saturating_sub(2), picked, words);
    b.close();
}

fn other_needs(root: &Domain, me: &c::Me, project: u32, local: bool, words: &Words) -> Option<Box<[u8]>> {
    let mut total = 0_u64;
    let mut projects = 0_u64;
    let mut cut_count = false;
    let mut name: &[u8] = b"";
    for row in &me.projects {
        if row.project == project {
            continue;
        }
        let count = root.pages().needs().count(root.client(), root.forge().approvals(), row.project);
        if count.count == 0 {
            continue;
        }
        total = total.checked_add(u64::from(count.count)).expect("project counts fit");
        projects = projects.checked_add(1).expect("projects fit");
        cut_count |= count.cut;
        name = row.name.bytes();
    }
    let (count, hint) = match projects {
        0 => return None,
        1 => (
            words.say(
                if cut_count { Word::NeedsCutInProject } else { Word::NeedsInProject },
                &[Hole::Number(total), Hole::Name(copy_of(name))],
            ),
            words.say(Word::NamedProjectHint, &[Hole::Name(copy_of(name))]),
        ),
        _ => (
            words.say(
                if cut_count { Word::NeedsCutInProjects } else { Word::NeedsInProjects },
                &[Hole::Number(total), Hole::Number(projects)],
            ),
            words.say(Word::ProjectHint, &[]),
        ),
    };
    let also = if local { words.say(Word::AlsoNeeds, &[]) } else { Box::default() };
    Some(concat(&[&also, &count, &hint]))
}
