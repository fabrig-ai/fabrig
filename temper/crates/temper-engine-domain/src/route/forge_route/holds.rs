//! Retained accounts of procedure decisions and resource holds
//! (temper/docs/design/domain/forge/change/repairs.md and temper/docs/design/domain/forge/change/drift.md, 1 and temper/docs/design/domain/forge/branches.md).
use super::forge::hold_words::{append_recovery, drift_change};
pub(super) use super::forge::hold_words::{effect, findings};
use super::{
    Domain, EffectDescription, Env, Limits, List, ProcedureStep, StepEnd, append, append_change_replies, authority,
    decimal, forge, tasks,
};
use alloc::boxed::Box;
use jig_domain_contract::ops::Op;
use jig_domain_contract::ops::Why;
use jig_domain_contract::{Connector, Up, resources};

pub(super) use forge::hold_account::{
    account as change_account, fallback as change_fallback, fallback_reason as change_fallback_reason,
    questions_account, replay as replay_judgement,
};
pub(super) fn source(domain: &Domain, entry: Option<u64>, words: Box<[u8]>) -> tasks::HoldSource {
    tasks::HoldSource::Account { connector: domain.config.forge_connector, entry, words }
}

pub(super) fn apply_from(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut crate::Decision,
    task: u64,
    why: tasks::Hold,
    source: &tasks::HoldSource,
    fence: resources::HoldFence,
) -> bool {
    let requests = super::step_engine(
        domain,
        env,
        jig_domain_core::Event::Connector(
            Connector(domain.config.forge_connector),
            Up::Resources(resources::Up::Hold {
                fence: Some(fence),
                task,
                why,
                source: Some(Box::new(source.clone())),
            }),
        ),
    );
    let mut admitted = true;
    for request in &requests {
        if let jig_domain_core::Request::Ask(
            Connector(connector),
            jig_domain_contract::Ask::Resources(resources::Ask::TaskHoldRefused { task: target, .. }),
        ) = request
            && *connector == domain.config.forge_connector
            && *target == task
        {
            admitted = false;
        }
    }
    crate::route::route_engine_requests(domain, env, decision, requests);
    admitted
}

pub(super) fn decision(domain: &Domain, env: &Env<Limits>, task: u64, words: Box<[u8]>) -> ProcedureStep {
    decision_as(domain, env, task, tasks::Hold::Procedure, words)
}

pub(super) fn decision_as(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    why: tasks::Hold,
    words: Box<[u8]>,
) -> ProcedureStep {
    let mut decision =
        ProcedureStep::new(StepEnd::HoldFrom { why, source: Box::new(source(domain, None, words.clone())) });
    if let Some(row) = domain.forge.procedure_context(task)
        && let tasks::Party::Task(target) = row.requester
    {
        decision.ops = Box::new([Op::Message {
            task: target,
            kind: tasks::MessageKind::Words,
            words: forge::text::fit(
                &words,
                usize::try_from(env.limits.tasks.message_bytes).expect("bounded message"),
                b"...",
            ),
        }]);
    }
    decision
}

/// Keep the operation and admission refusal together on the task's account.
pub(super) fn effect_refusal(
    domain: &Domain,
    task: u64,
    description: &EffectDescription,
    why: jig_domain_core::effects::connector::EffectRefusal,
    findings_: &[authority::Finding],
) -> Box<[u8]> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    effect(&mut words, description);
    append(
        &mut words,
        match why {
            jig_domain_core::effects::connector::EffectRefusal::Authority => b" was vetoed by authority",
            jig_domain_core::effects::connector::EffectRefusal::Obsolete => {
                b" was refused: its procedure step or entry is no longer valid"
            }
            jig_domain_core::effects::connector::EffectRefusal::Description => {
                b" was refused: its connector description is invalid"
            }
            jig_domain_core::effects::connector::EffectRefusal::Capacity => {
                b" was refused: effect admission has no room"
            }
            jig_domain_core::effects::connector::EffectRefusal::Dependencies => {
                b" was refused: its dependency is still pending"
            }
            jig_domain_core::effects::connector::EffectRefusal::Proposal => {
                b" was refused: its proposal could not be admitted or addressed"
            }
            jig_domain_core::effects::connector::EffectRefusal::Unavailable => {
                b" was refused: effect admission is unavailable"
            }
        },
    );
    findings(&mut words, findings_);
    recovery(domain, task, &mut words);
    words.into_boxed()
}

