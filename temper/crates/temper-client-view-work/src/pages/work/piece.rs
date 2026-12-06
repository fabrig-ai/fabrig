//! The browser's Work page (temper/docs/design/client/pages/piece.md, 1–3).
mod timeline;

use super::{flight, link, look, text};
use crate::{
    bindings::Bindings,
    words::{TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{
    Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Key, Role, Run, State, Style, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{
        Act, composer, goals,
        task::{DocumentRead, ReadEnd, Sending},
        work::{
            self,
            piece::{Control, End, Ending, Need, Offers, Part, Piece, Progress},
        },
    },
};

pub fn main(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, rows: u32, times: &mut Times) {
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    b.style(look::PIECE);
    if let Some(piece) = root.pages().piece() {
        if let Some(task) = piece.document() {
            let me = root.pages().me(root.client());
            let offers = piece.offers(me);
            let mut view = View { words, bindings, times };
            view.head(b, piece, task, me, offers);
            for need in piece.needs() {
                view.need(b, root, need);
            }
            view.parts(b, piece);
            view.timeline(b, piece);
            if offers.message
                && let Some(me) = me
            {
                view.tell(b, root, piece, me);
            }
            view.foot(b, piece);
        } else {
            let reading = match piece.document_read() {
                DocumentRead::Ended {
                    why: ReadEnd::Busy | ReadEnd::Unreachable | ReadEnd::Limit | ReadEnd::SignIn,
                    ..
                }
                | DocumentRead::Reading
                | DocumentRead::Ready => words.say(Word::PieceReading, &[]),
                DocumentRead::Ended { why, .. } => super::super::task::not_read(words, piece.number(), why),
            };
            b.open(Role::Status);
            b.text(Run::Plain, &reading);
            b.close();
        }
    }
    b.close();
    crate::confirm::main(b, root, words, bindings, rows);
}

struct View<'a> {
    words: &'a Words,
    bindings: &'a mut Bindings,
    times: &'a mut Times,
}

impl View<'_> {
    fn head(&mut self, b: &mut Builder, piece: &Piece, task: &c::Task, me: Option<&c::Me>, offers: Offers) {
        let title = first_line(task.chip.title.bytes());
        let mut progress = piece.progress();
        // A no-change part is settled, not a part that was done (piece-page, state 02).
        for part in piece.parts() {
            if let Some(End { state: Ending::SetAside, .. }) = part.end() {
                progress.done = progress.done.checked_sub(1).expect("settled parts include those set aside");
            }
        }
        let end = piece.end();
        let by_you = closed_by_you(task, me);
        b.open(Role::Slot);
        b.style(look::PIECE_HEAD);
        b.open(Role::Slot);
        b.style(look::PIECE_TOP);
        self.trail(b, piece, task.project, me);
        self.acts(b, piece, offers);
        b.close();
        b.open(Role::Slot);
        b.style(look::PIECE_TITLE);
        let name = if task.work == piece.number() {
            match &task.recipes {
                Some(recipes) => Some(recipes.name.as_ref()),
                None => None,
            }
        } else {
            task.recipe.as_deref()
        };
        if let Some(name) = name
            && !name.is_empty()
        {
            tag(b, piece.ways(), name, task.work != piece.number());
        }
        b.open(Role::Heading { level: 1 });
        b.text(Run::Plain, title);
        b.close();
        b.close();
        let now = match piece.headline() {
            Some(headline) => copy_of(headline),
            None => self.now(piece, progress, end, by_you),
        };
        text(b, Role::Paragraph, look::PIECE_NOW, &now);
        if progress.total > 0 {
            b.open(Role::Slot);
            b.style(look::PIECE_PROGRESS);
            let _count = self.bar(
                b,
                work::Progress {
                    done: progress.done,
                    live: progress.running,
                    waiting: progress.waiting,
                    total: progress.total,
                },
            );
        }
        b.open(Role::Paragraph);
        b.style(look::PIECE_FACTS);
        if let Some(end) = end {
            let word =
                if end.state == Ending::Closed && by_you { Word::PieceClosedByYou } else { end_words(end.state).2 };
            ending_mark(b, end.state);
            let ended = self.ended_at(word, end.at);
            fact(b, Run::Plain, &ended);
            if let Some(commit) = end.commit {
                separator(b);
                fact(b, Run::Code, &commit);
            }
        } else {
            self.live_facts(b, piece, progress);
        }
        b.close();
        if progress.total > 0 {
            b.close();
        }
        b.close();
    }

    fn trail(&mut self, b: &mut Builder, piece: &Piece, project: u32, me: Option<&c::Me>) {
        let name = match crate::common::project_name(me, project) {
            Some(name) => name,
            None => self.words.say(Word::Project, &[Hole::Number(u64::from(project))]),
        };
        let home = self.words.say(Word::WorkKicker, &[Hole::Name(name)]);
        b.open(Role::Navigation);
        b.name(&self.words.say(Word::PieceTrail, &[]));
        b.style(look::PIECE_TRAIL);
        crate::bindings::link(b, &home, self.bindings.insert(Act::OpenDashboard { project }));
        b.text(Run::Plain, &home);
        b.close();
        for ancestor in piece.trail() {
            b.open(Role::Text);
            b.run(Run::Plain, "›".as_bytes());
            b.close();
            let title = crate::common::chat::cut_title(&ancestor.title, 40, false);
            link(b, self.words, self.bindings, &title, ancestor.address());
            b.close();
        }
        b.close();
    }

    fn acts(&mut self, b: &mut Builder, piece: &Piece, offers: Offers) {
        b.open(Role::Slot);
        b.style(look::PIECE_ACTS);
        match offers.control {
            Some(Control::Pause) => self.button(b, Word::Pause, Act::Pause, piece.sending(Sending::Stop)),
            Some(Control::Resume) => self.button(b, Word::Resume, Act::Resume, piece.sending(Sending::Resume)),
            None => {}
        }
        if offers.close {
            self.button(b, Word::Close, Act::Close, piece.sending(Sending::Cancel));
        }
        b.close();
    }

    fn now(&mut self, piece: &Piece, progress: Progress, end: Option<End>, by_you: bool) -> Box<[u8]> {
        if let Some(end) = end {
            let word =
                if end.state == Ending::Closed && by_you { Word::PieceClosedByYou } else { end_words(end.state).2 };
            let mut lead = self.ended_at(word, end.at);
            if let Some(first) = lead.first_mut() {
                first.make_ascii_uppercase();
            }
            return concat(&[&lead, b"."]);
        }
        let lead = if progress.total == 0 {
            self.words.say(Word::PieceGettingStarted, &[])
        } else {
            self.count(progress, Word::PiecePartsLanded, Word::PiecePartsDone)
        };
        if let Some(need) = piece.needs().first()
            && let Some(title) = &need.asker_title
        {
            let wait = self.words.say(Word::PieceWaiting, &[Hole::Name(copy_of(title))]);
            return concat(&[&lead, &wait]);
        }
        lead
    }

    fn live_facts(&mut self, b: &mut Builder, piece: &Piece, progress: Progress) {
        if let Some(work::piece::State::Live(state)) = piece.state() {
            self.state(b, state, false);
        }
        if let Some(owed) = flight::reds(self.words, piece.reds_owed().unwrap_or_default()) {
            separator(b);
            text(b, Role::Text, look::FLIGHT_REDS, &owed);
        }
        if progress.total > 0 {
            separator(b);
            fact(b, Run::Plain, &self.count(progress, Word::PieceLandedCount, Word::PieceDoneCount));
        }
        if let Some(since) = piece.since() {
            separator(b);
            fact(b, Run::Plain, &self.clock_words(Word::GoalSince, since));
        }
    }

    fn count(&self, p: Progress, landed: Word, done: Word) -> Box<[u8]> {
        self.words.say(
            if p.done != 0 && p.done == p.landed { landed } else { done },
            &[Hole::Number(u64::from(p.done)), Hole::Number(u64::from(p.total))],
        )
    }

    fn need(&mut self, b: &mut Builder, root: &Domain, need: &Need) {
        let name = self.words.say(Word::NeedsYou, &[]);
        b.open(Role::Region);
        b.style(look::PIECE_NEED);
        b.name(&name);
        b.open(Role::Paragraph);
        b.style(look::PIECE_NEED_KICKER);
        b.open(Role::Text);
        b.style(look::PIECE_NEED_DOT);
        b.close();
        let kicker = match &need.asker_title {
            Some(title) => concat(&[&name, &self.words.say(Word::ToolSeparator, &[]), first_line(title)]),
            None => name,
        };
        b.text(Run::Plain, &kicker);
        b.close();
        b.open(Role::Slot);
        b.style(look::PIECE_NEED_ROW);
        let question = super::super::needs::short_question(root, &need.card, self.words);
        text(b, Role::Paragraph, look::PIECE_NEED_Q, &question);
        link(b, self.words, self.bindings, &self.words.say(Word::Answer, &[]), need.address.clone());
        b.style(look::PIECE_ANSWER);
        b.close();
        b.close();
        if let Some(at) = need.asked {
            let when = self.clock_words(Word::PieceAskedAt, at);
            text(b, Role::Paragraph, look::PIECE_NEED_WHEN, &when);
        }
        b.close();
    }

    fn parts(&mut self, b: &mut Builder, piece: &Piece) {
        if piece.parts().is_empty() {
            return;
        }
        b.open(Role::Region);
        b.name(&self.words.say(Word::PieceParts, &[]));
        b.style(look::WORK_SECTION);
        b.open(Role::Slot);
        b.style(look::WORK_SECTION_HEAD);
        let title = self.words.say(Word::PiecePartsCount, &[Hole::Number(skein_lib::len_u64(piece.parts().len()))]);
        text(b, Role::Heading { level: 2 }, look::GOALS_SECTION_TITLE, &title);
        b.close();
        b.open(Role::Slot);
        b.style(look::FLIGHT_ROWS);
        for part in piece.parts() {
            self.part(b, part, piece.ways());
        }
        b.close();
        b.close();
    }

    fn part(&mut self, b: &mut Builder, part: &Part, ways: &[temper_client_protocol_wire::v1::WayRow]) {
        b.open(Role::Slot);
        b.style(look::FLIGHT_LINE);
        b.key(Key { owner: look::owner(), kind: 360, a: part.line.chip.task, b: 0 });
        if let Some(recipe) = part.recipe()
            && !recipe.is_empty()
        {
            tag(b, ways, recipe, true);
        } else {
            empty(b);
        }
        b.open(Role::Slot);
        b.style(look::FLIGHT_NAME);
        let title = crate::common::chat::row_title(first_line(part.line.chip.title.bytes()));
        crate::bindings::link(b, &title, self.bindings.insert(Act::Go { address: part.address() }));
        b.hint(part.line.chip.title.bytes());
        b.style(look::FLIGHT_LINK);
        b.open(Role::Text);
        b.run(Run::Plain, &title);
        b.close();
        b.close();
        if let Some(owed) = flight::reds(self.words, part.reds_owed.unwrap_or_default()) {
            text(b, Role::Text, look::FLIGHT_REDS, &owed);
        }
        b.close();
        if let Some(end) = part.end() {
            empty(b);
            let at = match end.at {
                Some(at) => self.times.say(self.words, TimeForm::Clock, at),
                None => Box::default(),
            };
            flight::count_cell(b, &at);
            b.open(Role::Text);
            b.style(look::FLIGHT_STATE);
            ending_mark(b, end.state);
            b.text(Run::Plain, &concat(&[b" ", &self.words.say(end_words(end.state).2, &[])]));
            b.close();
        } else {
            let c::OrdinaryDelegates { done, running: live, waiting, total } = part.line.ordinary_delegates;
            if total > 0 {
                let progress = work::Progress { done, live, waiting, total };
                let count = self.bar(b, progress);
                flight::count_cell(b, &count);
            } else {
                empty(b);
                flight::count_cell(b, b"");
            }
            self.state(b, goals::state(&part.line.chip, part.waiting_on_you, false, total), true);
        }
        b.close();
    }

    fn bar(&self, b: &mut Builder, progress: work::Progress) -> Box<[u8]> {
        let count = flight::count_words(self.words, progress.done, progress.total);
        flight::bar(b, self.words, progress, &count);
        count
    }

    fn state(&self, b: &mut Builder, state: goals::State, row: bool) {
        use goals::State;
        let word = match state {
            State::Needs { .. } => Word::PieceNeeds,
            State::Paused => Word::HomeWorkPaused,
            State::Waits(_) | State::WaitsForRoom => Word::HomeWorkWaiting,
            State::Planning => Word::GoalPlanning,
            State::Running => Word::Running,
            State::Landed => Word::GoalLandedAlone,
            State::Closed => Word::GoalClosed,
            State::Failed => Word::GoalFailed,
        };
        let signal = word == Word::PieceNeeds;
        if row || signal {
            b.open(Role::Text);
            if row {
                b.style(look::FLIGHT_STATE);
            }
            if signal {
                b.style(look::PIECE_SIGNAL);
            }
            b.run(Run::Plain, &self.words.say(word, &[]));
            b.close();
        } else {
            fact(b, Run::Plain, &self.words.say(word, &[]));
        }
    }

    fn ended_at(&mut self, word: Word, at: Option<Wall>) -> Box<[u8]> {
        let outcome = self.words.say(word, &[]);
        match at {
            Some(at) => concat(&[&outcome, &self.clock_words(Word::PieceAt, at)]),
            None => outcome,
        }
    }

    fn clock_words(&mut self, word: Word, at: Wall) -> Box<[u8]> {
        self.words.say(word, &[Hole::Name(self.times.say(self.words, TimeForm::Clock, at))])
    }

    fn tell(&mut self, b: &mut Builder, root: &Domain, piece: &Piece, me: &c::Me) {
        let over = composer::over(piece.words(), piece.beyond(), me.words_bytes);
        let sending = piece.sending(Sending::Message);
        b.open(Role::Slot);
        b.style(look::ASK_LINE);
        b.style(look::PIECE_TELL);
        b.open(Role::TextField);
        b.name(&self.words.say(Word::PieceTell, &[]));
        b.placeholder(&self.words.say(Word::PieceTellPlaceholder, &[]));
        if piece.composer_focus() != 0 && root.pages().switcher().renaming().is_none() {
            b.focus(piece.composer_focus());
        }
        if !sending && over == 0 {
            b.state(State::SubmitsOnEnter);
        } else {
            self.bindings.block_submissions();
        }
        b.value(piece.words(), temper_client_domain::pages::shown(root.pages()));
        b.bind(self.bindings.insert(Act::MessageWords { words: Box::default() }));
        b.close();
        self.button(b, Word::Send, Act::Send, piece.words().is_empty() || over != 0 || sending);
        b.close();
        super::super::session::over(b, self.words, over);
        if let Some(outcome) = piece.outcome() {
            crate::common::chats::outcome_text(b, self.words, outcome, 0);
        }
    }

    fn foot(&mut self, b: &mut Builder, piece: &Piece) {
        b.open(Role::Paragraph);
        b.style(look::PIECE_FOOT);
        if let Some(way) = piece.way() {
            b.text(Run::Plain, &way.headline);
            if let Some(line) = &way.line {
                b.text(Run::Plain, b" ");
                b.text(Run::Plain, line);
            }
            b.text(Run::Plain, b" ");
        }
        link(b, self.words, self.bindings, &self.words.say(Word::PieceDetails, &[]), piece.details_address());
        b.close();
        b.close();
    }

    fn button(&mut self, b: &mut Builder, word: Word, act: Act, disabled: bool) {
        b.open(Role::Button);
        b.name(&self.words.say(word, &[]));
        if disabled {
            b.state(State::Disabled);
        }
        b.bind(self.bindings.insert(act));
        b.close();
    }
}

