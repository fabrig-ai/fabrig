//! A holder's readable copy (temper/docs/design/domain/copies/README.md, 6; offers.md, 7).
use super::{Decision, Delivery, Domain, Limits, Work, emit, forge, people};
use alloc::boxed::Box;
use jig_domain_core::{
    self as core,
    reads::{Answer, ApplicationFacts, Filter, Group, Read, Reader},
};
use jig_domain_core_vocabulary::views::End;

use skein_lib::{Env, List, Queue, ReplyTo, Token};

use temper_engine_domain_reporting::copies;
use temper_engine_domain_views::copy::chats::{Candidate, document_person, owned};
use temper_engine_domain_views::copy::{
    self,
    gathering::{Gathering, Wanted},
};
use temper_engine_domain_views::task_lineage::live_task;

pub(super) mod chats;

#[derive(Debug, Hash)]
pub(super) enum Destination {
    Copy(Token),
    Details { reply: Token, details: Box<crate::TaskDetails> },
    Panel { watcher: Token, connector: u16, subject: Token },
    ChatRow { page: Box<chats::Join>, row: Candidate, party: u64 },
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
    view: Box<forge::CopyView>,
    gathering: Gathering,
    related: bool,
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
        Stage::Work { wanted, .. } => Read::Task { task: wanted.task() },
        Stage::Needs(copy) => Read::Inbox {
            group: Group::Needs,
            filter: Filter { project: Some(copy.gathering.project()), goal: None },
            from: None,
        },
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
            let (row, root) = match copy::holder_answer(&domain.forge, scope, task, &answer, facts.as_deref()) {
                Ok(value) => value,
                Err(why) => return deliver(domain, env, decision, to, Err(why)),
            };
            let Some((mut view, change)) = copies::view(
                &domain.forge,
                &domain.work_settings,
                &domain.models,
                env,
                row,
                root,
                copies::hold_words(facts.as_deref()),
            ) else {
                return deliver(domain, env, decision, to, Ok(None));
            };
            let person = copy::holder_person(&domain.forge, task, row);
            if let Some(person) = person {
                view.attended = domain.forge.attended(person, task, env.wall);
            }
            let record = domain.forge.copy(task).expect("the copy used for this view");
            let page = Box::new(CopyPage {
                to,
                holder: task,
                view,
                gathering: Gathering::new(record, row.project, person == Some(party)),
                related: false,
            });
            if let Some(task) = change {
                issue(domain, env, decision, party, Stage::Change { copy: page, task });
            } else {
                gather(domain, env, decision, party, page);
            }
        }
        Stage::Change { mut copy, task } => {
            if let Some(row) = live_task(&answer)
                && row.project == copy.gathering.project()
                && let Some(ask) = copies::ask(row, copies::hold_words(facts.as_deref()))
            {
                copy::join_ask(&mut copy.view, ask);
            }
            copy.gathering.keep_change(&domain.forge, copy.holder, task, &answer, facts);
            gather(domain, env, decision, party, copy);
        }
        Stage::Needs(mut copy) => {
            if let Some(facts) = facts
                && let ApplicationFacts::ProjectNeeds(needs) = *facts
            {
                copy.gathering.attention(&domain.forge, needs.into_boxed());
            }
            copy.gathering.forget_members();
            next_work(domain, env, decision, party, copy);
        }
        Stage::Work { mut copy, wanted } => {
            copy.gathering.keep(&domain.forge, wanted, &answer, facts);
            next_work(domain, env, decision, party, copy);
        }
        Stage::ChatCandidate { page, task } => chats::candidate(domain, env, decision, page, task, &answer),
        Stage::OfferChat { mut offers, task } => {
            if let Some(row) = live_task(&answer)
                && document_person(row) == Some(party)
            {
                offers.chats.push(task).expect("one per forge copy");
            }
            next_offer(domain, env, decision, party, offers);
        }
    }
}

fn chat_owned(domain: &Domain, answer: &Answer, party: u64) -> bool {
    if let Some(row) = live_task(answer) { owned(&domain.forge, row, party) } else { false }
}

fn gather(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, party: u64, mut page: Box<CopyPage>) {
    let Some(record) = domain.forge.copy(page.holder) else {
        return deliver(domain, env, decision, page.to, Ok(None));
    };
    if !page.gathering.seed_roots(record) {
        return deliver(domain, env, decision, page.to, Ok(Some(page.view)));
    }
    next_work(domain, env, decision, party, page);
}

fn next_work(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, party: u64, mut page: Box<CopyPage>) {
    if !page.gathering.has_pending() && !page.related {
        page.related = true;
        page.gathering.related(&domain.forge, page.holder, party);
        if page.gathering.own() {
            return issue(domain, env, decision, party, Stage::Needs(page));
        }
        page.gathering.forget_members();
    }
    if let Some(wanted) = page.gathering.pop() {
        return issue(domain, env, decision, party, Stage::Work { copy: page, wanted });
    }
    let Some(record) = domain.forge.copy(page.holder) else {
        return deliver(domain, env, decision, page.to, Ok(None));
    };
    page.view.started = page.gathering.started(&domain.forge, env.limits.tasks.depth, record, party);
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
        let project = match copy::offer_project(&domain.forge, task, party) {
            copy::OfferProject::Hidden => continue,
            copy::OfferProject::Unknown => {
                offers.wanted.push(task);
                continue;
            }
            copy::OfferProject::Known(project) => project,
        };
        // A held context can outlast the project's admission. The party's frame
        // supplies its open projects; a missing row in a cut frame is not proof.
        if frame.is_none() {
            let Some(answer) = super::page_reads::frame_for(domain, env, decision, party) else {
                return complete_offers(domain, env, decision, &offers, Err(End::NotAllowed));
            };
            frame = Some(answer);
        }
        let frame = frame.as_ref().expect("the party's frame");
        if copy::in_frame(frame, project) {
            offers.chats.push(task).expect("one per forge copy");
        } else if frame.cut {
            offers.wanted.push(task);
        }
    }
    next_offer(domain, env, decision, party, offers);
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
