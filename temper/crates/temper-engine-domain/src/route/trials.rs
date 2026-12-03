//! Joins the trials child to the core; holds each running row's last wait (temper/docs/design/domain/trial.md, 4 and 5).
use crate::{Domain, Limits, TryAnswer, boundary::Work};
use alloc::boxed::Box;
use jig_domain_contract::parts::ChipWork;
use jig_domain_contract::{Up, procedures, requests};
use jig_domain_core as core;
use jig_domain_core::documents::{Task, TaskRunWait, TaskSourceState, TaskWaitWhy};
use jig_domain_core::engine::{
    application::{self, AccountChoice, AccountLimit, Facts, Read, TaskWatch},
    party,
};
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List, Queue, Token};
use temper_engine_domain_trials as trials;

pub(crate) const TRIAL_CHARTER: u32 = 10;
// temper/docs/design/domain/agent/agents.md, 4: remove once dev.fabrig.ai has run this build.
pub(super) const DRAFTER_CHARTER: u32 = 12;

pub(crate) fn asked(domain: &mut Domain, env: &Env<Limits>, person: u64, account: u32, again: bool) -> TryAnswer {
    let Facts::PersonAccount(choice) =
        super::application::facts(domain, env, Read::PersonAccount { party: person, account, charter: TRIAL_CHARTER })
    else {
        unreachable!("one choice per account read")
    };
    if let AccountChoice::NotTheirs = choice {
        return TryAnswer::NotTheirs;
    }
    route_with_choice(domain, env, trials::Event::Try { account, person, again }, choice);
    TryAnswer::Tried
}

pub(crate) fn route(domain: &mut Domain, env: &Env<Limits>, event: trials::Event) {
    route_with_choice(domain, env, event, AccountChoice::NotTheirs);
}

fn route_with_choice(domain: &mut Domain, env: &Env<Limits>, event: trials::Event, mut choice: AccountChoice) {
    let mut out = Queue::uncapped();
    trials::step(&mut domain.trials, &env.with(crate::limits::trial_limits(&env.limits)), event, &mut out);
    // A Make can answer Refused once; all other requests terminate here.
    while let Some(request) = out.pop() {
        match request {
            trials::Request::Make { account, person } => {
                let llm = match ::core::mem::replace(&mut choice, AccountChoice::NotTheirs) {
                    AccountChoice::Default => None,
                    AccountChoice::Held(llm) => Some(llm),
                    AccountChoice::NotTheirs => unreachable!("a make follows an admitted try"),
                    AccountChoice::Unserved => {
                        trials::step(
                            &mut domain.trials,
                            &env.with(crate::limits::trial_limits(&env.limits)),
                            trials::Event::Refused { account },
                            &mut out,
                        );
                        continue;
                    }
                };
                super::seeds::trial(domain, env, account, person, llm, &mut out);
            }
            trials::Request::Cancel { task } => {
                let _prior = domain.trial_waits.remove(&task);
                domain.work.push(Work::Engine(core::Event::Party(party::In::UnwatchTaskForApplication { task })));
                cancel(domain, task);
            }
            trials::Request::Changed { person: _ } => mark(domain),
        }
    }
}

fn mark(domain: &mut Domain) {
    let mut subjects = List::with_capacity(1);
    subjects.push(Token::new(trials::TRIALS_SUBJECT)).expect("one trials subject");
    crate::route::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
}

