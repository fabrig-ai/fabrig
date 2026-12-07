//! Deferrals drawn on the open questions of the parks workload (jig/docs/design/domain/tasks/deferrals.md, 3–6).
use super::{
    Driver, Duration, Kind, Party, Wall, Workload, World, answer, core, ops, parks, requests, root, row, stuck, tasks,
};
use crate::parks as kinds;
use jig_domain_contract::requests::ApplicationScope;
use skein_lib::{ReplyTo, Token};
use skein_world::streams::{Stream, Streams};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Act {
    Answer,
    TaskEnd,
    OutsideWork,
    QuestionEnd,
    Unreadable,
    Unsubscribe,
    PassUp,
}

impl Act {
    fn kind(self) -> Kind {
        match self {
            Self::Answer => kinds::MET_BY_ANSWER,
            Self::TaskEnd => kinds::MET_BY_TASK_END,
            Self::OutsideWork => kinds::REFUSED_OUTSIDE_WORK,
            Self::QuestionEnd => kinds::DEAD_BY_QUESTION_END,
            Self::Unreadable => kinds::DEAD_BY_UNREADABLE_WATCH,
            Self::Unsubscribe => kinds::DEAD_BY_UNSUBSCRIBE,
            Self::PassUp => kinds::DEFERRED_PASS_UP,
        }
    }
}

pub(super) struct Draw {
    pair: stuck::Pair,
    peer: Option<stuck::Pair>,
    acts: Vec<Act>,
}

pub(super) fn draw(
    streams: Streams,
    configured: &[Kind],
    workload: &Workload,
    stuck: Option<&stuck::Draw>,
) -> Option<Draw> {
    let Some(stuck::Draw::Circle(members)) = stuck else { return None };
    let mut rng = streams.rng(Stream::Faults, "deferrals");
    let pair = members[usize::try_from(rng.below(members.len() as u64)).expect("bounded circle")];
    let peer =
        members.iter().copied().find(|other| workload.tasks[other.goal].party != workload.tasks[pair.goal].party);
    // Reuse a circle's seen, open holding. A peer in another party's tree
    // can enter the asker's after list and give a watch by reading, not by reference.
    // Its end and the question's pass-up are irreversible; draw either last.
    let mut acts: Vec<_> = [Act::Answer, Act::QuestionEnd, Act::Unsubscribe, Act::Unreadable]
        .into_iter()
        .filter(|act| configured.contains(&act.kind()) && (*act != Act::Unreadable || peer.is_some()))
        .collect();
    for end in (1..acts.len()).rev() {
        let choice = usize::try_from(rng.below((end + 1) as u64)).expect("bounded acts");
        acts.swap(end, choice);
    }
    if peer.is_some() && configured.contains(&Act::OutsideWork.kind()) {
        acts.insert(0, Act::OutsideWork);
    }
    let last = if peer.is_some() && configured.contains(&Act::TaskEnd.kind()) { Act::TaskEnd } else { Act::PassUp };
    acts.extend(configured.contains(&last.kind()).then_some(last));
    (!acts.is_empty()).then_some(Draw { pair, peer, acts })
}

struct Held {
    holder: u64,
    asker: u64,
    question: u64,
}

impl Held {
    fn deferral<'w>(&self, world: &'w World) -> Option<&'w tasks::Deferral> {
        row(world, self.holder)?
            .question_lines
            .iter()
            .find(|line| line.message == self.question)?
            .holding
            .as_ref()?
            .deferral
            .as_ref()
    }

    fn finding(&self, act: Act, why: &str) -> String {
        format!(
            "{}: question {}, holding at task {} (asker {}): {why}",
            act.kind().name,
            self.question,
            self.holder,
            self.asker
        )
    }
}

impl Draw {
    pub(super) fn drive(self, driver: &mut Driver, world: &mut World) -> Result<(), String> {
        let holder = driver.progress[self.pair.goal].number.expect("drawn holder");
        let asker = driver.progress[self.pair.child].number.expect("drawn asker");
        let question = row(world, asker).expect("live asker").questions[0].number;
        let held = Held { holder, asker, question };
        for &act in &self.acts {
            self.step(driver, world, &held, act)?;
            driver.record_park(world, self.pair.goal, act.kind())?;
        }
        Ok(())
    }

