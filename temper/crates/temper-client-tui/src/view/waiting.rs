//! What a chat waits on (temper/docs/design/client/tui/pages/waiting.md, 1 to 3).
pub(crate) mod list;
use super::{foot::width, launchpad, one_line, text, working};
use crate::{
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::contract as c;
use skein_lib::{
    List, Map, Wall,
    bytes::{concat, copy_of, is_utf8, utf8_replaced, zeroed},
};
use skein_ui::{Builder, Role, Style, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::delegation::{self, Kind, State, Tag},
};
use temper_client_view_parts::shared;
use temper_client_view_words::words::TimeForm;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// After "Waiting on " and on the launchpad.
    Row,
    /// After "Started ".
    Line,
    /// In the list's tag column and after "The " in an end line.
    Bare,
}

pub(crate) fn tag_words(tag: Tag<'_>, me: Option<u64>, form: Form) -> Box<[u8]> {
    let name: &[u8] = match tag {
        Tag::Way(way) => {
            if !is_utf8(way) {
                return named(&utf8_replaced(way), form);
            }
            way
        }
        Tag::Question { party } => match form {
            Form::Row if me == Some(party) => return copy_of(b"your answer"),
            Form::Row => return copy_of(b"an answer"),
            Form::Line | Form::Bare => b"question",
        },
        Tag::Contract(kind) => match kind {
            Kind::Change => b"change",
            Kind::Report => b"report",
            Kind::Verdict => b"verdict",
            Kind::Approval => b"approval",
            Kind::Job => b"job",
        },
        Tag::Task => b"task",
    };
    named(name, form)
}

fn named(name: &[u8], form: Form) -> Box<[u8]> {
    match form {
        Form::Row | Form::Line => {
            let article: &[u8] = if let Some(first) = name.first()
                && b"aeiouAEIOU".contains(first)
            {
                b"an "
            } else {
                b"a "
            };
            concat(&[article, name])
        }
        Form::Bare => copy_of(name),
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Waited<'a> {
    pub task: &'a c::Task,
    pub tag: Tag<'a>,
    /// A question the signed-in person is to answer, its phase a person's.
    pub you: bool,
}

fn party(root: &Domain) -> Option<u64> {
    Some(root.pages().me(root.client())?.party.number)
}

/// The chat's live delegates, in the order that most needs the person.
pub(crate) fn waited(root: &Domain) -> List<Waited<'_>> {
    let client = root.client();
    let Some(chat) = root.pages().chat() else { return List::with_capacity(0) };
    let Some(parent) = chat.task(client) else { return List::with_capacity(0) };
    let mut ordered = Map::with_capacity(parent.delegates.len());
    let me = party(root);
    for link in &parent.delegates {
        let Some(task) = chat.delegation(client, link.chip.task) else { continue };
        let held = match delegation::facts(task).state {
            State::Running => false,
            State::Held => true,
            State::Landed
            | State::Cleared
            | State::Uncleared
            | State::Done
            | State::Failed
            | State::Cancelled
            | State::Ended => continue,
        };
        let you = your_question(task, me);
        let failed = match task.chip.details.details.retry {
            Some(c::RetryNotice::Failed { .. } | c::RetryNotice::OwnerFailed { .. }) => true,
            Some(c::RetryNotice::Refused { .. }) | None => false,
        };
        let need = if you {
            0_u8
        } else if held {
            1
        } else if failed {
            2
        } else {
            3
        };
        let key = (need, Reverse(task.made), task.chip.task);
        let _before = ordered
            .insert(key, Waited { task, tag: delegation::tag(task), you })
            .expect("at most one entry per delegate");
    }
    let mut live = List::with_capacity(ordered.len());
    for (_, item) in &ordered {
        live.push(*item).expect("one slot per entry");
    }
    live
}

fn your_question(task: &c::Task, me: Option<u64>) -> bool {
    match task.chip.details.phase {
        c::ChipPhase::Person { .. } => match task.chip.executor {
            c::ChipExecutor::Party { party } => me == Some(party),
            c::ChipExecutor::Agent { .. }
            | c::ChipExecutor::Procedure { .. }
            | c::ChipExecutor::Role { .. }
            | c::ChipExecutor::Job { .. } => false,
        },
        c::ChipPhase::Waiting { .. }
        | c::ChipPhase::Active(_)
        | c::ChipPhase::Closing(_)
        | c::ChipPhase::Held { .. }
        | c::ChipPhase::Ended => false,
    }
}

/// The card's state, except for a question the signed-in person is to answer.
pub(crate) fn state(waited: &Waited<'_>, words: &Words) -> (Box<[u8]>, Style) {
    if waited.you {
        (words.say(Word::WaitingOnYou, &[]), look::CHAT_WAITING)
    } else {
        (shared::delegation_line(waited.task, words.view()).state, look::HINT)
    }
}

/// Time since `made`, and when those words next change (`wall` if out of range).
pub(crate) fn since(made: Wall, wall: Wall, words: &Words) -> (Box<[u8]>, Wall) {
    let seconds = working::seconds(made, wall);
    if seconds < 60 {
        (working::time(seconds, words), working::next_second(made, wall).unwrap_or(wall))
    } else {
        let (said, next) = words.view().time(TimeForm::ShortSpan, made, wall);
        (said, next.unwrap_or(wall))
    }
}

