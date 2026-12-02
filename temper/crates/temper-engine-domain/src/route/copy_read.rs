//! A holder's readable copy (temper/docs/design/domain/copies/README.md, 6; offers.md, 7).
use super::{Decision, Delivery, Domain, Limits, Work, emit, forge, people};
use alloc::boxed::Box;
use jig_domain_core::{
    self as core, documents,
    reads::{Answer, ApplicationFacts, EndedValue, Filter, Group, NeedFacts, Read, Reader},
};
use jig_domain_core_vocabulary::{tasks, views::End};

use skein_lib::{Env, List, Map, Queue, ReplyTo, Token};

use temper_engine_domain_reporting::copies;
use temper_engine_domain_views::copy::{self, Copies};

pub(super) mod chats;

#[derive(Debug, Hash)]
pub(super) enum Destination {
    Copy(Token),
    Details { reply: Token, details: Box<crate::TaskDetails> },
    Panel { watcher: Token, connector: u16, subject: Token },
    ChatRow { page: Box<chats::Join>, row: chats::Candidate, party: u64 },
}

#[derive(Debug, Hash)]
pub(crate) struct Pending {
    party: u64,
    stage: Stage,
}

#[derive(Debug, Hash)]
enum Stage {
    Holder { to: Destination, scope: people::ApplicationScope, task: u64 },
    Change { copy: Box<CopyPage>, task: u64 },
    Needs(Box<CopyPage>),
    Work { copy: Box<CopyPage>, wanted: Wanted },
    OfferChat { offers: Box<OffersPage>, task: u64 },
    ChatCandidate { page: Box<chats::Selecting>, task: u64 },
}

