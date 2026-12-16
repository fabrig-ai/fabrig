//! The keep supplies observations; only the write record judges them
//! (temper/docs/design/domain/forge/writes.md, 4–5).
use super::{Actor, Domain, Limits, Name, Queue, Request, Seen};
use skein_forge::api::Commit;
use skein_forge_client::{Event, Resource};
use skein_lib::{Env, List};

#[derive(Clone, Copy, Hash, Debug)]
pub(in crate::domain) struct Movement {
    expected: Commit,
    observed: Option<Commit>,
    actor: Actor,
}

pub(in crate::domain) fn moved(
    d: &mut Domain,
    env: &Env<Limits>,
    resource: &Resource,
    expected: Commit,
    observed: Option<Commit>,
    actor: Option<u64>,
    out: &mut Queue<Request>,
) {
    let Some(name) = super::super::from_client(resource, &env.limits) else { return };
    let actor = match actor {
        Some(author) if d.writers.get(&resource.repository.forge) == Some(&author) => Actor::Writer,
        Some(_) => Actor::Other,
        None => Actor::Unknown,
    };
    if let Some(prior) = d.kept_moves.remove(&name)
        && prior.observed == observed
        && actor == Actor::Unknown
    {
        // A repeated read without a hint does not undo an attribution we
        // are still checking for this observation.
        judge(d, env, name, Movement { expected, observed, actor: prior.actor }, out);
    } else {
        judge(d, env, name, Movement { expected, observed, actor }, out);
    }
}

fn judge(d: &mut Domain, env: &Env<Limits>, name: Name, movement: Movement, out: &mut Queue<Request>) {
    let seen = if d.writes.contains_key(&name) {
        d.observe(&name, movement.observed, movement.actor, env.wall, out)
    } else {
        // Previous-layout watches can still have an expected head without
        // a record. They have no entries that can explain a move.
        Seen::Drift { nearest: None }
    };
    match seen {
        Seen::Current | Seen::Explained { .. } | Seen::Behind { .. } => {}
        Seen::Owed => {
            d.kept_moves.insert(name, movement).expect("one observation per watched branch");
        }
        Seen::Drift { .. } => {
            let Some(resource) = super::super::to_client(&name, &env.limits) else { return };
            let expected = super::known_head(d, &name).unwrap_or(movement.expected);
            let change = crate::DriftChange::Branch { expected, observed: movement.observed };
            super::super::drift(d, env, resource, change, out);
            if let Some(commit) = movement.observed {
                crate::close::moved(d, &name, commit, out);
            }
        }
    }
}

pub(in crate::domain) fn rejudge(d: &mut Domain, env: &Env<Limits>, name: &Name, out: &mut Queue<Request>) {
    if let Some(movement) = d.kept_moves.remove(name) {
        judge(d, env, name.clone(), movement, out);
    }
}

pub(in crate::domain) fn rejudge_effect(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    // An outcome can settle or remove the very intent a kept read is waiting for.
    let mut names = List::with_capacity(d.kept_moves.len());
    for (name, _) in &d.kept_moves {
        names.push(name.clone()).expect("one name per pending observation");
    }
    for name in &names {
        rejudge(d, env, name, out);
    }
}

pub(in crate::domain) fn fence(d: &mut Domain, env: &Env<Limits>, resource: &Resource) {
    if let Some(name) = super::super::from_client(resource, &env.limits) {
        d.kept_moves.remove(&name);
    }
}

pub(in crate::domain) fn refresh_head(d: &mut Domain, name: &Name) {
    if !d.write_heads.contains_key(name) {
        d.write_heads.insert(name.clone(), None).expect("uncapped head changes");
    }
}

/// A new watch or a restored watch inherits the record's head.
pub(in crate::domain) fn watches(d: &mut Domain, env: &Env<Limits>) {
    for resource in d.client.live_keys() {
        if let Some(name) = super::super::from_client(&resource, &env.limits)
            && d.writes.contains_key(&name)
        {
            refresh_head(d, &name);
        }
    }
    let mut gone = List::with_capacity(d.kept_moves.len());
    for (name, _) in &d.kept_moves {
        if let Some(resource) = super::super::to_client(name, &env.limits)
            && d.client.cached(&resource).is_none()
        {
            gone.push(name.clone()).expect("one name per pending observation");
        }
    }
    for name in &gone {
        d.kept_moves.remove(name);
    }
}

