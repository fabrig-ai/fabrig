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
    Verify { sign_in: u64, person: u64, reply: ReplyTo, answer: ForgeReadAnswer },
    Ready(Delivery),
}

fn ready(reply: ReplyTo, row: Option<forge::Playground>, tours: Box<[TourProgress]>) -> Reading {
    Reading::Ready(Delivery::ForgeRead { reply, answer: ForgeReadAnswer::Playground { row, tours } })
}

impl Ledger {
    #[must_use]
    pub fn read(&self, forge: &forge::Domain, reply: ReplyTo, sign_in: u64, person: u64) -> Reading {
        let Some(row) = forge.playground().copied() else {
            return ready(reply, None, Box::new([]));
        };
        let mut tours = self.snapshot(forge, &row);
        let mut remaining = Queue::uncapped();
        for (index, tour) in tours.iter_mut().enumerate() {
            let Some(reached) = &mut tour.reached else { continue };
            let number = u32::try_from(index).expect("bounded tours");
            // Needs you identities belong to the question's recipient, the tour's person.
            if let Some(TourFocus::Need { .. }) = &reached.focus
                && !owned(&self.armed, number, person)
            {
                reached.focus = None;
            }
            if let Some(focus) = &reached.focus {
                match focus {
                    TourFocus::Offer { chat, .. } => remaining.push((number, *chat)),
                    TourFocus::ChatWork { task } | TourFocus::Need { task, .. } | TourFocus::FailedCheck { task } => {
                        remaining.push((number, *task));
                    }
                    TourFocus::Work { tasks } => {
                        for &task in tasks {
                            remaining.push((number, task));
                        }
                    }
                }
            }
        }
        let Some(checking) = remaining.pop() else {
            return ready(reply, Some(row), tours);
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
            for tour in &mut tours {
                if let Some(reached) = &mut tour.reached {
                    reached.focus = None;
                }
            }
            return ready(read.reply, row, tours);
        }
        let (index, task) = read.checking;
        let visible = project.is_some() && project == read.row.project;
        if !visible
            && let Some(tour) = read.tours.get_mut(usize::try_from(index).expect("tour ordinal"))
            && let Some(reached) = &mut tour.reached
        {
            redact(reached, task);
        }
        if let Some(checking) = read.remaining.pop() {
            read.checking = checking;
            Reading::Check(read)
        } else {
            Reading::Verify {
                sign_in: read.sign_in,
                person: read.person,
                reply: read.reply,
                answer: ForgeReadAnswer::Playground { row: Some(read.row), tours: read.tours },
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

fn redact(reached: &mut TourReached, task: u64) {
    if let Some(TourFocus::Work { tasks }) = &mut reached.focus {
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
