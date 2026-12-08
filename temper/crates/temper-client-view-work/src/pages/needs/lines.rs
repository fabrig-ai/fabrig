//! The list's short lines and the same needs' detail facts (temper/docs/design/client/pages/needs-you.md, 1).
use super::{MergedNeed, address, ask};
use crate::{
    bindings::{self, Bindings},
    look,
    words::{TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract::{self as c, InboxEntry, InboxGroup, ReadValue, Requester, TaskLink};
use skein_lib::{Wall, bytes::concat};
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    address::Filter,
    pages::{Act, needs},
};
use temper_client_protocol_wire::v1::{ChangeFrom, NeedNodeKind};

const PATH_SEP: &[u8] = " › ".as_bytes();

pub(super) fn project_name(root: &Domain, w: &Words, project: u32) -> Box<[u8]> {
    match super::super::project_name(root.pages().me(root.client()), project) {
        Some(name) => name,
        None => w.say(Word::Project, &[Hole::Number(u64::from(project))]),
    }
}

pub(super) fn row(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    filter: Filter,
    need: MergedNeed<'_>,
) {
    if let MergedNeed::Existing(needs::Need::RoleFile(row)) = need {
        ask::text(b, Role::Paragraph, &crate::common::role_need::line(w, row), look::ASK_CONTEXT);
        return;
    }
    let Some(to) = address(filter, need) else { return };
    let line = Line::read(root, need, w, times);
    bindings::link(b, &line.question, bindings.insert(Act::Go { address: to }));
    b.style(look::NEED_ROW);
    ask::text(b, Role::Text, &w.say(line.kind, &[]), look::NEED_KIND);
    b.open(Role::Slot);
    b.style(look::NEED_ROW_WORDS);
    b.open(Role::Text);
    b.style(look::NEED_ROW_TITLE);
    if let MergedNeed::Row(_) = need {
        b.style(look::NEED_UNREAD);
    }
    b.name(&line.short);
    b.text(Run::Plain, &line.short);
    b.close();
    if let Some(source) = line.from.short(root, w, filter, line.kind == Word::NeedKindPersonTask && !line.unread()) {
        ask::text(b, Role::Text, &source, look::NEED_ROW_SOURCE);
    }
    b.close();
    b.open(Role::Slot);
    b.style(look::NEED_AGE);
    if let Some(at) = line.since {
        let age = age(w, times, at);
        b.text(Run::Plain, &age);
    }
    line.overdue(b, w);
    b.close();
    if let Some(object) = line.object()
        && let Some(outcome) = root.pages().needs().refused(object)
    {
        let text = crate::shared::answer_feedback(outcome, w).words();
        ask::text(b, Role::Text, &text, look::REFUSAL);
    }
    b.close();
}

pub(super) struct Line<'a> {
    need: MergedNeed<'a>,
    kind: Word,
    task: Option<u64>,
    short: Box<[u8]>,
    pub(super) question: Box<[u8]>,
    pub(super) pending_title: Box<[u8]>,
    from: Origin,
    since: Option<Wall>,
    overdue: bool,
}

