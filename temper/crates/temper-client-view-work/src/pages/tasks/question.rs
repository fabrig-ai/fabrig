//! A person task on Tasks (temper/docs/design/client/pages/tasks.md, 3.1).
use super::{Census, facts, text};
use crate::{
    accounts::words::join,
    bindings::{self, Bindings},
    look,
    words::{Shell, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{Duration, Wall};
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    address::{Filter, InboxDetail, NeedKey},
    delegation,
    pages::{
        Act, needs,
        task_detail::{State, TaskDetail},
    },
    question::{self, Parsed},
};

pub(super) struct Detail<'a> {
    root: &'a Domain,
    view: &'a Census<'a>,
    read: &'a TaskDetail,
    task: &'a c::Task,
    waiting_on_you: bool,
    state: State,
}

impl<'a> Detail<'a> {
    pub(super) fn new(
        root: &'a Domain,
        view: &'a Census<'a>,
        read: &'a TaskDetail,
        task: &'a c::Task,
        state: State,
    ) -> Self {
        let waiting_on_you = state == State::Live && needs::task_waits_on_reader(root, task);
        Self { root, view, read, task, waiting_on_you, state }
    }

    pub(super) fn draw(&self, b: &mut Builder, task_name: &[u8], bindings: &mut Bindings, times: &Times) {
        let in_words = question::task_in_words(self.task);
        self.head(b, bindings, task_name, in_words);
        let w = self.view.words;
        let task_title = facts::title(self.view, &self.task.chip);
        let words = self.read.person_words();
        let parsed = if in_words && let Some(words) = words { Some(question::parse(words, false)) } else { None };
        let title = match &parsed {
            Some(asked) if !asked.question.is_empty() => asked.question.as_ref(),
            Some(_) | None => task_title.words.as_ref(),
        };
        if words.is_some() {
            // The line terminal lifts a main heading to its frame. Keep this title after the task head.
            b.open(if w.shell == Shell::Terminal { Role::Paragraph } else { Role::Heading { level: 1 } });
            b.style(look::TASKS_DETAIL_TITLE);
            b.style(if title == task_title.words.as_ref() { task_title.style() } else { look::TASKS_TITLE });
            b.name(title);
            b.text(Run::Plain, title);
            b.close();
        }
        let answer = self.read.person_answer();
        let at = self.ending_at();
        let by = chosen_by(self.read.person_result());
        self.facts(b, bindings, title, answer.is_some(), at, by, times);
        if let Some(answer) = answer {
            self.answer(b, answer, at, by);
        }
        if let Some(asked) = &parsed {
            asked_body(b, w, &asked.context, Some(asked), self.report_words(answer));
        } else if let Some(words) = words {
            let context = crate::common::chat::words_past_title(words, self.task.chip.title.bytes()).unwrap_or(words);
            asked_body(b, w, context, None, None);
        }
    }