pub(super) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    account: u32,
    person: u64,
    llm: Option<tasks::LlmChoice>,
    seed: Option<Box<procedures::PersonSeed>>,
    out: &mut Queue<trials::Request>,
) {
    let event = match seed {
        Some(seed) => {
            let task = seed.number();
            domain.work.push(Work::Engine(core::Event::Application(application::In::PersonTask {
                seed,
                executor: tasks::Executor::Agent { charter: TRIAL_CHARTER },
                llm,
                spec: tasks::Spec {
                    job: None,
                    asks: false,
                    words: Box::from(b"Say one word.".as_slice()),
                    parameters: Box::new([]),
                    inputs: Box::new([]),
                },
                contract: tasks::Contract::Report { words: 64 },
            })));
            domain.work.push(Work::Engine(core::Event::Party(party::In::WatchTaskForApplication {
                task,
                party: person,
                account,
            })));
            trials::Event::Made { account, task }
        }
        None => trials::Event::Refused { account },
    };
    trials::step(&mut domain.trials, &env.with(crate::limits::trial_limits(&env.limits)), event, out);
}

pub(crate) fn saved(domain: &mut Domain, env: &Env<Limits>, record: &core::Record) {
    let core::Record::Tasks(tasks::Stored::Activity(row)) = record else { return };
    if domain.trials.running_row(row.task).is_none() {
        return;
    }
    let event = match &row.line {
        tasks::Line::Turn { .. } => trials::Event::Turn { task: row.task },
        tasks::Line::RunEnded { end, .. } => match end {
            tasks::EndKind::Finished => trials::Event::Finished { task: row.task },
            tasks::EndKind::Failed { class: why, .. } => {
                trials::Event::RunFailed { task: row.task, class: class(*why) }
            }
            // Refusal comes with the account facts of this same line, through the watch.
            tasks::EndKind::Refused
            | tasks::EndKind::Parked
            | tasks::EndKind::Cancelled
            | tasks::EndKind::Suspended { .. } => return,
        },
        tasks::Line::Words { .. }
        | tasks::Line::Heard(_)
        | tasks::Line::Notified { .. }
        | tasks::Line::RunBegan { .. }
        | tasks::Line::Decided { .. }
        | tasks::Line::Milestone { .. }
        | tasks::Line::NowWritten { .. }
        | tasks::Line::Stood { .. }
        | tasks::Line::TalkOpened { .. }
        | tasks::Line::TalkEnded { .. }
        | tasks::Line::SessionEnded { .. }
        | tasks::Line::Kept { .. } => return,
    };
    route(domain, env, event);
}

fn refused(task: u64, limit: Option<AccountLimit>) -> trials::Event {
    match limit {
        Some(limit) => trials::Event::RunLimited { task, reset: limit.until },
        None => trials::Event::RunFailed { task, class: trials::Class::Refused },
    }
}

fn wait_limited(task: u64, wait: Option<TaskRunWait>) -> Option<trials::Event> {
    if let Some(TaskRunWait::Account { why: TaskWaitWhy::Source(TaskSourceState::Limited { until }), .. }) = wait {
        Some(trials::Event::RunLimited { task, reset: until })
    } else {
        None
    }
}

fn class(class: tasks::Class) -> trials::Class {
    match class {
        tasks::Class::Transient => trials::Class::Transient,
        tasks::Class::Permanent => trials::Class::Permanent,
        tasks::Class::Run => trials::Class::Run,
        tasks::Class::Agent => trials::Class::Agent,
        tasks::Class::Lost => trials::Class::Lost,
        tasks::Class::Invalid => trials::Class::Invalid,
        tasks::Class::Infrastructure => trials::Class::Infrastructure,
    }
}

pub(super) fn watched(domain: &mut Domain, env: &Env<Limits>, value: TaskWatch) {
    match value {
        TaskWatch::Document(document) => updated(domain, env, &document),
        TaskWatch::RunRefused { task, took, limit } => {
            let Some(row) = domain.trials.running_row(task) else { return };
            if limit.is_some() && row.took.is_none() && took.is_some() {
                route(domain, env, trials::Event::Observed { task, past_starting: true, took });
            }
            route(domain, env, refused(task, limit));
        }
        TaskWatch::Ended { task } => {
            if domain.trial_waits.remove(&task).is_some() {
                mark(domain);
            }
        }
    }
}