impl<'a> Line<'a> {
    pub(super) fn read(root: &Domain, need: MergedNeed<'a>, w: &Words, times: &mut Times) -> Self {
        use super::super::inbox;
        let (kind, task, question, short, pending_title, from, since, overdue) = match need {
            MergedNeed::Existing(needs::Need::Card(card)) => {
                let entry = inbox::need_row(root, card.object);
                let budgets = crate::shared::budgets(root);
                let asked = ask::read(card, w, budgets);
                let (kind, question, short) = card_words(&asked, w);
                let task = task_number(need);
                let pending = match entry {
                    Some(entry) => entry_title(w, entry),
                    None => asked.title.clone(),
                };
                let from = Origin::card(root, w, &asked, entry);
                (
                    kind,
                    task,
                    question,
                    short,
                    pending,
                    from,
                    inbox::card_since(card, entry),
                    inbox::overdue(entry, times),
                )
            }
            MergedNeed::Existing(needs::Need::Approval(row)) => {
                let question = super::super::approval::question(row, w);
                let from = Origin {
                    project: Some(row.project),
                    goal: named_goal(root, w, row.goal),
                    task: Some(Place::new(w, row.task, &row.title)),
                    ..Origin::empty()
                };
                (
                    Word::NeedKindApproval,
                    Some(row.task),
                    question.clone(),
                    question,
                    row.title.clone(),
                    from,
                    Some(row.since),
                    inbox::overdue_at(row.bound, times),
                )
            }
            MergedNeed::Existing(needs::Need::Follow { row, .. }) => {
                let question = super::super::follow_need::question(row, w);
                let from = Origin {
                    project: Some(row.project),
                    task: match row.task {
                        Some(task) => Some(Place::new(w, task, &row.title)),
                        None => None,
                    },
                    ..Origin::empty()
                };
                (
                    Word::NeedKindFollow,
                    row.task,
                    question.clone(),
                    question,
                    row.title.clone(),
                    from,
                    Some(row.since),
                    inbox::overdue_at(Some(row.bound), times),
                )
            }
            MergedNeed::Existing(needs::Need::Stock(row)) => return Self::stock(root, need, row, w),
            MergedNeed::Existing(needs::Need::RoleFile(row)) => {
                let line = crate::common::role_need::line(w, row);
                (
                    Word::RoleFileNeedKind,
                    None,
                    line.clone(),
                    line,
                    row.path.clone(),
                    Origin { project: Some(row.project), ..Origin::empty() },
                    Some(Wall::from_nanos(row.since)),
                    false,
                )
            }
            MergedNeed::Row(entry) => {
                let title = entry_title(w, entry);
                let from = Origin::entry(w, entry);
                (
                    unread_kind(entry.group()),
                    task_number(need),
                    title.clone(),
                    title.clone(),
                    title,
                    from,
                    entry.at,
                    inbox::overdue(Some(entry), times),
                )
            }
        };
        Self { need, kind, task, short, question, pending_title, from, since, overdue }
    }

    fn stock(
        root: &Domain,
        need: MergedNeed<'a>,
        row: &temper_client_domain::forge::approvals::StockNeed,
        w: &Words,
    ) -> Self {
        let name = crate::common::stock_need::name(root, w, row.project);
        let question = crate::common::stock_need::question(w, &name);
        Self {
            need,
            kind: Word::StockNeedKind,
            task: None,
            short: question.clone(),
            question,
            pending_title: name,
            from: Origin { project: Some(row.project), ..Origin::empty() },
            since: Some(Wall::from_nanos(row.since)),
            overdue: false,
        }
    }

    const fn unread(&self) -> bool {
        match self.need {
            MergedNeed::Row(_) => true,
            MergedNeed::Existing(_) => false,
        }
    }

    fn object(&self) -> Option<c::ObjectKey> {
        match self.need {
            MergedNeed::Existing(need) => need.object(),
            MergedNeed::Row(entry) => Some(entry.card_key()),
        }
    }

    pub(super) fn kind_with_task(&self, w: &Words, card: Option<&ChatSource<'_>>) -> Box<[u8]> {
        if card.is_some() {
            return w.say(Word::NeedKindQuestion, &[]);
        }
        let kind = w.say(self.kind, &[]);
        if let Some(task) = self.task {
            concat(&[&kind, &w.say(Word::ToolSeparator, &[]), &w.say(Word::Task, &[Hole::Number(task)])])
        } else {
            kind
        }
    }