    fn step(&self, driver: &mut Driver, world: &mut World, held: &Held, act: Act) -> Result<(), String> {
        let Held { holder, asker, question } = *held;
        let party = driver.workload.tasks[self.pair.goal].party;
        nudge_holder(driver, world, held, act, party)?;
        let until = self.condition(driver, world, held, act)?;
        let key = driver.park_action(
            world,
            holder,
            ops::Op::Defer { task: asker, question, until, words: b"Waiting on the condition".as_slice().into() },
        );
        world.try_drain()?;
        if act == Act::OutsideWork {
            let tasks::DeferUntil::Task { task } = until else { unreachable!("outside work names a task") };
            if !matches!(receipt(world, key), Some(core::CallPart::MessageRefused(problem))
                if problem.deferral_check() == Some(tasks::DeferralRefusal::TaskNotWork { task }))
                || held.deferral(world).is_some()
            {
                return Err(held.finding(act, &format!("expected a work refusal, got {:?}", receipt(world, key))));
            }
            return park(world, holder);
        }
        let deferral =
            held.deferral(world).filter(|deferred| deferred.until == until && deferred.met.is_none()).ok_or_else(
                || held.finding(act, &format!("defer {until:?} was not committed: {:?}", receipt(world, key))),
            )?;
        let subscription = deferral.condition;
        if act != Act::Unsubscribe {
            park(world, holder)?;
        }
        if held.deferral(world).is_none_or(|deferral| deferral.met.is_some()) {
            return Err(held.finding(act, "the condition did not stay pending"));
        }
        if act == Act::PassUp {
            read(driver, world, asker)?;
            park(world, asker)?;
            // Keep the same ledger across cold adoption: the holding's once
            // was spent before restart, and its condition is still pending.
            let deferred = held.deferral(world).expect("pending deferral").clone();
            world.restart_configured(crate::oracle::configuration(&world.restart_config.0))?;
            if held.deferral(world) != Some(&deferred) {
                return Err(held.finding(act, "the pending deferral changed during restore"));
            }
            return pass_up(world, held, deferred);
        }
        self.trigger(driver, world, held, act, until, subscription)?;
        let met = if [Act::Answer, Act::TaskEnd].contains(&act) {
            Some(held.deferral(world).and_then(|deferral| deferral.met).ok_or_else(|| {
                held.finding(act, &format!("no met entry, holder phase {:?}", row(world, holder).map(|row| &row.phase)))
            })?)
        } else {
            if held.deferral(world).is_some()
                || subscription.is_some_and(|id| {
                    row(world, holder).is_some_and(|row| row.subscriptions.iter().any(|s| s.number == id))
                })
            {
                return Err(held.finding(act, "the dead condition or its deferral is still installed"));
            }
            None
        };
        read(driver, world, holder)?;
        if let Some(entry) = met
            && held.deferral(world).is_some()
        {
            return Err(held.finding(act, &format!("met entry {entry} was not taken by a fence")));
        }
        park(world, holder)
    }

    fn condition(
        &self,
        driver: &mut Driver,
        world: &mut World,
        held: &Held,
        act: Act,
    ) -> Result<tasks::DeferUntil, String> {
        Ok(match act {
            Act::Answer | Act::QuestionEnd | Act::PassUp => {
                let key = driver.message(
                    world,
                    held.holder,
                    held.asker,
                    tasks::MessageKind::Question,
                    b"What should I wait for?",
                );
                world.try_drain()?;
                let Some(core::CallPart::Sent { message, deferred: false, .. }) = receipt(world, key) else {
                    return Err(
                        held.finding(act, &format!("could not open the condition question: {:?}", receipt(world, key)))
                    );
                };
                tasks::DeferUntil::Answer { question: *message }
            }
            Act::TaskEnd | Act::Unreadable | Act::OutsideWork => {
                let peer = self.peer.expect("task condition has a peer");
                let task = driver.progress[peer.goal].number.expect("watch target");
                if act != Act::OutsideWork && !row(world, held.asker).expect("asker live").dependencies.contains(&task)
                {
                    let amendment = tasks::Amendment {
                        cadence: None,
                        name: None,
                        tracked: None,
                        addressed: None,
                        instructions: None,
                        release: None,
                        spec: None,
                        wake: None,
                        wake_mark: None,
                        dependencies: Some(Box::new([task])),
                        authority: None,
                        llm: None,
                        reason: b"Wait for related work".as_slice().into(),
                    };
                    let revision = row(world, held.asker).expect("asker live").revision;
                    let key = driver.park_action(
                        world,
                        held.holder,
                        ops::Op::Amend {
                            task: held.asker,
                            revision,
                            change: ops::Amending::Tasks { amendment: Box::new(amendment), keep_parameters: true },
                        },
                    );
                    world.try_drain()?;
                    if !row(world, held.asker).expect("asker live").dependencies.contains(&task) {
                        return Err(held.finding(
                            act,
                            &format!("could not name the asker's dependency: {:?}", receipt(world, key)),
                        ));
                    }
                }
                tasks::DeferUntil::Task { task }
            }
            Act::Unsubscribe => tasks::DeferUntil::Task { task: held.holder },
        })
    }

