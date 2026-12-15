//! The workload's loop keeps scripts separate from independently paced party inputs.
use super::{Act, Bound, Expect, Moment, Observation, Party, TaskKind, Workload};
use crate::{
    bounds, fixtures, open, people,
    world::{Setup, World},
};
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_people as requests;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, ReplyTo, Time, Token, Wall};
use skein_world::{
    faults::{FaultLedger, Kind, Struck},
    streams::{Stream, Streams},
    sweep::Sweep,
};

mod actions;
mod deferrals;
mod funds;
mod parks;
mod stuck;

#[expect(clippy::struct_excessive_bools, reason = "independent script milestones survive task holds and new attempts")]
#[derive(Debug)]
struct Progress {
    number: Option<u64>,
    submitted: bool,
    start_epoch: Option<usize>,
    pruned: bool,
    parked: bool,
    words: bool,
    asked: bool,
    last: (Time, u64),
    expect: Expect,
    stuck_words: Option<String>,
    watch_call: Option<core::CallKey>,
}

#[derive(Debug)]
struct DrawnAct {
    act: Act,
    seen: Option<u64>,
    fired: bool,
}

struct Driver {
    workload: Workload,
    progress: Vec<Progress>,
    acts: Vec<DrawnAct>,
    funds: Vec<funds::Draw>,
    joining: bool,
    request_margin: usize,
    sign_ins: [u64; 2],
    persons: [u64; 2],
    key: u8,
    acknowledgements: usize,
    completion: u32,
    script_target: Option<usize>,
    seed: u64,
    receipts: Vec<actions::Receipt>,
    parks: Vec<parks::Park>,
    stuck: Option<stuck::Draw>,
    reads: Vec<(u64, u64, u64)>,
}