    fn overdue(&self, b: &mut Builder, w: &Words) {
        if self.overdue {
            ask::text(b, Role::Text, &w.say(Word::NeedOverdue, &[]), look::NEED_OVERDUE);
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "facts draw the detail’s selected source with the page’s filter and clock"
    )]
    pub(super) fn facts(
        &self,
        b: &mut Builder,
        root: &Domain,
        w: &Words,
        bindings: &mut Bindings,
        times: &mut Times,
        filter: Filter,
        card: Option<&ChatSource<'_>>,
    ) {
        if let MergedNeed::Existing(needs::Need::Stock(row)) = self.need {
            super::super::stock_need::from(b, root, row, w, times);
            return;
        }
        b.open(Role::Group);
        b.style(look::TASKS_DETAIL_FACTS);
        if let Some(card) = card {
            card.from(b, w, bindings);
        } else {
            self.from.fact(b, root, w, bindings, filter, self.kind == Word::NeedKindPersonTask);
            if let MergedNeed::Existing(need) = self.need {
                through(b, root, w, bindings, need);
            }
        }
        if let Some(at) = self.since {
            fact(b, w, Word::NeedsAsked, false);
            let age = times.say(w, TimeForm::Ago, at);
            let clock = times.say(w, TimeForm::Clock, at);
            if age == w.say(Word::TimeAt, &[Hole::Name(clock.clone())]) {
                // Ago already uses today's clock for older needs.
                b.text(Run::Plain, &age);
            } else {
                b.text(Run::Plain, &w.say(Word::NeedsAskedTime, &[Hole::Name(age), Hole::Name(clock)]));
            }
            self.overdue(b, w);
            b.close();
            b.close();
        }
        let why = match self.need.why(root) {
            Some(needs::Why::Reach { reach, .. })
                if reach.reason == temper_protocol_reaches::Reason::Always && card.is_some() =>
            {
                let card = card.expect("a chat card");
                Some(w.say(Word::NeedAskerWhyAlways, &[Hole::Name(w.say(card.kind(), &[]))]))
            }
            Some(why) => crate::shared::why_fact(root, w, &why),
            None => None,
        };
        if let Some(words) = why {
            fact(b, w, Word::NeedsWhyYou, false);
            b.text(Run::Plain, &words);
            b.close();
            b.close();
        }
        if let Some(object) = self.object()
            && root.pages().needs().later(object)
        {
            if card.is_some() {
                fact(b, w, Word::NeedLaterLabel, false);
                w.text(b, Word::NeedsLaterMeta, &[]);
                b.close();
                b.close();
            } else {
                ask::text(b, Role::Paragraph, w.say(Word::NeedsLaterMeta, &[]).trim_ascii(), look::WORK_BYLINE);
            }
        }
        b.close();
    }
}

pub(super) struct ChatSource<'a> {
    asker: u64,
    task: Option<&'a c::Task>,
    kind: NeedNodeKind,
}

impl<'a> ChatSource<'a> {
    pub(super) fn read(root: &'a Domain, need: MergedNeed<'_>) -> Option<Self> {
        let MergedNeed::Existing(need @ needs::Need::Card(row)) = need else { return None };
        let card = needs::chat_card(root, need)?;
        let task = root.pages().inbox()?.card_asker(card.asker, row.project);
        // A bounded relay path can be missing even when the asker is visible.
        let kind = if let Some(task) = task
            && let Some(kind) = asker_kind(task)
        {
            kind
        } else {
            asker_node(root, need, card.asker).unwrap_or(NeedNodeKind::Task)
        };
        Some(Self { asker: card.asker, task, kind })
    }

    pub(super) const fn kind(&self) -> Word {
        match self.kind {
            NeedNodeKind::Goal => Word::WorkGoalTag,
            NeedNodeKind::Change => Word::WorkChangeTag,
            NeedNodeKind::Milestone => Word::MsTag,
            NeedNodeKind::Chat => Word::WorkChatTag,
            NeedNodeKind::Build | NeedNodeKind::Repair | NeedNodeKind::Resolution | NeedNodeKind::Task => {
                Word::WaitTagTask
            }
        }
    }

    fn from(&self, b: &mut Builder, w: &Words, bindings: &mut Bindings) {
        let where_to = match self.kind {
            NeedNodeKind::Chat => Address::Chat { task: self.asker },
            NeedNodeKind::Build | NeedNodeKind::Repair | NeedNodeKind::Resolution | NeedNodeKind::Task => {
                Address::Task { task: self.asker }
            }
            NeedNodeKind::Goal | NeedNodeKind::Change | NeedNodeKind::Milestone => Address::Work { task: self.asker },
        };
        let words = if let Some(task) = self.task { task.chip.title.bytes() } else { b"" };
        fact(b, w, Word::NeedFrom, true);
        b.style(look::NEED_FROM);
        ask::link(b, bindings, &title(w, self.asker, words), where_to);
        if let Some(task) = self.task
            && let Some(lineage) = temper_client_domain::milestones::lineage(task)
        {
            b.open(Role::Text);
            b.style(look::NEED_FROM_OF);
            w.text(b, Word::NeedFromOf, &[Hole::Name(w.say(self.kind(), &[]))]);
            let milestone = lineage.milestone;
            ask::link(
                b,
                bindings,
                &title(w, milestone.task, milestone.title.bytes()),
                Address::Work { task: milestone.task },
            );
            b.close();
        }
        b.close();
        b.close();
    }
}

