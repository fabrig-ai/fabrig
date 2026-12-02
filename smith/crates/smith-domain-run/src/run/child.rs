//! Sub-agent admission and its immutable opening.
//! Calls retain their child until its terminal; admission never interprets provider
//! syntax. Contract: smith/docs/design/domain/run.md, section 5.3.

use alloc::boxed::Box;

use skein_lib::bytes::copy_of;
use skein_lib::{Deadlines, Env, Id, Queue, Slab, Time, Token};

use super::{Alarm, Asking, Conversation, Phase, Run, begin_call, jobs, relay, retire_call, working_main};
use crate::agent::{self, Child, Means};
use crate::call::{Call, Calls, Work};
use crate::charter::{self, Families, Llm};
use crate::{AskRefusal, Domain, Invalid, Limits, ModelReply, Opening, Request, Returned, Share, Spend, prompt};

pub(super) const MODEL_ROOM: &[u8] = b"its window cannot hold the child's brief and required room";

pub(super) const NO_MODEL_ANSWER: &[u8] = b"the host gave no answer";

/// What a conversation asks for when it asks for a sub-agent.
#[derive(Debug)]
pub(super) struct Wanted {
    pub(super) brief: Box<[u8]>,
    pub(super) families: Families,
    pub(super) llm: Option<Box<[u8]>>,
    pub(super) share: Share,
}

/// Working: the conversation `asker` asked for a sub-agent as `made`. Open
/// it, with no more time than to the call's deadline, or return why not.
#[expect(clippy::too_many_arguments, reason = "a cell handler takes the fields it touches")]
pub(super) fn sub_agent(
    run: &mut Run,
    run_id: Id<Run>,
    conversations: &mut Slab<Conversation>,
    calls: &mut Calls,
    alarms: &mut Deadlines<Alarm>,
    asker: Id<Conversation>,
    made: Asking,
    wanted: Wanted,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) {
    let Asking { call, deadline, .. } = made;
    let named = agent::model(&run.charter, wanted.llm.as_deref());
    if skein_lib::len_u64(wanted.brief.len()) > env.limits.host_part && (named.is_some() || run.charter.more.is_none())
    {
        return refuse(out, call, AskRefusal::TooLarge { bound: env.limits.host_part });
    }
    let asking = conversations.get(asker).expect("a conversation lives until it has ended");
    let occupied = run.conversations.saturating_add(run.model_calls);
    if run.charter.budget.exhausted(run.spent).is_some() {
        return refuse(out, call, AskRefusal::Over);
    }
    if let Err(refusal) = agent::check(&run.charter, occupied, asking.families, wanted.families, &env.limits) {
        return refuse(out, call, refusal);
    }
    let llm = match named {
        Some(llm) => llm.clone(),
        None if run.charter.more.is_some() => {
            return relay::model_call(run, run_id, conversations, calls, alarms, asker, made, wanted, env, out);
        }
        None => return refuse(out, call, AskRefusal::UnknownLlm),
    };
    let plan = match plan(run, &wanted, deadline, env) {
        Ok(plan) => plan,
        Err(refusal) => return refuse(out, call, refusal),
    };
    if !brief_fits(run, &wanted, &env.limits) {
        return refuse(out, call, AskRefusal::TooLarge { bound: env.limits.host_part });
    }
    if conversations.is_full() || calls.is_full() {
        out.push(Request::Return { spent: 0, call, result: Returned::Busy });
        return;
    }
    if run.next_ordinal == u32::MAX {
        return refuse(out, call, AskRefusal::TooMany);
    }
    let unnamed = Call { run: run_id, conversation: asker, owner: call, work: Work::Child(Child::Closed) };
    let id = begin_call(calls, alarms, unnamed, deadline);
    let asking = conversations.get_mut(asker).expect("a conversation lives until it has ended");
    asking.calls = asking.calls.saturating_add(1);
    open_child(run, run_id, conversations, calls, id, made, wanted, plan, llm, false, env, out);
}

fn refuse(out: &mut Queue<Request>, call: Token, refusal: AskRefusal) {
    out.push(Request::Return { spent: 0, call, result: Returned::Refused { refusal } });
}

pub(super) fn model_refusal(name: Box<[u8]>, why: Box<[u8]>) -> Returned {
    Returned::Refused { refusal: AskRefusal::Model { name, why } }
}

