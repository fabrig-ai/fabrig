//! Dials and decisions (temper/docs/design/domain/forge/attention.md, 4, 5).
use crate::{Answered, Domain, Key, Limits, NamedCall, Request, Stored};
use alloc::boxed::Box;
use skein_lib::{Env, List, Queue, ReplyTo, Token, Writer, bytes};
pub use temper_engine_domain_forge_vocabulary::away::*;
use temper_protocol_reaches::{Ask, Classes, Subject, judge};

pub(crate) fn set_dial(
    d: &mut Domain,
    request: Token,
    token: Token,
    party: u64,
    project: u32,
    position: DialPosition,
    out: &mut Queue<Request>,
) {
    let key = (party, project);
    let answer = if d.person_dial(party, project) == position {
        SetDialAnswer::Dial
    } else if !d.dials.contains_key(&key) && d.dials.len() == d.dials.capacity() {
        SetDialAnswer::TooLarge
    } else {
        let row = Dial { party, project, position };
        d.dials.insert(key, row).expect("dial room checked");
        out.push(Request::Save { record: Stored::Dial(row), release: None, read_afresh: None });
        out.push(Request::Marked { tasks: Box::new([DIAL_SUBJECT]) });
        SetDialAnswer::Dial
    };
    d.connect.answer(request, token, Answered::SetDial(answer), out);
}

#[expect(clippy::too_many_arguments, reason = "the named call and its caller cross the boundary whole")]
pub(crate) fn decided(
    d: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    key: NamedCall,
    party: u64,
    project: u32,
    task: u64,
    always: bool,
    work_classes: Option<Classes>,
    answering: Option<(DecisionAnswer, Box<[u8]>)>,
    call: DecidedCall,
    out: &mut Queue<Request>,
) {
    let Some(words) = call.options.get(usize::from(call.took)) else {
        out.push(Request::Decided { to, key, took: None, reach: None, question: None });
        return;
    };
    let dial = d.person_dial(party, project);
    let ask = Ask { kind: call.kind, paths: &call.paths, under: call.under, dial, always };
    let reach = judge(&d.decision_classes(project, work_classes), &ask);
    let took = if reach.decided() { Some(words.clone()) } else { None };
    let question = match &answering {
        Some((answered, _)) if took.is_some() => Some(QuestionDecision::Answer {
            asker: answered.asker,
            question: answered.question,
            words: bytes::concat(&[words, b"\n\n", &call.why]),
        }),
        Some((answered, original)) => Some(QuestionDecision::Ask {
            asker: answered.asker,
            question: answered.question,
            words: decided_card_words(&call, original, words),
        }),
        None => None,
    };
    let (options, index, why) =
        if took.is_some() { (call.options, Some(call.took), call.why) } else { (Box::default(), None, Box::default()) };
    let row = Decided {
        project,
        number: 0,
        party,
        task,
        at: env.wall,
        question: call.question,
        options,
        took: index,
        why,
        overturned: false,
        reach,
        goal: None,
        answered: match answering {
            Some((answer, _)) => Some(answer),
            None => None,
        },
    };
    let kept = d.write_decided(env, row, out).is_some();
    // Asking with a card doesn't need a slot in the person's decision list.
    let (took, question) = match question {
        question @ Some(QuestionDecision::Ask { .. }) => (None, question),
        question @ (Some(QuestionDecision::Answer { .. }) | None) => {
            if kept {
                (took, question)
            } else {
                (None, None)
            }
        }
    };
    out.push(Request::Decided { to, key, took, reach: Some(reach), question });
}

/// Render the card's words from an admitted call, also used to lay a playground card.
#[must_use]
pub fn decided_card_words(call: &DecidedCall, original: &[u8], recommended: &[u8]) -> Box<[u8]> {
    let first = original.get(..bytes::line_end(original).unwrap_or(original.len())).expect("first line");
    let first = bytes::utf8_prefix(first, DECIDED_QUESTION_BYTES);
    // The call bounds (400 + 400 + six 120-byte choices) and the original's
    // first line fit the card's report contract, including all separators.
    let mut size = Writer::measure(4096);
    write_card(&mut size, call, first, recommended);
    let mut text = Writer::new(size.written());
    write_card(&mut text, call, first, recommended);
    text.finish()
}

fn write_card(text: &mut Writer, call: &DecidedCall, first: &[u8], recommended: &[u8]) {
    write_flat(text, &call.question);
    text.put(b"\n\n").expect("card context separator");
    text.put(&call.why).expect("bounded reason");
    text.put(b"\n\nYour work asks: ").expect("original question introduction");
    text.put(first).expect("bounded question excerpt");
    text.put(b"\n\nChoice: ").expect("first choice prefix");
    write_flat(text, recommended);
    text.put(b" (recommended)").expect("recommendation marker");
    for (index, option) in call.options.iter().enumerate() {
        if index != usize::from(call.took) {
            text.put(b"\nChoice: ").expect("choice prefix");
            write_flat(text, option);
        }
    }
}

