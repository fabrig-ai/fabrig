//! Phrasebook sentences from the public, typed Work timeline (temper/docs/design/draft/piece-page.md, 4.2).
use super::super::{first_line, link_address};
use crate::{
    bindings::Bindings,
    common,
    words::{Word as W, Words, shown},
};
use jig_client::contract as c;
use skein_lib::{List, bytes::copy_of};
use skein_ui::{Builder, Run, phrases::Hole};
use temper_client_domain::pages::work::piece::{
    Ending,
    timeline::{Kind, Title},
};

pub(super) fn draw(b: &mut Builder, words: &Words, bindings: &mut Bindings, me: Option<&c::Me>, kind: &Kind) {
    let mut s = Sentence { b, words, bindings, me };
    s.draw(kind);
}

struct Sentence<'a> {
    b: &'a mut Builder,
    words: &'a Words,
    bindings: &'a mut Bindings,
    me: Option<&'a c::Me>,
}

impl Sentence<'_> {
    fn draw(&mut self, kind: &Kind) {
        match kind {
            Kind::Started { by_you, chat } => self.started(*by_you, named(chat.as_ref())),
            Kind::PlannedBy { requester } => self.titled(named(requester.as_ref()), W::PiecePlannedBy, W::PiecePlanned),
            Kind::PartsPlanned { count, titles } => self.planned(*count, titles.as_slice()),
            Kind::PartsAdded { parts } => self.group(parts.as_slice(), false),
            Kind::PlanningStarted => self.plain(W::PiecePlanning),
            Kind::PartsStarted { parts } => self.group(parts.as_slice(), true),
            Kind::Ended { part, state, by_you, branch } => {
                self.ended(named(part.as_ref()), *state, *by_you, branch.as_deref());
            }
            Kind::NeedAsked { asker, question } => self.asked(named(asker.as_ref()), question),
            Kind::NeedAnswered { by_you, choice } => self.answered(*by_you, choice.as_deref()),
            Kind::Words { by_you, snippet } => self.message(*by_you, snippet.as_deref()),
            Kind::Amended { by_you: true, by: _ } => self.plain(W::PieceAmendedYou),
            Kind::Amended { by_you: false, by } => self.titled(named(by.as_ref()), W::PieceAmendedBy, W::PieceAmended),
            Kind::Held { by_you: true, why: _ } => self.plain(W::PiecePausedYou),
            Kind::Held { by_you: false, why } => {
                let reason = common::hold::sentence(*why, None, self.words, c::Budgets::Off);
                self.value(W::PieceHeld, &reason);
            }
            Kind::Released { .. } => self.plain(W::PieceResumed),
            Kind::Ready { .. } => self.plain(W::PieceReady),
            Kind::Conflict { branch, earlier, .. } => self.conflict(branch.as_deref(), *earlier, false),
            Kind::Resolved { branch, earlier, .. } => self.conflict(branch.as_deref(), *earlier, true),
            Kind::ChecksStarted { .. } => self.plain(W::PieceChecksStarted),
            Kind::ChecksPassed { .. } => self.plain(W::PieceChecksPassed),
            Kind::RedFiled { piece, tests } => self.red(named(piece.as_ref()), *tests),
            Kind::RedCleared { piece } => {
                self.titled(named(piece.as_ref()), W::PieceRedClearedTitle, W::PieceRedCleared);
            }
        }
    }

    fn started(&mut self, by_you: bool, chat: Option<&Title>) {
        let (linked, plain) =
            if by_you { (W::PieceStartedYouChat, W::PieceStartedYou) } else { (W::PieceStartedChat, W::PieceStarted) };
        self.titled(chat, linked, plain);
    }

    fn planned(&mut self, count: u32, titles: &[Title]) {
        let n = Hole::Number(u64::from(count));
        let mut shown = List::with_capacity(3);
        for title in titles {
            if shown.len() == 3 {
                break;
            }
            if let Some(title) = named(Some(title)) {
                shown.push(title).expect("up to three planned titles");
            }
        }
        match shown.as_slice() {
            [a, b] => self.emit(W::PiecePlanTwoTitles, &[n, self.reference(0, a), self.reference(1, b)], &[*a, *b]),
            [a, b, c] => self.emit(
                W::PiecePlanThreeTitles,
                &[n, self.reference(0, a), self.reference(1, b), self.reference(2, c)],
                &[*a, *b, *c],
            ),
            [] | [_] | [_, _, _, _, ..] if count == 1 => self.plain(W::PiecePlanOne),
            [] | [_] | [_, _, _, _, ..] => self.emit(W::PiecePlanMany, &[n], &[]),
        }
    }

    fn group(&mut self, parts: &[Title], started: bool) {
        let words = if started {
            Group { none: W::PieceStartNone, one: W::PieceStartOne, pair: W::PieceStartPair, last: W::PieceStartLast }
        } else {
            Group { none: W::PieceAddNone, one: W::PieceAddOne, pair: W::PieceAddPair, last: W::PieceAddLast }
        };
        let (mut first, mut second) = (None, None);
        let mut last = words.pair;
        for part in parts {
            let Some(title) = named(Some(part)) else { continue };
            match (first, second) {
                (Some(a), Some(b)) => {
                    self.emit(W::PieceListTitle, &[self.reference(0, a)], &[a]);
                    first = Some(b);
                    second = Some(title);
                    last = words.last;
                }
                (Some(_), None) => second = Some(title),
                (None, _) => first = Some(title),
            }
        }
        match (first, second) {
            (Some(a), Some(b)) => self.emit(last, &[self.reference(0, a), self.reference(1, b)], &[a, b]),
            (Some(a), None) => self.emit(words.one, &[self.reference(0, a)], &[a]),
            (None, _) => self.plain(words.none),
        }
    }

    fn ended(&mut self, part: Option<&Title>, state: Ending, by_you: bool, branch: Option<&[u8]>) {
        let (linked, plain) = match state {
            Ending::Landed => {
                if part.is_none()
                    && let Some(branch) = branch
                    && !branch.is_empty()
                {
                    return self.emit(W::PieceLandedOn, &[Hole::Name(copy_of(branch))], &[]);
                }
                (W::PiecePartLanded, W::PieceLanded)
            }
            Ending::Done => (W::PiecePartDone, W::PieceDone),
            Ending::SetAside => (W::PiecePartAside, W::PieceSetAside),
            Ending::Failed => (W::PiecePartFailed, W::PieceFailed),
            Ending::Closed if by_you => (W::PiecePartClosed, W::PieceClosedYou),
            Ending::Closed => (W::PiecePartClosed, W::PieceClosed),
            Ending::Ended => (W::PiecePartEnded, W::PieceEnded),
        };
        self.titled(part, linked, plain);
    }

    fn asked(&mut self, asker: Option<&Title>, question: &c::TimelineQuestion) {
        let question = match question {
            c::TimelineQuestion::Question { words } | c::TimelineQuestion::PersonTask { words, .. } => {
                let parsed = temper_client_domain::question::parse(words.bytes(), words.cut);
                common::chat::cut_title(first_line(&parsed.question).trim_ascii(), 100, false)
            }
            c::TimelineQuestion::Proposal { .. } => self.words.say(W::PieceAskApproval, &[]),
            c::TimelineQuestion::Escalation { why } => common::hold::sentence(*why, None, self.words, c::Budgets::Off),
        };
        let question = if question.is_empty() { self.words.say(W::PieceAskFallback, &[]) } else { question };
        let question = Hole::Name(shown(&question, self.words));
        if let Some(asker) = asker {
            self.emit(W::PiecePartAsk, &[self.reference(0, asker), question], &[asker]);
        } else {
            self.emit(W::PieceAsk, &[question], &[]);
        }
    }

    fn answered(&mut self, by_you: bool, choice: Option<&[u8]>) {
        let (with_choice, plain) = if by_you {
            (W::PieceAnsweredYouChoice, W::PieceAnsweredYou)
        } else {
            (W::PieceAnsweredChoice, W::PieceAnswered)
        };
        if let Some(choice) = choice
            && !choice.is_empty()
        {
            self.value(with_choice, choice);
        } else {
            self.plain(plain);
        }
    }

    fn message(&mut self, by_you: bool, snippet: Option<&[u8]>) {
        if !by_you {
            self.plain(W::PieceWords);
        } else if let Some(snippet) = snippet
            && !snippet.is_empty()
        {
            self.value(W::PieceWordsSnippet, snippet);
        } else {
            self.plain(W::PieceWordsYou);
        }
    }

    fn conflict(&mut self, branch: Option<&[u8]>, earlier: bool, resolved: bool) {
        let (plain, with_branch, with_earlier) = if resolved {
            (W::PieceResolved, W::PieceResolvedBranch, W::PieceResolvedEarlier)
        } else {
            (W::PieceConflict, W::PieceConflictBranch, W::PieceConflictEarlier)
        };
        if earlier {
            self.plain(with_earlier);
        } else if let Some(branch) = branch
            && !branch.is_empty()
        {
            self.emit(with_branch, &[Hole::Name(copy_of(branch))], &[]);
        } else {
            self.plain(plain);
        }
    }

    fn red(&mut self, piece: Option<&Title>, tests: Option<u32>) {
        match (piece, tests) {
            (Some(title), Some(1)) => self.emit(W::PieceRedTitleOne, &[self.reference(0, title)], &[title]),
            (Some(title), Some(n @ 2..=u32::MAX)) => {
                self.emit(W::PieceRedTitleMany, &[Hole::Number(u64::from(n)), self.reference(0, title)], &[title]);
            }
            (Some(title), Some(0) | None) => self.emit(W::PieceRedTitle, &[self.reference(0, title)], &[title]),
            (None, Some(1)) => self.plain(W::PieceRedOne),
            (None, Some(n @ 2..=u32::MAX)) => self.emit(W::PieceRedMany, &[Hole::Number(u64::from(n))], &[]),
            (None, Some(0) | None) => self.plain(W::PieceRed),
        }
    }

    fn plain(&mut self, word: W) {
        self.words.text(self.b, word, &[]);
    }

    fn value(&mut self, word: W, value: &[u8]) {
        self.words.text(self.b, word, &[Hole::Name(shown(value, self.words))]);
    }

    fn titled(&mut self, title: Option<&Title>, linked: W, plain: W) {
        if let Some(title) = title {
            self.emit(linked, &[self.reference(0, title)], &[title]);
        } else {
            self.plain(plain);
        }
    }

    fn reference(&self, number: u64, title: &Title) -> Hole {
        let line = first_line(&title.title).trim_ascii();
        let title = if line.is_empty()
            && let Some(kind) = title.job
        {
            common::chat::part_job_title(kind, self.words)
        } else {
            common::chat::cut_title(line, 72, true)
        };
        Hole::Reference { number, name: shown(&title, self.words) }
    }

    fn emit(&mut self, word: W, holes: &[Hole], titles: &[&Title]) {
        let said = self.words.saying(word, holes);
        let mut from = 0;
        for span in &said.references {
            let start = usize::try_from(span.start).expect("phrase offset fits");
            let end = usize::try_from(span.end).expect("phrase offset fits");
            let index = usize::try_from(span.number).expect("title index fits");
            let title = titles.get(index).expect("phrase reference names a title");
            self.prose(said.text.get(from..start).expect("prose before the title"));
            let label = said.text.get(start..end).expect("title in sentence");
            if let Some(address) = &title.address {
                super::super::super::link(
                    self.b,
                    self.words,
                    self.bindings,
                    label,
                    link_address(address.clone(), self.me),
                );
                self.b.close();
            } else {
                self.prose(label);
            }
            from = end;
        }
        self.prose(said.text.get(from..).expect("prose after the last title"));
    }

    fn prose(&mut self, text: &[u8]) {
        if !text.is_empty() {
            self.b.text(Run::Plain, text);
        }
    }
}

struct Group {
    none: W,
    one: W,
    pair: W,
    last: W,
}

fn named(title: Option<&Title>) -> Option<&Title> {
    match title {
        Some(title) if title.job.is_some() || !first_line(&title.title).trim_ascii().is_empty() => Some(title),
        Some(_) | None => None,
    }
}