fn plan(run: &Run, wanted: &Wanted, deadline: Time, env: &Env<Limits>) -> Result<agent::Plan, AskRefusal> {
    let means = Means {
        spent: run.spent,
        left: run.deadline.saturating_since(env.now),
        call_left: deadline.saturating_since(env.now),
    };
    agent::plan(&run.charter, means, wanted.families, wanted.share)
}

fn brief_fits(run: &Run, wanted: &Wanted, limits: &Limits) -> bool {
    match prompt::child_host_bytes(&run.charter, run.workspace.as_ref(), &run.found, &wanted.brief, wanted.families) {
        Some(bytes) => bytes <= limits.host_part,
        None => false,
    }
}

/// The relay settled; reuse its call slot for the child, or return it once.
pub(super) fn model_returned(
    domain: &mut Domain,
    env: &Env<Limits>,
    id: Id<Call>,
    made: Asking,
    mut wanted: Wanted,
    reply: ModelReply,
    out: &mut Queue<Request>,
) {
    let name = wanted.llm.take().expect("model lookup has a name");
    let run_id = domain.calls.get(id).expect("relay call lives").run;
    let run = domain.runs.get_mut(run_id).expect("run waits for relay terminal");
    run.model_calls = run.model_calls.checked_sub(1).expect("relay claimed a child slot");
    domain.facts.about(run_id.token());
    let opened = match reply {
        ModelReply::Refused(why) if why.len() <= 1024 => Err(why),
        ModelReply::Refused(_) => Err(copy_of(b"the host's refusal is too large")),
        ModelReply::Invalid(invalid) => Err(copy_of(invalid_model(&invalid))),
        ModelReply::Llm(llm) => match give(run, &wanted, &name, &llm, made.deadline, env) {
            Ok(plan) => Ok((plan, llm)),
            Err(why) => Err(copy_of(why)),
        },
    };
    let result = match opened {
        Ok((plan, llm)) => {
            let models = charter::count(run.charter.models.len());
            if run.next_ordinal == u32::MAX || run.next_ordinal.checked_add(models).is_none() {
                Returned::Refused { refusal: AskRefusal::TooMany }
            } else if domain.conversations.is_full() {
                Returned::Busy
            } else {
                return open_child(
                    run,
                    run_id,
                    &mut domain.conversations,
                    &mut domain.calls,
                    id,
                    made,
                    wanted,
                    plan,
                    llm,
                    true,
                    env,
                    out,
                );
            }
        }
        Err(why) => model_refusal(name, why),
    };
    out.push(Request::Return { spent: 0, call: made.call, result });
    retire_call(&mut domain.calls, &mut domain.alarms, &mut domain.conversations, id);
}

fn give(
    run: &Run,
    wanted: &Wanted,
    name: &[u8],
    llm: &Llm,
    deadline: Time,
    env: &Env<Limits>,
) -> Result<agent::Plan, &'static [u8]> {
    if working_main(&run.state).is_none() || env.now >= deadline || env.now >= run.deadline {
        return Err(NO_MODEL_ANSWER);
    }
    if llm.model.as_ref() != name {
        return Err(b"the host's record names a different model");
    }
    if let Err(invalid) = charter::check_llm(llm, env.limits.effort_bytes) {
        return Err(invalid.words());
    }
    if !charter::has_spare(llm, &env.limits)
        || !charter::has_room(llm, &env.limits)
        || !brief_fits(run, wanted, &env.limits)
    {
        return Err(MODEL_ROOM);
    }
    let plan = plan(run, wanted, deadline, env).or(Err(b"the child has no budget above the reserve".as_slice()))?;
    match crate::budget::most_costly(llm) {
        Some(most) if most <= plan.budget.spend.saturating_sub(run.reserved) => Ok(plan),
        Some(_) | None => Err(b"the spend above the reserve cannot hold one completion"),
    }
}