fn write_flat(text: &mut Writer, words: &[u8]) {
    let mut cr = false;
    for &byte in words {
        if !(cr && byte == b'\n') {
            text.put(&[if bytes::is_line_end(byte) { b' ' } else { byte }]).expect("bounded single line");
        }
        cr = byte == b'\r';
    }
}

struct DecidedSlot {
    number: u32,
    evict: Option<u32>,
}

fn decided_slot(
    d: &Domain,
    env: &Env<Limits>,
    project: u32,
    mut erases: Option<&mut List<u32>>,
) -> Option<DecidedSlot> {
    let mut count = 0_u32;
    let mut highest = 0_u32;
    let mut oldest = None;
    for ((_, number), row) in d.decisions.range((project, 0)..=(project, u32::MAX)) {
        highest = *number;
        let age = env.wall.as_nanos().saturating_sub(row.at.as_nanos());
        if age > DECIDED_KEPT_NS {
            if let Some(erases) = &mut erases {
                erases.push(*number).expect("bounded project decisions");
            }
        } else {
            count = count.checked_add(1).expect("bounded decision rows");
            if age > DECIDED_DAY_NS {
                match oldest {
                    Some((at, _)) if at <= row.at => {}
                    Some(_) | None => oldest = Some((row.at, *number)),
                }
            }
        }
    }
    let evict = if count >= env.limits.decided_per_project {
        let (_, number) = oldest?;
        Some(number)
    } else {
        None
    };
    Some(DecidedSlot { number: highest.checked_add(1).expect("project decision number fits u32"), evict })
}

impl Domain {
    /// Resolve the table for both the judgment and the brief (temper/docs/design/domain/forge/attention.md, 5).
    #[must_use]
    pub fn decision_classes(&self, project: u32, work: Option<Classes>) -> Classes {
        let project = self.project_classes(project);
        let Some(mut work) = work else { return project };
        let mut items = List::from_boxed(work.items);
        let sets = u32::try_from(project.sets.len()).expect("bounded project sets");
        items.raise(items.len().saturating_add(sets));
        for item in project.items {
            if let Subject::Set(_) = item.subject {
                items.push(item).expect("one item per project set");
            }
        }
        work.items = items.into_boxed();
        work.sets = project.sets;
        work
    }
}

pub(crate) fn overturn(
    d: &mut Domain,
    request: Token,
    token: Token,
    party: u64,
    project: u32,
    number: u32,
    out: &mut Queue<Request>,
) {
    let answer = match d.decisions.get_mut(&(project, number)) {
        Some(row) if row.party == party && row.took.is_some() => {
            if row.overturned {
                OverturnAnswer::Already
            } else {
                row.overturned = true;
                out.push(Request::Save { record: Stored::Decided(row.clone()), release: None, read_afresh: None });
                out.push(Request::Marked { tasks: Box::new([decided_subject(project)]) });
                OverturnAnswer::Overturned
            }
        }
        Some(_) | None => OverturnAnswer::Unknown,
    };
    d.connect.answer(request, token, Answered::Overturn(answer), out);
}

fn erase_decided(d: &mut Domain, project: u32, number: u32, out: &mut Queue<Request>) {
    if let Some(row) = d.decisions.remove(&(project, number))
        && row.answered.is_some()
    {
        out.push(Request::CopyJudgementErased { chat: row.task });
    }
    out.push(Request::Erase { key: Key::Decided { project, number } });
}

pub(crate) fn erase_project(d: &mut Domain, project: u32, out: &mut Queue<Request>) {
    let mut erases = List::with_capacity(d.dials.len());
    for ((party, held), _) in &d.dials {
        if *held == project {
            erases.push(*party).expect("bounded dial rows");
        }
    }
    if !erases.is_empty() {
        for party in erases.into_boxed() {
            d.dials.remove(&(party, project));
            out.push(Request::Erase { key: Key::Dial { party, project } });
        }
        out.push(Request::Marked { tasks: Box::new([DIAL_SUBJECT]) });
    }
    let mut erases = List::with_capacity(d.decisions.len());
    for ((_, number), _) in d.decisions.range((project, 0)..=(project, u32::MAX)) {
        erases.push(*number).expect("bounded project decisions");
    }
    if !erases.is_empty() {
        for number in erases.into_boxed() {
            erase_decided(d, project, number, out);
        }
        out.push(Request::Marked { tasks: Box::new([decided_subject(project)]) });
    }
}