    fn head(&self, b: &mut Builder, bindings: &mut Bindings, task_name: &[u8], in_words: bool) {
        let w = self.view.words;
        let kind = if in_words { Word::NeedKindQuestion } else { Word::NeedKindPersonTask };
        let label = join(&[&w.say(kind, &[]), &w.say(Word::ToolSeparator, &[]), task_name]);
        b.open(Role::Slot);
        b.style(look::TASKS_DETAIL_HEAD);
        b.open(Role::Text);
        b.style(look::TASKS_KIND);
        b.style(look::HOME_TILE_KIND);
        if self.waiting_on_you {
            b.style(look::TASKS_KIND_OPEN);
        }
        b.run(Run::Plain, &label);
        b.close();
        if self.waiting_on_you {
            let address = Address::InboxDetail {
                filter: Filter { project: Some(self.task.project), ..Filter::ALL },
                detail: InboxDetail::Need(NeedKey::Task { task: self.task.chip.task, at: None }),
            };
            let label = w.say(Word::Answer, &[]);
            bindings::link(b, &label, bindings.insert(Act::Go { address }));
            b.style(look::PIECE_ANSWER);
            b.text(Run::Plain, &label);
            b.close();
        }
        b.close();
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the facts display the supplied answer identity and clock alongside live age"
    )]
    fn facts(
        &self,
        b: &mut Builder,
        bindings: &mut Bindings,
        title: &[u8],
        answered: bool,
        at: Option<Wall>,
        by: Option<u64>,
        times: &Times,
    ) {
        let w = self.view.words;
        b.open(Role::Group);
        b.style(look::TASKS_DETAIL_FACTS);
        label(b, w, Word::TasksState, false);
        if self.state == State::Live {
            b.open(Role::Text);
            let waiting = if self.waiting_on_you {
                w.say(Word::TasksWaitingOnYou, &[])
            } else if let c::ChipExecutor::Party { party } = self.task.chip.executor {
                w.say(Word::TasksWaitingOn, &[Hole::Name(self.person_name(party))])
            } else {
                w.say(Word::TasksWaiting, &[])
            };
            if self.waiting_on_you {
                text(b, Role::Text, look::TASKS_WAITING, &waiting);
            } else {
                b.text(Run::Plain, &waiting);
            }
            let asked = self.task.made;
            let wall = self.read.person_wall(self.view.tasks.now()).unwrap_or(times.now);
            let age = Duration::from_nanos(wall.as_nanos().saturating_sub(asked.as_nanos()));
            let since = w.say(Word::TasksSince, &[Hole::Name(facts::age(w, age)), Hole::Name(w.turn_clock(asked))]);
            b.text(Run::Plain, &join(&[&w.say(Word::ToolSeparator, &[]), &since]));
            b.close();
        } else {
            b.text(Run::Plain, &self.ended_state(answered, at, by));
        }
        b.close();
        label(b, w, Word::TasksQuestionAsked, false);
        b.text(Run::Plain, &w.turn_clock(self.task.made));
        b.close();
        if let Some(piece) = self.view.tasks.in_piece(self.task.chip.task)
            && let Some(name) = facts::named_piece(piece)
            && name.as_ref() != title
        {
            label(b, w, Word::TasksInLabel, true);
            b.open(Role::Text);
            super::super::ask::link(b, bindings, &name, Address::Work { task: piece.task });
            b.close();
            b.close();
        }
        if self.waiting_on_you
            && let Some(why) = needs::task_why(self.root, self.task)
            && let Some(words) = crate::shared::why_fact(self.root, w, &why)
        {
            label(b, w, Word::NeedsWhyYou, true);
            b.text(Run::Plain, &words);
            b.close();
        }
        b.close();
    }

    fn ended_state(&self, answered: bool, at: Option<Wall>, by: Option<u64>) -> Box<[u8]> {
        let w = self.view.words;
        if answered {
            let state = match by {
                Some(by) => w.say(Word::TasksAnsweredBy, &[Hole::Name(self.person_name(by))]),
                None => w.say(Word::TasksAnswered, &[]),
            };
            return if let Some(at) = at {
                join(&[&state, &w.say(Word::ToolSeparator, &[]), &w.turn_clock(at)])
            } else {
                state
            };
        }
        match self.state {
            State::Ended => {
                if let Some(at) = at {
                    w.say(Word::TasksClosedAt, &[Hole::Name(w.turn_clock(at))])
                } else {
                    w.say(Word::TasksClosed, &[])
                }
            }
            State::ReadingEnd => w.say(Word::TasksResultReading, &[]),
            State::EndUnavailable => w.say(Word::TasksResultUnavailable, &[]),
            State::Pending | State::Unavailable(_) | State::Live => w.say(Word::TasksNotAvailable, &[]),
        }
    }

    fn ending_at(&self) -> Option<Wall> {
        if let Some(result) = self.read.person_result() {
            if result.at.is_some() {
                return result.at;
            }
            if let c::Ending::Cancelled { at: Some(at), .. } = result.ending {
                return Some(at);
            }
            if let c::Ending::Task(ending) = &result.ending
                && let c::ChipEnding::Cancelled { at, .. } = ending.as_ref()
            {
                return Some(*at);
            }
        }
        let details = &self.task.chip.details.details;
        if details.ended_at.is_some() {
            return details.ended_at;
        }
        if let Some(c::TaskResult::Ending(ending)) = &self.task.result
            && let c::ChipEnding::Cancelled { at, .. } = ending.as_ref()
        {
            return Some(*at);
        }
        if let Some(c::ChipEnding::Cancelled { at, .. }) = &details.ending {
            return Some(*at);
        }
        None
    }

    fn person_name(&self, party: u64) -> Box<[u8]> {
        let w = self.view.words;
        if self.is_you(party) {
            return w.say(Word::TasksYou, &[]);
        }
        for member in self.root.pages().wait_members(self.task.project) {
            if member.party == party && !member.name.bytes().is_empty() {
                return member.name.bytes().into();
            }
        }
        w.say(Word::TasksPerson, &[Hole::Number(party)])
    }

    fn is_you(&self, party: u64) -> bool {
        self.root.client().link().party == Some(party)
    }

    fn report_words(&self, answer: Option<&'a c::ResultValue>) -> Option<&[u8]> {
        if let Some(c::ResultValue::Report(report)) = answer {
            if report.cut { self.read.whole_report() } else { Some(report.bytes()) }
        } else {
            None
        }
    }

    fn answer(&self, b: &mut Builder, answer: &'a c::ResultValue, at: Option<Wall>, by: Option<u64>) {
        let w = self.view.words;
        let label = w.say(
            if by == self.root.client().link().party && by.is_some() {
                Word::TasksYourAnswer
            } else {
                Word::TasksTheAnswer
            },
            &[],
        );
        b.open(if w.shell == Shell::Terminal { Role::Slot } else { Role::Region });
        b.style(look::TASKS_ANSWER);
        if w.shell != Shell::Terminal {
            b.name(&label);
        }
        b.open(Role::Paragraph);
        b.style(look::TASKS_ANSWER_HEAD);
        text(b, Role::Text, look::TASKS_ANSWER_LABEL, &label);
        if let Some(at) = at {
            if w.shell == Shell::Terminal {
                w.text(b, Word::ToolSeparator, &[]);
            }
            text(b, Role::Text, look::TASKS_ANSWER_WHEN, &w.turn_clock(at));
        }
        b.close();
        if let c::ResultValue::Report(_) = answer {
            if let Some(words) = self.report_words(Some(answer)) {
                text(b, Role::Paragraph, look::TASKS_ANSWER_WORDS, words);
            }
        } else {
            super::super::task::result_body(b, delegation::facts_with_result(self.task, self.read.person_result()), w);
        }
        b.close();
    }
}

