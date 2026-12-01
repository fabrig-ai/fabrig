//! A change's relay of its agents' questions (temper/docs/design/domain/forge/change/questions.md, 1).
use alloc::boxed::Box;
use skein_lib::{List, Wall, Writer, bytes};

use crate::{
    AMENDMENTS_KEPT, ANSWERS_KEPT, Amended, Answered, Blocked, Limits, Open, QUESTION_LINE, QUESTIONS_OPEN, Questions,
    Route, Stands,
};

/// A question one of the change's own agents asked, taken at this step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Asked<'a> {
    pub asker: u64,
    pub number: u64,
    pub words: &'a [u8],
}

/// The requester's answer, naming the change's own question credit (zero for a person task).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RelayAnswer<'a> {
    pub question: u64,
    pub words: &'a [u8],
}

/// What a step heard for the relay.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RelayHeard<'a> {
    /// The change task’s spec revision as this step reads it.
    pub revision: u64,
    /// Reasons taken at this step, in inbox order, under either route.
    pub amended: &'a [&'a [u8]],
    pub message_bytes: usize,
    pub asked: &'a [Asked<'a>],
    pub answer: Option<RelayAnswer<'a>>,
    /// Whether this step can pass a taken question to the requester.
    pub can_ask: bool,
    /// Askers among the open questions' that have ended.
    pub ended: &'a [u64],
    /// The change was released from its questions hold since its last step.
    pub released: bool,
    /// The first pending dependency that holds the answer, if any.
    pub dependency: Option<u64>,
    pub now: Wall,
}

/// What the root applies for a change's relay.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RelayAct {
    /// Answer the asker's question with these words.
    Answer { asker: u64, number: u64, words: Box<[u8]> },
    /// Tell the requester in the room the change's own question kept.
    Held { question: u64, blocked: Blocked },
    /// Tell the requester in ordinary message room, with the answer to the asker.
    Delivered { question: u64, since: Wall, asker: u64 },
    /// Ask the requester.
    Ask { asker: u64, number: u64, reasons: Box<[u8]> },
    /// Tell the requester that a question's asker ended.
    Left { asker: u64, number: u64, line: Box<[u8]>, answered: bool },
    /// Hold the change past its bound.
    Hold,
}

/// The relay's next record and the acts to commit with it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Relayed {
    pub questions: Questions,
    pub acts: Box<[RelayAct]>,
    /// Work is left for a later step because message room ran out.
    pub more: bool,
}

/// Decide the relay purely; `room` bounds all messages except the question's `Held` notice.
#[must_use]
pub fn relay(questions: &Questions, heard: &RelayHeard<'_>, limits: &Limits, mut room: usize) -> Relayed {
    let amended = keep_amendments(&questions.amended, heard);
    if questions.route == Route::None {
        return Relayed {
            questions: with_history(
                questions,
                questions.taken,
                questions.open.clone(),
                questions.answered.clone(),
                amended,
            ),
            acts: Box::new([]),
            more: false,
        };
    }
    let mut acts = List::uncapped();
    let mut more = false;
    let mut open = take_questions(questions, heard, &mut acts, &mut room, &mut more);
    let mut heard = *heard;
    let mut taken = questions.taken;
    let mut answered = questions.answered.clone();
    let mut done: usize = 0;
    for question in &mut open {
        if heard.ended.contains(&question.asker) && question.stands != Stands::Asked {
            break;
        }
        if question.stands == Stands::Asked
            && let Some(answer) = heard.answer
        {
            answered = keep_answer(&answered, question, answer.words, heard.revision);
            let ended = heard.ended.contains(&question.asker);
            let dependency = if ended { None } else { heard.dependency };
            if dependency.is_some() || room == 0 {
                acts.push(hold_answer(question, answer, dependency, heard.now)).expect("relay acts fit a list");
                more |= dependency.is_none();
                break;
            }
            if ended {
                room = room.saturating_sub(1);
                acts.push(left(question, true)).expect("relay acts fit a list");
                heard.answer = None;
                done = done.saturating_add(1);
                continue;
            }
        }
        let Ok(delivery) = prepare_held_delivery(question, &heard, room) else {
            more |= heard.dependency.is_none();
            break;
        };
        let Some(act) = next_act(question, &heard, limits, taken, questions.route) else { break };
        if act != RelayAct::Hold {
            if room == 0 {
                more = true;
                break;
            }
            room = room.saturating_sub(1);
        }
        if question.stands == Stands::Taken && act != RelayAct::Hold {
            taken = if heard.released { 1 } else { taken.saturating_add(1) };
            heard.released = false;
        }
        match &act {
            RelayAct::Answer { .. } => {
                match question.stands {
                    Stands::Asked => heard.answer = None,
                    Stands::Held { .. } => {}
                    Stands::Taken => unreachable!("a taken question is delegated or passed up"),
                }
                done = done.saturating_add(1);
                acts.push(act).expect("relay acts fit a list");
                if let Some(delivery) = delivery {
                    room = room.saturating_sub(1);
                    acts.push(delivery).expect("relay acts fit a list");
                }
            }
            RelayAct::Ask { .. } => {
                question.stands = Stands::Asked;
                acts.push(act).expect("relay acts fit a list");
                break;
            }
            RelayAct::Hold => {
                acts.push(act).expect("relay acts fit a list");
                break;
            }
            RelayAct::Left { .. } | RelayAct::Held { .. } | RelayAct::Delivered { .. } => {
                unreachable!("notices are emitted when working the answer or removing an ended question")
            }
        }
    }
    let remaining = open.get(done..).expect("only answered heads leave the open questions");
    Relayed {
        questions: with_history(questions, taken, Box::from(remaining), answered, amended),
        acts: acts.into_boxed(),
        more,
    }
}