/// Run a workload with the caller's configured kinds and exclusions.
/// Each person question is a person delegate, answered through `AnswerPerson`
/// (jig/docs/design/domain/people/README.md, 7); a parked requester receives its
/// result on its next run, just as it receives any delegate's result.
/// Funds-edge tasks keep `Ends`: a funds refusal or hold is not silently
/// accepted as completion (jig/docs/design/domain/authority-budgets.md, 1).
#[expect(clippy::too_many_lines, reason = "the fixture preserves the complete deterministic workload")]
pub fn run(streams: Streams, configured: &[Kind], sweep: &Sweep) -> Result<FaultLedger, String> {
    let workload = Workload::draw(streams);
    let (mut configuration, mut limits) = fixture(streams.seed_of(Stream::Scheduling, "core"));
    let (parks, stuck) = parks::draw(&workload, streams, configured, &limits.engine.tasks);
    let deferrals = deferrals::draw(streams, configured, &workload, stuck.as_ref());
    if stuck.as_ref().is_some_and(stuck::Draw::watches) {
        configuration.core.defaults.charters[0].policy.resume = false;
        // The tracked goal reserves 64 for news, 256 for the question,
        // 128 per delegate and 128 for the watch (jig/docs/design/domain/testing-workloads.md, 4).
        limits.engine.tasks.inbox_bytes = 704;
    }
    // The limit is shared by the watch's goals and other goals with up to
    // three simultaneous delegate-result reservations.
    jig_test_profile::admit_person_reports(&mut limits, 3);
    let minimum = configuration.core.defaults.rules.minimum_run_spend;
    let mut world = World::new(Setup {
        seed: streams.seed(),
        configuration: Some(configuration),
        limits,
        initial: Some(jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen { seen: requests::Seen::Results { through: 0 } },
        )),
        require_assignment: false,
        ..Setup::default()
    });
    let owner = world.sign_in.expect("owner signed in");
    world.fault_ledger = Some(FaultLedger::new());
    if configured.iter().any(|kind| kind.family == crate::parks::FAMILY) {
        world.enable_holding_wake_check(configured.contains(&crate::parks::REMINDER));
    }
    let funds = funds::draw(streams, configured, &workload, minimum);
    let joining = funds.iter().any(|draw| draw.kind == open::NEW_PARTY_ASKS_FOR_FUNDS);
    let member =
        if joining { 0 } else { fixtures::second_party(&mut world, b"workload-member", requests::Role::Member) };
    let owner_person = person(&world, owner);
    let member_person = if joining { 0 } else { person(&world, member) };
    let party_kinds: Vec<_> = configured.iter().copied().filter(|kind| kind.family != bounds::FAMILY).collect();
    let acts = [Party::Owner, Party::Member]
        .into_iter()
        .flat_map(|party| workload.acts(streams, party, &party_kinds))
        .map(|act| DrawnAct { act, seen: None, fired: false })
        .collect();
    let last = (world.clocks().0, world.iterations());
    let progress = workload
        .tasks
        .iter()
        .map(|_| Progress {
            number: None,
            submitted: false,
            start_epoch: None,
            pruned: false,
            parked: false,
            words: false,
            asked: false,
            last,
            expect: Expect::Ends,
            stuck_words: None,
            watch_call: None,
        })
        .collect();
    let mut driver = Driver {
        workload,
        progress,
        acts,
        funds,
        joining,
        request_margin: if configured.contains(&bounds::KEPT_ANSWERS) { 0 } else { 3 },
        sign_ins: [owner, member],
        persons: [owner_person, member_person],
        key: 1,
        acknowledgements: 0,
        completion: 1000,
        script_target: None,
        seed: streams.seed(),
        receipts: Vec::new(),
        parks,
        stuck,
        reads: Vec::new(),
    };
    let bound = Bound::default();
    let mut script_turn = true;
    loop {
        driver.refresh(&world);
        driver.join(&mut world);
        driver.make_request_room(&mut world);
        if script_turn {
            driver.script(&mut world, sweep)?;
        } else {
            driver.script_target = None;
        }
        script_turn = !script_turn;
        world
            .try_drain_with(&mut |world| {
                driver.refresh(world);
                driver.drive_parks(world, sweep)?;
                driver.act(world, sweep)
            })
            .map_err(|finding| {
                let finding = world.diagnostic(&finding);
                eprintln!("{finding}");
                finding
            })?;
        driver.refresh(&world);
        if driver.finished(&world, bound).inspect_err(|finding| eprintln!("{finding}"))? {
            driver.check_outcomes(&world)?;
            driver.check_parks(&world)?;
            driver.check_stuck(&world)?;
            if let Some(draw) = deferrals {
                draw.drive(&mut driver, &mut world)?;
            }
            return Ok(world.fault_ledger.take().expect("workload ledger"));
        }
        // Waiting on a person's choice does not busy-spin the simulator.
        // Each pass still drains and checks every immediate transition first.
        world.advance(Duration::from_millis(10));
    }
}

/// The plan's task, worker and funds bounds, with permission to ask both parties.
fn fixture(seed: u64) -> (root::Config, root::Limits) {
    use jig_domain_authority::Executor;
    let (mut configuration, mut limits) = crate::faults::plan_fixture(seed);
    limits.engine.authority.roles = 2;
    limits.engine.authority.executors = 3;
    limits.engine.documents.executors = 3;
    let kinds: Box<[Executor]> =
        Box::new([Executor::Charter(1), Executor::Role(0), Executor::Role(requests::Role::Member.number())]);
    configuration.core.defaults.rules.ceiling.delegation.kinds.clone_from(&kinds);
    let policy = &mut configuration.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.kinds.clone_from(&kinds);
    let mut member = policy.roles[0].clone();
    member.number = requests::Role::Member.number();
    member.decides = jig_domain_authority::Proposals(0);
    member.authority.delegation.kinds = Box::new([Executor::Charter(1), Executor::Role(member.number)]);
    policy.roles[0].authority.delegation.kinds = kinds;
    policy.roles = Box::new([policy.roles[0].clone(), member]);
    (configuration, limits)
}

fn person(world: &World, sign_in: u64) -> u64 {
    world
        .people_answers
        .iter()
        .find_map(|reply| match reply {
            requests::Reply::SignedIn { sign_in: actual, person, .. } if *actual == sign_in => Some(*person),
            _ => None,
        })
        .expect("signed-in person's number")
}