fn tag(b: &mut Builder, ways: &[temper_client_protocol_wire::v1::WayRow], name: &[u8], part: bool) {
    let mut place = 0;
    for (index, way) in ways.iter().enumerate() {
        if way.name.as_ref() == name {
            place = u32::try_from(index).expect("ways fit").checked_add(1).expect("ways fit");
            break;
        }
    }
    b.open(Role::Text);
    b.style(look::FLIGHT_TAG);
    b.style(if part && place == 0 { look::FLIGHT_RECIPE } else { flight::palette(place) });
    b.run(Run::Plain, name);
    b.close();
}

fn empty(b: &mut Builder) {
    b.open(Role::Text);
    b.close();
}

fn separator(b: &mut Builder) {
    b.open(Role::Text);
    b.run(Run::Plain, "·".as_bytes());
    b.close();
}

fn fact(b: &mut Builder, run: Run, said: &[u8]) {
    b.open(Role::Text);
    b.style(look::PIECE_FACT);
    b.run(run, said);
    b.close();
}

fn first_line(title: &[u8]) -> &[u8] {
    let mut end = 0_usize;
    for byte in title {
        if *byte == b'\n' {
            break;
        }
        end = end.checked_add(1).expect("title length fits");
    }
    title.get(..end).expect("end lies within the title")
}

fn ending_mark(b: &mut Builder, ending: Ending) {
    let (mark, style, _) = end_words(ending);
    b.open(Role::Text);
    b.style(style);
    b.run(Run::Plain, mark.as_bytes());
    b.close();
}

const fn end_words(end: Ending) -> (&'static str, Style, Word) {
    match end {
        Ending::Landed => ("✓", look::FLIGHT_GOOD, Word::GoalLandedAlone),
        Ending::Done => ("✓", look::FLIGHT_GOOD, Word::MsDone),
        Ending::SetAside => ("–", look::FLIGHT_MUTED, Word::PieceAside),
        Ending::Failed => ("✕", look::PIECE_SIGNAL, Word::GoalFailed),
        Ending::Closed => ("–", look::FLIGHT_MUTED, Word::GoalClosed),
        Ending::Ended => ("–", look::FLIGHT_MUTED, Word::MsEnded),
    }
}

fn closed_by_you(task: &c::Task, me: Option<&c::Me>) -> bool {
    if let Some(c::ChipEnding::Cancelled { by: c::Requester::Person(party), .. }) = &task.chip.details.details.ending
        && let Some(me) = me
    {
        return *party == me.party.number;
    }
    false
}
