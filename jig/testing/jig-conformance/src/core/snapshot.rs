//! Stateless projection of the core's durable rows for every application adapter.
use crate::referee as r;
use jig_domain_core_vocabulary as core;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use std::collections::{BTreeMap, BTreeSet};

/// Translate the core and child rows without consulting live domain state.
#[must_use]
pub fn snapshot(records: &BTreeMap<core::Key, &core::Record>) -> r::Snapshot {
    let mut snapshot = project(records.iter().map(|(key, record)| (key, *record)), |project| {
        records.get(&core::Key::People(people::Key::Roles(project))).copied()
    });
    resolve(&mut snapshot, records);
    snapshot
}

/// Project only the facts contributed by each row, before cross-row resolution.
#[expect(clippy::too_many_lines, reason = "one outside translation covers the durable row vocabulary")]
pub(super) fn project<'a>(
    records: impl IntoIterator<Item = (&'a core::Key, &'a core::Record)>,
    roles: impl Fn(u32) -> Option<&'a core::Record>,
) -> r::Snapshot {
    let mut snapshot = r::Snapshot::default();
    for (key, record) in records {
        if let Some(name) = super::naming::naming(key, record) {
            if let core::Record::Accounts(jig_domain_accounts::Stored::Account { uses: Some(uses), .. }) = record {
                for payer in uses {
                    if let jig_domain_accounts::Use::Project(project) = payer {
                        snapshot.naming.push(r::Naming { project: Some(*project), ..name.clone() });
                    }
                }
            } else {
                snapshot.naming.push(name);
            }
        }
        if let core::Record::People(people::Stored::Deletion { project, .. }) = record {
            snapshot.deleting.insert(*project);
        }
        match record {
            core::Record::Core(core::CoreRecord::Deployment(header)) => {
                snapshot.budgets_off = header.budgets == core::settings::Budgets::Off;
            }
            core::Record::Core(core::CoreRecord::Settings(core::settings::Record::Revision {
                history: false,
                revision,
            })) => {
                snapshot.newest = snapshot.newest.max(revision.head.number);
            }
            core::Record::Tasks(tasks::Stored::PlacedHold(row)) => {
                snapshot.placed_holds.insert(
                    row.number,
                    r::PlacedHold {
                        root: match row.scope {
                            tasks::Scope::Subtree { task } => Some(task),
                            tasks::Scope::Project => None,
                        },
                        lifted: row.lifted,
                    },
                );
            }
            core::Record::Tasks(tasks::Stored::Pool(row)) => {
                snapshot.pools.insert(super::name(&row.pool), row.slots);
            }
            core::Record::Tasks(tasks::Stored::PersonProposal(row))
                if matches!(row.state, tasks::PersonProposalState::Pending { .. }) =>
            {
                snapshot.party_proposals.insert(row.number, row.proposer);
            }
            core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)) => {
                if matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Budget, .. }) {
                    snapshot.budget_holds.insert(row.number);
                }
                snapshot.tasks.insert(row.number, super::task_with_roles(row, || roles(row.project)).into());
                connector_holding_receipts(&mut snapshot.receipts, row);
                if let Some(person) = super::party_work_funder(row) {
                    snapshot.party_work.insert(row.number, person);
                }
                if let tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(holder), entry, .. } =
                    row.escalation
                {
                    snapshot.receipts.insert(r::Receipt::Word(holder, entry));
                }
                if let Some(proposal) = &row.proposal
                    && let tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Task(holder), .. } =
                        proposal.state
                {
                    snapshot.receipts.insert(r::Receipt::Word(holder, proposal.number));
                }
                for credit in &row.questions {
                    if let Some(tasks::QuestionOffer {
                        holder: tasks::EscalationHolder::Task(holder),
                        relay,
                        holding,
                        ..
                    }) = &credit.offer
                    {
                        if let Some(relay) = relay {
                            snapshot.receipts.insert(r::Receipt::Word(*holder, relay.entry));
                        }
                        holding_receipts(&mut snapshot.receipts, *holder, holding.as_ref());
                    }
                }
                for position in &row.question_lines {
                    holding_receipts(&mut snapshot.receipts, row.number, position.holding.as_ref());
                    if let Some(notice) = position.resolution.as_ref().and_then(|resolution| resolution.notice.as_ref())
                    {
                        snapshot.receipts.insert(r::Receipt::Word(row.number, notice.number));
                    }
                }
                snapshot.receipts.insert(r::Receipt::Task(row.number));
                if matches!(row.phase, tasks::Phase::Ended(_)) {
                    snapshot.receipts.insert(r::Receipt::Ended(row.number));
                }
                for word in &row.inbox {
                    snapshot.receipts.insert(r::Receipt::Word(row.number, word.number));
                }
            }
            core::Record::Tasks(tasks::Stored::Writer(row)) => {
                let (task, attempt) = match row.writer {
                    tasks::Writer::Run { task, attempt } => (task, attempt),
                    tasks::Writer::Effect { entry } => (0, entry),
                };
                snapshot.writers.push((
                    r::Name {
                        connector: row.resource.connector,
                        path: row.resource.path.iter().map(|x| x.to_vec()).collect(),
                    },
                    task,
                    attempt,
                ));
            }
            core::Record::Tasks(tasks::Stored::Ledger(row) | tasks::Stored::ClosedLedger(row)) => {
                snapshot.balances.push((
                    row.numbers.budget,
                    row.numbers.spent,
                    row.numbers.spent_below,
                    row.numbers.reserved,
                ));
                if let tasks::Funder::Pool { person, .. } = row.funder {
                    *snapshot.person_spend.entry(person).or_default() += row.numbers.spent;
                }
            }
            core::Record::People(
                people::Stored::ReadConversation { party, task, through }
                | people::Stored::EndedRead { party, task, through },
            ) => {
                snapshot.read_positions.insert((*party, *task), *through);
            }
            core::Record::People(people::Stored::SignIn { number, .. }) => {
                snapshot.receipts.insert(r::Receipt::SignIn(*number));
            }
            core::Record::People(people::Stored::Answer { key, .. }) => {
                snapshot.receipts.insert(r::Receipt::Party(key.person, key.key));
            }
            core::Record::Core(core::CoreRecord::RunProof(row)) => {
                snapshot.receipts.insert(r::Receipt::Claim(row.task, row.attempt));
            }
            core::Record::Core(core::CoreRecord::Turn(row)) => {
                snapshot.receipts.insert(r::Receipt::Turn(row.task, row.attempt, row.turn));
            }
            core::Record::Core(core::CoreRecord::Terminal(row)) => {
                snapshot.receipts.insert(r::Receipt::Terminal(row.task, row.attempt));
            }
            core::Record::Core(core::CoreRecord::Call(row)) => {
                snapshot.receipts.insert(r::Receipt::Call(
                    row.key.task,
                    row.key.attempt,
                    row.key.completion,
                    row.key.position,
                ));
                if let core::CallPart::Delegated(members) = &row.part {
                    snapshot.batches.push(members.iter().map(|member| member.task).collect());
                }
            }
            core::Record::Core(_)
            | core::Record::Tasks(_)
            | core::Record::People(_)
            | core::Record::Notes(_)
            | core::Record::Accounts(_) => {}
        }
    }
    snapshot
}