fn invalid_model(invalid: &Invalid) -> &'static [u8] {
    match invalid {
        Invalid::Endpoint => b"its endpoint is not configured here",
        Invalid::Price(rate) => charter::LlmProblem::Price(*rate).words(),
        Invalid::ProgramSpeed { .. } => b"its speed is not offered by the program",
        Invalid::Effort => charter::LlmProblem::Effort.words(),
        Invalid::Llm => charter::LlmProblem::Size.words(),
        Invalid::Grants => b"its account is not among the run's grants",
        Invalid::MalformedCharter | Invalid::CharterVersion => b"the host's LLM record does not decode",
        Invalid::HostPart { .. } | Invalid::Room { .. } => MODEL_ROOM,
        Invalid::Messages
        | Invalid::Activation
        | Invalid::Window
        | Invalid::Conventions
        | Invalid::TooLarge
        | Invalid::Workspace
        | Invalid::Outcome
        | Invalid::Budget(_)
        | Invalid::Conversation
        | Invalid::Ripgrep => b"the host's LLM record is invalid",
    }
}

#[expect(clippy::too_many_arguments, reason = "a child transition moves its opening into the same call slot")]
fn open_child(
    run: &mut Run,
    run_id: Id<Run>,
    conversations: &mut Slab<Conversation>,
    calls: &mut Calls,
    id: Id<Call>,
    made: Asking,
    wanted: Wanted,
    plan: agent::Plan,
    llm: Llm,
    given: bool,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) {
    let Asking { call, deadline, name } = made;
    let asker = calls.get(id).expect("call owns its child").conversation;
    let ordinal = run.next_ordinal;
    let next_ordinal = ordinal.checked_add(1).expect("ordinal checked before opening");
    assert!(
        plan.budget == crate::Budget { turns: plan.granted.turns, time: plan.granted.time, spend: plan.granted.spend },
        "a child's opening budget is exactly its effective grant"
    );
    if plan.families.tools.modify || plan.families.tools.shell {
        run.lease.child(id);
    } else {
        run.lease.assert_free();
    }
    let child = Conversation {
        run: run_id,
        kind: crate::facts::Kind::Child { parent: asker.token(), call, asked: wanted.share, granted: plan.granted },
        opened_at: env.now,
        asker: Some(id),
        position: name.position,
        families: plan.families,
        spent: Spend::ZERO,
        subtree_spent: 0,
        reservation: None,
        budget_close: None,
        calls: 0,
        phase: Phase::Opening,
    };
    let child = conversations.insert(child).expect("checked for room above");
    run.children.insert(child).expect("admitted child count fits run slots");
    calls.get_mut(id).expect("inserted above").work = Work::Child(agent::working(child));
    run.conversations = run.conversations.saturating_add(1);
    run.next_ordinal = next_ordinal;
    let opening = child_opening(run, &wanted.brief, plan, llm, ordinal, given, &env.limits);
    if plan_writing(conversations, child) {
        calls.get_mut(id).expect("admitted child call").work =
            Work::Child(Child::Cancelling { child, opening: Box::new(opening), deadline, why: None });
        out.push(Request::CancelJobs { peer: jobs::peer(conversations, asker) });
    } else {
        out.push(Request::Open { conversation: child.token(), opening });
    }
}

fn plan_writing(conversations: &Slab<Conversation>, child: Id<Conversation>) -> bool {
    let families = conversations.get(child).expect("admitted child").families;
    families.tools.modify || families.tools.shell
}

/// Render an admitted child's immutable opening from its effective grant.
fn child_opening(
    run: &Run,
    brief: &[u8],
    plan: agent::Plan,
    llm: Llm,
    ordinal: u32,
    given: bool,
    limits: &Limits,
) -> Opening {
    Opening {
        tell_parts: run.tell_parts,
        final_turn: Some(crate::FinalTurn {
            note: prompt::child_final_note(),
            allowance: agent::final_allowance(plan.budget.time, limits.wrap_up),
        }),
        generated_schema_bytes: 0,
        identity: run.identity,
        ordinal,
        activation: run.activation,
        transcript: None,
        wait: false,
        host_tools: Box::new([]),
        deliver: false,
        save: false,
        system: prompt::child(
            &run.charter,
            run.workspace.as_ref(),
            &run.found,
            brief,
            plan.families,
            plan.granted,
            limits.answer_bytes,
            run.host_reach,
        ),
        prompt: prompt::child_begin(run.activation),
        summary: copy_of(prompt::SUMMARY),
        preamble: copy_of(prompt::PREAMBLE),
        tools: plan.families.tools,
        workspace: run.workspace.clone(),
        budget: plan.budget,
        finish: false,
        conversation: false,
        families: plan.families,
        line: charter::line(&llm, limits.compaction_material),
        llm,
        given,
    }
}