fn updated(domain: &mut Domain, env: &Env<Limits>, document: &Task) {
    let task = document.chip.number;
    let Some(row) = domain.trials.running_row(task) else { return };
    let past_starting = row.step == trials::Step::Starts && past_starting(document);
    let took = if row.took.is_none() { document.kept_account } else { None };
    let wait = document.run_wait;
    if domain.trial_waits.get(&task).copied() != wait {
        if let Some(wait) = wait {
            let _prior = domain.trial_waits.insert(task, wait).expect("one wait per running trial");
        } else {
            let _prior = domain.trial_waits.remove(&task);
        }
        mark(domain);
    }
    if past_starting || took.is_some() {
        route(domain, env, trials::Event::Observed { task, past_starting, took });
    }
    if let Some(event) = wait_limited(task, wait) {
        route(domain, env, event);
    }
}

fn past_starting(document: &Task) -> bool {
    let Some(observation) = &document.chip.details.observation else { return false };
    match observation.work {
        ChipWork::Preparing | ChipWork::Starting => false,
        ChipWork::Active | ChipWork::Writing | ChipWork::Tool { .. } | ChipWork::Waiting | ChipWork::Ending => true,
    }
}

pub(super) fn restarted(domain: &mut Domain, env: &Env<Limits>) {
    let Facts::ProjectlessTasks(tasks) =
        super::application::facts(domain, env, Read::ProjectlessTasks { charter: TRIAL_CHARTER })
    else {
        unreachable!("one task list per deployment read")
    };
    for &task in &tasks {
        cancel(domain, task);
    }
}

fn cancel(domain: &mut Domain, task: u64) {
    crate::route::forge_procedure(
        domain,
        procedures::Up::Control {
            reply: super::internal(u64::MAX),
            by: tasks::Party::Deployment { project: 0 },
            control: procedures::Control::Cancel(tasks::Cancel {
                task,
                reason: Box::new([]),
                grace: None,
                message: None,
            }),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::Wall;

    #[test]
    fn a_refused_run_is_limited_only_when_the_account_is_held_by_its_limit() {
        let task = 7;
        for until in [None, Some(Wall::from_nanos(300))] {
            assert_eq!(refused(task, Some(AccountLimit { until })), trials::Event::RunLimited { task, reset: until });
        }
        assert_eq!(refused(task, None), trials::Event::RunFailed { task, class: trials::Class::Refused });
    }

    #[test]
    fn a_wait_on_a_limited_source_ends_the_trial_without_waiting_for_reset() {
        let task = 7;
        for until in [None, Some(Wall::from_nanos(300))] {
            let wait = |state| {
                Some(TaskRunWait::Account { account: Some(11), source: Some(12), why: TaskWaitWhy::Source(state) })
            };
            assert_eq!(
                wait_limited(task, wait(TaskSourceState::Limited { until })),
                Some(trials::Event::RunLimited { task, reset: until }),
            );
            assert_eq!(wait_limited(task, wait(TaskSourceState::Later { until })), None);
        }
        assert_eq!(wait_limited(task, Some(TaskRunWait::Credential)), None);
        assert_eq!(wait_limited(task, None), None);
    }

    #[test]
    fn rows_fit_the_accounts_wire_and_delivery_room() {
        let mut limits = crate::tests::resume_fixture::limits();
        limits.accounts.accounts = 100;
        limits.journal.result_bytes = 0;
        let row = u32::try_from(size_of::<crate::TrialRow>()).unwrap();
        limits.journal.transcript_bytes = row * 2 - 1;
        assert_eq!(crate::limits::trial_limits(&limits).rows, 1);
        limits.journal.transcript_bytes = row * 2;
        assert_eq!(crate::limits::trial_limits(&limits).rows, 2);
        limits.journal.transcript_bytes = row * 100;
        assert_eq!(crate::limits::trial_limits(&limits).rows, 64);
        limits.accounts.accounts = 3;
        assert_eq!(crate::limits::trial_limits(&limits).rows, 3);
    }
}