fn asker_node(root: &Domain, need: needs::Need<'_>, asker: u64) -> Option<NeedNodeKind> {
    for node in &needs::path(root, need)?.nodes {
        if node.task == asker {
            return Some(node.kind.clone());
        }
    }
    None
}

fn asker_kind(task: &c::Task) -> Option<NeedNodeKind> {
    if temper_client_domain::pages::work::is_change(&task.chip) {
        Some(NeedNodeKind::Change)
    } else if temper_client_domain::milestones::is(&task.chip) {
        Some(NeedNodeKind::Milestone)
    } else if task.flags.conversation
        && let Requester::Person(_) = task.requester
    {
        Some(NeedNodeKind::Chat)
    } else if task.goal == Some(task.chip.task) {
        Some(NeedNodeKind::Goal)
    } else {
        None
    }
}

pub(super) fn card_words(asked: &ask::Asked<'_>, w: &Words) -> (Word, Box<[u8]>, Box<[u8]>) {
    let kind = match asked.kind {
        ask::Kind::Words => Word::NeedKindMessage,
        ask::Kind::Question => Word::NeedKindQuestion,
        ask::Kind::Proposal => Word::NeedKindProposal,
        ask::Kind::Held => Word::NeedKindStuck,
        ask::Kind::Funds { .. } => Word::NeedKindFunds,
        ask::Kind::PersonTask => Word::NeedKindPersonTask,
    };
    // A plain person task (including a report with no choice line) is titled by its own spec.
    let question = match &asked.parsed {
        Some(parsed) if !parsed.question.is_empty() => parsed.question.clone(),
        Some(_) | None => match ask::question(asked, w) {
            Some(words) if !words.is_empty() => words,
            Some(_) | None => asked.title.clone(),
        },
    };
    let short = match asked.kind {
        ask::Kind::Question => first_line(&question).into(),
        ask::Kind::Words | ask::Kind::Proposal | ask::Kind::Held | ask::Kind::PersonTask | ask::Kind::Funds { .. } => {
            asked.short.clone()
        }
    };
    (kind, question, short)
}

fn age(w: &Words, times: &mut Times, at: Wall) -> Box<[u8]> {
    let elapsed = times.now.as_nanos().saturating_sub(at.as_nanos());
    if elapsed < 60_000_000_000 {
        // Reconsider at one minute; the normal short span advances from there.
        let next = Wall::from_nanos(at.as_nanos().saturating_add(60_000_000_000));
        times.next = [times.next, Some(next)].into_iter().flatten().min();
        return w.say(Word::TasksSeconds, &[Hole::Number(elapsed / 1_000_000_000)]);
    }
    times.say(w, TimeForm::ShortSpan, at)
}

fn first_line(words: &[u8]) -> &[u8] {
    let end = skein_lib::bytes::find(words, b"\n").unwrap_or(words.len());
    words.get(..end).expect("first line fits").trim_ascii()
}

fn unread_kind(group: InboxGroup) -> Word {
    match group {
        InboxGroup::Questions => Word::NeedKindQuestion,
        InboxGroup::Proposals => Word::NeedKindProposal,
        InboxGroup::Escalations => Word::NeedKindStuck,
        InboxGroup::PersonTasks => Word::NeedKindPersonTask,
        InboxGroup::Words | InboxGroup::Replies | InboxGroup::Results => Word::NeedKindMessage,
    }
}

fn task_number(need: MergedNeed<'_>) -> Option<u64> {
    use temper_client_domain::address::NeedKey;
    match need.key()? {
        NeedKey::Task { task, .. } | NeedKey::Approval(task) => Some(task),
        NeedKey::PartyProposal { .. } | NeedKey::Follow { .. } | NeedKey::Stock(_) => None,
    }
}

fn entry_title(w: &Words, entry: &InboxEntry) -> Box<[u8]> {
    let title = entry_words(w, entry);
    if title.is_empty() { w.say(Word::TaskWho, &[Hole::Number(entry.task_number())]) } else { title }
}

fn entry_words(w: &Words, entry: &InboxEntry) -> Box<[u8]> {
    match &entry.task {
        TaskLink::Live(chip) | TaskLink::Retained { chip, .. } => crate::common::chat::task_row_title(chip, w),
        TaskLink::Stored { .. } => Box::default(),
    }
}