/// Resolve facts whose meaning depends on more than one current row.
pub(super) fn resolve(snapshot: &mut r::Snapshot, records: &BTreeMap<core::Key, &core::Record>) {
    for task in snapshot.tasks.values_mut() {
        if !task.tracked
            && records.contains_key(&core::Key::Core(core::CoreKey::Projection(core::ProjectionKey::Goal(task.number))))
        {
            task.tracked = true;
        }
    }
    let mut authority_acceptances = records
        .values()
        .filter_map(|row| match row {
            core::Record::Tasks(tasks::Stored::History(row)) => super::acceptance::task(row),
            core::Record::Core(_)
            | core::Record::Tasks(_)
            | core::Record::People(_)
            | core::Record::Notes(_)
            | core::Record::Accounts(_) => None,
        })
        .collect::<Vec<_>>();
    for accepted in proposal_decisions(records) {
        let key = core::Key::Tasks(tasks::Key::DecidedProposal(accepted.proposal));
        if let Some(core::Record::Tasks(tasks::Stored::DecidedProposal(proposal))) = records.get(&key)
            && let tasks::PersonAction::Amend { task, .. } = proposal.action
        {
            authority_acceptances.push((
                accepted.at,
                task,
                r::Acceptance { proposal: accepted.proposal, by: r::Source::Person(accepted.by) },
            ));
        }
        if let Some((first, last)) = accepted.created {
            for task in first..=last {
                if snapshot.tasks.get(&task).is_some_and(|row| {
                    row.source
                        == match accepted.proposer {
                            people::Proposer::Task(task) => r::Source::Task(task),
                            people::Proposer::Party(person) => r::Source::Person(person),
                        }
                }) {
                    snapshot.accepted_tasks.insert(
                        task,
                        r::Acceptance { proposal: accepted.proposal, by: r::Source::Person(accepted.by) },
                    );
                }
            }
        }
    }
    authority_acceptances.sort_by_key(|(at, ..)| *at);
    for (_, task, accepted) in authority_acceptances {
        snapshot.accepted_tasks.insert(task, accepted);
    }
}

pub(super) fn connector_holding_receipts(receipts: &mut BTreeSet<r::Receipt>, row: &tasks::TaskRecord) {
    for holding in row.connector_holdings() {
        if let Some(entry) = holding.entry {
            receipts.insert(r::Receipt::Word(row.number, entry));
        }
        holding_receipts(receipts, row.number, Some(&holding.state));
    }
}

fn holding_receipts(receipts: &mut BTreeSet<r::Receipt>, holder: u64, holding: Option<&tasks::HoldingState>) {
    if let Some(holding) = holding {
        if let Some(number) = holding.reminder {
            receipts.insert(r::Receipt::Word(holder, number));
        }
        if let Some(number) = holding.deferral.as_ref().and_then(|deferral| deferral.met) {
            receipts.insert(r::Receipt::Word(holder, number));
        }
    }
}

/// The committed proposal decisions used to attribute connector-owned effects.
#[must_use]
pub fn proposal_decisions(records: &BTreeMap<core::Key, &core::Record>) -> Vec<core::ProposalDecisionRecord> {
    records
        .values()
        .filter_map(|row| {
            if let core::Record::Core(core::CoreRecord::ProposalDecision(value)) = row
                && value.choice == people::ProposalChoice::Accepted
            {
                Some(*value)
            } else {
                None
            }
        })
        .collect()
}