#[derive(Debug)]
pub(crate) struct Row {
    spans: List<(Box<[u8]>, Option<Style>)>,
    tick: Option<Wall>,
}

impl Row {
    pub(super) const fn tick(&self) -> Option<Wall> {
        self.tick
    }

    fn add(&mut self, bytes: Box<[u8]>, style: Option<Style>) {
        if !bytes.is_empty() {
            self.spans.push((bytes, style)).expect("the waiting row has at most eight spans");
        }
    }

    fn hint(&mut self, hint: Box<[u8]>, gap: u32) {
        let mut spaces = zeroed(skein_lib::usize_of(gap));
        spaces.fill(b' ');
        self.add(spaces, None);
        self.add(hint, Some(look::HINT));
    }

    pub(super) fn draw(&self, b: &mut Builder) {
        b.open(Role::Region);
        b.region(look::WAITS_ON);
        b.open(Role::Paragraph);
        for (bytes, style) in &self.spans {
            text(b, Role::Text, bytes, *style);
        }
        b.close();
        b.close();
    }
}

#[expect(clippy::disallowed_methods, reason = "twenty title characters are counted as Unicode scalars")]
fn fit_title(title: &[u8], room: u32, words: &Words) -> Option<Box<[u8]>> {
    let (cut, kept) = launchpad::cut(title, skein_lib::usize_of(room), words);
    if kept == title.len() {
        return Some(cut);
    }
    let prefix = title.get(..kept).expect("cut is a prefix of the title");
    let scalars = core::str::from_utf8(prefix).expect("titles are UTF-8").chars().take(20).count();
    (scalars == 20).then_some(cut)
}

pub(super) fn read(domain: &Domain, columns: u16, wall: Wall, words: &Words) -> Option<Row> {
    let live = waited(domain);
    let first = live.get(0)?;
    let tag = tag_words(first.tag, party(domain), Form::Row);
    let (base, before, after, short_hint, long_hint, status, time) = if live.len() == 1 {
        (
            words.say(Word::WaitOne, &[Hole::Name(tag)]),
            copy_of(b": "),
            Box::default(),
            Word::WaitShowsIt,
            Word::WaitUpShowsIt,
            Some(state(first, words)),
            Some(since(first.task.made, wall, words)),
        )
    } else {
        (
            words.say(Word::WaitMany, &[Hole::Number(u64::from(live.len()))]),
            concat(&[b": ", &tag, b", "]),
            words.say(Word::WaitMore, &[Hole::Number(u64::from(live.len().saturating_sub(1)))]),
            Word::WaitListsThem,
            Word::WaitUpListsThem,
            None,
            None,
        )
    };
    let columns = u32::from(columns);
    let short_hint = words.say(short_hint, &[]);
    let short_width = width(&short_hint);
    let room = columns.saturating_sub(short_width).saturating_sub(2);
    let mut row = Row { spans: List::with_capacity(8), tick: None };
    let base_width = width(&base);
    if base_width <= room {
        let title_width = base_width.saturating_add(width(&before)).saturating_add(width(&after));
        let separator = words.say(Word::Separator, &[]);
        let title = one_line(delegation::facts(first.task).title);
        let long_hint = words.say(long_hint, &[]);
        let long_width = width(&long_hint);
        let long_room = columns.saturating_sub(long_width).saturating_sub(2);
        let levels = if status.is_some() { 2_u8 } else { 0 };
        for level in (0..=levels).rev() {
            let state = if level > 0 { status.as_ref() } else { None };
            let time = if level > 1 { time.as_ref() } else { None };
            let mut used = title_width;
            if let Some((state, _)) = state {
                used = used.saturating_add(width(state)).saturating_add(width(&separator));
            }
            if let Some((time, _)) = time {
                used = used.saturating_add(width(time)).saturating_add(width(&separator));
            }
            if used > room {
                continue;
            }
            let (title, hint, hint_width) = if level == levels && used.saturating_add(width(&title)) <= long_room {
                (title, long_hint, long_width)
            } else if let Some(title) = fit_title(&title, room.saturating_sub(used), words) {
                (title, short_hint, short_width)
            } else {
                continue;
            };
            used = used.saturating_add(width(&title));
            row.add(concat(&[&base, &before]), Some(look::HINT));
            row.add(title, None);
            row.add(after, Some(look::HINT));
            if let Some((state, paint)) = state {
                row.add(copy_of(&separator), Some(look::FAINT));
                row.add(copy_of(state), Some(*paint));
            }
            if let Some((time, tick)) = time {
                row.add(separator, Some(look::FAINT));
                row.add(copy_of(time), Some(look::HINT));
                row.tick = (*tick > wall).then_some(*tick);
            }
            row.hint(hint, columns.saturating_sub(hint_width).saturating_sub(used));
            return Some(row);
        }
        row.add(base, Some(look::HINT));
        let gap = columns.saturating_sub(short_width).saturating_sub(base_width);
        row.hint(short_hint, gap);
    } else {
        row.add(copy_of(working::fits(&base, columns)), Some(look::HINT));
    }
    Some(row)
}
