//! The standing Triager's setting and Now (temper/docs/design/protocol/setup/playground-laying.md, 3.3).
use super::{Laying, Numbered, PersonPool, Site, Standing, forge, jig, tasks};
use crate::playground::person;
use alloc::boxed::Box;
use jig::{notes, settings as s, tasks as t};
use skein_lib::{List, bytes};
use temper_engine_domain_forge::playground_story::{PieceState, Requester, Seed};

pub(super) fn setting(lay: &mut Laying, site: &Site, task: u64) {
    use forge::settings::{Edit, SettingKey, SettingRow, SettingSlot};
    use s::application::{Follows, Replaced, RevisionRecorded, SizedEdit, State};

    let (value, _) = person::triager_setting(site.project, task);
    let (kind, scope, number, bytes) = (value.kind, value.scope, value.number, value.value.size);
    // Like a settings change with Running::Stays, retain the previous head for its tasks.
    let revision = site.settings.checked_add(1).expect("the deployment can revise its settings");
    lay.core(jig::CoreRecord::Settings(s::Record::Application {
        setting: s::Setting::Application { kind, scope, number },
        state: State { follows: Follows::Changed { revision }, size: bytes, charters: Box::new([]) },
    }));
    lay.core(jig::CoreRecord::Settings(s::Record::Revision {
        history: false,
        revision: s::Revision {
            head: s::Head {
                number: revision,
                against: site.settings,
                at: lay.now,
                by: s::Decider::Party(site.person),
                proposal: None,
                moved: false,
            },
            items: Box::new([]),
            applications: Box::new([RevisionRecorded {
                kind,
                scope,
                number,
                edit: SizedEdit::Set { size: bytes },
                replaced: Replaced::NotOffered,
            }]),
        },
    }));
    lay.forge(forge::Stored::Setting(SettingRow {
        key: SettingKey { kind, scope, number, slot: SettingSlot::Change },
        edit: Edit::Set(value.value),
    }));
}

pub(super) fn now(lay: &mut Laying, row: &mut t::TaskRecord, entry: &Numbered, body: &[u8]) {
    let scope = notes::Scope::Goal { project: row.project, goal: row.number };
    let name = entry.note.expect("the Triager's Now has a message number");
    let attempt = entry.attempt.expect("the Triager's Now belongs to its run");
    let changed = row.last_activity;
    let revision = 1;
    let description: &[u8] = b"now";
    lay.save(super::Record::Core(jig::Record::Notes(notes::Record::Entry(notes::Entry {
        name,
        scope: scope.clone(),
        description: bytes::copy_of(description),
        body: bytes::copy_of(body),
        references: List::uncapped(),
        author: notes::Author::Task { task: row.number, attempt },
        revision,
        changed,
    }))));
    lay.save(super::Record::Core(jig::Record::Notes(notes::Record::Line(notes::Line {
        scope,
        name,
        description: bytes::copy_of(description),
        revision,
    }))));
    let end = bytes::find(body, b"\n").unwrap_or(body.len());
    let line = bytes::copy_of(body.get(..end).expect("headline ends in the Now's body"));
    tasks::activity(lay, row, changed, t::Line::NowWritten { attempt, line });
}

/// Carve the person's pool when this is their first task, then reserve the role's allotment there.
pub(super) fn fund(lay: &mut Laying, site: &Site, standing: &Standing, allotment: u64) -> t::Funder {
    let mut pool = match standing.funding {
        PersonPool::Kept(row) => row,
        PersonPool::Unopened { budget } => {
            let parent = site.funding.funder;
            let period = match parent {
                t::Funder::Period { period, .. } => period,
                t::Funder::Task(_) | t::Funder::Pool { .. } | t::Funder::Recurring { .. } => {
                    unreachable!("the kept project funding is its open period")
                }
            };
            lay.reserved = lay.reserved.checked_add(budget).expect("the period covers the person's pool");
            t::FundingRecord {
                funder: t::Funder::Pool { project: site.project, person: site.person, period },
                parent: Some(parent),
                period: None,
                numbers: t::Numbers { budget, spent: 0, spent_below: 0, reserved: 0 },
                made: 0,
                closed: false,
            }
        }
    };
    pool.numbers.reserved =
        pool.numbers.reserved.checked_add(allotment).expect("the Triager's allotment fits its pool");
    lay.task(t::Stored::Ledger(pool));
    pool.funder
}

pub(super) fn reserved(seed: &Seed, default: u64) -> u64 {
    let mut reserved = 0_u64;
    for piece in &seed.pieces {
        match piece.requester {
            Requester::Triager => match piece.state {
                PieceState::Asking { .. } | PieceState::Waiting | PieceState::Running | PieceState::Checking { .. } => {
                    reserved =
                        reserved.checked_add(piece.spend.unwrap_or(default)).expect("the Triager's allotments fit");
                }
                PieceState::Landed { .. } | PieceState::Ended { .. } => {}
            },
            Requester::Person | Requester::Chat(_) | Requester::Piece(_) => {}
        }
    }
    reserved
}
