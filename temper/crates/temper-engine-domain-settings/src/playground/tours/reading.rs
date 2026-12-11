//! The playground read snapshots the ledger and requires ordinary task visibility.
use super::{Armed, Ledger, forge};
use alloc::boxed::Box;
use forge::playground_story::{TourFocus, TourProgress, TourReached};
use jig_domain_core::{
    self as core,
    engine::party,
    reads::{Answer, Read, Reader, Why},
};
use skein_lib::{List, Queue, ReplyTo, Token};
use temper_engine_domain_boundary::{Delivery, ForgeReadAnswer, routing::Work};

/// A read keeps a snapshot while checking its targets with ordinary task reads.
#[derive(Debug, Hash)]
pub struct ReadFlight {
    reply: ReplyTo,
    sign_in: u64,
    person: u64,
    row: forge::Playground,
    tours: Box<[TourProgress]>,
    checking: (u32, u64),
    remaining: Queue<(u32, u64)>,
}

impl ReadFlight {
    #[must_use]
    pub fn task_read(&self, token: Token) -> Work {
        let reader = Reader::Application { reply: ReplyTo::new(token), party: self.person };
        read_work(reader, Read::Task { task: self.checking.1 })
    }

    pub fn into_reply(self) -> ReplyTo {
        self.reply
    }
}

#[derive(Debug)]
pub enum Reading {
    Check(ReadFlight),
    Verify { sign_in: u64, person: u64, reply: ReplyTo, row: Option<forge::Playground>, tours: Box<[TourProgress]> },
    Ready(Delivery),
}

fn delivery(reply: ReplyTo, row: Option<forge::Playground>, tours: Box<[TourProgress]>) -> Delivery {
    Delivery::ForgeRead { reply, answer: ForgeReadAnswer::Playground { row, tours } }
}

/// Membership may have changed while an ordinary task read was in flight.
#[must_use]
pub fn checked(
    reply: ReplyTo,
    row: Option<forge::Playground>,
    mut tours: Box<[TourProgress]>,
    member: bool,
) -> Delivery {
    if !member {
        redact_all(&mut tours);
    }
    delivery(reply, row, tours)
}

impl Ledger {
    #[must_use]
    pub fn read(&self, forge: &forge::Domain, reply: ReplyTo, sign_in: u64, person: u64) -> Reading {
        let Some(row) = forge.playground().copied() else {
            return Reading::Ready(delivery(reply, None, Box::new([])));
        };
        let mut tours = self.snapshot(forge, &row);
        let mut remaining = Queue::uncapped();
        for (index, tour) in tours.iter_mut().enumerate() {
            let number = u32::try_from(index).expect("bounded tours");
            if let Some(chat) = tour.chat {
                remaining.push((number, chat));
            }
            if let Some(work) = tour.work
                && tour.chat != Some(work)
            {
                remaining.push((number, work));
            }
            // Needs you identities belong to the question's recipient, the tour's person.
            let recipient = owned(&self.armed, number, person);
            if !recipient {
                tour.answered_question = None;
            }
            if let Some(question) = tour.answered_question {
                if tour.chat != Some(question.task) && tour.work != Some(question.task) {
                    remaining.push((number, question.task));
                }
                if let Some(card) = question.card {
                    remaining.push((number, card));
                }
            }
            let Some(reached) = &mut tour.reached else { continue };
            if let Some(TourFocus::Need { .. }) = &reached.focus
                && !recipient
            {
                reached.focus = None;
            }
            if let Some(focus) = &reached.focus {
                for &task in targets(focus) {
                    if tour.chat != Some(task) && tour.work != Some(task) {
                        remaining.push((number, task));
                    }
                }
            }
        }
        let Some(checking) = remaining.pop() else {
            return Reading::Ready(delivery(reply, Some(row), tours));
        };
        Reading::Check(ReadFlight { reply, sign_in, person, row, tours, checking, remaining })
    }