pub(super) fn recovery(domain: &Domain, task: u64, words: &mut List<u8>) {
    let previous = if let Some(context) = domain.forge.procedure_context(task) {
        context.revisions.hold
    } else if let Some((_, revision, _)) = domain.forge.task_hold(task) {
        *revision
    } else if let Some(context) = domain.forge.holding_task_context(task) {
        context.revisions.hold
    } else {
        return;
    };
    append_recovery(task, previous.saturating_add(1), words);
}

pub(crate) fn refused_step(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    step: u64,
    findings_: &[authority::Finding],
) {
    let Some((connector, code @ (2 | 3), current)) = domain.forge.offered_step(task) else { return };
    if current != step || connector != domain.config.forge_connector {
        return;
    }
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, if code == 3 { b"Landing prepare delegate refused" } else { b"Delegate refused" });
    findings(&mut words, findings_);
    recovery(domain, task, &mut words);
    let decision = decision(domain, env, task, words.into_boxed());
    let decision = append_change_replies(domain, env, task, decision);
    domain.work.push(super::super::procedure_step(connector, task, step, code, decision));
}

pub(crate) fn hold(domain: &mut Domain, task: u64, reason: &[u8]) {
    hold_as(domain, task, tasks::Hold::Procedure, reason);
}

pub(super) fn taken_words(domain: &Domain, resource: &forge::Name, by: u64) -> Box<[u8]> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    resource_words(domain, resource, &mut words);
    append(&mut words, b" is taken by holder ");
    append(&mut words, &decimal(by));
    words.into_boxed()
}

/// Retain the resource and its recorded observation in the goal's drift account.
pub(super) fn drift(domain: &mut Domain, task: u64, resource: &forge::Name) {
    let recorded = match domain.forge.hold(resource) {
        Some(hold) => hold.drift.as_ref(),
        None => None,
    };
    let words = drift_words(domain, resource, recorded);
    hold_as(domain, task, tasks::Hold::Drift, words.as_slice());
}

fn drift_words(domain: &Domain, resource: &forge::Name, recorded: Option<&forge::Drift>) -> List<u8> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, b"Resource drift");
    if let Some(drift) = recorded {
        append(&mut words, b" at ");
        append(&mut words, &decimal(drift.at.as_nanos()));
        append(&mut words, b" ns since Unix epoch: ");
        drift_change(&mut words, &drift.change);
        if let forge::DriftChange::Branch { .. } = drift.change
            && let Some(entry) = domain.forge.nearest_write(resource)
        {
            forge::hold_account::last_write(&mut words, entry);
        }
    }
    append(&mut words, b"; ");
    resource_words(domain, resource, &mut words);
    words
}

pub(super) fn make_words(domain: &Domain, resource: &forge::Name, reason: &[u8]) -> Box<[u8]> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    resource_words(domain, resource, &mut words);
    append(&mut words, b" could not be made: ");
    append(&mut words, reason);
    words.into_boxed()
}

pub(super) fn lost_words(domain: &Domain, task: u64, attempt: u64, resource: &forge::Name, reason: &[u8]) -> Box<[u8]> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, b"task ");
    append(&mut words, &decimal(task));
    append(&mut words, b"'s ");
    resource_words(domain, resource, &mut words);
    append(&mut words, b" could not be read again after run ");
    append(&mut words, &decimal(attempt));
    append(&mut words, b" ended: ");
    append(&mut words, reason);
    words.into_boxed()
}

pub(super) fn refused_words(
    domain: &Domain,
    task: Option<u64>,
    operation: &[u8],
    resource: Option<&forge::Name>,
    cause: forge::RefusalCause,
) -> Box<[u8]> {
    let mut context = None;
    if let forge::RefusalCause::Limit { .. } = cause
        && let Some(task) = task
        && let Some(row) = domain.forge.change(task)
    {
        let use_branch = match resource {
            None => true,
            Some(name) => match name.what {
                forge::What::Repository => {
                    name.forge == row.repository.forge && name.repository == row.repository.repository
                }
                forge::What::Branch(_) | forge::What::Pull(_) | forge::What::Issue(_) => false,
            },
        };
        if use_branch {
            context = Some(forge::branch_name(row.repository, &row.branch));
        }
    }
    let resource = context.as_ref().or(resource);
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, operation);
    if let Some(resource) = resource {
        append(&mut words, b" on ");
        resource_words(domain, resource, &mut words);
    }
    let reason = cause.words();
    if let forge::RefusalCause::Limit { .. } = cause {
        let room = tasks::HOLD_ACCOUNT_BYTES
            .saturating_sub(u32::try_from(reason.len()).expect("bounded refusal words"))
            .saturating_sub(2);
        if words.len() > room {
            words.truncate(room.saturating_sub(3));
            append(&mut words, b"...");
        }
    }
    append(&mut words, b": ");
    append(&mut words, &reason);
    words.into_boxed()
}