#[derive(Debug, Hash)]
struct CopyPage {
    to: Destination,
    holder: u64,
    project: u32,
    view: Box<forge::CopyView>,
    own: bool,
    after: Option<u64>,
    tasks: Map<u64, copy::Task>,
    needs: Box<[NeedFacts]>,
    // Roots come from bounded offer history and exits; goal and attention
    // lookups share a flight and are deduplicated against these roots.
    wanted: Queue<Wanted>,
    seen: Map<u64, ()>,
    /// A complete live subtree lets us ignore unrelated project attention.
    members: Map<u64, ()>,
    members_cut: bool,
    related: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Wanted {
    task: u64,
    root: bool,
}

#[derive(Debug, Hash)]
struct OffersPage {
    watcher: Token,
    connector: u16,
    subject: Token,
    chats: List<u64>,
    wanted: Queue<u64>,
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: Option<u64>,
    scope: people::ApplicationScope,
    task: u64,
    to: Destination,
) {
    let Some(party) = party else { return deliver(domain, env, decision, to, Err(End::NotAllowed)) };
    issue(domain, env, decision, party, Stage::Holder { to, scope, task });
}

fn issue(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, party: u64, stage: Stage) {
    if domain.copy_reads.len() == domain.copy_reads.capacity() {
        let to = match stage {
            Stage::Holder { to, .. } => to,
            Stage::Change { copy, .. } | Stage::Needs(copy) | Stage::Work { copy, .. } => copy.to,
            Stage::ChatCandidate { page, .. } => {
                return chats::complete(domain, env, decision, page.to, Err(End::Gone));
            }
            Stage::OfferChat { offers, .. } => {
                return complete_offers(domain, env, decision, &offers, Err(End::Gone));
            }
        };
        return deliver(domain, env, decision, to, Err(End::Gone));
    }
    let token = domain.fresh_part();
    let reader = Reader::Application { reply: ReplyTo::new(token), party };
    let read = match &stage {
        Stage::Holder { task, .. }
        | Stage::Change { task, .. }
        | Stage::OfferChat { task, .. }
        | Stage::ChatCandidate { task, .. } => Read::Task { task: *task },
        Stage::Work { wanted, .. } => Read::Task { task: wanted.task },
        Stage::Needs(copy) => {
            Read::Inbox { group: Group::Needs, filter: Filter { project: Some(copy.project), goal: None }, from: None }
        }
    };
    domain.copy_reads.insert(token, Pending { party, stage }).expect("bounded copy reads");
    domain.work.push(Work::Engine(core::Event::Party(core::engine::party::In::Read { reader, read })));
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    pending: Pending,
    answer: Answer,
    facts: Option<Box<ApplicationFacts>>,
) {
    let party = pending.party;
    match pending.stage {
        Stage::Holder { to, scope, task } => {
            if let Destination::ChatRow { .. } = to
                && !chat_owned(domain, &answer, party)
            {
                return deliver(domain, env, decision, to, Ok(None));
            }
            let (mut view, change) = match holder(domain, env, scope, task, &answer, facts.as_deref()) {
                Ok(Some(value)) => value,
                Ok(None) => return deliver(domain, env, decision, to, Ok(None)),
                Err(why) => return deliver(domain, env, decision, to, Err(why)),
            };
            let row = live(&answer).expect("admitted live holder");
            let person = if let Some(kept) = domain.forge.holding_context(task) {
                context_person(kept)
            } else {
                document_person(row)
            };
            if let Some(person) = person {
                view.attended = domain.forge.attended(person, task, env.wall);
            }
            let record = domain.forge.copy(task).expect("the copy used for this view");
            let after = match record.change {
                Some(change) if !change.landed => Some(change.task),
                Some(_) | None => None,
            };
            let page = Box::new(CopyPage {
                to,
                holder: task,
                project: row.project,
                view,
                own: person == Some(party),
                after,
                tasks: Map::uncapped(),
                needs: Box::new([]),
                wanted: Queue::uncapped(),
                seen: Map::uncapped(),
                members: Map::uncapped(),
                members_cut: !record.milestones.is_empty(),
                related: false,
            });
            if let Some(task) = change {
                issue(domain, env, decision, party, Stage::Change { copy: page, task });
            } else {
                gather(domain, env, decision, party, page);
            }
        }
        Stage::Change { mut copy, task } => {
            if let Some(row) = live(&answer)
                && row.project == copy.project
                && let Some(ask) = copies::ask(row, copies::hold_words(facts.as_deref()))
            {
                let mut asks = List::with_capacity(2);
                for previous in ::core::mem::replace(&mut copy.view.asks, Box::new([])) {
                    asks.push(previous).expect("at most one holder ask");
                }
                asks.push(ask).expect("one linked change ask");
                copy.view.asks = asks.into_boxed();
                if copy.view.state != forge::CopyState::Closed {
                    copy.view.state = forge::CopyState::AsksYou;
                }
            }
            let root = if let Some(record) = domain.forge.copy(copy.holder) { record.started(task) } else { false };
            copy.seen.insert(task, ()).expect("first read of the linked change");
            copy.keep(&domain.forge, Wanted { task, root }, answer, facts);
            gather(domain, env, decision, party, copy);
        }
        Stage::Needs(mut copy) => {
            if let Some(facts) = facts
                && let ApplicationFacts::ProjectNeeds(needs) = *facts
            {
                copy.attention(&domain.forge, needs.into_boxed());
            }
            copy.members = Map::uncapped();
            next_work(domain, env, decision, party, copy);
        }
        Stage::Work { mut copy, wanted } => {
            copy.keep(&domain.forge, wanted, answer, facts);
            next_work(domain, env, decision, party, copy);
        }
        Stage::ChatCandidate { page, task } => chats::candidate(domain, env, decision, page, task, &answer),
        Stage::OfferChat { mut offers, task } => {
            if let Some(row) = live(&answer)
                && document_person(row) == Some(party)
            {
                offers.chats.push(task).expect("one per forge copy");
            }
            next_offer(domain, env, decision, party, offers);
        }
    }
}

fn live(answer: &Answer) -> Option<&documents::Task> {
    let Answer::Document(document) = answer else { return None };
    let documents::Document::Task(row) = document.as_ref() else { return None };
    Some(row)
}

type Holder = (Box<forge::CopyView>, Option<u64>);

fn holder(
    domain: &Domain,
    env: &Env<Limits>,
    scope: people::ApplicationScope,
    task: u64,
    answer: &Answer,
    facts: Option<&ApplicationFacts>,
) -> Result<Option<Holder>, End> {
    let Some(row) = live(answer) else {
        if let Answer::None(_) = answer
            && domain.forge.copy(task).is_some()
        {
            return Err(End::NotAllowed);
        }
        return Err(End::Gone);
    };
    match scope {
        people::ApplicationScope::Project(project) if project == row.project => {}
        people::ApplicationScope::Deployment => {}
        people::ApplicationScope::Own | people::ApplicationScope::Project(_) => return Err(End::NotAllowed),
    }
    let Some(ApplicationFacts::Task(facts)) = facts else { return Err(End::Gone) };
    let Some(root) = facts.root else { return Err(End::Gone) };
    Ok(copies::view(&domain.forge, &domain.work_settings, &domain.models, env, row, root, facts.hold_words.as_deref()))
}

fn chat_owned(domain: &Domain, answer: &Answer, party: u64) -> bool {
    if let Some(row) = live(answer) { chats::owned(domain, row, party) } else { false }
}

fn document_person(row: &documents::Task) -> Option<u64> {
    match row.chip.phase {
        documents::PhaseLine::Closing(_) | documents::PhaseLine::Ended => None,
        documents::PhaseLine::Waiting { .. }
        | documents::PhaseLine::Active(_)
        | documents::PhaseLine::Person { .. }
        | documents::PhaseLine::Held { .. } => conversation_person(row.flags, row.requester),
    }
}

fn context_person(row: &tasks::RunContext) -> Option<u64> {
    if forge::copy_closed(&row.phase, row.in_grace) { None } else { conversation_person(row.flags, row.requester) }
}

const fn conversation_person(flags: tasks::Flags, requester: tasks::Party) -> Option<u64> {
    if flags.conversation
        && let tasks::Party::Person(person) = requester
    {
        Some(person)
    } else {
        None
    }
}

impl CopyPage {
    fn want(&mut self, task: u64, root: bool) {
        if self.seen.get(&task).is_none() {
            self.seen.insert(task, ()).expect("one entry per named task");
            self.wanted.push(Wanted { task, root });
        }
    }

