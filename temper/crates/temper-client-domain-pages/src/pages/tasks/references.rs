//! On-demand names and words for the census (temper/docs/design/client/pages/tasks.md, 2).
use super::{Census, Request, read, unwatch};
use alloc::boxed::Box;
use jig_client::{Handle, Readout, contract as c, shapes};
use skein_lib::{List, Map, Queue};

// Keep reads for names out of the way of the traversal and other page work.
const IN_FLIGHT: u32 = 4;
// The forge's change procedure (temper/docs/design/domain/forge/README.md).
const CHANGE: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Goal,
    Milestone,
    Change,
    Chat,
}

/// The first pending dependency, or the dependency that held the task.
#[must_use]
pub fn dependency(row: &c::TaskLine) -> Option<u64> {
    match &row.chip.details.phase {
        c::ChipPhase::Waiting { dependencies, .. } => dependencies.get(0).copied(),
        c::ChipPhase::Held { reason: c::HoldCategory::Dependency { task }, .. } => Some(*task),
        c::ChipPhase::Held { .. }
        | c::ChipPhase::Active(_)
        | c::ChipPhase::Person { .. }
        | c::ChipPhase::Closing(_)
        | c::ChipPhase::Ended => None,
    }
}

/// The row's own first question; a descendant's first wait is not the row's.
#[must_use]
pub const fn question_number(row: &c::TaskLine) -> Option<u64> {
    if let Some(wait) = &row.wait
        && wait.task == row.chip.task
    {
        return match wait.object {
            c::WaitObject::Question { number, .. }
            | c::WaitObject::Entry { kind: c::WaitedFor::Question, number, .. } => Some(number),
            c::WaitObject::Task(_)
            | c::WaitObject::Run(_)
            | c::WaitObject::News { .. }
            | c::WaitObject::Resource { .. }
            | c::WaitObject::Procedure { .. }
            | c::WaitObject::Entry { .. } => None,
        };
    }
    if let c::WaitsOn::Question { number } = row.waits_on { Some(number) } else { None }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Labels {
    goal: Option<u32>,
    chat: Option<u32>,
    asking: Option<u32>,
}

impl Labels {
    fn piece(self, facts: TaskFact<'_>) -> Option<Piece> {
        let chip = facts.chip();
        let label = Some(facts.label());
        if temper_client_domain_forge::milestones::is(chip) {
            Some(Piece::Milestone)
        } else if chip.executor
            == (c::ChipExecutor::Procedure { connector: temper_client_protocol_wire::FORGE, kind: CHANGE })
        {
            Some(Piece::Change)
        } else if self.goal == label {
            Some(Piece::Goal)
        } else if self.chat == label || self.asking == label {
            Some(Piece::Chat)
        } else {
            None
        }
    }
}

#[derive(Debug)]
pub(super) struct Related {
    pub(super) chip: c::Chip,
    pub(super) label: u32,
    pub(super) requester: c::Requester,
}

#[derive(Clone, Copy)]
pub(super) enum TaskFact<'a> {
    Line(&'a c::TaskLine),
    Related(&'a Related),
}

impl<'a> TaskFact<'a> {
    pub(super) const fn chip(self) -> &'a c::Chip {
        match self {
            Self::Line(line) => &line.chip,
            Self::Related(facts) => &facts.chip,
        }
    }

    const fn label(self) -> u32 {
        match self {
            Self::Line(line) => line.label,
            Self::Related(facts) => facts.label,
        }
    }

    const fn requester(self) -> c::Requester {
        match self {
            Self::Line(line) => line.requester,
            Self::Related(facts) => facts.requester,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Task(u64),
    Question { task: u64, message: u64 },
}

impl Key {
    const fn read(self) -> c::Read {
        match self {
            Self::Task(task) => c::Read::Task { task },
            Self::Question { task, message } => c::Read::Question { task, message },
        }
    }
}

#[derive(Debug)]
enum Value {
    Task(Box<Related>),
    Question(c::DocumentText),
    Unavailable,
}

#[derive(Debug)]
pub(super) struct References {
    labels: Labels,
    pending: Map<Handle, Key>,
    kept: Map<Key, Value>,
}

fn is_job(chip: &c::Chip) -> bool {
    match chip.executor {
        c::ChipExecutor::Job { .. } => true,
        c::ChipExecutor::Agent { .. }
        | c::ChipExecutor::Procedure { .. }
        | c::ChipExecutor::Party { .. }
        | c::ChipExecutor::Role { .. } => false,
    }
}

impl References {
    pub(super) fn new() -> Self {
        Self {
            labels: Labels { goal: None, chat: None, asking: None },
            pending: Map::with_capacity(IN_FLIGHT),
            kept: Map::uncapped(),
        }
    }

    pub(super) fn labels(&mut self, project: u32, me: &c::Me) -> bool {
        let labels = Labels {
            goal: label(me, project, shapes::GOAL),
            chat: label(me, project, shapes::CHAT),
            asking: label(me, project, super::super::chats::ASKING_TEMPLATE),
        };
        if self.labels == labels {
            return false;
        }
        self.labels = labels;
        true
    }

    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        for (handle, _) in &self.pending {
            unwatch(*handle, out);
        }
        *self = Self::new();
    }

    pub(super) fn task<'a>(&'a self, census: &'a Census, task: u64) -> Option<TaskFact<'a>> {
        if let Some(row) = census.row(task) {
            return Some(TaskFact::Line(row));
        }
        if let Some(facts) = census.other.get(&task) {
            return Some(TaskFact::Related(facts));
        }
        if let Some(Value::Task(facts)) = self.kept.get(&Key::Task(task)) {
            return Some(TaskFact::Related(facts));
        }
        None
    }

    pub(super) fn question(&self, task: u64, message: u64) -> Option<&c::DocumentText> {
        if let Some(Value::Question(words)) = self.kept.get(&Key::Question { task, message }) {
            Some(words)
        } else {
            None
        }
    }

    pub(super) fn in_piece<'a>(&'a self, census: &'a Census, task: u64) -> Option<(Piece, &'a c::Chip)> {
        let row = census.row(task)?;
        self.chain(census, row, false, &mut Map::uncapped())
    }

    pub(super) fn job_piece<'a>(&'a self, census: &'a Census, task: u64) -> Option<(Piece, &'a c::Chip)> {
        let row = census.row(task)?;
        if !is_job(&row.chip) {
            return None;
        }
        self.chain(census, row, true, &mut Map::uncapped())
    }

    fn chain<'a>(
        &'a self,
        census: &'a Census,
        row: &'a c::TaskLine,
        prefer_goal: bool,
        visited: &mut Map<u64, ()>,
    ) -> Option<(Piece, &'a c::Chip)> {
        if !prefer_goal && self.labels.piece(TaskFact::Line(row)).is_some() {
            return None;
        }
        let mut nearest = None;
        let mut requester = row.requester;
        let known = u64::from(census.rows.len())
            .saturating_add(u64::from(census.other.len()))
            .saturating_add(u64::from(self.kept.len()));
        // Visit each readable requester at most once, plus the first missing one.
        for _ in 0..=known {
            let task = match requester {
                c::Requester::Task(task) => task,
                c::Requester::Person(_) | c::Requester::Deployment { .. } => break,
            };
            if task == row.chip.task || visited.insert(task, ()).expect("requester chain fits").is_some() {
                break;
            }
            let Some(facts) = self.task(census, task) else { break };
            if let Some(piece) = self.labels.piece(facts) {
                if !prefer_goal || piece == Piece::Goal {
                    return Some((piece, facts.chip()));
                }
                if nearest.is_none() {
                    nearest = Some((piece, facts.chip()));
                }
            }
            requester = facts.requester();
        }
        nearest
    }

    pub(super) fn refresh(&mut self, census: &Census, online: bool, next: &mut u64, out: &mut Queue<Request>) {
        let mut needed = Map::uncapped();
        for row in &census.rows {
            if let Some(task) = dependency(row)
                && census.row(task).is_none()
                && !census.other.contains_key(&task)
            {
                need(&mut needed, Key::Task(task));
            }
            if let Some(message) = question_number(row) {
                need(&mut needed, Key::Question { task: row.chip.task, message });
            }
            let mut chain = Map::uncapped();
            let _: Option<(Piece, &c::Chip)> = self.chain(census, row, is_job(&row.chip), &mut chain);
            // Keep the readable intermediate requesters as well as the first missing one.
            for (task, ()) in &chain {
                if census.row(*task).is_none() && !census.other.contains_key(task) {
                    need(&mut needed, Key::Task(*task));
                }
            }
        }
        self.prune(&needed, out);
        if online {
            self.fill(&needed, next, out);
        }
    }

    fn prune(&mut self, needed: &Map<Key, ()>, out: &mut Queue<Request>) {
        let mut expired = List::uncapped();
        for (key, _) in &self.kept {
            if !needed.contains_key(key) {
                expired.push(*key).expect("expired reference keys fit");
            }
        }
        for key in &expired {
            drop(self.kept.remove(key));
        }
        let mut cancel = List::with_capacity(IN_FLIGHT);
        for (handle, key) in &self.pending {
            if !needed.contains_key(key) {
                cancel.push(*handle).expect("at most the read bound");
            }
        }
        for handle in &cancel {
            let _: Option<Key> = self.pending.remove(handle);
            unwatch(*handle, out);
        }
    }

    fn fill(&mut self, needed: &Map<Key, ()>, next: &mut u64, out: &mut Queue<Request>) {
        for (key, ()) in needed {
            if self.pending.len() >= IN_FLIGHT {
                break;
            }
            if !self.kept.contains_key(key) && !self.pending_key(*key) {
                let handle = read(key.read(), next, out);
                let _: Option<Key> = self.pending.insert(handle, *key).expect("below the reference read bound");
            }
        }
    }

    fn pending_key(&self, key: Key) -> bool {
        for (_, pending) in &self.pending {
            if key == *pending {
                return true;
            }
        }
        false
    }

    pub(super) fn accept(&mut self, handle: Handle, page: &Readout, project: u32) -> bool {
        let Some(key) = self.pending.remove(&handle) else { return false };
        let value = match key {
            Key::Task(number) => match task_page(page, number) {
                Some(task) if task.project == project => Value::Task(Box::new(Related {
                    chip: task.chip.clone(),
                    label: task.label,
                    requester: task.requester,
                })),
                Some(_) | None => Value::Unavailable,
            },
            Key::Question { task, message } => match question_page(page, task, message) {
                Some(question) if question.task.details.details.project == project => {
                    Value::Question(question.words.clone())
                }
                Some(_) | None => Value::Unavailable,
            },
        };
        drop(self.kept.insert(key, value).expect("reference facts fit"));
        true
    }
}