pub(in crate::domain) fn sync_heads(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    while let Some((name, _)) = d.write_heads.first() {
        let name = name.clone();
        let advanced_from = d.write_heads.remove(&name).expect("queued head sync");
        let Some(record) = d.writes.get(&name) else { continue };
        let Some(commit) = record.head else { continue };
        let previous = d.branch_head(&name);
        let owned = d.holds.contains_key(&name) || super::super::owned_head(d, &name);
        if previous != Some(commit) && owned {
            super::super::record_owned_head(d, env, &name, commit, None, out);
        }
        if let Some(before) = advanced_from
            && before != commit
        {
            crate::close::moved(d, &name, commit, out);
        }
        let Some(resource) = super::super::to_client(&name, &env.limits) else { continue };
        // A settled write advances an observed shared tip without taking ownership.
        // A watch refresh alone must not overwrite that observation.
        let shared_advance = !owned && advanced_from.is_some() && advanced_from == previous && previous != Some(commit);
        if shared_advance {
            super::super::record_branch_tip(d, env, name, &resource, commit, out);
        }
        if let Some(cached) = d.client.cached(&resource)
            && (owned || cached.tip == Some(commit) || (shared_advance && cached.tip == advanced_from))
            && d.client.expected(&resource) != Some(commit)
        {
            // Pushed also sets the cached tip. Don't replace a different observation on a shared branch.
            skein_forge_client::step(
                &mut d.client,
                &super::super::child_env(env),
                Event::Pushed { resource, commit },
                &mut d.client_out,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{adopted, domain, env, fixtures, outputs};
    use crate::writes::{Operation, Sender, WriteState, Writes, Written};
    use crate::{CloseRefresh, Event as ForgeEvent, Stored};
    use temper_engine_domain_forge_change as change;

    const GOAL: u64 = 31;
    const OLDER: Commit = fixtures::BASE;
    const PIN: Commit = fixtures::HEAD;
    const NEW: Commit = [0x23; 32];
    const GOAL_BRANCH: &[u8] = b"g/31";
    const SENDER: Sender = Sender::Entry { task: GOAL, entry: 1 };

    fn hold(d: &mut Domain, name: &Name, task: u64) {
        outputs(
            d,
            ForgeEvent::Restore {
                record: Stored::Hold(crate::Hold {
                    name: name.clone(),
                    task,
                    writer: None,
                    design_writers: Box::new([]),
                    beside: None,
                    caught_up: None,
                    start_head: None,
                    dot_goal: crate::DotGoal::Goal,
                    drift: None,
                }),
            },
        );
    }

    fn waiting_close() -> (Domain, Resource, Name) {
        let mut d = domain();
        let repo = adopted();
        let resource =
            Resource { repository: repo.provider, what: skein_forge_client::What::Branch(GOAL_BRANCH.into()) };
        let name = crate::domain::from_client(&resource, &env().limits).unwrap();
        outputs(&mut d, ForgeEvent::Restore { record: Stored::Repository(repo) });
        hold(&mut d, &name, GOAL);
        let mut row = fixtures::opening_row();
        row.close = Some(b"close".as_slice().into());
        row.base = GOAL_BRANCH.into();
        row.goal = Some(GOAL);
        row.close_at = Some(change::CloseAt {
            branch: PIN,
            landing: OLDER,
            asked: true,
            refused: Some(change::CloseRefused { counts: None }),
            outdated: None,
        });
        row.change.state = change::State::Held {
            was: Box::new(change::State::Producing { requested: true }),
            hold: change::Hold::new(change::Cause::CloseRefused, env().wall),
        };
        outputs(&mut d, ForgeEvent::Change { row });
        let entries = Box::new([
            Written {
                delivery: None,
                order: 1,
                operation: Operation::Push { before: Some(OLDER), after: PIN },
                sender: SENDER,
                state: WriteState::Confirmed,
                copy: None,
            },
            Written {
                delivery: None,
                order: 2,
                operation: Operation::Update { pull: 1, before: PIN, base: OLDER, after: None },
                sender: SENDER,
                state: WriteState::Sent,
                copy: None,
            },
        ]);
        d.writes.insert(name.clone(), Writes { name: name.clone(), head: Some(PIN), next: 3, entries }).unwrap();
        (d, resource, name)
    }

    #[test]
    fn an_unqualified_branch_observation_cannot_expire_a_close_refusal() {
        for (observation, owed) in [(Some(OLDER), false), (Some(NEW), true), (None, false)] {
            let (mut d, resource, name) = waiting_close();
            moved(&mut d, &env(), &resource, PIN, observation, None, &mut Queue::uncapped());
            assert_eq!(d.kept_moves.contains_key(&name), owed);
            let row = d.change(fixtures::CHANGE).unwrap();
            assert_eq!(row.close_refresh, None);
            assert!(!crate::close::stale_hold(row));
        }
        let (mut d, _, _) = waiting_close();
        let row = d.change(fixtures::CHANGE).unwrap();
        let scratch = crate::domain::writes::branch(&env().limits, row.repository, &row.branch).unwrap();
        hold(&mut d, &scratch, fixtures::CHANGE);
        crate::close::moved(&mut d, &scratch, NEW, &mut Queue::uncapped());
        assert_eq!(d.change(fixtures::CHANGE).unwrap().close_refresh, None);
    }

    #[test]
    fn a_confirmed_owned_head_advance_expires_the_refusal() {
        let (mut d, _, name) = waiting_close();
        let mut out = Queue::uncapped();
        super::super::accept_head(&mut d, &name, NEW, &mut out);
        sync_heads(&mut d, &env(), &mut out);
        assert_eq!(
            d.change(fixtures::CHANGE).unwrap().close_refresh,
            Some(CloseRefresh::Preparing { since: env().wall })
        );
    }
}