fn chosen_by(result: Option<&c::Result>) -> Option<u64> {
    result?.details.as_ref()?.chosen_by
}

fn label(b: &mut Builder, w: &Words, word: Word, wide: bool) {
    b.open(Role::Paragraph);
    b.style(look::TASKS_FACT);
    if wide {
        b.style(look::NEED_FACT_WIDE);
    }
    text(b, Role::Text, look::TASKS_FACT_LABEL, &w.say(word, &[]));
    if w.shell == Shell::Terminal {
        w.text(b, Word::ToolSeparator, &[]);
    }
}

fn asked_body(b: &mut Builder, w: &Words, context: &[u8], parsed: Option<&Parsed>, answer: Option<&[u8]>) {
    let (saw, choices) = match parsed {
        Some(parsed) => (parsed.saw.as_deref(), parsed.choices.as_ref()),
        None => (None, &[][..]),
    };
    if context.is_empty() && saw.is_none() && choices.is_empty() {
        return;
    }
    b.open(Role::Slot);
    b.style(look::NEED_BODY);
    b.style(look::TASKS_ASKED);
    if !context.is_empty() {
        text(b, Role::Paragraph, look::ASK_CONTEXT, context);
    }
    if let Some(saw) = saw {
        super::super::ask::evidence(b, w, saw);
    }
    if !choices.is_empty() {
        let label = w.say(Word::TasksItOffered, &[]);
        b.open(if w.shell == Shell::Terminal { Role::Slot } else { Role::Region });
        b.style(look::TASKS_OFFERED);
        if w.shell != Shell::Terminal {
            b.name(&label);
        }
        b.open(Role::Heading { level: 2 });
        b.text(Run::Plain, &label);
        b.close();
        b.open(Role::List);
        for choice in choices {
            b.open(Role::Item);
            if choice.recommended {
                b.style(look::TASKS_OFFERED_REC);
            }
            let chosen = answer == Some(choice.words.as_ref());
            if chosen {
                b.style(look::TASKS_OFFERED_CHOSEN);
            }
            if chosen && w.shell == Shell::Terminal {
                b.text(Run::Plain, &join(&["✓ ".as_bytes(), &choice.words]));
            } else {
                b.text(Run::Plain, &choice.words);
            }
            if choice.recommended {
                text(b, Role::Text, look::TASKS_OFFERED_TAG, &w.say(Word::NeedsRecommended, &[]));
            }
            b.close();
        }
        b.close();
        b.close();
    }
    b.close();
}