// questions.md, 1, Its amendments, kept for later work: these commit with the step.
fn with_history(
    questions: &Questions,
    taken: u32,
    open: Box<[Open]>,
    answered: Box<[Answered]>,
    amended: Box<[Amended]>,
) -> Questions {
    Questions {
        route: questions.route,
        taken,
        open,
        waiting: questions.waiting.clone(),
        answered,
        amended,
        replies: questions.replies.clone(),
    }
}

fn keep_amendments(amended: &[Amended], heard: &RelayHeard<'_>) -> Box<[Amended]> {
    let mut kept = List::with_capacity(u32::try_from(AMENDMENTS_KEPT).expect("amendment bound fits u32"));
    let skip = amended.len().saturating_add(heard.amended.len()).saturating_sub(AMENDMENTS_KEPT);
    for previous in amended.get(skip.min(amended.len())..).expect("bounded skip") {
        kept.push(previous.clone()).expect("new amendment slots reserved");
    }
    for reason in heard.amended.get(skip.saturating_sub(amended.len())..).expect("bounded skip") {
        let reason = if reason.len() <= heard.message_bytes {
            bytes::copy_of(reason)
        } else {
            let mark = "…".as_bytes();
            let mark = mark.get(..mark.len().min(heard.message_bytes)).expect("bounded marker");
            // A message bound holds the UTF-8 marker whole.
            let mark = bytes::utf8_prefix(mark, mark.len());
            joined(bytes::utf8_prefix(reason, heard.message_bytes.saturating_sub(mark.len())), mark)
        };
        kept.push(Amended { revision: heard.revision, reason }).expect("new amendment slots reserved");
    }
    kept.into_boxed()
}

// questions.md, 1, Its answers, kept for later work: taking an Asked answer is the only write.
fn keep_answer(answered: &[Answered], question: &Open, answer: &[u8], revision: u64) -> Box<[Answered]> {
    let mut kept = List::with_capacity(u32::try_from(ANSWERS_KEPT).expect("answer bound fits u32"));
    let skip = answered.len().saturating_add(1).saturating_sub(ANSWERS_KEPT);
    for previous in answered.get(skip..).expect("only the oldest answers leave") {
        kept.push(previous.clone()).expect("one answer slot reserved");
    }
    kept.push(Answered {
        revision,
        asker: question.asker,
        number: question.number,
        line: question.line.clone(),
        answer: bytes::copy_of(answer),
    })
    .expect("one answer slot reserved");
    kept.into_boxed()
}

