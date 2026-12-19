//! Joins the trials child to the core; holds each running row's last wait.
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
// Remove once dev.fabrig.ai has run this build.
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
    use jig_domain_contract::parts::ChipObservation;
    use jig_domain_core::documents as d;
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

    const PERSON: u64 = 5;
    const ACCOUNT: u32 = 21;
    const TASK: u64 = 31;

    fn fixture() -> (Domain, Env<Limits>) {
        crate::tests::resume_fixture::root()
    }

    fn step(domain: &mut Domain, env: &Env<Limits>, event: trials::Event) -> Queue<trials::Request> {
        let mut out = Queue::uncapped();
        trials::step(&mut domain.trials, &env.with(crate::limits::trial_limits(&env.limits)), event, &mut out);
        out
    }

    /// A running trial of `ACCOUNT` for `PERSON`, its task made as `TASK`.
    fn running() -> (Domain, Env<Limits>) {
        let (mut domain, env) = fixture();
        drop(step(&mut domain, &env, trials::Event::Try { account: ACCOUNT, person: PERSON, again: false }));
        drop(step(&mut domain, &env, trials::Event::Made { account: ACCOUNT, task: TASK }));
        (domain, env)
    }

    fn row(domain: &Domain) -> &trials::Row {
        let mut rows = domain.trials.rows(PERSON);
        let row = rows.next().expect("the person's trial");
        assert!(rows.next().is_none(), "one trial");
        row
    }

    fn work_of(domain: &mut Domain) -> List<Work> {
        let mut work = List::uncapped();
        while let Some(next) = domain.work.pop() {
            work.push(next).expect("uncapped");
        }
        work
    }

    /// How many times the trials subject was marked.
    fn marks(work: &List<Work>) -> u32 {
        let mut marks = 0_u32;
        for work in work {
            if let Work::Connector(_, Up::Requests(requests::Up::Marked { subjects })) = work
                && subjects.as_slice() == [Token::new(trials::TRIALS_SUBJECT)]
            {
                marks = marks.checked_add(1).expect("a few marks");
            }
        }
        marks
    }

    fn unwatched(work: &List<Work>, task: u64) -> bool {
        for work in work {
            if let Work::Engine(core::Event::Party(party::In::UnwatchTaskForApplication { task: named })) = work
                && *named == task
            {
                return true;
            }
        }
        false
    }

    fn cancelled(work: &List<Work>, task: u64) -> bool {
        for work in work {
            if let Work::Connector(
                _,
                Up::Procedures(procedures::Up::Control {
                    control: procedures::Control::Cancel(tasks::Cancel { task: named, .. }),
                    ..
                }),
            ) = work
                && *named == task
            {
                return true;
            }
        }
        false
    }

    #[test]
    fn a_tasks_failure_class_is_its_trials_class() {
        for (task, expected) in [
            (tasks::Class::Transient, trials::Class::Transient),
            (tasks::Class::Permanent, trials::Class::Permanent),
            (tasks::Class::Run, trials::Class::Run),
            (tasks::Class::Agent, trials::Class::Agent),
            (tasks::Class::Lost, trials::Class::Lost),
            (tasks::Class::Invalid, trials::Class::Invalid),
            (tasks::Class::Infrastructure, trials::Class::Infrastructure),
        ] {
            assert_eq!(class(task), expected);
        }
    }

    fn text(words: &[u8]) -> d::Text {
        d::Text { bytes: words.into(), cut: false }
    }
    fn budget() -> d::BudgetLine {
        d::BudgetLine {
            numbers: tasks::Numbers { budget: 1250, spent: 123, spent_below: 101, reserved: 300 },
            left: 726,
            funder: tasks::Funder::Task(1),
            deadline: None,
        }
    }
    fn chip() -> d::Chip {
        d::Chip {
            number: 41,
            title: text(b"Add CSV export"),
            executor: d::ExecutorKind::Agent,
            phase: d::PhaseLine::Active(tasks::Active::Running { attempt: 1 }),
            details: Box::new(d::ChipDetails {
                dependencies: List::uncapped(),
                project: 7,
                executor: tasks::Executor::Agent { charter: 2 },
                scope: None,
                kind: None,
                phase_since: Wall::EPOCH,
                run_since: None,
                attempt: None,
                retry: None,
                wake: tasks::WakePolicy::DEFAULT,
                person_wait: None,
                hold: None,
                budget: budget(),
                activity: 1,
                resources: List::uncapped(),
                resources_cut: false,
                resources_observed: false,
                procedure: None,
                live_delegates: 0,
                closing_connectors: None,
                ending: None,
                ended_at: None,
                observation: None,
            }),
        }
    }
    fn authority() -> d::AuthorityLine {
        d::AuthorityLine {
            models: tasks::Models::NONE,
            tools: tasks::Tools(0),
            grants: List::uncapped(),
            executors: List::uncapped(),
            tasks: 0,
            depth: 0,
            ceiling: tasks::Budget { spend: 0, deadline: None },
            notes: tasks::Scopes(0),
            note_resources: List::uncapped(),
        }
    }
    fn task() -> Task {
        Task {
            work: 0,
            recipe: None,
            recipes: None,
            tasks_left: 0,
            concluded: None,
            talk: None,
            session: None,
            settings: None,
            waits_on: d::WaitsOn::Nothing,
            wait: None,
            nearest: None,
            waits: List::with_capacity(0),
            wait_count: 0,
            received: List::with_capacity(0),
            received_count: 0,
            label: 2,
            flags: tasks::Flags::PLAIN,
            last_activity: Wall::EPOCH,
            made: Wall::EPOCH,
            chip: chip(),
            acts: List::uncapped(),
            project: 7,
            goal: Some(12),
            priority: Some(1),
            executor: tasks::Executor::Agent { charter: 2 },
            requester: tasks::Party::Person(9),
            lineage: List::uncapped(),
            delegates: List::uncapped(),
            changed: Wall::EPOCH,
            spec_revision: 1,
            person_revision: None,
            taken_by: None,
            activity: 3,
            spec: d::SpecLine {
                words: text(b"Add CSV export"),
                parameters: List::uncapped(),
                inputs: List::uncapped(),
                cut: false,
                asks: false,
            },
            words: text(b"Add CSV export\nsecret metadata stays off the summary"),
            parameters: List::uncapped(),
            instructions: None,
            llm: None,
            kept_account: None,
            output: None,
            run_wait: None,
            resources: List::uncapped(),
            inputs: List::uncapped(),
            dependencies: List::uncapped(),
            dependency_facts: List::uncapped(),
            unread: List::uncapped(),
            references: List::uncapped(),
            subscriptions: List::uncapped(),
            wake: tasks::WakePolicy::DEFAULT,
            contract: d::ContractLine::Report { words: 1024 },
            result: None,
            budget: budget(),
            authority: authority(),
            hold: None,
            proposals: List::uncapped(),
            cut: false,
        }
    }

    fn document(work: Option<ChipWork>, wait: Option<TaskRunWait>, kept: Option<u32>) -> Task {
        let mut document = task();
        document.chip.number = TASK;
        document.run_wait = wait;
        document.kept_account = kept;
        document.chip.details.observation = match work {
            Some(work) => Some(ChipObservation {
                channel: Token::new(7),
                work,
                since: Wall::EPOCH,
                reported_at: Wall::EPOCH,
                started: None,
            }),
            None => None,
        };
        document
    }

    fn late(env: &Env<Limits>) -> Env<Limits> {
        Env { now: env.now, wall: Wall::from_nanos(trials::WAIT.as_nanos()), limits: env.limits }
    }

    fn seed(number: u64) -> Box<procedures::PersonSeed> {
        use jig_domain_contract::ops;
        Box::new(procedures::PersonSeed {
            number,
            funder: ops::Funder::Pool { project: 0, person: PERSON, period: 0 },
            authority: ops::Authority {
                tools: ops::Tools(0),
                models: ops::Models::All,
                grants: Box::new([]),
                delegation: ops::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
                budget: ops::Budget { spend: 0, deadline: None },
                notes: ops::Scopes(0),
                note_resources: Box::new([]),
            },
            opens: (None, None),
        })
    }

    #[test]
    fn a_trial_is_one_report_of_a_word_by_the_trial_charter_watched_for_its_account() {
        let (mut domain, env) = fixture();
        drop(step(&mut domain, &env, trials::Event::Try { account: ACCOUNT, person: PERSON, again: false }));
        let mut out = Queue::uncapped();
        seeded(&mut domain, &env, ACCOUNT, PERSON, None, Some(seed(TASK)), &mut out);
        assert_eq!(out.pop(), Some(trials::Request::Changed { person: PERSON }));
        assert_eq!(row(&domain).task, Some(TASK), "the made task is the row's");
        let work = work_of(&mut domain);
        let [
            Work::Engine(core::Event::Application(application::In::PersonTask { seed, executor, llm, spec, contract })),
            Work::Engine(core::Event::Party(party::In::WatchTaskForApplication { task, party, account })),
        ] = work.as_slice()
        else {
            panic!("a person's task, then the watch of it: {work:?}")
        };
        assert_eq!(seed.number(), TASK);
        assert_eq!(*executor, tasks::Executor::Agent { charter: 10 });
        assert!(llm.is_none(), "the person's default account names no llm");
        assert_eq!(spec.words.as_ref(), b"Say one word.");
        assert!(spec.job.is_none() && !spec.asks && spec.parameters.is_empty() && spec.inputs.is_empty());
        assert_eq!(*contract, tasks::Contract::Report { words: 64 });
        assert_eq!((*task, *party, *account), (TASK, PERSON, ACCOUNT));
    }

    #[test]
    fn a_trial_the_core_cannot_seed_is_refused() {
        let (mut domain, env) = fixture();
        drop(step(&mut domain, &env, trials::Event::Try { account: ACCOUNT, person: PERSON, again: false }));
        let mut out = Queue::uncapped();
        seeded(&mut domain, &env, ACCOUNT, PERSON, None, None, &mut out);
        assert_eq!(row(&domain).state, trials::State::Failed { why: trials::Why::Refused });
        assert!(work_of(&mut domain).is_empty(), "no task is made or watched");
    }

    #[test]
    fn a_try_of_an_account_not_theirs_makes_no_trial_and_no_task() {
        let (mut domain, env) = fixture();
        for again in [false, true] {
            assert_eq!(asked(&mut domain, &env, PERSON, ACCOUNT, again), TryAnswer::NotTheirs);
            assert_eq!(domain.trials.rows(PERSON).count(), 0);
            assert!(work_of(&mut domain).is_empty());
        }
    }

    #[test]
    fn a_run_refused_by_its_accounts_limit_is_limited_at_answers_and_keeps_the_account_it_took() {
        for until in [None, Some(Wall::from_nanos(300))] {
            let (mut domain, env) = running();
            let refused =
                TaskWatch::RunRefused { task: TASK, took: Some(ACCOUNT), limit: Some(AccountLimit { until }) };
            watched(&mut domain, &env, refused);
            let row = row(&domain);
            assert_eq!(row.state, trials::State::Limited { reset: until });
            assert_eq!((row.step, row.took), (trials::Step::Answers, Some(ACCOUNT)));
        }
    }

    #[test]
    fn a_run_refused_with_no_limit_fails_and_notes_no_account() {
        let (mut domain, env) = running();
        watched(&mut domain, &env, TaskWatch::RunRefused { task: TASK, took: Some(ACCOUNT), limit: None });
        let row = row(&domain);
        assert_eq!(row.state, trials::State::Failed { why: trials::Why::Ended { class: trials::Class::Refused } });
        assert_eq!((row.step, row.took), (trials::Step::Starts, None));
    }

    #[test]
    fn a_wait_on_a_limited_source_limits_the_row_with_the_account_the_task_kept() {
        let (mut domain, env) = running();
        let until = Some(Wall::from_nanos(300));
        let wait = TaskRunWait::Account {
            account: Some(ACCOUNT),
            source: Some(12),
            why: TaskWaitWhy::Source(TaskSourceState::Limited { until }),
        };
        updated(&mut domain, &env, &document(None, Some(wait), Some(ACCOUNT)));
        let row = row(&domain);
        assert_eq!(row.state, trials::State::Limited { reset: until });
        assert_eq!((row.step, row.took), (trials::Step::Answers, Some(ACCOUNT)));
    }

    #[test]
    fn a_document_moves_the_row_past_starting_once_its_run_works_and_marks_it_once() {
        for (work, past) in [
            (None, false),
            (Some(ChipWork::Preparing), false),
            (Some(ChipWork::Starting), false),
            (Some(ChipWork::Active), true),
            (Some(ChipWork::Writing), true),
            (Some(ChipWork::Tool { call: Box::new([]), tool: Box::new([]) }), true),
            (Some(ChipWork::Waiting), true),
            (Some(ChipWork::Ending), true),
        ] {
            let (mut domain, env) = running();
            drop(work_of(&mut domain));
            let observed = document(work, None, None);
            updated(&mut domain, &env, &observed);
            let expected = if past { trials::Step::Answers } else { trials::Step::Starts };
            assert_eq!(row(&domain).step, expected, "{:?}", observed.chip.details.observation);
            assert_eq!(marks(&work_of(&mut domain)), u32::from(past));
            updated(&mut domain, &env, &observed);
            assert_eq!(marks(&work_of(&mut domain)), 0, "an unchanged observation marks nothing");
        }
    }

    #[test]
    fn a_rows_run_wait_follows_its_document_and_each_change_marks_once() {
        let (mut domain, env) = running();
        let empty = TaskRunWait::Account { account: None, source: None, why: TaskWaitWhy::Empty };
        for (wait, marked) in [
            (Some(empty), 1),
            (Some(empty), 0),
            (Some(TaskRunWait::Host), 1),
            (Some(TaskRunWait::Host), 0),
            (None, 1),
            (None, 0),
        ] {
            updated(&mut domain, &env, &document(None, wait, None));
            assert_eq!(domain.trial_waits.get(&TASK).copied(), wait);
            assert_eq!(marks(&work_of(&mut domain)), marked, "{wait:?}");
        }
        assert_eq!(
            (row(&domain).step, row(&domain).took, row(&domain).state),
            (trials::Step::Starts, None, trials::State::Running)
        );
    }

    #[test]
    fn an_ended_task_drops_its_last_wait_and_marks_it() {
        let (mut domain, env) = running();
        updated(&mut domain, &env, &document(None, Some(TaskRunWait::Host), None));
        drop(work_of(&mut domain));
        watched(&mut domain, &env, TaskWatch::Ended { task: TASK });
        assert!(domain.trial_waits.get(&TASK).is_none());
        assert_eq!(marks(&work_of(&mut domain)), 1);
        watched(&mut domain, &env, TaskWatch::Ended { task: TASK });
        assert_eq!(marks(&work_of(&mut domain)), 0, "no wait, no mark");
    }

    #[test]
    fn a_minute_fails_the_row_drops_its_wait_and_cancels_its_task() {
        let (mut domain, env) = running();
        updated(&mut domain, &env, &document(None, Some(TaskRunWait::Host), None));
        drop(work_of(&mut domain));
        route(&mut domain, &env, trials::Event::Due);
        assert_eq!(row(&domain).state, trials::State::Running, "not yet a minute");
        assert!(work_of(&mut domain).is_empty());
        route(&mut domain, &late(&env), trials::Event::Due);
        assert_eq!(row(&domain).state, trials::State::Failed { why: trials::Why::Waited });
        assert!(domain.trial_waits.get(&TASK).is_none(), "a failed row drops its last wait");
        let work = work_of(&mut domain);
        assert_eq!(marks(&work), 1);
        assert!(unwatched(&work, TASK));
        assert!(cancelled(&work, TASK), "its task is cancelled: {:?}", work.as_slice());
    }

    #[test]
    fn the_calendar_takes_no_period_of_project_zero() {
        // Project zero is the people's pool: a project's first period gets a renewal, a person's never does.
        for (project, renewed) in [(0, false), (1, true)] {
            let (mut domain, env) = fixture();
            let period = crate::PartyInput::Period { project, period: 0, budget: 1_000, next: None };
            crate::route::step_routed(&mut domain, &env, crate::Event::Party(period), &mut Queue::uncapped());
            assert_eq!(domain.calendar.next_start().is_some(), renewed, "project {project}");
        }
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