    fn may_belong(&self, task: u64) -> bool {
        self.members_cut || self.members.get(&task).is_some()
    }

    fn lineage(&mut self, forge: &forge::Domain, task: u64) {
        if self.may_belong(task) && forge.task_context(task).is_none() {
            self.want(task, false);
        }
    }

    fn attention(&mut self, forge: &forge::Domain, needs: Box<[NeedFacts]>) {
        let mut kept = List::uncapped();
        for need in needs {
            let task = match need.entry.kind {
                people::EntryKind::Question { .. } => {
                    let Some(asker) = need.asker else { continue };
                    asker
                }
                people::EntryKind::Proposal { .. } | people::EntryKind::Escalation { .. } => need.entry.task,
                people::EntryKind::Words { .. }
                | people::EntryKind::PersonTask
                | people::EntryKind::Reply { .. }
                | people::EntryKind::ChatReply { .. } => continue,
            };
            if self.may_belong(task) {
                self.lineage(forge, task);
                kept.push(need).expect("subset of the project needs");
            }
        }
        self.needs = kept.into_boxed();
    }

    fn keep(&mut self, forge: &forge::Domain, wanted: Wanted, answer: Answer, facts: Option<Box<ApplicationFacts>>) {
        let Some(facts) = facts else {
            self.members_cut |= wanted.root;
            return;
        };
        let ApplicationFacts::Task(facts) = *facts else { unreachable!("task read supplement") };
        let row = if let Some(row) = live(&answer) {
            row
        } else if let Answer::Ended(ended) = &answer
            && let EndedValue::Task { document, .. } = &ended.value
        {
            document.as_ref()
        } else {
            self.members_cut |= wanted.root;
            return;
        };
        if row.project != self.project {
            return;
        }
        if wanted.root {
            for child in &facts.descendants {
                self.members.insert(child.task, ()).expect("live subtree of a started root");
            }
        }
        if wanted.root
            && tasks::gathering::executor(facts.executor)
            && let Some(after) = self.after
            && !facts.pending.contains(&after)
        {
            for goal in &facts.delegates {
                self.want(goal.number, false);
            }
        }
        self.tasks
            .insert(wanted.task, copy::Task::from_answer(row, *facts, forge.task_context(wanted.task)))
            .expect("one fact row per admitted task");
    }
}

fn gather(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, party: u64, mut page: Box<CopyPage>) {
    let Some(record) = domain.forge.copy(page.holder) else {
        return deliver(domain, env, decision, page.to, Ok(None));
    };
    let roots = copy::roots(record);
    if roots.is_empty() && record.milestones.is_empty() {
        return deliver(domain, env, decision, page.to, Ok(Some(page.view)));
    }
    for &task in &roots {
        page.members.insert(task, ()).expect("one member per started root");
        if page.seen.get(&task).is_some() {
            continue;
        }
        page.want(task, true);
    }
    for start in &record.milestones {
        page.want(start.milestone, false);
    }
    next_work(domain, env, decision, party, page);
}

fn related(forge: &forge::Domain, page: &mut CopyPage, party: u64) {
    for (_, red) in forge.open_reds() {
        page.lineage(forge, red.goal);
    }
    for (task, change) in forge.changes() {
        if change.ending.is_none()
            && let Some(repository) = forge.repository(change.repository)
            && repository.project == page.project
            && change.base == repository.landing
        {
            page.lineage(forge, *task);
        }
    }
    if page.own {
        for &row in &forge.chat_judgements(page.project, party, page.holder) {
            if let Some(answer) = &row.answered {
                page.lineage(forge, answer.asker);
            }
        }
    }
}

fn next_work(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, party: u64, mut page: Box<CopyPage>) {
    if page.wanted.is_empty() && !page.related {
        page.related = true;
        related(&domain.forge, &mut page, party);
        if page.own {
            return issue(domain, env, decision, party, Stage::Needs(page));
        }
        page.members = Map::uncapped();
    }
    if let Some(wanted) = page.wanted.pop() {
        return issue(domain, env, decision, party, Stage::Work { copy: page, wanted });
    }
    let Some(record) = domain.forge.copy(page.holder) else {
        return deliver(domain, env, decision, page.to, Ok(None));
    };
    let copies = Copies {
        forge: &domain.forge,
        depth: env.limits.tasks.depth,
        tasks: &page.tasks,
        needs: &page.needs,
        own: page.own,
    };
    page.view.started = copy::started(&copies, record, page.project, party);
    deliver(domain, env, decision, page.to, Ok(Some(page.view)));
}

pub(super) fn offers(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    watcher: Token,
    connector: u16,
    subject: Token,
) {
    let copies = domain.forge.copy_tasks();
    let mut offers = Box::new(OffersPage {
        watcher,
        connector,
        subject,
        chats: List::with_capacity(u32::try_from(copies.len()).expect("bounded copies")),
        wanted: Queue::uncapped(),
    });
    let mut frame = None;
    for task in copies {
        let record = domain.forge.copy(task).expect("named copy");
        if !has_standing_offer(record) {
            continue;
        }
        let Some(row) = domain.forge.holding_context(task) else {
            offers.wanted.push(task);
            continue;
        };
        if context_person(row) != Some(party) {
            continue;
        }
        let project = row.project;
        // A held context can outlast the project's admission. The party's frame
        // supplies its open projects; a missing row in a cut frame is not proof.
        if frame.is_none() {
            let Some(answer) = super::page_reads::frame_for(domain, env, decision, party) else {
                return complete_offers(domain, env, decision, &offers, Err(End::NotAllowed));
            };
            frame = Some(answer);
        }
        let frame = frame.as_ref().expect("the party's frame");
        let mut open = false;
        for row in &frame.projects {
            open |= row.project == project;
        }
        if open {
            offers.chats.push(task).expect("one per forge copy");
        } else if frame.cut {
            offers.wanted.push(task);
        }
    }
    next_offer(domain, env, decision, party, offers);
}

fn has_standing_offer(copy: &forge::CopyRecord) -> bool {
    if let Some(offer) = &copy.offer
        && offer.state == forge::CopyOfferState::Standing
    {
        return true;
    }
    for row in &copy.offers {
        if row.offer.state == forge::CopyOfferState::Standing {
            return true;
        }
    }
    false
}

fn next_offer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    mut offers: Box<OffersPage>,
) {
    if let Some(task) = offers.wanted.pop() {
        return issue(domain, env, decision, party, Stage::OfferChat { offers, task });
    }
    let document = copy::offers(&domain.forge, env.wall, party, offers.chats.as_slice());
    complete_offers(domain, env, decision, &offers, Ok(forge::Document::Offers(document)));
}

fn complete_offers(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    offers: &OffersPage,
    result: Result<forge::Document, End>,
) {
    super::panels::completed(domain, env, decision, offers.watcher, offers.connector, offers.subject, result);
}

fn deliver(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: Destination,
    result: Result<Option<Box<forge::CopyView>>, End>,
) {
    match to {
        Destination::Copy(reply) => emit(
            decision,
            &env.limits,
            Delivery::ForgeRead {
                reply: ReplyTo::new(reply),
                answer: crate::ForgeReadAnswer::Copy(result.ok().flatten()),
            },
        ),
        Destination::Details { reply, mut details } => {
            details.copy = result.ok().flatten();
            emit(
                decision,
                &env.limits,
                Delivery::ForgeRead {
                    reply: ReplyTo::new(reply),
                    answer: crate::ForgeReadAnswer::TaskDetails(details),
                },
            );
        }
        Destination::ChatRow { page, row, party } => chats::joined(domain, env, decision, party, page, row, result),
        Destination::Panel { watcher, connector, subject } => {
            let document = match result {
                Ok(copy) => Ok(forge::Document::Copy(copy)),
                Err(why) => Err(why),
            };
            super::panels::completed(domain, env, decision, watcher, connector, subject, document);
        }
    }
}
