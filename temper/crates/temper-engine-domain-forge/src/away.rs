//! Away spells and decisions (temper/docs/design/domain/forge/attention.md, 4, 5).
use crate::{Answered, Domain, Key, Limits, NamedCall, Request, Stored};
use alloc::boxed::Box;
use skein_lib::{Env, List, Queue, ReplyTo, Token, Wall};
pub use temper_engine_domain_forge_vocabulary::away::*;
use temper_protocol_reaches::{Ask, Classes, Reach, Subject, judge};

#[expect(clippy::too_many_arguments, reason = "the admitted switch request and decision environment")]
pub(crate) fn set_away(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    token: Token,
    party: u64,
    project: u32,
    on: bool,
    until: Option<Wall>,
    out: &mut Queue<Request>,
) {
    let key = (party, project);
    let held = d.aways.get(&key).copied();
    if held.is_none() && d.aways.len() == d.aways.capacity() {
        d.connect.answer(request, token, Answered::SetAway(SetAwayAnswer::TooLarge), out);
        return;
    }
    let (landed, main) = match d.project_facts.get(&project) {
        Some(row) => (row.landed, row.main),
        None => (0, 0),
    };
    let mut row = match held {
        Some(row) => row,
        None => Away { party, project, since: env.wall, until, landed, off: Some(env.wall), main },
    };
    if on {
        if !row.on_at(env.wall) {
            row.since = env.wall;
            row.landed = landed;
            row.main = main;
            row.off = None;
        }
    } else if row.on_at(env.wall) {
        row.off = Some(env.wall);
    } else if row.off.is_none() {
        row.off = row.until;
    }
    row.until = until;
    if held != Some(row) {
        d.aways.insert(key, row).expect("away room checked");
        out.push(Request::Save { record: Stored::Away(row), release: None, read_afresh: None });
        out.push(Request::Marked { tasks: Box::new([AWAY_SUBJECT]) });
    }
    d.connect.answer(request, token, Answered::SetAway(SetAwayAnswer::Away), out);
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
    answered: Option<DecisionAnswer>,
    call: DecidedCall,
    out: &mut Queue<Request>,
) {
    let Some(words) = call.options.get(usize::from(call.took)) else {
        out.push(Request::Decided { to, key, took: None, reach: None, question: None });
        return;
    };
    let away = match d.aways.get(&(party, project)) {
        Some(row) => row.on_at(env.wall),
        None => false,
    };
    let project_classes = d.project_classes(project);
    let ask = Ask { kind: call.kind, paths: &call.paths, under: call.under, away, always };
    let reach = match work_classes {
        Some(classes) => judge_work(classes, project_classes, ask),
        None => judge(&project_classes, &ask),
    };
    let took = if reach.decided() { Some(words.clone()) } else { None };
    let question = match &answered {
        Some(answered) if took.is_some() => Some(QuestionDecision::Answer {
            asker: answered.asker,
            question: answered.question,
            words: skein_lib::bytes::concat(&[words, b"\n\n", &call.why]),
        }),
        Some(answered) => Some(QuestionDecision::Suggest { question: answered.question, choice: words.clone() }),
        None => None,
    };
    let (options, index, why, suggestion) = if took.is_some() {
        (call.options, Some(call.took), call.why, None)
    } else if answered.is_some() {
        let suggestion = Suggestion { options: call.options, took: call.took, why: call.why };
        (Box::default(), None, Box::default(), Some(suggestion))
    } else {
        (Box::default(), None, Box::default(), None)
    };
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
        answered,
        suggestion,
    };
    let (took, question) = if d.write_decided(env, row, out).is_some() { (took, question) } else { (None, None) };
    out.push(Request::Decided { to, key, took, reach: Some(reach), question });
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

/// Use the work's kinds and the project's sets (temper/docs/design/domain/ways/README.md, 8).
fn judge_work(mut work: Classes, project: Classes, mut ask: Ask<'_>) -> Reach {
    if project.sets.is_empty() {
        return judge(&work, &ask);
    }
    let named = usize::from(ask.under).checked_sub(1);
    let mut items = List::from_boxed(work.items);
    let capacity = items.len().saturating_add(u32::try_from(project.items.len()).expect("bounded project classes"));
    items.raise(capacity);
    let mut set_under = None;
    for (index, item) in project.items.into_iter().enumerate() {
        if let Subject::Set(_) = item.subject {
            if item.words.is_empty() {
                items.push(item).expect("project items fit");
            } else if named == Some(index) {
                // A project set's worded item owns this number, even if its paths do not match.
                items.push(item).expect("project items fit");
                set_under = Some(u8::try_from(items.len()).expect("bounded work and project classes"));
            }
        }
    }
    work.items = items.into_boxed();
    work.sets = project.sets;
    let under = ask.under;
    if let Some(number) = set_under {
        ask.under = number;
    }
    let mut reach = judge(&work, &ask);
    if reach.under != 0 {
        reach.under = under;
    }
    reach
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
    let mut erases = List::with_capacity(d.aways.len());
    for ((party, held), _) in &d.aways {
        if *held == project {
            erases.push(*party).expect("bounded away rows");
        }
    }
    if !erases.is_empty() {
        for party in erases.into_boxed() {
            d.aways.remove(&(party, project));
            out.push(Request::Erase { key: Key::Away { party, project } });
        }
        out.push(Request::Marked { tasks: Box::new([AWAY_SUBJECT]) });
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
    pub fn person_away_at(&self, party: u64, project: u32, wall: Wall) -> bool {
        match self.aways.get(&(party, project)) {
            Some(row) => row.on_at(wall),
            None => false,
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

    pub(crate) fn aways_view(&self, party: u64) -> AwaysView {
        let mut rows = List::with_capacity(self.aways.len());
        for (_, row) in self.aways.range((party, 0)..=(party, u32::MAX)) {
            rows.push(*row).expect("bounded away rows");
        }
        AwaysView { rows: rows.into_boxed() }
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

    /// Whether a kept judgement already names this chat's question.
    #[must_use]
    pub fn judged_question(&self, project: u32, chat: u64, question: u64) -> bool {
        for (_, row) in self.decisions.range((project, 0)..=(project, u32::MAX)) {
            if row.task == chat
                && let Some(answered) = &row.answered
                && answered.question == question
            {
                return true;
            }
        }
        false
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
                            suggestion: row.suggestion.clone(),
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
