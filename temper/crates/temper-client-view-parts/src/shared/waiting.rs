//! What a chat waits on, in words (temper/docs/design/client/tui/pages/waiting.md, 3).
use crate::words::{TimeForm, Word, Words};
use alloc::boxed::Box;
use skein_lib::{
    Wall,
    bytes::{concat, copy_of, utf8_replaced},
};
use skein_ui::phrases::Hole;
use temper_client_domain::{
    Domain,
    pages::{
        chat::{NamedWait, WaitedDelegate},
        delegation::{self, Kind, Tag},
    },
};

/// The form of a delegate's tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagForm {
    /// After "Waiting on ", including "your answer".
    Row,
    /// After "Started ": "a question" for any question.
    Line,
    /// The name alone, for the list's column and the end line.
    Bare,
}

/// `me` is the party number of the person signed in, when read.
#[must_use]
pub fn tag_words(tag: Tag<'_>, me: Option<u64>, form: TagForm, w: &Words) -> Box<[u8]> {
    let name = match tag {
        Tag::Way(way) => utf8_replaced(way),
        Tag::Question { party } => match form {
            TagForm::Row if me == Some(party) => return w.say(Word::WaitTagYourAnswer, &[]),
            TagForm::Row => return w.say(Word::WaitTagAnAnswer, &[]),
            TagForm::Line | TagForm::Bare => w.say(Word::WaitTagQuestion, &[]),
        },
        Tag::Contract(kind) => w.say(
            match kind {
                Kind::Change => Word::WaitTagChange,
                Kind::Report => Word::WaitTagReport,
                Kind::Verdict => Word::WaitTagVerdict,
                Kind::Approval => Word::WaitTagApproval,
                Kind::Job => Word::WaitTagJob,
            },
            &[],
        ),
        Tag::Task => w.say(Word::WaitTagTask, &[]),
    };
    match form {
        TagForm::Row | TagForm::Line => {
            let article = if let Some(first) = name.first()
                && b"aeiouAEIOU".contains(first)
            {
                Word::WaitTagAn
            } else {
                Word::WaitTagA
            };
            w.say(article, &[Hole::Name(name)])
        }
        TagForm::Bare => name,
    }
}

/// The words and time of a chat's wait. Each view adds its own mark and separators.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingLine {
    pub count: u32,
    pub lead: Box<[u8]>,
    pub before: Box<[u8]>,
    pub title: Box<[u8]>,
    pub after: Box<[u8]>,
    pub state: Option<Box<[u8]>>,
    pub yours: bool,
    pub time: Option<Box<[u8]>>,
    pub next: Option<Wall>,
}

impl WaitingLine {
    /// The whole line, without a view's mark.
    #[must_use]
    pub fn whole(&self, w: &Words) -> Box<[u8]> {
        let separator = w.say(Word::WaitSeparator, &[]);
        let (before_state, state) = separated(&separator, self.state.as_deref());
        let (before_time, time) = separated(&separator, self.time.as_deref());
        concat(&[&self.lead, &self.before, &self.title, &self.after, before_state, state, before_time, time])
    }
}

fn separated<'a>(separator: &'a [u8], part: Option<&'a [u8]>) -> (&'a [u8], &'a [u8]) {
    match part {
        Some(part) => (separator, part),
        None => (b"", b""),
    }
}

/// The chat page's line, whenever its reconciled count is above zero, whatever its `waits_on`.
#[must_use]
pub fn waiting_line(root: &Domain, w: &Words, now: Wall) -> Option<WaitingLine> {
    let client = root.client();
    let pages = root.pages();
    let chat = pages.chat()?;
    let me = match pages.me(client) {
        Some(me) => Some(me.party.number),
        None => None,
    };
    let waited = chat.waited(client, me);
    if waited.count == 0 {
        return None;
    }
    let mut line = WaitingLine {
        count: waited.count,
        lead: Box::default(),
        before: Box::default(),
        title: Box::default(),
        after: Box::default(),
        state: None,
        yours: false,
        time: None,
        next: None,
    };
    let (tag, comma) = match waited.named.get(0) {
        Some(NamedWait::Delegate(first)) => {
            line.title = one_line(delegation::facts(first.task).title);
            if waited.count == 1 {
                line.before = copy_of(b": ");
                line.state = Some(waited_state(first, w));
                line.yours = first.you;
                let (time, next) = since(first.task.made, now, w);
                line.time = Some(time);
                line.next = next;
            }
            (Some(tag_words(first.tag, me, TagForm::Row, w)), b", ".as_slice())
        }
        Some(NamedWait::Landing(landing)) => {
            if waited.count == 1 {
                let (time, next) = since(landing.since, now, w);
                line.time = Some(time);
                line.next = next;
            }
            (Some(w.say(Word::WaitOfferToLand, &[Hole::Number(landing.offer)])), b"".as_slice())
        }
        None => (None, b"".as_slice()),
    };
    if let Some(tag) = tag {
        if waited.count == 1 {
            line.lead = w.wait_one(&tag);
            return Some(line);
        }
        line.before = concat(&[b": ", &tag, comma]);
        line.after = w.say(Word::WaitMore, &[Hole::Number(u64::from(waited.count.saturating_sub(1)))]);
    }
    line.lead = w.say(Word::WaitMany, &[Hole::Number(u64::from(waited.count))]);
    Some(line)
}

fn one_line(title: &[u8]) -> Box<[u8]> {
    let mut title = copy_of(title);
    for byte in &mut title {
        if *byte == b'\n' || *byte == b'\r' || *byte == b'\t' {
            *byte = b' ';
        }
    }
    title
}

/// The card's state, except for a question the signed-in person is to answer.
#[must_use]
pub fn waited_state(delegate: &WaitedDelegate<'_>, w: &Words) -> Box<[u8]> {
    if delegate.you { w.say(Word::WaitingOnYou, &[]) } else { super::delegation_line(delegate.task, w).state }
}

const SECOND: u64 = 1_000_000_000;

/// Whole seconds under a minute, then the short span, and when its words next change.
#[must_use]
pub fn since(made: Wall, now: Wall, w: &Words) -> (Box<[u8]>, Option<Wall>) {
    let seconds = now.as_nanos().saturating_sub(made.as_nanos()).div_euclid(SECOND);
    if seconds < 60 {
        (w.say(Word::WorkSeconds, &[Hole::Number(seconds)]), next_second(made, seconds))
    } else {
        w.time(TimeForm::ShortSpan, made, now)
    }
}

fn next_second(made: Wall, seconds: u64) -> Option<Wall> {
    let next = seconds.checked_add(1)?.checked_mul(SECOND)?;
    Some(Wall::from_nanos(made.as_nanos().checked_add(next)?))
}