fn title(w: &Words, task: u64, words: &[u8]) -> Box<[u8]> {
    let words = crate::common::chat::row_title(words);
    if words.is_empty() { w.say(Word::Task, &[Hole::Number(task)]) } else { words }
}

struct Place {
    task: u64,
    title: Box<[u8]>,
}

impl Place {
    fn new(w: &Words, task: u64, words: &[u8]) -> Self {
        Self { task, title: title(w, task, words) }
    }
    fn from(w: &Words, node: &ChangeFrom) -> Self {
        Self::new(w, node.task, &node.title)
    }
    fn optional(w: &Words, node: Option<&ChangeFrom>) -> Option<Self> {
        match node {
            Some(node) => Some(Self::from(w, node)),
            None => None,
        }
    }
}

struct Origin {
    project: Option<u32>,
    milestone: Option<Place>,
    goal: Option<Place>,
    task: Option<Place>,
    // If a question has climbed to a chat, that chat is the list's last fallback source.
    chat: Option<Place>,
}

impl Origin {
    const fn empty() -> Self {
        Self { project: None, milestone: None, goal: None, task: None, chat: None }
    }

    const fn visible_project(&self, filter: Filter) -> Option<u32> {
        if filter.project.is_none() { self.project } else { None }
    }

    fn entry(w: &Words, entry: &InboxEntry) -> Self {
        let part = temper_client_domain::parts::need(entry);
        let (milestone, goal, task) = match &part {
            Some(part) => (part.milestone.as_ref(), part.goal.as_ref(), part.requester.as_ref()),
            None => (None, None, None),
        };
        Self {
            project: entry.project,
            milestone: Place::optional(w, milestone),
            goal: Place::optional(w, goal),
            task: Some(match task {
                Some(node) => Place::from(w, node),
                None => Place { task: entry.task_number(), title: entry_title(w, entry) },
            }),
            chat: None,
        }
    }

    fn card(root: &Domain, w: &Words, asked: &ask::Asked<'_>, entry: Option<&InboxEntry>) -> Self {
        let mut from = match entry {
            Some(entry) => Self::entry(w, entry),
            None => Self::empty(),
        };
        let card = asked.card;
        from.project = card.project.or(from.project);
        if let Some(document) = card.document() {
            read_lineage(&mut from, w, document);
        }
        let part = match entry {
            Some(entry) => temper_client_domain::parts::need(entry),
            None => None,
        };
        if let Some(ReadValue::Question(question)) = &card.page {
            let sending_task = match question.from {
                Some(Requester::Task(task)) => task,
                Some(Requester::Deployment { .. } | Requester::Person(_)) | None => question.task.task,
            };
            if let Some(part) = part
                && let Some(held) = part.requester
            {
                from.task = Some(Place::from(w, &held));
            } else if sending_task == question.task.task {
                from.task = Some(if question.task.title.bytes().is_empty() {
                    named(root, w, sending_task, entry)
                } else {
                    Place::new(w, sending_task, question.task.title.bytes())
                });
            } else {
                from.chat = Some(Place::new(w, question.task.task, question.task.title.bytes()));
                from.task = Some(named(root, w, sending_task, entry));
            }
        } else if let Some(task) = asked.source {
            from.task = Some(Place::new(w, task, &asked.title));
        }
        from
    }

    fn short(&self, root: &Domain, w: &Words, filter: Filter, own_title: bool) -> Option<Box<[u8]>> {
        let fallback = if own_title { None } else { self.task.as_ref() };
        let place = self.goal.as_ref().or(self.milestone.as_ref()).or(self.chat.as_ref()).or(fallback);
        let title = match (place, self.visible_project(filter)) {
            (Some(place), Some(project)) => concat(&[&project_name(root, w, project), PATH_SEP, &place.title]),
            (Some(place), None) => place.title.clone(),
            (None, Some(project)) => project_name(root, w, project),
            (None, None) => return None,
        };
        Some(w.say(Word::TasksIn, &[Hole::Name(title)]))
    }

