//! Child entry points and their shared ordering (jig/docs/design/domain/engine/README.md, 3, and jig/docs/design/domain/engine/vocabulary.md, 1.4).

use crate::{Core, Limits};
use jig_domain_accounts as accounts;
use jig_domain_authority as authority;
use jig_domain_brief as brief;
use jig_domain_fleet as fleet;
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{Env, Queue};

impl Core {
    /// Waits by reading use the current root requester's role, never the executor's
    /// (jig/docs/design/domain/tasks/messages.md, 5).
    pub(crate) fn task_reads_project(&self, task: u64) -> bool {
        let Some(row) = self.tasks.task(task) else { return false };
        if !self.open_project(row.project) {
            return false;
        }
        let Some(root) = self.tasks.task(row.root) else { return false };
        match root.requester {
            tasks::Party::Person(person) => self.people.role(person, row.project).is_some(),
            tasks::Party::Task(_) | tasks::Party::Deployment { .. } => false,
        }
    }

    pub(crate) fn creator_reads_project(&self, creator: tasks::Party) -> bool {
        match creator {
            tasks::Party::Task(task) => self.task_reads_project(task),
            tasks::Party::Person(_) | tasks::Party::Deployment { .. } => false,
        }
    }
}

pub(crate) fn step_tasks(core: &mut Core, env: &Env<Limits>, event: tasks::Event, out: &mut Queue<tasks::Request>) {
    step_tasks_with_charters(core, env, event, &[], out);
}

pub(crate) fn step_tasks_with_charters(
    core: &mut Core,
    env: &Env<Limits>,
    mut event: tasks::Event,
    bindings: &[Option<tasks::CharterBinding>],
    out: &mut Queue<tasks::Request>,
) {
    if let tasks::Event::DeferHolding { task, until, .. } | tasks::Event::DeferSubject { task, until, .. } = &event {
        let subscription = match until {
            tasks::DeferUntil::Answer { .. } => None,
            tasks::DeferUntil::Task { .. } | tasks::DeferUntil::At { .. } => {
                crate::fresh(&mut core.counters, crate::Family::Message)
            }
        };
        let admission = tasks::HoldingAdmission { subscription, reads_project: core.task_reads_project(*task) };
        tasks::step_with_holding_admission(&mut core.tasks, &env.with(env.limits.tasks), event, admission, out);
        return;
    }
    // These events can arrive after loads or effects. Stamp the fact only at the child entrance.
    if let tasks::Event::Make { creator, maker, reads_project, .. } = &mut event {
        *reads_project = maker.is_none() && core.creator_reads_project(*creator);
    } else if let tasks::Event::Amend { by, reads_project, .. }
    | tasks::Event::AmendStanding { by, reads_project, .. } = &mut event
    {
        *reads_project = core.creator_reads_project(*by);
    } else if let tasks::Event::MakeApplicationDelegate { task, reads_project, .. }
    | tasks::Event::Subscribe { task, reads_project, .. }
    | tasks::Event::Defer { task, reads_project, .. }
    | tasks::Event::Procedure { task, reads_project, .. }
    | tasks::Event::MakeResultFollowups { proposer: task, reads_project, .. } = &mut event
    {
        *reads_project = core.task_reads_project(*task);
    } else if let tasks::Event::Activation { task, end, reads_project, .. } = &mut event {
        *reads_project = false;
        if let tasks::End::FinishedWithFollowups { followups: tasks::ResultFollowups::Delegates(_), .. } = end {
            *reads_project = core.task_reads_project(*task);
        }
    }
    let park = core.waits.alarms().park_terminal(&mut event);
    let quiet_news_due = crate::runs::waits::alarm::quiet_news_due(core, &event, env.wall);
    let before = out.len();
    let env = env.with(env.limits.tasks);
    tasks::step_with_charters(&mut core.tasks, &env, event, bindings, quiet_news_due, out);
    if let Some(task) = park {
        for request in out.iter().skip(skein_lib::usize_of(before)) {
            if let tasks::Request::Acknowledged {
                task: acknowledged, accepted: tasks::Accepted::New, parked: true, ..
            } = request
                && *acknowledged == task
            {
                if let Some(hold) = core.waits.alarms_mut().parked(&core.tasks, task) {
                    tasks::step(&mut core.tasks, &env, hold, out);
                }
                break;
            }
        }
    }
}

pub(crate) fn step_people(core: &mut Core, env: &Env<Limits>, event: people::Event, out: &mut Queue<people::Request>) {
    super::view::marks::touch_people_event(core, &event);
    people::step(&mut core.people, &env.with(env.limits.people), event, out);
}

pub(crate) fn step_fleet(core: &mut Core, env: &Env<Limits>, event: fleet::Event, out: &mut Queue<fleet::Request>) {
    if let fleet::Event::Lost { channel } = &event {
        super::view::marks::background_lost(core, env, *channel);
    }
    fleet::step(&mut core.fleet, &env.with(env.limits.fleet), event, out);
}

pub(crate) fn step_views(core: &mut Core, env: &Env<Limits>, event: views::Event, out: &mut Queue<views::Request>) {
    views::step(&mut core.views, &env.with(env.limits.views), event, out);
}

pub(crate) fn step_accounts(
    core: &mut Core,
    env: &Env<Limits>,
    event: accounts::Event,
    out: &mut Queue<accounts::Request>,
) {
    accounts::step(&mut core.accounts, &env.with(env.limits.accounts), event, out);
}

pub(crate) fn step_notes(core: &mut Core, env: &Env<Limits>, event: notes::Event, out: &mut Queue<notes::Request>) {
    notes::step(&mut core.notes, &env.with(env.limits.notes), event, out);
}

pub(crate) fn step_brief(
    core: &mut Core,
    env: &Env<Limits>,
    event: brief::GatherEvent,
    out: &mut Queue<brief::GatherRequest>,
) {
    brief::gather_step(&mut core.brief, &env.with(env.limits.brief), event, out);
}

pub(crate) fn step_authority(core: &mut Core, event: authority::Event, out: &mut Queue<authority::PolicyFact>) {
    authority::step(&mut core.authority, event, out);
}

pub(crate) fn fire_tasks(core: &mut Core, env: &Env<Limits>, out: &mut Queue<tasks::Request>) {
    tasks::fire(&mut core.tasks, &env.with(env.limits.tasks), out);
}

pub(crate) fn fire_people(core: &mut Core, env: &Env<Limits>, out: &mut Queue<people::Request>) {
    people::fire(&mut core.people, &env.with(env.limits.people), out);
}

pub(crate) fn fire_fleet(core: &mut Core, env: &Env<Limits>, out: &mut Queue<fleet::Request>) {
    fleet::fire(&mut core.fleet, &env.with(env.limits.fleet), out);
}

pub(crate) fn fire_accounts(core: &mut Core, env: &Env<Limits>, out: &mut Queue<accounts::Request>) {
    accounts::fire(&mut core.accounts, &env.with(env.limits.accounts), out);
}

pub(crate) fn fire_brief(core: &mut Core, env: &Env<Limits>, out: &mut Queue<brief::GatherRequest>) {
    brief::gather_fire(&mut core.brief, &env.with(env.limits.brief), out);
}

pub(crate) fn resume_fleet(core: &mut Core, env: &Env<Limits>, out: &mut Queue<fleet::Request>) {
    let place = !core.settling();
    fleet::resume(&mut core.fleet, &env.with(env.limits.fleet), place, out);
}