    fn trigger(
        &self,
        driver: &mut Driver,
        world: &mut World,
        held: &Held,
        act: Act,
        until: tasks::DeferUntil,
        subscription: Option<u64>,
    ) -> Result<(), String> {
        let Held { holder, asker, .. } = *held;
        match (act, until) {
            (Act::Answer, tasks::DeferUntil::Answer { question }) => {
                read(driver, world, asker)?;
                driver.message(world, asker, holder, tasks::MessageKind::Answer { question }, b"Here it is");
                world.try_drain()?;
                park(world, asker)?;
            }
            (Act::QuestionEnd, tasks::DeferUntil::Answer { question }) => {
                world.enqueue(root::Event::CoreForTest(core::test_access::CoreEvent::Tasks(
                    tasks::Event::CancelQuestion { reply_to: ReplyTo::new(Token::new(9400)), task: holder, question },
                )));
                world.try_drain()?;
                if !row(world, holder).is_some_and(|row| {
                    row.inbox.iter().any(|word| word.kind == (tasks::MessageKind::QuestionEnded { question }))
                }) {
                    return Err(held.finding(act, "no unanswered ending for the condition question"));
                }
                read(driver, world, asker)?;
                park(world, asker)?;
            }
            (Act::Unsubscribe, tasks::DeferUntil::Task { .. }) => {
                let key = driver.park_action(
                    world,
                    holder,
                    ops::Op::Unsubscribe { subscription: subscription.expect("watch") },
                );
                world.try_drain()?;
                if !matches!(receipt(world, key), Some(core::CallPart::Unsubscribed)) {
                    return Err(held.finding(act, &format!("unsubscribe did not commit: {:?}", receipt(world, key))));
                }
            }
            (Act::Unreadable, tasks::DeferUntil::Task { .. }) => {
                // Inject the people child's reading-loss report; a reference
                // watch would survive it and would not end the deferral.
                let person = driver.persons[driver.workload.tasks[self.pair.goal].party.index()];
                world.enqueue(root::Event::CoreForTest(core::test_access::CoreEvent::Tasks(
                    tasks::Event::ReadingLost { project: 1, parties: Box::new([person]) },
                )));
                world.try_drain()?;
            }
            (Act::TaskEnd, tasks::DeferUntil::Task { task }) => {
                let peer = self.peer.expect("drawn peer");
                driver.ask(
                    world,
                    driver.workload.tasks[peer.goal].party,
                    requests::PartyIntent::one(
                        ApplicationScope::Project(1),
                        ops::Op::Cancel { task, reason: b"work ended".as_slice().into(), grace: None },
                    ),
                )?;
                world.try_drain()?;
            }
            _ => unreachable!("drawn condition and trigger"),
        }
        Ok(())
    }
}

fn receipt(world: &World, key: core::CallKey) -> Option<&core::CallPart> {
    world.answers.iter().rev().find_map(|(_, accepted, part)| (*accepted == key).then_some(part))
}

fn nudge_holder(driver: &mut Driver, world: &mut World, held: &Held, act: Act, party: Party) -> Result<(), String> {
    if !row(world, held.holder).is_some_and(parks::running) {
        driver.ask(
            world,
            party,
            requests::PartyIntent::one(
                ApplicationScope::Project(1),
                ops::Op::Message {
                    task: held.holder,
                    words: b"check the condition".as_slice().into(),
                    kind: tasks::MessageKind::Words,
                },
            ),
        )?;
        world.try_drain()?;
    }
    if !row(world, held.holder).is_some_and(parks::running) {
        return Err(held.finding(act, &format!("could not wake holder for defer: {:?}", world.people_answers.last())));
    }
    read(driver, world, held.holder)
}

fn read(driver: &mut Driver, world: &mut World, task: u64) -> Result<(), String> {
    for _ in 0..super::Bound::default().iterations {
        if !driver.read_run(world, task)? {
            return Ok(());
        }
        world.try_drain()?;
    }
    Err(format!("task {task} did not finish reading its offers"))
}

fn park(world: &mut World, task: u64) -> Result<(), String> {
    if let Some(row) = row(world, task)
        && parks::running(row)
    {
        world.enqueue(answer(task, row.attempt, tasks::End::Parked));
        world.try_drain()?;
    }
    Ok(())
}

fn advance_to(world: &mut World, at: Wall) {
    world.advance(Duration::from_nanos(at.as_nanos().saturating_sub(world.clocks().1.as_nanos())));
}

fn pass_up(world: &mut World, held: &Held, deferred: tasks::Deferral) -> Result<(), String> {
    let core = world.domain.core();
    let asker = core.tasks.task(held.asker).expect("live asker");
    let at = core
        .inspection_wait_facts(asker)
        .iter()
        .find_map(|wait| match (&wait.object, wait.bound) {
            (ops::WaitObject::Question { number, .. }, core::Bound::At { at, then: core::AtBound::PassUp })
                if *number == held.question =>
            {
                Some(at)
            }
            _ => None,
        })
        .ok_or_else(|| held.finding(Act::PassUp, "question has no pass-up bound"))?;
    advance_to(world, at);
    let passed = row(world, held.asker)
        .and_then(|row| row.questions.iter().find(|q| q.number == held.question))
        .and_then(|q| q.offer.as_ref())
        .and_then(|offer| offer.context.as_ref())
        == Some(&tasks::Deferral { condition: None, met: None, ..deferred });
    if !passed || held.deferral(world).is_some() {
        return Err(held.finding(Act::PassUp, "the bound did not pass the question up with its deferral as context"));
    }
    Ok(())
}