pub(super) fn row(world: &World, number: u64) -> Option<&tasks::TaskRecord> {
    [tasks::Key::Live(number), tasks::Key::Ended(number)].into_iter().find_map(|key| {
        match world.store.rows.get(&root::Key::Core(core::Key::Tasks(key))) {
            Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))) => {
                Some(row.as_ref())
            }
            _ => None,
        }
    })
}

fn live_count(world: &World) -> u32 {
    world
        .store
        .rows
        .values()
        .filter(|record| matches!(record, root::Record::Core(core::Record::Tasks(tasks::Stored::Live(_)))))
        .count()
        .try_into()
        .expect("bounded live rows")
}

fn hold_room(world: &World) -> bool {
    world
        .store
        .rows
        .values()
        .filter(|record| {
            matches!(record,
        root::Record::Core(core::Record::Tasks(tasks::Stored::PlacedHold(hold))) if !hold.lifted)
        })
        .count()
        < usize::try_from(world.env().limits.engine.tasks.placed_holds).expect("bounded holds")
}

fn ended(world: &World, number: u64) -> bool {
    row(world, number).is_some_and(|row| matches!(row.phase, tasks::Phase::Ended(_)))
}

impl Driver {
    fn make_request_room(&mut self, world: &mut World) {
        let answers: Vec<_> = world
            .store
            .rows
            .values()
            .filter_map(|record| match record {
                root::Record::Core(core::Record::People(requests::Stored::Answer { at, .. })) => Some(*at),
                _ => None,
            })
            .collect();
        // Party sweeps keep duplicate-answer room. The bounds sweep lets ordinary
        // requests fill the table, then expires answers through the owner's timer.
        if answers.len() + self.request_margin
            < usize::try_from(world.env().limits.engine.people.requests).expect("bounded requests")
        {
            return;
        }
        let until = answers.into_iter().min().expect("full answer table").as_nanos()
            + world.env().limits.engine.people.request_retention.as_nanos()
            + 1;
        world.advance(Duration::from_nanos(until.saturating_sub(world.clocks().1.as_nanos())));
        for (party, subject) in
            [(Party::Owner, 7_u64.to_be_bytes().to_vec()), (Party::Member, b"workload-member".to_vec())]
        {
            if let Some(root::Record::Core(core::Record::People(requests::Stored::SignIn { expires, .. }))) = world
                .store
                .rows
                .get(&root::Key::Core(core::Key::People(requests::Key::SignIn(self.sign_ins[party.index()]))))
                && *expires > world.clocks().1
            {
                continue;
            }
            world.send(fixtures::sign_in(
                Token::new(30_000 + u64::try_from(party.index()).expect("two parties")),
                0,
                &subject,
                party.part().as_bytes(),
                party.part().as_bytes(),
            ));
            let Some(requests::Reply::SignedIn { sign_in, .. }) = world.people_answers.last() else {
                panic!("workload party signs in again: {:?}", world.people_answers.last())
            };
            self.sign_ins[party.index()] = *sign_in;
        }
    }

    fn ask(&mut self, world: &mut World, party: Party, ask: jig_domain_people::PartyIntent) -> Result<u8, String> {
        let key = self.key;
        self.key = self.key.checked_add(1).ok_or_else(|| "workload exhausted request keys".to_string())?;
        world.enqueue(fixtures::party_ask(8200, self.sign_ins[party.index()], key, ask));
        Ok(key)
    }

