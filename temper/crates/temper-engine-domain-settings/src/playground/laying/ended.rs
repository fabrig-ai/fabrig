//! The ended task and its archive indexes (temper/docs/design/protocol/setup/playground-laying.md, 3.3).
use super::{Forged, Laying, Numbers, Site, connector, jig, tasks};
use alloc::boxed::Box;
use jig::{notes, tasks as t};
use skein_lib::{Decimal, List, bytes::concat};
use temper_engine_domain_forge::{
    self as forge,
    playground_story::{Conversation, Requester, Seed, SeedPiece},
};

pub(super) fn save(
    lay: &mut Laying,
    mut row: t::TaskRecord,
    position: u64,
    result: t::TaskResult,
    attempt: Option<u64>,
    conversation: &Conversation,
    site: &Site,
) {
    if let Some(attempt) = attempt {
        let end = t::End::Finished { result: result.clone(), cancel_delegates: false };
        tasks::write_run(lay, &mut row, attempt, conversation, site, end);
    }
    indexes(lay, row, position, result);
}

fn indexes(lay: &mut Laying, mut row: t::TaskRecord, position: u64, result: t::TaskResult) {
    let task = row.number;
    let project = row.project;
    let at = row.last_activity;
    row.phase = t::Phase::Ended(t::Ending::Done(result));
    row.ended_at = Some(at);
    row.result_position = position;
    row.recipe_counts = Box::new([]);
    row.holds_taken = false;
    assert!(row.delegates.is_empty(), "a seed cannot end a task with live delegates");
    match row.requester {
        t::Party::Person(party) => {
            lay.task(t::Stored::EndedByParty(t::EndedByParty { party, label: row.label, ended_at: at, task }));
            lay.task(t::Stored::Result(t::ResultRow { party, position, task }));
            lay.task(t::Stored::Update(t::Update { party, at, task, object: t::UpdateObject::Result }));
        }
        t::Party::Task(requester) => lay.task(t::Stored::EndedDelegate(t::Edge { requester, task })),
        t::Party::Deployment { .. } => {}
    }
    if row.flags.listed {
        lay.task(t::Stored::EndedByProject(t::EndedByProject { project, label: row.label, ended_at: at, task }));
    }
    if row.work == task {
        lay.task(t::Stored::EndedWorkByProject(t::EndedWorkByProject { project, ended_at: at, task }));
    }
    if row.tracked.is_some() {
        lay.task(t::Stored::EndedTrackedByProject(t::EndedTrackedByProject { project, ended_at: at, task }));
    }
    lay.task(t::Stored::Summary(Box::new(t::TaskSummary::of(&row))));
    lay.task(t::Stored::Retention(t::RetentionRow::of(&row)));
    lay.task(t::Stored::Ended(Box::new(row)));
}

pub(super) fn goal(
    lay: &mut Laying,
    seed: &Seed,
    numbers: &Numbers,
    piece: &SeedPiece,
    row: &mut t::TaskRecord,
    forged: &Forged,
    report: &[u8],
) -> t::TaskResult {
    let site = numbers.site();
    let entry = numbers.get(&piece.name);
    let chain = entry.closer.as_ref().expect("a landed goal has a numbered closer chain");
    let t::EndedBy::Closer(executor) = row.flags.ended_by else { unreachable!("a goal ends by its closer") };
    let report = t::TaskResult::Report { raised: Box::new([]), words: report.into() };
    let mut closing = tasks::procedure(
        lay,
        row,
        &chain.closer,
        tasks::Procedure {
            executor: t::Executor::Procedure { connector: executor.connector, code: executor.code },
            words: b"Close your requester: nothing more will come.".as_slice().into(),
            contract: row.contract.clone(),
            spend: row.numbers.budget,
            times: piece.times,
        },
        site,
    );
    closing.ended_below.done = 2;
    closing.ended_delegates.done = 2;
    closing.made = 3;
    changes(lay, seed, numbers, piece, &closing, forged);
    indexes(lay, closing, chain.closer.result_position, report.clone());
    if let t::TaskResult::Report { words, .. } = &report {
        note(lay, row, entry.note.expect("numbered report"), entry.attempt.expect("goal attempt"), words);
    }
    report
}

fn changes(
    lay: &mut Laying,
    seed: &Seed,
    numbers: &Numbers,
    piece: &SeedPiece,
    closer: &t::TaskRecord,
    forged: &Forged,
) {
    let site = numbers.site();
    let chain = numbers.get(&piece.name).closer.as_ref().expect("closer chain numbered");
    let goal = numbers.get(&piece.name).task;
    let number = Decimal::of(goal);
    let base = numbers.branch(&piece.name).expect("goal branch");
    let facts = connector::facts(forged, &piece.name);
    let executor =
        t::Executor::Procedure { connector: site.connector, code: temper_engine_domain_translate::CHANGE_CODE };
    let contract =
        tasks::resolved(site, b"change").recipes.named(b"change").expect("stock change").template.contract.clone();
    let spend = closer.numbers.budget / 2;
    let close = tasks::procedure(
        lay,
        closer,
        &chain.close,
        tasks::Procedure {
            executor,
            words: concat(&[b"Settle goal ", number.as_bytes(), b"'s status."]),
            contract: contract.clone(),
            spend,
            times: piece.times,
        },
        site,
    );
    let land = tasks::procedure(
        lay,
        closer,
        &chain.land,
        tasks::Procedure { executor, words: piece.title.clone(), contract, spend, times: piece.times },
        site,
    );
    let no_change = connector::settled(lay, seed, numbers, piece, &close, base, facts);
    indexes(lay, close, chain.close.result_position, no_change);
    let result = connector::goal_landing(lay, seed, numbers, piece, &land, base, facts);
    indexes(lay, land, chain.land.result_position, result);
}

fn note(lay: &mut Laying, row: &t::TaskRecord, name: u64, attempt: u64, report: &[u8]) {
    let scope = notes::Scope::Goal { project: row.project, goal: row.number };
    let description = Box::from(b"Goal report".as_slice());
    let line = notes::Line { scope: scope.clone(), name, description, revision: 1 };
    let entry = notes::Entry {
        name,
        scope,
        description: line.description.clone(),
        revision: line.revision,
        body: report.into(),
        references: List::uncapped(),
        author: notes::Author::Task { task: row.number, attempt },
        changed: row.last_activity,
    };
    lay.save(super::Record::Core(jig::Record::Notes(notes::Record::Entry(entry))));
    lay.save(super::Record::Core(jig::Record::Notes(notes::Record::Line(line))));
}

pub(super) fn last_landing(
    lay: &Laying,
    seed: &Seed,
    numbers: &Numbers,
    name: &[u8],
) -> Option<forge::MilestoneLanding> {
    let mut last: Option<forge::MilestoneLanding> = None;
    for piece in &seed.pieces {
        if let Requester::Piece(parent) = &piece.requester
            && parent.as_ref() == name
            && let Some(chain) = &numbers.get(&piece.name).closer
        {
            let at = lay.before(piece.times.activity);
            let latest = match &last {
                Some(previous) => previous.at < at,
                None => true,
            };
            if latest {
                last =
                    Some(forge::MilestoneLanding { at, goal: numbers.get(&piece.name).task, change: chain.land.task });
            }
        }
    }
    last
}