fn resource_words(domain: &Domain, resource: &forge::Name, words: &mut List<u8>) {
    match &resource.what {
        forge::What::Branch(segments) => {
            append(words, b"branch ");
            for (index, segment) in segments.iter().enumerate() {
                if index > 0 {
                    append(words, b"/");
                }
                append(words, segment);
            }
        }
        forge::What::Repository => append(words, b"repository"),
        forge::What::Pull(number) | forge::What::Issue(number) => {
            append(words, b"item ");
            append(words, &decimal(*number));
        }
    }
    append(words, b" in ");
    let provider = skein_forge::api::Repository { forge: resource.forge, repository: resource.repository };
    if let Some(repository) = domain.forge.repository(provider) {
        append(words, &repository.owner);
        append(words, b"/");
        append(words, &repository.name);
    } else {
        append(words, b"forge ");
        append(words, &decimal(u64::from(resource.forge)));
        append(words, b" repository ");
        append(words, &decimal(u64::from(resource.repository)));
    }
}

pub(crate) fn hold_as(domain: &mut Domain, task: u64, why: tasks::Hold, reason: &[u8]) {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, reason);
    if let Some(row) = domain.forge.change(task) {
        append(&mut words, b" for branch ");
        append(&mut words, &row.branch);
        if let Some(repository) = domain.forge.repository(row.repository) {
            append(&mut words, b" in ");
            append(&mut words, &repository.owner);
            append(&mut words, b"/");
            append(&mut words, &repository.name);
        }
    }
    recovery(domain, task, &mut words);
    crate::route::forge_up(
        domain,
        Up::Resources(resources::Up::Hold {
            fence: None,
            task,
            why,
            source: Some(Box::new(source(domain, None, words.into_boxed()))),
        }),
    );
}

pub(crate) fn start_refused(domain: &mut Domain, task: u64) {
    if let Some(row) = domain.forge.change(task)
        && row.effect == super::forge_change::EffectResult::Failed
        && let Some(account) = &row.effect_account
    {
        crate::route::forge_up(
            domain,
            Up::Resources(resources::Up::Hold {
                fence: None,
                task,
                why: tasks::Hold::EffectFailed,
                source: Some(Box::new(source(domain, Some(account.entry), account.words.clone()))),
            }),
        );
    } else {
        let words = match domain.forge.procedure_context(task) {
            Some(context) if super::prepared_parameter_conflict(&context.spec.parameters) => {
                Some(b"malformed prepared landing parameter 22: another source or producer was also given.".as_slice())
            }
            Some(context) => super::close::refusal(domain, context),
            None => None,
        };
        hold(domain, task, words.unwrap_or(b"change procedure cannot start from its repository and branch parameters"));
    }
}

