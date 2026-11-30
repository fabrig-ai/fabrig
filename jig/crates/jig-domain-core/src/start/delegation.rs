//! Delegation brought by a release (jig/docs/design/domain/engine/settings-store.md, 1).
use crate::{Core, Key, Limits, Output, Record, Write, admission::policy, engine::Request, settings};
use alloc::boxed::Box;
use jig_domain_authority::{Executor, Policy};
use jig_domain_people as people;
use settings::{Edit, Value};
use skein_lib::{Env, List, Map, Queue};

impl Core {
    pub(super) fn bring_delegation(&mut self, env: &Env<Limits>, before_link: u32, out: &mut Queue<Output>) {
        let given = core::mem::replace(&mut self.brought, Box::new([]));
        if given.is_empty() {
            return;
        }
        let ceiling = &self.current.rules().ceiling.delegation.kinds;
        let mut brought = List::with_capacity(env.limits.authority.executors);
        for &executor in &given {
            if ceiling.contains(&executor) && !brought.as_slice().contains(&executor) {
                brought.push(executor).expect("the rules' ceiling bounds brought delegation");
            }
        }
        if brought.is_empty() {
            return;
        }
        let mut saves = Map::with_capacity(env.limits.authority.projects);
        for project in self.projects.to_boxed() {
            if project != people::DEPLOYMENT
                && !self.deletions.contains(project)
                && let Some(row) = self.bring_project(env, project, brought.as_slice())
            {
                saves.insert(Key::People(row.key()), row).expect("at most one policy for each live project");
            }
        }
        save(saves, before_link, out);
    }

    fn bring_project(&mut self, env: &Env<Limits>, project: u32, brought: &[Executor]) -> Option<people::Stored> {
        let mut value = self.configured_policy(project).expect("live project policy");
        if !widen(&mut value.policy, brought, env.limits.authority.executors)? {
            return None;
        }
        let item = settings::Item {
            setting: settings::Setting::ProjectPolicy { project },
            edit: Edit::Set(Value::Policy(Box::new(value))),
        };
        settings::check_change(
            &self.current,
            core::slice::from_ref(&item),
            &self.settings,
            &self.connectors,
            &env.limits,
        )
        .ok()?;
        let value = match item.edit {
            Edit::Set(Value::Policy(value)) => value,
            Edit::Set(
                Value::Charter(_)
                | Value::Overlay(_)
                | Value::Template(_)
                | Value::Model(_)
                | Value::Rules(_)
                | Value::Limits(_)
                | Value::Provider(_)
                | Value::Worker(_)
                | Value::Application(_),
            )
            | Edit::Removed
            | Edit::Reset => unreachable!("the checked item sets the widened policy"),
        };
        let rules = self.current.rules();
        if !policy::role_models_fit(&value.policy, rules) {
            return None;
        }
        let (snapshot, resize) = self.check_policy_replacement(&env.limits, project, &value, rules).ok()?;
        assert!(resize.period.is_none() && resize.pools.is_empty(), "bringing delegation never changes spend");
        self.commit_policy(project, value.policy, value.permissions, value.templates);
        let name = self.names.get(&project).expect("live project name").clone();
        Some(people::Stored::Policy { project, name, value: snapshot })
    }
}

// A refused widening leaves the held policy alone, including when one role cannot fit it.
fn widen(policy: &mut Policy, brought: &[Executor], limit: u32) -> Option<bool> {
    let mut changed = include(&mut policy.ceiling.delegation.kinds, brought, limit)?;
    for role in &mut policy.roles {
        if !role.authority.delegation.kinds.is_empty() {
            changed |= include(&mut role.authority.delegation.kinds, brought, limit)?;
        }
    }
    Some(changed)
}

fn include(kinds: &mut Box<[Executor]>, brought: &[Executor], limit: u32) -> Option<bool> {
    let mut union = List::with_capacity(limit);
    for &executor in brought {
        if !kinds.contains(&executor) {
            if union.is_empty() {
                for &held in kinds.as_ref() {
                    union.push(held).ok()?;
                }
            }
            union.push(executor).ok()?;
        }
    }
    if union.is_empty() {
        return Some(false);
    }
    *kinds = union.into_boxed();
    Some(true)
}

fn save(mut saves: Map<Key, people::Stored>, before_link: u32, out: &mut Queue<Output>) {
    if saves.is_empty() {
        return;
    }
    // On a first start with application settings, seed policy rows share this decision.
    for position in 0..out.len() {
        let request = out.pop().expect("queued link output");
        let replacement = match &request {
            Output::Port(Request::Write(Write::Save(row))) if position >= before_link => saves.remove(&row.key()),
            Output::Port(
                Request::Write(
                    Write::Save(_)
                    | Write::Erase(_)
                    | Write::DropTranscript { .. }
                    | Write::DropHistory { .. }
                    | Write::CopySettingsRevision(_)
                    | Write::Wires,
                )
                | Request::Ask(..)
                | Request::AskDecided(..)
                | Request::Held(_)
                | Request::Now(_),
            )
            | Output::Host(_) => None,
        };
        match replacement {
            Some(row) => out.push(Output::Port(Request::Write(Write::Save(Record::People(row))))),
            None => out.push(request),
        }
    }
    for _ in 0..saves.len() {
        let (key, _) = saves.first().expect("counted policy saves");
        let key = key.clone();
        let row = saves.remove(&key).expect("counted policy save");
        out.push(Output::Port(Request::Write(Write::Save(Record::People(row)))));
    }
}
