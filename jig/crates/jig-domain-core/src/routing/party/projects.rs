//! One project decision includes its roster, policy, first period and answer
//! (domain/people/acts.md, 1–3; domain/model.md, 6.1; client/domain/contract/requests.md, 2).
use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::{
    Core, CoreEvent, Limits, Output, Record, Write,
    routing::{
        Work,
        party::dispatch::{Party, Routed},
    },
};
use alloc::boxed::Box;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token};

pub(crate) fn visibility_request(core: &mut Core, env: &Env<Limits>, routed: &mut Routed, party: Party, public: bool) {
    let Party { request, project, role, .. } = party;
    let outcome = if !core.open_project(project) {
        people::Outcome::refused(people::Refusal::Unknown)
    } else if role != Some(people::Role::Owner) {
        people::Outcome::refused(people::Refusal::Role { held: role })
    } else {
        if public {
            core.visibility.public.insert(project, ()).expect("open project visibility fits the project bound");
            crate::public::publish(core, env.limits.public, project);
            routed
                .out
                .push(Output::Port(Request::Write(Write::Save(Record::People(people::Stored::Public { project })))));
        } else {
            let _previous = core.visibility.public.remove(&project);
            core.public_index.withdraw(project);
            routed
                .out
                .push(Output::Port(Request::Write(Write::Erase(crate::Key::People(people::Key::Public(project))))));
        }
        core.touch_project_parties(project);
        people::Outcome::VisibilitySet { project, public }
    };
    decided(&mut routed.work, request, outcome);
}

pub(crate) fn rename_request(core: &mut Core, env: &Env<Limits>, routed: &mut Routed, party: Party, name: Box<str>) {
    let Party { request, person, project, .. } = party;

    match core.rename(&env.limits, person, project, name) {
        Ok(()) => {
            crate::public::publish(core, env.limits.public, project);
            let policy = core.authority.policy(project).expect("renamed project policy");
            let permissions = core.permission_roles.get(&project).expect("project permission mappings");
            let templates = core.template_overrides.get(&project).expect("project template overrides");
            let value =
                crate::admission::policy::snapshot(policy, permissions, templates).expect("checked policy snapshot");
            let name = core.names.get(&project).expect("renamed project name").clone();
            routed.out.push(Output::Port(Request::Write(Write::Save(Record::People(people::Stored::Policy {
                project,
                name,
                value,
            })))));
            core.touch_project_parties(project);
            crate::settings::facts::revision(core, &env.limits, &mut routed.out);
            decided(&mut routed.work, request, people::Outcome::Renamed { project });
        }
        Err(why) => decided(&mut routed.work, request, people::Outcome::refused(why)),
    }
}

pub(crate) fn make_project_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    name: Box<str>,
    policy: u32,
) {
    let Party { request, person: maker, .. } = party;

    if core.tasks.funding_room() < 1 {
        return crate::routing::refusals::pool_again(&mut routed.work, request, people::Again::Busy);
    }
    match core.make_project(&env.limits, maker, name, policy) {
        Ok(made) => {
            let project = made.project;
            let budget = made.policy.period_spend;
            routed.out.push(Output::Port(Request::Write(Write::Save(Record::People(people::Stored::Policy {
                project,
                name: made.name,
                value: made.policy,
            })))));
            routed.work.push(Work::Event(CoreEvent::People(people::Event::Roles {
                project,
                holdings: Box::new([people::Holding { person: maker, role: people::Role::Owner }]),
            })));
            routed.work.push(Work::Event(CoreEvent::Tasks(tasks::Event::OpenPeriod {
                reply_to: ReplyTo::new(core.internal(crate::routing::flight::Internal::Admission)),
                project,
                period: 1,
                budget,
            })));
            routed.work.push(Work::Event(CoreEvent::Tasks(tasks::Event::PeriodNext {
                project,
                period: 1,
                next: None,
            })));
            core.touch_party(maker);
            routed.out.push(Output::Port(Request::Held(Peer::Application(application::Out::FundingPolicy {
                project,
                period_spend: Some(budget),
            }))));
            routed.out.push(Output::Port(Request::Held(Peer::Application(application::Out::ProjectMade {
                project,
                period: application::FundingPeriod { number: 1, began: env.wall, next: None, period_spend: budget },
            }))));
            decided(&mut routed.work, request, people::Outcome::ProjectMade { project });
        }
        Err(why) => decided(&mut routed.work, request, people::Outcome::refused(why)),
    }
}

pub(crate) fn make_project_act(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    party: Party,
    name: Box<str>,
    policy: u32,
) {
    let Party { request, person: maker, .. } = party;
    if core.people.role(maker, people::DEPLOYMENT) != Some(people::Role::Owner) {
        return decided(work, request, people::Outcome::refused(people::Refusal::Unknown));
    }
    let mut routed = Routed::new(work);
    make_project_request(core, env, &mut routed, party, name, policy);
    let mut follow = routed.finish(work);
    for _ in 0..follow.len() {
        let next = follow.pop().expect("project route output count");
        out.push(next);
    }
}

fn decided(work: &mut Queue<Work>, request: Token, outcome: people::Outcome) {
    work.push(Work::Event(CoreEvent::People(people::Event::Decided { request, outcome })));
}