    fn fact(
        &self,
        b: &mut Builder,
        root: &Domain,
        w: &Words,
        bindings: &mut Bindings,
        filter: Filter,
        own_heading: bool,
    ) {
        let project = self.visible_project(filter);
        let task = match &self.task {
            Some(task)
                if !own_heading
                    && !same_place(self.milestone.as_ref(), task.task)
                    && !same_place(self.goal.as_ref(), task.task) =>
            {
                Some(task)
            }
            Some(_) | None => None,
        };
        if project.is_none() && self.milestone.is_none() && self.goal.is_none() && task.is_none() {
            return;
        }
        fact(b, w, Word::TasksInLabel, true);
        let mut joined = false;
        if let Some(project) = project {
            ask::link(b, bindings, &project_name(root, w, project), Address::Home { project });
            joined = true;
        }
        for place in [self.milestone.as_ref(), self.goal.as_ref(), task].into_iter().flatten() {
            if joined {
                b.text(Run::Plain, PATH_SEP);
            }
            ask::link(b, bindings, &place.title, Address::Task { task: place.task });
            joined = true;
        }
        b.close();
        b.close();
    }
}

fn same_place(place: Option<&Place>, task: u64) -> bool {
    match place {
        Some(place) => place.task == task,
        None => false,
    }
}

fn named_goal(root: &Domain, w: &Words, goal: Option<u64>) -> Option<Place> {
    Some(named(root, w, goal?, None))
}

fn read_lineage(from: &mut Origin, w: &Words, document: &c::Task) {
    use temper_client_domain::milestones;
    if let Some(lineage) = milestones::lineage(document) {
        if from.milestone.is_none() {
            from.milestone = Some(Place::new(w, lineage.milestone.task, lineage.milestone.title.bytes()));
        }
        if from.goal.is_none() {
            from.goal = Some(Place::new(w, lineage.goal.task, lineage.goal.title.bytes()));
        }
    } else if from.milestone.is_none() {
        for chip in document.lineage_chips.iter().rev() {
            if milestones::is(chip) {
                from.milestone = Some(Place::new(w, chip.task, chip.title.bytes()));
                break;
            }
        }
    }
}

// A supplied row, document or filter title is enough; these facts never ask for another read.
fn named(root: &Domain, w: &Words, task: u64, entry: Option<&InboxEntry>) -> Place {
    if let Some(entry) = entry {
        if let Some(line) = &entry.reply
            && line.chip.task == task
            && !line.chip.title.bytes().is_empty()
        {
            return Place::new(w, task, line.chip.title.bytes());
        }
        if entry.task_number() == task {
            return Place::new(w, task, &entry_words(w, entry));
        }
    }
    if let Some(inbox) = root.pages().inbox() {
        if let Some(read) = &inbox.goal
            && let Some(document) = &read.document
            && document.chip.task == task
        {
            return Place::new(w, task, document.chip.title.bytes());
        }
        for row in &inbox.rows {
            if row.task_number() == task {
                return Place::new(w, task, &entry_words(w, row));
            }
        }
    }
    Place::new(w, task, b"")
}

fn through(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, need: needs::Need<'_>) {
    let Some(path) = needs::path(root, need) else { return };
    let Some(chat) = path.nodes.as_slice().last() else { return };
    if path.judgement != needs::Judgement::Unjudged || chat.kind != NeedNodeKind::Chat {
        return;
    }
    let task = chat.task;
    let name = match need {
        needs::Need::Card(card)
            if let Some(ReadValue::Question(question)) = &card.page
                && question.task.task == task =>
        {
            title(w, task, question.task.title.bytes())
        }
        needs::Need::Card(_)
        | needs::Need::Approval(_)
        | needs::Need::Follow { .. }
        | needs::Need::Stock(_)
        | needs::Need::RoleFile(_) => named(root, w, task, None).title,
    };
    fact(b, w, Word::NeedsThrough, true);
    ask::link(b, bindings, &name, Address::Task { task });
    b.text(Run::Plain, &w.say(Word::NeedsThroughUnjudged, &[]));
    b.close();
    b.close();
}

fn fact(b: &mut Builder, w: &Words, word: Word, wide: bool) {
    b.open(Role::Slot);
    b.style(look::TASKS_FACT);
    if wide {
        b.style(look::NEED_FACT_WIDE);
    }
    ask::text(b, Role::Text, &w.say(word, &[]), look::TASKS_FACT_LABEL);
    b.open(Role::Text);
    // Nest a run of breadcrumb links as a single value on the fact's flex track.
}