fn label(me: &c::Me, project: u32, template: u32) -> Option<u32> {
    Some(shapes::template(me, project, template)?.label)
}

fn need(needed: &mut Map<Key, ()>, key: Key) {
    let _: Option<()> = needed.insert(key, ()).expect("reference keys fit");
}

fn task_page(page: &Readout, task: u64) -> Option<&c::Task> {
    let Readout::Jig(c::ReadResult::Value(value)) = page else { return None };
    if let c::ReadValue::Task(value) = value
        && value.chip.task == task
    {
        return Some(value);
    }
    if let c::ReadValue::Ended(ended) = value
        && ended.matches(c::ObjectKey::Task(task))
        && let c::EndedValue::Task { document, .. } = &ended.value
    {
        return Some(document);
    }
    None
}

fn question_page(page: &Readout, task: u64, message: u64) -> Option<&c::Question> {
    let Readout::Jig(c::ReadResult::Value(value)) = page else { return None };
    if let c::ReadValue::Question(value) = value
        && value.task.task == task
        && value.message == message
    {
        return Some(value);
    }
    if let c::ReadValue::Ended(ended) = value
        && ended.matches(c::ObjectKey::Question { task, message })
        && let c::EndedValue::Question { question, .. } = &ended.value
    {
        return Some(question);
    }
    None
}