    #[must_use]
    pub fn read_answered(&self, forge: &forge::Domain, mut read: ReadFlight, project: Option<u32>) -> Reading {
        if forge.playground() != Some(&read.row) {
            // A reset cannot complete a read carrying identities from the retired instance.
            let row = forge.playground().copied();
            let mut tours = match &row {
                Some(row) => self.snapshot(forge, row),
                None => Box::new([]),
            };
            redact_all(&mut tours);
            return Reading::Verify { sign_in: read.sign_in, person: read.person, reply: read.reply, row, tours };
        }
        let (index, task) = read.checking;
        let visible = project.is_some() && project == read.row.project;
        if !visible {
            let tour = read.tours.get_mut(usize::try_from(index).expect("tour ordinal")).expect("checked tour");
            redact_task(tour, task);
        }
        if let Some(checking) = read.remaining.pop() {
            read.checking = checking;
            Reading::Check(read)
        } else {
            Reading::Verify {
                sign_in: read.sign_in,
                person: read.person,
                reply: read.reply,
                row: Some(read.row),
                tours: read.tours,
            }
        }
    }
}

fn owned(armed: &List<Armed>, tour: u32, person: u64) -> bool {
    for row in armed {
        if row.tour == tour {
            return row.person == person;
        }
    }
    false
}

fn targets(focus: &TourFocus) -> &[u64] {
    match focus {
        TourFocus::Offer { chat, .. } => ::core::slice::from_ref(chat),
        TourFocus::ChatWork { task } | TourFocus::Need { task, .. } | TourFocus::FailedCheck { task } => {
            ::core::slice::from_ref(task)
        }
        TourFocus::Work { tasks } => tasks,
    }
}

fn redact_all(tours: &mut [TourProgress]) {
    for tour in tours {
        tour.chat = None;
        tour.work = None;
        tour.answered_question = None;
        if let Some(reached) = &mut tour.reached {
            reached.focus = None;
        }
    }
}

fn redact_task(tour: &mut TourProgress, task: u64) {
    if tour.chat == Some(task) {
        tour.chat = None;
    }
    if tour.work == Some(task) {
        tour.work = None;
    }
    if let Some(question) = tour.answered_question
        && (question.task == task || question.card == Some(task))
    {
        tour.answered_question = None;
    }
    if let Some(reached) = &mut tour.reached {
        redact_focus(reached, task);
    }
}

fn redact_focus(reached: &mut TourReached, task: u64) {
    let Some(focus) = &mut reached.focus else { return };
    if !targets(focus).contains(&task) {
        return;
    }
    if let TourFocus::Work { tasks } = focus {
        let mut visible = List::with_capacity(u32::try_from(tasks.len()).expect("bounded work focus"));
        for &number in tasks.as_ref() {
            if number != task {
                visible.push(number).expect("at most the previous targets");
            }
        }
        if !visible.is_empty() {
            *tasks = visible.into_boxed();
            return;
        }
    }
    reached.focus = None;
}

#[must_use]
pub fn denied(reply: ReplyTo, why: Why) -> Delivery {
    Delivery::Read { reply, answer: Answer::None(why) }
}

pub(super) fn read_work(reader: Reader, read: Read) -> Work {
    Work::Engine(core::Event::Party(party::In::Read { reader, read }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denying_one_destination_keeps_the_other_and_only_its_visible_focus() {
        let chat = 10;
        let task = 11;
        let observed = Some(skein_lib::Wall::from_nanos(123_456));
        let progress = TourProgress {
            started: true,
            chat: Some(chat),
            work: Some(task),
            answered_question: None,
            reached: Some(TourReached {
                step: 3,
                revision: 4,
                since: observed,
                focus: Some(TourFocus::ChatWork { task }),
            }),
        };
        let mut no_chat = progress.clone();
        redact_task(&mut no_chat, chat);
        assert_eq!(no_chat, TourProgress { chat: None, ..progress.clone() });

        let mut no_work = progress.clone();
        redact_task(&mut no_work, task);
        assert_eq!(no_work.chat, Some(chat));
        assert_eq!(no_work.work, None);
        assert_eq!(no_work.reached, Some(TourReached { step: 3, revision: 4, since: observed, focus: None }));
    }
}