/// A change keeps its roles' charters and choices (temper/docs/design/domain/forge/change/gates.md, 3).
pub(in crate::route) fn hold_changed_charter(
    domain: &mut Domain,
    task: u64,
    step: u64,
    delegation: Option<temper_engine_domain_forge_change::Delegate>,
    refusal: &Why,
) -> bool {
    use temper_engine_domain_forge_change::{Delegate, GateKind};
    let Some((owner, 2, current)) = domain.forge.offered_step(task) else { return false };
    if owner != domain.config.forge_connector || current != step {
        return false;
    }
    let Some(row) = domain.forge.change(task) else { return false };
    let (role, charter, choice): (&[u8], u32, _) = match delegation {
        Some(Delegate::Gate { number, .. }) => {
            let mut kind = None;
            for gate in &row.change.gates {
                if gate.number == number {
                    kind = Some(gate.kind);
                    break;
                }
            }
            match kind {
                Some(GateKind::Agent) => (b"review", row.review_charter, &row.review_llm),
                Some(GateKind::Check) => (b"producer", row.producing_charter, &row.producing_llm),
                Some(GateKind::Person | GateKind::Follow) | None => return false,
            }
        }
        Some(Delegate::Produce | Delegate::Repair(_) | Delegate::Resolve { .. }) => {
            (b"producer", row.producing_charter, &row.producing_llm)
        }
        Some(Delegate::Merge { .. } | Delegate::Close | Delegate::Head { .. } | Delegate::Finish) | None => {
            return false;
        }
    };
    let model_and_speed = match refusal {
        Why::Denied { findings, .. }
            if executor_refused(findings)
                && (!domain
                    .forge_charters
                    .rules
                    .ceiling
                    .delegation
                    .kinds
                    .contains(&authority::Executor::Charter(charter))
                    || domain.forge_charters.charter(charter).is_none()) =>
        {
            None
        }
        Why::Problem(tasks::Problem { why: tasks::Refusal::Llm { model, why: tasks::LlmFault::Charter }, .. }) => {
            Some((*model, None))
        }
        Why::Problem(tasks::Problem { why: tasks::Refusal::Llm { model, why: tasks::LlmFault::Speed }, .. }) => {
            let Some(choice) = choice else { return false };
            let Some(speed) = super::refused_speed(domain, *model, choice) else { return false };
            Some((*model, Some(speed)))
        }
        Why::Moved { .. }
        | Why::Problem(_)
        | Why::Denied { .. }
        | Why::Refusal(_)
        | Why::Note(_)
        | Why::HoldOwner { .. }
        | Why::Again { .. }
        | Why::Unavailable => {
            return false;
        }
    };
    let Some(words) = changed_charter_words(domain, role, charter, model_and_speed) else { return false };
    crate::route::forge_up(
        domain,
        Up::Resources(resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::Procedure,
            source: Some(Box::new(tasks::HoldSource::Account {
                connector: domain.config.forge_connector,
                entry: None,
                words,
            })),
        }),
    );
    true
}

fn changed_charter_words(
    domain: &Domain,
    role: &[u8],
    charter: u32,
    model_and_speed: Option<(u8, Option<skein_lib::Name<32>>)>,
) -> Option<Box<[u8]>> {
    const CHARTER: &[u8] = b", which charter ";
    const DISALLOWED: &[u8] = b" no longer allows";
    const REMEDY: &[u8] = b"; cancel the change or make it again";
    const AT_SPEED: &[u8] = b" at speed ";
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    let charter_number = decimal(u64::from(charter));
    append_hold(&mut words, b"the change's ");
    append_hold(&mut words, role);
    match model_and_speed {
        Some((model, speed)) => {
            append_hold(&mut words, b" choice names model ");
            match domain.models().get(usize::from(model)) {
                Some(configured) => {
                    if let Some(speed) = speed {
                        // Leave room for the speed even when a long model name needs shortening.
                        let tail = AT_SPEED
                            .len()
                            .saturating_add(speed.as_bytes().len())
                            .saturating_add(CHARTER.len())
                            .saturating_add(charter_number.len())
                            .saturating_add(DISALLOWED.len())
                            .saturating_add(REMEDY.len());
                        let room = skein_lib::usize_of(words.room()).saturating_sub(tail);
                        append_hold_name(&mut words, &configured.name, room);
                    } else {
                        append_hold(&mut words, &configured.name);
                    }
                }
                None if speed.is_some() => append_hold(&mut words, &decimal(u64::from(model))),
                None => return None,
            }
            if let Some(speed) = speed {
                append_hold(&mut words, AT_SPEED);
                append_hold(&mut words, speed.as_bytes());
            }
            append_hold(&mut words, CHARTER);
            append_hold(&mut words, &charter_number);
            append_hold(&mut words, DISALLOWED);
        }
        None => {
            append_hold(&mut words, b" charter ");
            append_hold(&mut words, &charter_number);
            append_hold(&mut words, b" is no longer offered");
        }
    }
    append_hold(&mut words, REMEDY);
    Some(words.into_boxed())
}