impl Domain {
    #[must_use]
    pub fn person_dial(&self, party: u64, project: u32) -> DialPosition {
        match self.dials.get(&(party, project)) {
            Some(row) => row.position,
            None => DialPosition::AsSet,
        }
    }

    /// Whether an admitted project can write a decision at this wall without erasing a row inside its day.
    #[must_use]
    pub fn decided_room(&self, env: &Env<Limits>, project: u32) -> bool {
        decided_slot(self, env, project, None).is_some()
    }

    /// Sweep expired decisions and write an admitted project's row, replacing its number.
    /// At the bound, only the oldest row past its day can make room.
    #[must_use]
    pub fn write_decided(&mut self, env: &Env<Limits>, mut row: Decided, out: &mut Queue<Request>) -> Option<u32> {
        let project = row.project;
        let mut erases = List::with_capacity(env.limits.decided_per_project);
        let slot = decided_slot(self, env, project, Some(&mut erases));
        let swept = !erases.is_empty();
        for number in erases.into_boxed() {
            erase_decided(self, project, number, out);
        }
        let Some(slot) = slot else {
            if swept {
                out.push(Request::Marked { tasks: Box::new([decided_subject(project)]) });
            }
            return None;
        };
        if let Some(number) = slot.evict {
            erase_decided(self, project, number, out);
        }
        row.number = slot.number;
        self.decisions.insert((project, slot.number), row.clone()).expect("admitted project's decision room");
        out.push(Request::Save { record: Stored::Decided(row), release: None, read_afresh: None });
        out.push(Request::Marked { tasks: Box::new([decided_subject(project)]) });
        Some(slot.number)
    }

    pub(crate) fn dials_view(&self, party: u64) -> DialsView {
        let mut rows = List::with_capacity(self.dials.len());
        for (_, row) in self.dials.range((party, 0)..=(party, u32::MAX)) {
            rows.push(*row).expect("bounded dial rows");
        }
        DialsView { rows: rows.into_boxed() }
    }
    /// Whether the project's decided subject contains a taken decision, optionally by or starting this task.
    #[must_use]
    pub fn has_decided_for(&self, project: u32, task: Option<u64>) -> bool {
        for (_, row) in self.decisions.range((project, 0)..=(project, u32::MAX)) {
            if row.took.is_some() && (task.is_none() || task == Some(row.task) || task == row.goal) {
                return true;
            }
        }
        false
    }
    /// The pushed head visible to the forge at judgement, for a change's question alone.
    #[must_use]
    pub fn question_head(&self, asker: u64) -> Option<Box<[u8]>> {
        let row = self.change(asker)?;
        let name = crate::tiers::name(row.repository, &row.branch);
        let head = self.branch_head(&name).or(row.change.last_head)?;
        Some(crate::commit_text(&head))
    }

    /// Kept judgements linking this person's chat to a question of its work.
    #[must_use]
    pub fn chat_judgements(&self, project: u32, party: u64, chat: u64) -> List<&Decided> {
        let mut rows = List::with_capacity(self.decisions.len());
        for (_, row) in self.decisions.range((project, 0)..=(project, u32::MAX)) {
            if row.party == party && row.task == chat && row.answered.is_some() {
                rows.push(row).expect("subset of the kept judgements");
            }
        }
        rows
    }

    pub(crate) fn decisions_view(&self, project: u32, party: u64) -> DecisionsView {
        let shown = u32::try_from(DECISIONS_SHOWN).expect("document bound fits");
        let mut rows = List::with_capacity(shown);
        let mut asked = List::with_capacity(shown);
        let mut cut = false;
        for (_, row) in self.decisions.range((project, 0)..=(project, u32::MAX)).rev() {
            if row.party != party {
                continue;
            }
            match row.took {
                Some(index) => {
                    if rows.len() == shown {
                        cut = true;
                        continue;
                    }
                    let took = row.options.get(usize::from(index)).expect("restored taken option checked").clone();
                    rows.push(DecisionView {
                        number: row.number,
                        task: row.task,
                        at: row.at,
                        question: row.question.clone(),
                        took,
                        why: row.why.clone(),
                        overturned: row.overturned,
                        reach: row.reach,
                        facts: None,
                        answered: row.answered.clone(),
                        goal: row.goal,
                        goal_title: None,
                    })
                    .expect("document room checked");
                }
                None => {
                    if asked.len() == shown {
                        cut = true;
                        continue;
                    }
                    asked
                        .push(AskedView {
                            number: row.number,
                            task: row.task,
                            at: row.at,
                            reach: row.reach,
                            answered: row.answered.clone(),
                        })
                        .expect("document room checked");
                }
            }
        }
        let mut rows = rows.into_boxed();
        let mut asked = asked.into_boxed();
        rows.reverse();
        asked.reverse();
        DecisionsView { project, rows, asked, cut }
    }
}
