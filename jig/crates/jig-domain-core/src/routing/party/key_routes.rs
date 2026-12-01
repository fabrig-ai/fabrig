//! LLM keys and moved records travel by carried number only (domain/accounts.md, section 5).
use crate::engine::{Peer, Request};
use crate::{Carried, Core, Limits, Output, routing::Work};
use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_people as people;
use skein_lib::{Env, Queue, Token};

pub(crate) fn start(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    act: Box<Act>,
    models: Box<[Box<[u8]>]>,
    carried: Carried,
) -> Queue<Output> {
    let digest = if let [
        Op::AccountChange {
            change:
                people::AccountChange::AddKey { digest, .. }
                | people::AccountChange::ReplaceKey { digest, .. }
                | people::AccountChange::FinishSignIn { digest, .. }
                | people::AccountChange::MoveIn { digest },
            ..
        },
    ] = act.ops.as_slice()
    {
        Some(*digest)
    } else {
        None
    };
    if digest != Some(carried.digest) {
        let Actor::Party { reply: reply_to, .. } = act.by else { unreachable!("party key input") };
        let mut out = Queue::uncapped();
        out.push(Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply {
            to: reply_to,
            reply: people::Reply::Refused(people::Refusal::NotOffered),
        }))));

        return crate::routing::application_routes::first(Some(carried.number), out);
    }
    assert!(core.key_input.is_none(), "one LLM key admission at a time");
    core.key_input = Some(carried);
    let routed = super::people::route_people(core, env, work, people::Event::Act { act, models });
    let unused = crate::routing::application_routes::number(core.key_input.take());
    crate::routing::application_routes::first(unused, routed)
}

/// A carried account change's cleanup is fixed at admission (protocol/store/secrets.md).
#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq)]
pub(crate) struct Flight {
    pub number: u64,
    pub always_unused: bool,
}

pub(crate) fn admitted(
    core: &mut Core,
    request: Token,
    holder: accounts::Holder,
    by: Option<u64>,
    change: people::AccountChange,
) -> Result<accounts::Change, people::Refusal> {
    let change = match change {
        people::AccountChange::AddKey { provider, join, .. } => {
            let carried = take(core, request, false)?;
            if let Some(account) = join {
                held(core, holder, account)?;
            }
            accounts::Change::AddKey { provider, join, carried }
        }
        people::AccountChange::FinishSignIn { source, .. } => accounts::Change::FinishSignIn {
            source,
            carried: take(core, request, true)?,
            by: by.ok_or(people::Refusal::NotOffered)?,
        },
        people::AccountChange::MoveIn { .. } => accounts::Change::MoveIn { carried: take(core, request, false)? },
        people::AccountChange::ReplaceKey { source, .. } => {
            let carried = take(core, request, false)?;
            if let Some(row) = core.accounts.source(source) {
                held(core, holder, row.account)?;
            }
            accounts::Change::ReplaceKey { source, carried }
        }
        other @ (people::AccountChange::LoginProgram { .. }
        | people::AccountChange::CancelLogin { .. }
        | people::AccountChange::LoginEnded { .. }
        | people::AccountChange::DeclareProgram { .. }
        | people::AccountChange::ReadLists { .. }
        | people::AccountChange::CheckProgram { .. }
        | people::AccountChange::RemoveKey { .. }
        | people::AccountChange::Resume { .. }
        | people::AccountChange::Remove { .. }
        | people::AccountChange::MoveAccount { .. }
        | people::AccountChange::MoveSource { .. }
        | people::AccountChange::SetUses { .. }
        | people::AccountChange::MoveOut { .. }
        | people::AccountChange::Written { .. }) => {
            return super::account_requests::change(core, holder, other);
        }
    };
    Ok(change)
}
fn take(core: &mut Core, request: Token, always_unused: bool) -> Result<u64, people::Refusal> {
    let carried = core.key_input.take().ok_or(people::Refusal::NotOffered)?;
    let flight = Flight { number: carried.number, always_unused };
    *core.flights.key_mut(request).expect("account continuation").1 = Some(flight);
    Ok(carried.number)
}

/// A finish is always unused. Only a kept key or adopted moved record consumes its value.
pub(crate) fn finished(core: &mut Core, request: Token, outcome: &people::Outcome) -> Option<(Token, Option<u64>)> {
    let (request, carried) = core.flights.take_key(request)?;
    let unused = unused(carried, outcome);
    Some((request, unused))
}

fn unused(carried: Option<Flight>, outcome: &people::Outcome) -> Option<u64> {
    let carried = carried?;
    if carried.always_unused {
        return Some(carried.number);
    }
    if let people::Outcome::AccountKeyKept { .. } | people::Outcome::AccountMovedIn { .. } = outcome {
        None
    } else {
        Some(carried.number)
    }
}

fn held(core: &Core, holder: accounts::Holder, account: u32) -> Result<(), people::Refusal> {
    if let Some(row) = core.accounts.account(account)
        && row.holder() != holder
    {
        return Err(people::Refusal::NotOffered);
    }
    Ok(())
}