fn append_hold_name(words: &mut List<u8>, name: &[u8], room: usize) {
    if name.len() <= room {
        append_hold(words, name);
    } else {
        const CUT: &[u8] = b"...";
        let prefix = skein_lib::bytes::utf8_prefix(name, room.saturating_sub(CUT.len()));
        append_hold(words, prefix);
        append_hold(words, CUT);
    }
}

fn executor_refused(findings: &[jig_domain_authority::Finding]) -> bool {
    for finding in findings {
        if let jig_domain_authority::Finding::Executor { .. } = finding {
            return true;
        }
    }
    false
}

fn append_hold(words: &mut List<u8>, bytes: &[u8]) {
    for byte in bytes {
        if words.room() > 0 {
            words.push(*byte).expect("checked hold account room");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Work;
    use super::*;
    use skein_lib::Queue;

    fn goal_branch() -> forge::Name {
        forge::Name {
            forge: 1,
            repository: 2,
            what: forge::What::Branch(Box::new([
                b"temper".as_slice().into(),
                b"7".as_slice().into(),
                b"g7".as_slice().into(),
            ])),
        }
    }

    #[test]
    fn a_long_resource_keeps_both_heads_in_the_drift_account() {
        let (domain, _, _) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
        let mut resource = goal_branch();
        let branch = [b'x'; 240];
        resource.what = forge::What::Branch(Box::new([branch.as_slice().into()]));
        let expected = [0xab; 32];
        let observed = [0xcd; 32];
        let recorded = forge::Drift {
            at: skein_lib::Wall::from_nanos(u64::MAX),
            change: forge::DriftChange::Branch { expected, observed: Some(observed) },
        };
        let mut words = drift_words(&domain, &resource, Some(&recorded));
        append_recovery(u64::MAX, u64::MAX, &mut words);
        for text in [
            super::super::commit_text(&expected),
            super::super::commit_text(&observed),
            b"18446744073709551615".as_slice().into(),
            b"branch ".as_slice().into(),
        ] {
            let mut found = false;
            for part in words.as_slice().windows(text.len()) {
                if part == text.as_ref() {
                    found = true;
                    break;
                }
            }
            assert!(found, "whole field {text:?} in {words:?}");
        }
        assert!(words.len() <= tasks::HOLD_ACCOUNT_BYTES);
    }

    #[test]
    fn a_failed_goal_branch_making_holds_the_goal_with_the_forge_answer() {
        let (mut domain, env, task) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
        let mut out = Queue::uncapped();
        out.push(forge::Request::MakeFailed {
            task,
            resource: goal_branch(),
            reason: b"forge refused permission".as_slice().into(),
        });
        let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
        super::super::outputs(&mut domain, &env, &mut decision, &mut out);
        let Some(Work::Connector(connector, up @ Up::Resources(resources::Up::Hold { source: Some(_), .. }))) =
            domain.work.pop()
        else {
            panic!("the making failure holds its goal");
        };
        super::super::tests::connector_event(&mut domain, &env, connector, up);
        let tasks::Phase::Held { why, source: Some(source), .. } =
            &domain.engine.core().tasks.task(task).unwrap().phase
        else {
            panic!("the goal retains the making's failure");
        };
        assert_eq!(*why, tasks::Hold::EffectFailed);
        let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("retained forge answer") };
        assert!(
            words
                .starts_with(b"branch temper/7/g7 in forge 1 repository 2 could not be made: forge refused permission")
        );
    }

    #[test]
    fn a_taking_routes_the_cores_entry_to_the_forge() {
        use jig_domain_contract::{Ask, resources};
        const ENTRY: u64 = 21;
        let (mut domain, env, task) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
        let connector = domain.config.forge_connector;
        let resource = super::super::hub_name(connector, &goal_branch(), &env.limits.tasks).unwrap();
        let context = jig_domain_core::test_access::core(&domain.engine).tasks.task_context(task).unwrap();
        let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
        crate::route::asks::ask(
            &mut domain,
            &env,
            &mut decision,
            connector,
            Ask::Resources(resources::Ask::Hold {
                task,
                resource: resource.clone(),
                entry: ENTRY,
                context: context.clone(),
            }),
        );
        let Some(Work::Forge(event)) = domain.work.pop() else { panic!("the forge hears the taking") };
        assert_eq!(domain.forge.resource_holder_context(&resource), Some(context.as_ref()));
        assert_eq!(event, forge::Event::ResourceHold { entry: ENTRY, task, resource });
    }
}