fn take_questions(
    questions: &Questions,
    heard: &RelayHeard<'_>,
    acts: &mut List<RelayAct>,
    room: &mut usize,
    more: &mut bool,
) -> Box<[Open]> {
    let cap = u32::try_from(QUESTIONS_OPEN).expect("the open question bound fits a u32");
    let mut open = List::with_capacity(cap);
    for question in &questions.open {
        if heard.ended.contains(&question.asker) && question.stands != Stands::Asked {
            if *room == 0 {
                *more = true;
            } else {
                *room = room.saturating_sub(1);
                match question.stands {
                    Stands::Taken => acts.push(left(question, false)).expect("relay acts fit a list"),
                    Stands::Held { .. } => acts.push(left(question, true)).expect("relay acts fit a list"),
                    Stands::Asked => unreachable!("an asked question waits for its answer"),
                }
                continue;
            }
        }
        open.push(question.clone()).expect("the record fits the open question bound");
    }
    for asked in heard.asked {
        if open.room() == 0 {
            break;
        }
        let question = Open {
            asker: asked.asker,
            number: asked.number,
            line: first_line(asked.words),
            words: bytes::copy_of(asked.words),
            stands: Stands::Taken,
            person: None,
        };
        open.push(question).expect("open question room was checked");
    }
    open.into_boxed()
}

fn hold_answer(question: &mut Open, answer: RelayAnswer<'_>, dependency: Option<u64>, now: Wall) -> RelayAct {
    let blocked = Blocked { dependency, since: now };
    question.stands =
        Stands::Held { answer: bytes::copy_of(answer.words), question: answer.question, blocked: Some(blocked) };
    RelayAct::Held { question: answer.question, blocked }
}

// A held answer and its delivery notice need room in the same step.
fn prepare_held_delivery(question: &mut Open, heard: &RelayHeard<'_>, room: usize) -> Result<Option<RelayAct>, ()> {
    match &mut question.stands {
        Stands::Taken | Stands::Asked => Ok(None),
        Stands::Held { question: number, blocked, .. } => {
            // Question zero has no requester-side credit for delivery notices.
            let needed = if *number == 0 { 1 } else { 2 };
            if heard.dependency.is_some() || room < needed {
                refresh_blocker(blocked, heard.dependency, heard.now);
                return Err(());
            }
            if *number != 0
                && let Some(blocked) = blocked
            {
                return Ok(Some(RelayAct::Delivered {
                    question: *number,
                    since: blocked.since,
                    asker: question.asker,
                }));
            }
            Ok(None)
        }
    }
}

fn refresh_blocker(blocked: &mut Option<Blocked>, dependency: Option<u64>, now: Wall) {
    if let Some(held) = blocked
        && held.dependency == dependency
    {
        return;
    }
    *blocked = Some(Blocked { dependency, since: now });
}

fn left(question: &Open, answered: bool) -> RelayAct {
    RelayAct::Left { asker: question.asker, number: question.number, line: question.line.clone(), answered }
}

fn next_act(question: &Open, heard: &RelayHeard<'_>, limits: &Limits, taken: u32, route: Route) -> Option<RelayAct> {
    let Open { asker, number, stands, .. } = question;
    let asker = *asker;
    let number = *number;
    match stands {
        Stands::Taken => {
            let spent = taken >= limits.questions;
            if spent && !heard.released {
                return Some(RelayAct::Hold);
            }
            if !heard.can_ask {
                return None;
            }
            match route {
                Route::Up => Some(RelayAct::Ask { asker, number, reasons: Box::new([]) }),
                Route::None => unreachable!("a route of none returns before taking questions"),
            }
        }
        Stands::Asked => Some(RelayAct::Answer { asker, number, words: bytes::copy_of(heard.answer?.words) }),
        Stands::Held { answer, .. } => Some(RelayAct::Answer { asker, number, words: answer.clone() }),
    }
}

fn first_line(words: &[u8]) -> Box<[u8]> {
    let end = match bytes::find(words, b"\n") {
        Some(end) => end,
        None => words.len(),
    };
    let line = words.get(..end).expect("the first newline is within the words");
    if line.len() <= QUESTION_LINE {
        return bytes::copy_of(line);
    }
    let mark = "…".as_bytes();
    let prefix = bytes::utf8_prefix(line, QUESTION_LINE.saturating_sub(mark.len()));
    joined(prefix, mark)
}

fn joined(prefix: &[u8], words: &[u8]) -> Box<[u8]> {
    let length = prefix.len().checked_add(words.len()).expect("question text and its prefix fit usize");
    let mut out = Writer::new(length);
    out.put(prefix).expect("the prefix fits its sized writer");
    out.put(words).expect("the words fit their sized writer");
    out.finish()
}