    fn refresh(&mut self, world: &World) {
        for (index, task) in self.workload.tasks.iter().enumerate() {
            if self.progress[index].number.is_none() {
                self.progress[index].number =
                    world.store.rows.values().find_map(|record| match record {
                        root::Record::Core(core::Record::Tasks(
                            tasks::Stored::Live(row) | tasks::Stored::Ended(row),
                        )) if row.spec.words.as_ref() == task.name.as_bytes() => Some(row.number),
                        _ => None,
                    });
            }
            if let Some(parent) = task.parent {
                let pruned =
                    self.progress[parent].pruned || self.progress[parent].number.is_some_and(|n| ended(world, n));
                if self.progress[index].number.is_none() && pruned {
                    self.progress[index].pruned = true;
                }
            }
        }
        for (index, progress) in self.progress.iter_mut().enumerate() {
            let never = self
                .acts
                .iter()
                .any(|act| act.act.target == index && act.fired && act.act.kind == people::NEVER_ANSWERS);
            let held = progress.number.and_then(|number| row(world, number)).is_some_and(|row| {
                row.placed.is_some() || matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Stopped, .. })
            });
            progress.expect = self.stuck.as_ref().and_then(|draw| draw.expect(index)).unwrap_or(if held || never {
                Expect::Waits
            } else {
                Expect::Ends
            });
        }
        // A waiting child keeps each ancestor waiting, rather than giving it an independent timeout.
        for index in (0..self.progress.len()).rev() {
            if self.progress[index].expect == Expect::Waits
                && let Some(parent) = self.workload.tasks[index].parent
                && self.progress[parent].expect == Expect::Ends
            {
                self.progress[parent].expect = Expect::Waits;
            }
        }
    }

    fn read_run(&mut self, world: &mut World, number: u64) -> Result<bool, String> {
        let current = row(world, number).expect("scripted live task");
        if matches!(current.phase, tasks::Phase::Active(tasks::Active::Running { .. })) {
            let assigned = world
                .assignment_transcripts
                .iter()
                .rev()
                .find(|assigned| assigned.task == number && assigned.attempt == current.attempt)
                .expect("running assignment");
            // Virtual entries are not in the stored inbox. Fence their offered
            // numbers too, so a parked run does not leave a decision unheard.
            let entry_offers =
                assigned.messages.iter().chain(world.inbound_runs.iter().zip(&world.inbound).filter_map(
                    |(&(task, attempt, _), word)| (task == number && attempt == current.attempt).then_some(word),
                ));
            let entries: std::collections::BTreeSet<_> = entry_offers
                .filter(|word| {
                    (tasks::holding_entry(&word.kind)
                        || matches!(
                            word.kind,
                            tasks::MessageKind::PassedQuestion { .. }
                                | tasks::MessageKind::Proposal { .. }
                                | tasks::MessageKind::Escalation { .. }
                        ))
                        && !self.reads.iter().any(|(task, _, read)| *task == number && *read == word.number)
                })
                .map(|word| word.number)
                .collect();
            let last_entry = entries.last().copied();
            let last = current.inbox.last().map(|word| word.number).max(last_entry);
            if let Some(last) = last {
                let offered = |message| {
                    world.inbound_runs.contains(&(number, current.attempt, message))
                        || assigned.messages.iter().any(|word| word.number == message)
                };
                let reached = offered(last);
                if reached {
                    self.reads.extend(entries.into_iter().map(|entry| (number, current.attempt, entry)));
                    for message in
                        current.inbox.iter().filter(|message| message.number <= last && offered(message.number))
                    {
                        if self.reads.iter().any(|(task, _, read)| *task == number && *read == message.number) {
                            return Err(format!(
                                "seed {}: task {number}, attempt {} read message {} twice",
                                self.seed, current.attempt, message.number
                            ));
                        }
                        self.reads.push((number, current.attempt, message.number));
                    }
                }
                world.enqueue(root::Event::Turn {
                    channel: Token::new(7),
                    task: number,
                    attempt: current.attempt,
                    turn: current.turn() + 1,
                    cumulative: 0,
                    read: reached.then_some(last),
                    transcript: b"workload read".as_slice().into(),
                    opens_window: current.turn() == 0 && assigned.turns.is_empty(),
                    refused: Box::new([]),
                });
                return Ok(true);
            }
            if !current.unrecorded().is_empty() {
                self.completion += 1;
                world.enqueue(world.run_act(
                    core::CallKey { task: number, attempt: current.attempt, completion: self.completion, position: 0 },
                    ReplyTo::new(Token::new(20_000 + u64::from(self.completion))),
                    ops::Op::MarkRead {
                        messages: current.unrecorded().iter().map(|message| message.word.number).collect(),
                    },
                    None,
                ));
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn create(&mut self, world: &mut World, index: usize, sweep: &Sweep) -> Result<bool, String> {
        if self.joining && self.workload.tasks[index].party == Party::Member {
            return Ok(false);
        }
        let task = &self.workload.tasks[index];
        if self.progress[index].submitted {
            return Ok(false);
        }
        if let Some(parent) = task.parent {
            let Some(parent_number) = self.progress[parent].number else { return Ok(false) };
            let Some(parent_row) = row(world, parent_number) else { return Ok(false) };
            if !matches!(parent_row.phase, tasks::Phase::Active(tasks::Active::Running { .. })) {
                return Ok(false);
            }
            if live_count(world) >= world.env().limits.engine.tasks.tasks {
                return Ok(false);
            }
            let mut member = fixtures::member(
                world,
                match task.kind {
                    TaskKind::Question => {
                        tasks::Executor::Person(tasks::PersonAddress::Person(self.persons[task.party.index()]))
                    }
                    TaskKind::Run { .. } => tasks::Executor::Agent { charter: 1 },
                },
                task.name.as_bytes(),
            );
            member.authority = parent_row.authority.clone();
            member.authority.budget.spend = task.budget;
            // Child authority is bounded by its remaining depth and subtree size.
            member.authority.delegation.tasks = self.descendants(index);
            member.authority.delegation.depth = 2_u32.saturating_sub(parent_row.depth + 1);
            let completion = u32::try_from(index + 1).expect("bounded workload");
            world.enqueue(world.run_act(
                core::CallKey { task: parent_number, attempt: parent_row.attempt, completion, position: 0 },
                ReplyTo::new(Token::new(9000 + u64::from(completion))),
                ops::Op::Create { batch: ops::Batch::Tasks(Box::new([member])) },
                None,
            ));
            self.progress[index].submitted = true;
            return Ok(true);
        }
        // A refused start consumes no place; retry only after a live goal ends.
        let epoch = self
            .progress
            .iter()
            .enumerate()
            .filter(|(index, p)| {
                self.workload.tasks[*index].parent.is_none() && p.number.is_some_and(|n| ended(world, n))
            })
            .count();
        if self.progress[index].start_epoch == Some(epoch) {
            return Ok(false);
        }
        if live_count(world) >= world.env().limits.engine.tasks.tasks {
            return Ok(false);
        }
        self.fund(world, index, sweep)?;
        let task = &self.workload.tasks[index];
        let deadline = Wall::from_nanos(world.clocks().1.as_nanos() + task.deadline_ms * 1_000_000);
        let mut request = fixtures::goal(
            world,
            1,
            task.name.as_bytes().into(),
            requests::TaskExecutor::Agent { charter: 1 },
            jig_test_profile::fixtures::Goal { budget: task.budget, deadline: Some(deadline), priority: 1 },
        );
        if let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
            request.ops.get_mut(0)
        {
            if self
                .funds
                .iter()
                .any(|draw| draw.target == index && draw.injected && draw.kind == open::START_WITH_NO_BUDGET)
            {
                batch[0].budget = requests::Budget::AsAllowed { cap: None };
                batch[0].authority.spend = 0;
            }
            batch[0].authority.delegation.kinds = Box::new([
                requests::Executor::Charter(1),
                requests::Executor::Role(match task.party {
                    Party::Owner => 0,
                    Party::Member => requests::Role::Member.number(),
                }),
            ]);
        }
        self.ask(world, task.party, request)?;
        self.progress[index].start_epoch = Some(epoch);
        Ok(true)
    }

    fn script(&mut self, world: &mut World, sweep: &Sweep) -> Result<(), String> {
        self.script_target = None;
        // Every cancellation is acknowledged by the worker, including a held run.
        if let Some(&(task, attempt)) = world.cancellations.get(self.acknowledgements) {
            self.acknowledgements += 1;
            world.enqueue(answer(task, attempt, tasks::End::Parked));
            return Ok(());
        }
        for index in 0..self.progress.len() {
            if self.workload.tasks[index].parent.is_none()
                && self.progress[index].number.is_none()
                && !self.progress[index].pruned
                && self.can_start_stuck_goal(world, index)
            {
                self.script_target = Some(index);
                if self.create(world, index, sweep)? {
                    return Ok(());
                }
            }
        }
        if self.script_stuck(world, sweep)? {
            return Ok(());
        }
        for index in 0..self.progress.len() {
            if self.progress[index].pruned
                || self.stuck.as_ref().is_some_and(|draw| draw.expect(index).is_some())
                || self.receipts.iter().any(|receipt| self.related(index, receipt.target))
            {
                continue;
            }
            self.script_target = Some(index);
            if self.script_task(world, index, sweep)? {
                return Ok(());
            }
        }
        self.script_target = None;
        self.retire_waiting(world)
    }

    fn script_task(&mut self, world: &mut World, index: usize, sweep: &Sweep) -> Result<bool, String> {
        let Some(number) = self.progress[index].number else {
            if self.create(world, index, sweep)? {
                return Ok(true);
            }
            return Ok(false);
        };
        if self.read_run(world, number)? {
            return Ok(true);
        }
        let task = &self.workload.tasks[index];
        let Some(current) = row(world, number) else { return Ok(false) };
        if matches!(current.phase, tasks::Phase::Ended(_)) {
            return Ok(false);
        }
        if matches!(current.phase, tasks::Phase::Held { why: tasks::Hold::Deadline, .. })
            && !self
                .acts
                .iter()
                .any(|act| !act.fired && act.act.target == index && act.act.kind == open::AMENDS_A_PASSED_DEADLINE)
        {
            self.ask(
                world,
                task.party,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Cancel {
                        task: number,
                        reason: b"deadline ended work".as_slice().into(),
                        grace: None,
                    },
                ),
            )?;
            return Ok(true);
        }
        if let TaskKind::Question = task.kind {
            let reserved = self.acts.iter().any(|act| act.act.target == index && !act.fired);
            let never = self
                .acts
                .iter()
                .any(|act| act.act.target == index && act.fired && act.act.kind == people::NEVER_ANSWERS);
            if current.person_wait().is_some()
                && matches!(current.phase, tasks::Phase::Active(_))
                && !reserved
                && !never
            {
                self.ask(
                    world,
                    task.party,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        jig_domain_contract::ops::Op::AnswerPerson {
                            task: number,
                            revision: current.revisions.person,
                            result: requests::PersonResult::Report { words: b"answer".as_slice().into() },
                        },
                    ),
                )?;
                return Ok(true);
            }
            return Ok(false);
        }
        self.run_step(world, index, number)
    }

    fn question_step(&mut self, world: &mut World, index: usize, number: u64) -> bool {
        let current = row(world, number).expect("scripted running task");
        if !matches!(current.phase, tasks::Phase::Active(tasks::Active::Running { .. })) {
            return false;
        }
        if self.workload.tasks[index].asks_requester && !self.progress[index].asked {
            let tasks::Party::Task(parent) = current.requester else { panic!("delegate's requester") };
            self.message(world, number, parent, tasks::MessageKind::Question, b"Which next?");
            self.progress[index].asked = true;
            return true;
        }
        self.answer_children(world, index)
    }

    #[expect(clippy::too_many_lines, reason = "each scripted party action keeps its explicit scope and operation")]
    fn run_step(&mut self, world: &mut World, index: usize, number: u64) -> Result<bool, String> {
        if self.question_step(world, index, number) {
            return Ok(true);
        }
        let task = &self.workload.tasks[index];
        let current = row(world, number).expect("scripted running task");
        let before_deadline = task.short
            && current.authority.budget.deadline.is_some_and(|due| {
                due > world.clocks().1 && due.as_nanos() <= current.created_at.as_nanos() + task.deadline_ms * 1_000_000
            });
        if matches!(current.phase, tasks::Phase::Active(tasks::Active::Idle))
            && !self.workload.tasks.iter().enumerate().any(|(child, task)| {
                task.parent == Some(index) && self.progress[child].number.is_some_and(|n| !ended(world, n))
            })
            && !before_deadline
            && !self.acts.iter().any(|act| {
                !act.fired
                    && act.act.moment == Moment::RunEnded
                    && (act.act.target == index || self.workload.tasks[act.act.target].parent == Some(index))
            })
        {
            self.ask(
                world,
                task.party,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Message {
                        task: number,
                        words: b"continue work".as_slice().into(),
                        kind: jig_domain_contract::ops::MessageKind::Words,
                    },
                ),
            )?;
            return Ok(true);
        }
        if !matches!(current.phase, tasks::Phase::Active(tasks::Active::Running { .. })) {
            return Ok(false);
        }
        let children_pending = self.workload.tasks.iter().enumerate().any(|(child, task)| {
            task.parent == Some(index)
                && !self.progress[child].pruned
                && self.progress[child].number.is_none_or(|number| !ended(world, number))
        });
        let missing_children = self.workload.tasks.iter().enumerate().any(|(child, task)| {
            task.parent == Some(index) && !self.progress[child].pruned && self.progress[child].number.is_none()
        });
        if missing_children {
            if live_count(world) >= world.env().limits.engine.tasks.tasks
                && self.workload.tasks.iter().enumerate().any(|(child, task)| {
                    task.parent == Some(index) && self.progress[child].number.is_some_and(|n| !ended(world, n))
                })
            {
                world.enqueue(park(current));
                return Ok(true);
            }
            return Ok(false);
        }
        if self.parks_block(index, world) {
            return Ok(false);
        }
        let needs_park = self.acts.iter().any(|act| {
            !act.fired
                && act.act.moment == Moment::RunEnded
                && (act.act.target == index || self.workload.tasks[act.act.target].parent == Some(index))
        });
        if needs_park && !self.progress[index].parked {
            self.progress[index].parked = !current.subscriptions.is_empty();
            world.enqueue(park(current));
            return Ok(true);
        }
        if task.short
            && current
                .authority
                .budget
                .deadline
                .is_some_and(|due| due.as_nanos() <= current.created_at.as_nanos() + task.deadline_ms * 1_000_000)
        {
            world.enqueue(park(current));
            return Ok(true);
        }
        if children_pending {
            world.enqueue(park(current));
            return Ok(true);
        }
        if let TaskKind::Run { words: true } = task.kind
            && !self.progress[index].words
        {
            self.ask(
                world,
                task.party,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Message {
                        task: number,
                        words: b"workload words".as_slice().into(),
                        kind: jig_domain_contract::ops::MessageKind::Words,
                    },
                ),
            )?;
            self.progress[index].words = true;
            return Ok(true);
        }
        world.enqueue(answer(
            number,
            current.attempt,
            tasks::End::Finished {
                result: tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() },
                cancel_delegates: false,
            },
        ));
        Ok(true)
    }

    fn retire_waiting(&mut self, world: &mut World) -> Result<(), String> {
        // A completed waiting tree can be retired to admit a later drawn goal.
        if self.progress.iter().any(|p| p.number.is_none() && !p.pruned) {
            for index in 0..self.progress.len() {
                if self.workload.tasks[index].parent.is_some()
                    || self.progress[index].expect != Expect::Waits
                    || self.stuck.as_ref().is_some_and(|draw| draw.goal(index))
                {
                    continue;
                }
                let Some(number) = self.progress[index].number else { continue };
                if ended(world, number) {
                    continue;
                }
                let prefix = self.workload.tasks[index].name.clone() + ".";
                if self.acts.iter().any(|a| {
                    !a.fired
                        && (a.act.target == index || self.workload.tasks[a.act.target].name.starts_with(&prefix))
                        && self.progress[a.act.target].number.is_some()
                        && matches!(
                            a.act.moment,
                            Moment::Exists | Moment::Held | Moment::DeadlineHeld | Moment::QuestionOpen
                        )
                }) {
                    continue;
                }
                self.script_target = Some(index);
                self.ask(
                    world,
                    self.workload.tasks[index].party,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        jig_domain_contract::ops::Op::Cancel {
                            task: number,
                            reason: b"retire waiting tree".as_slice().into(),
                            grace: None,
                        },
                    ),
                )?;
                return Ok(());
            }
        }
        Ok(())
    }

    fn related(&self, left: usize, right: usize) -> bool {
        let a = &self.workload.tasks[left].name;
        let b = &self.workload.tasks[right].name;
        a == b || a.starts_with(&(b.clone() + ".")) || b.starts_with(&(a.clone() + "."))
    }

    fn descendants(&self, index: usize) -> u32 {
        self.workload
            .tasks
            .iter()
            .enumerate()
            .filter(|(child, _)| {
                let mut parent = self.workload.tasks[*child].parent;
                while let Some(next) = parent {
                    if next == index {
                        return true;
                    }
                    parent = self.workload.tasks[next].parent;
                }
                false
            })
            .count()
            .try_into()
            .expect("bounded subtree")
    }

    fn waiting_for_party(&self, mut index: usize, world: &World) -> bool {
        loop {
            if self.progress[index].number.and_then(|n| row(world, n)).is_some_and(|r| r.placed.is_some()) {
                return true;
            }
            if self.acts.iter().any(|a| a.fired && a.act.target == index && a.act.kind == people::NEVER_ANSWERS) {
                return true;
            }
            let Some(parent) = self.workload.tasks[index].parent else { return false };
            index = parent;
        }
    }

    fn finished(&mut self, world: &World, bound: Bound) -> Result<bool, String> {
        let moment = (world.clocks().0, world.iterations());
        let mut all = true;
        for (index, progress) in self.progress.iter().enumerate() {
            if progress.pruned {
                continue;
            }
            let Some(number) = progress.number else {
                if self.waiting_for_party(index, world) {
                    continue;
                }
                all = false;
                if moment.1.saturating_sub(progress.last.1) > bound.iterations {
                    return Err(format!(
                        "seed {}: task {} not admitted at {:?}",
                        self.seed, self.workload.tasks[index].name, moment
                    ));
                }
                continue;
            };
            let current = row(world, number);
            all &= progress
                .expect
                .check(
                    (&self.workload.tasks[index].name, number),
                    self.seed,
                    moment,
                    progress.last,
                    bound,
                    Observation {
                        phase: current.map(|row| &row.phase),
                        run_tries: current.map_or(0, |row| row.tries().run),
                        stuck: progress
                            .stuck_words
                            .as_deref()
                            .map(|words| (words, world.env().limits.engine.tasks.retries.run.retries)),
                    },
                )
                .map_err(|finding| {
                    format!(
                        "{finding}; phase {:?}; progress {:?}; acts {:?}",
                        row(world, number).map(|row| &row.phase),
                        self.progress,
                        self.acts
                    )
                })?;
        }
        Ok(all
            && self.receipts.is_empty()
            && self.parks_settled(world, bound)?
            && self.stuck_settled(world, bound)?
            && self.acts.iter().all(|act| {
                act.fired
                    || self.progress[act.act.target].pruned
                    || self.progress[act.act.target].number.is_some_and(|number| ended(world, number))
                    || self.waiting_for_party(act.act.target, world)
                        && !matches!(act.act.moment, Moment::Exists | Moment::Held)
                    || act.act.kind == people::HOLDS_A_TASK && !hold_room(world)
            }))
    }
}

fn park(row: &tasks::TaskRecord) -> root::Event {
    if row.subscriptions.is_empty() {
        let subscription = u64::MAX - row.number;
        jig_test_domain::test_support::drive(jig_test_domain::test_support::task_input(tasks::Event::Subscribe {
            reads_project: false,
            reply_to: ReplyTo::new(Token::new(subscription)),
            task: row.number,
            subscription: tasks::Subscription {
                number: subscription,
                kind: tasks::SubscriptionKind::Timer { at: Wall::from_nanos(u64::MAX), period: None },
            },
        }))
    } else {
        answer(row.number, row.attempt, tasks::End::Parked)
    }
}

fn answer(task: u64, attempt: u64, end: tasks::End) -> root::Event {
    root::Event::Answer { channel: Token::new(7), task, attempt, cumulative: 0, end, read: None, refused: Box::new([]) }
}
