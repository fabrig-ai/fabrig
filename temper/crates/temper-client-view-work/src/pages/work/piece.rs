//! The browser's Work page (temper/docs/design/client/pages/piece.md, 1–3).
mod timeline;

use super::super::needs;
use super::{flight, link, look, project_label, section, text};
use crate::{
    bindings::Bindings,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Key, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain, address,
    pages::{
        Act, composer,
        goal::first_line,
        goals,
        task::{DocumentRead, ReadEnd, Sending},
        work::{
            self, Doing, RowState,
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
            let mut view = View { words, bindings, times, me };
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
    me: Option<&'a c::Me>,
}

fn link_address(target: Address, me: Option<&c::Me>) -> Address {
    if let Address::Tasks { project, task: Some(task), .. } = target
        && !named_project(me, project)
    {
        return Address::Work { task };
    }
    target
}

fn named_project(me: Option<&c::Me>, project: u32) -> bool {
    if let Some(me) = me { address::project_name(me, project).is_some() } else { false }
}

impl View<'_> {
    fn head(&mut self, b: &mut Builder, piece: &Piece, task: &c::Task, me: Option<&c::Me>, offers: Offers) {
        let title = first_line(task.chip.title.bytes());
        let progress = piece.progress();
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
            tag(b, name, piece.tag_place(name), task.work != piece.number());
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
        let has_track = progress.shares.total > 0 || !work::is_change(&task.chip);
        if has_track {
            b.open(Role::Slot);
            b.style(look::PIECE_PROGRESS);
            if progress.shares.total == 0 {
                flight::track(b, self.words, piece.state() == Some(work::piece::State::Live(goals::State::Running)));
            } else {
                let count = flight::count_words(self.words, progress.shares.done, progress.shares.total);
                flight::bar(b, self.words, progress.shares, &count);
            }
        }
        let run = if named_project(me, task.project) { piece.run_address() } else { None };
        b.open(Role::Paragraph);
        b.style(look::PIECE_FACTS);
        if run.is_some() && self.words.shell == Shell::Terminal {
            b.state(State::InlineActs);
        }
        if let Some(end) = end {
            let label = flight::end_label(end.state);
            let ended = self.ended_at(label.word, end.at);
            if let Ending::Failed | Ending::Closed = end.state {
                b.open(Role::Text);
                b.style(look::PIECE_FACT);
                label.mark(b);
                b.text(Run::Plain, &concat(&[b" ", &ended]));
                b.close();
            } else {
                label.mark(b);
                fact(b, Run::Plain, &ended);
            }
            if let Some(commit) = end.commit {
                separator(b);
                fact(b, Run::Code, &commit);
            }
        } else {
            self.live_facts(b, piece, progress);
        }
        if let Some(address) = run {
            let word = if let c::ChipExecutor::Agent { .. } = task.chip.executor {
                Word::PieceTranscript
            } else {
                Word::PieceLog
            };
            if self.words.shell == Shell::Terminal {
                self.words.text(b, Word::ToolSeparator, &[]);
            } else {
                separator(b);
            }
            link(b, self.words, self.bindings, &self.words.say(word, &[]), address);
            b.style(look::PIECE_FACT);
            b.style(look::PIECE_RUN);
            b.close();
        }
        b.close();
        if has_track {
            b.close();
        }
        b.close();
    }

    fn trail(&mut self, b: &mut Builder, piece: &Piece, project: u32, me: Option<&c::Me>) {
        let overview = project_label(self.words, me, project);
        b.open(Role::Navigation);
        b.name(&self.words.say(Word::PieceTrail, &[]));
        b.style(look::PIECE_TRAIL);
        link(b, self.words, self.bindings, &overview, Address::WorkOverview { project });
        b.close();
        for ancestor in piece.trail() {
            b.open(Role::Text);
            b.run(Run::Plain, "›".as_bytes());
            b.close();
            let title = crate::common::chat::cut_title(&ancestor.title, 40, false);
            link(b, self.words, self.bindings, &title, ancestor.address());
            if title != ancestor.title {
                b.hint(&ancestor.title);
            }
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
            let word = if end.state == Ending::Closed && by_you {
                Word::PieceClosedByYou
            } else {
                flight::end_label(end.state).word
            };
            let mut lead = self.ended_at(word, end.at);
            if let Some(first) = lead.first_mut() {
                first.make_ascii_uppercase();
            }
            return concat(&[&lead, b"."]);
        }
        let lead = if progress.shares.total == 0 {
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
            self.state(b, state);
        }
        if let Some(owed) = flight::reds(self.words, piece.reds_owed().unwrap_or_default()) {
            separator(b);
            flight::reds_cell(b, &owed, None);
        }
        if progress.shares.total > 0 {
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
            if p.shares.done != 0 && p.shares.done == p.landed { landed } else { done },
            &[Hole::Number(u64::from(p.shares.done)), Hole::Number(u64::from(p.shares.total))],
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
            Some(title) => needs::band_kicker(self.words, first_line(title)),
            None => name,
        };
        b.text(Run::Plain, &kicker);
        b.close();
        b.open(Role::Slot);
        b.style(look::PIECE_NEED_ROW);
        let question = needs::short_question(root, &need.card, self.words);
        text(b, Role::Paragraph, look::PIECE_NEED_Q, &question);
        needs::link(b, self.bindings, &self.words.say(Word::Answer, &[]), need.address.clone(), look::PIECE_ANSWER);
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
        let title = self.words.say(Word::PiecePartsCount, &[Hole::Number(skein_lib::len_u64(piece.parts().len()))]);
        section(b, self.words, &title, Some(&self.words.say(Word::PieceParts, &[])), None);
        b.close();
        b.open(Role::Slot);
        b.style(look::FLIGHT_ROWS);
        for part in piece.parts() {
            self.part(b, piece, part);
        }
        b.close();
        b.close();
    }

    fn part(&mut self, b: &mut Builder, piece: &Piece, part: &Part) {
        b.open(Role::Slot);
        b.style(look::FLIGHT_LINE);
        b.key(Key { owner: look::owner(), kind: 360, a: part.line.chip.task, b: 0 });
        if let Some(recipe) = part.recipe()
            && !recipe.is_empty()
        {
            tag(b, recipe, piece.tag_place(recipe), true);
        } else {
            empty(b);
        }
        b.open(Role::Slot);
        b.style(look::FLIGHT_NAME);
        let title = part.line.chip.title.bytes();
        let address = link_address(part.address(), self.me);
        flight::name_link(b, self.words, self.bindings, first_line(title), address, Some(title));
        if let Some(owed) = flight::reds(self.words, part.reds_owed.unwrap_or_default()) {
            flight::reds_cell(b, &owed, None);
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
            let label = flight::end_label(end.state);
            label.mark(b);
            b.text(Run::Plain, &concat(&[b" ", &self.words.say(label.word, &[])]));
            b.close();
        } else if let Some(state) = part.state() {
            self.live_part(b, piece.parts(), part, state);
        }
        b.close();
    }

    fn live_part(&self, b: &mut Builder, parts: &[Part], part: &Part, state: RowState) {
        let progress = part.progress();
        if work::is_change(&part.line.chip) {
            empty(b);
            b.open(Role::Text);
            b.style(look::FLIGHT_COUNT);
            b.hint(b"");
            b.close();
        } else if progress.total == 0 {
            flight::track(b, self.words, state == RowState::Live(Doing::Running));
            flight::count_cell(b, b"");
        } else {
            let count = flight::count_words(self.words, progress.done, progress.total);
            flight::bar(b, self.words, progress, &count);
            flight::count_cell(b, &count);
        }
        b.open(Role::Text);
        b.style(look::FLIGHT_STATE);
        let word = match state {
            RowState::WaitingOnYou => {
                b.style(look::FLIGHT_SIGNAL);
                Word::PieceNeeds
            }
            RowState::Paused => Word::HomeWorkPaused,
            RowState::Waiting => {
                if let c::WaitsOn::Dependencies { pending, count } = &part.line.waits_on
                    && let Some(hint) = after(self.words, parts, pending, *count)
                {
                    b.hint(&hint);
                }
                Word::HomeWorkWaiting
            }
            RowState::Live(Doing::Running) => Word::Running,
            RowState::Live(Doing::Building) => Word::WorkBuilding,
            RowState::Live(Doing::Repairing) => Word::HomeWorkRepairing,
            RowState::Live(Doing::Resolving) => Word::WorkResolving,
            RowState::Live(Doing::InReview) => Word::WorkInReview,
        };
        b.run(Run::Plain, &self.words.say(word, &[]));
        b.close();
    }

    fn state(&self, b: &mut Builder, state: goals::State) {
        use goals::State;
        let word = match state {
            State::Needs { .. } => Word::PieceNeeds,
            State::Paused => Word::HomeWorkPaused,
            State::Waits(_) | State::WaitsForRoom => Word::HomeWorkWaiting,
            State::Running => Word::Running,
            State::Landed => Word::GoalLandedAlone,
            State::Closed => Word::GoalClosed,
            State::Failed => Word::GoalFailed,
        };
        let signal = word == Word::PieceNeeds;
        let paused_fact = state == State::Paused;
        if signal || paused_fact {
            b.open(Role::Text);
            if signal {
                b.style(look::FLIGHT_SIGNAL);
            } else if paused_fact {
                b.style(look::FLIGHT_MUTED);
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

fn after(words: &Words, parts: &[Part], pending: &List<u64>, count: u32) -> Option<Box<[u8]>> {
    let more = count.saturating_sub(pending.len());
    let mut names = List::uncapped();
    for &task in pending {
        let title = match part_title(parts, task) {
            Some(title) => copy_of(title),
            None => words.say(Word::NeedPathTask, &[Hole::Number(task)]),
        };
        names.push(title).expect("one name per listed dependency");
    }
    if more > 0 {
        let tail = words.say(Word::HomeCardsMore, &[Hole::Number(u64::from(more))]);
        names.push(tail).expect("one item for unlisted dependencies");
    }
    if names.is_empty() {
        return None;
    }
    let prefix = words.say(Word::PieceAfter, &[]);
    let mut pieces: List<&[u8]> = List::uncapped();
    pieces.push(&prefix).expect("dependency hint prefix fits");
    let mut left = names.len();
    for name in &names {
        if left != names.len() {
            let separator: &[u8] = if left == 1 { b" and " } else { b", " };
            pieces.push(separator).expect("one separator per later dependency");
        }
        pieces.push(name).expect("one title per dependency");
        left = left.saturating_sub(1);
    }
    Some(concat(pieces.as_slice()))
}

fn part_title(parts: &[Part], task: u64) -> Option<&[u8]> {
    for part in parts {
        if part.line.chip.task == task {
            return Some(first_line(part.line.chip.title.bytes()));
        }
    }
    None
}

fn tag(b: &mut Builder, name: &[u8], place: u32, part: bool) {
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

pub(in crate::pages) fn separator(b: &mut Builder) {
    b.open(Role::Text);
    b.run(Run::Plain, "·".as_bytes());
    b.close();
}

fn fact(b: &mut Builder, run: Run, said: &[u8]) {
    styled_fact(b, run, said, None);
}

pub(in crate::pages) fn styled_fact(b: &mut Builder, run: Run, said: &[u8], style: Option<skein_ui::Style>) {
    b.open(Role::Text);
    b.style(look::PIECE_FACT);
    if let Some(style) = style {
        b.style(style);
    }
    b.run(run, said);
    b.close();
}

fn closed_by_you(task: &c::Task, me: Option<&c::Me>) -> bool {
    if let Some(c::ChipEnding::Cancelled { by: c::Requester::Person(party), .. }) = &task.chip.details.details.ending
        && let Some(me) = me
    {
        return *party == me.party.number;
    }
    false
}
