//! Forge read admission and refusals (temper/docs/design/domain/agent/agents.md).
//! Authority findings reach both the tool result and volatile operator facts.
use super::{CallAnswer, CallKey, Decision, Domain, Env, Limits, List, ReplyTo, Token, Work, forge};
use alloc::boxed::Box;
use skein_forge::api::{self, Answer, Error, Read, Repository};
use temper_engine_domain_procedures::read_checks;

type Refusal = (&'static str, &'static str, Box<CallAnswer>);

/// Name every authority read before staged take-up. A file's commit is not
/// part of its authority name, so it needn't wait for the branch answer.
pub(in crate::route) fn checks(
    domain: &Domain,
    project: u32,
    tool: &crate::Tool,
    checks: &mut List<jig_domain_core::engine::host::CallCheck>,
) {
    read_checks::checks(
        &domain.forge,
        domain.config.forge_connector,
        domain.limits.authority.segments,
        project,
        tool,
        checks,
    );
}

/// Admit one reviewer or agent read without losing the refusing layer.
pub(crate) fn read_call(
    domain: &mut Domain,
    env: &Env<Limits>,
    _decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    repository: Repository,
    read: Read,
) {
    Domain::read_forge_call(domain, &env.limits, to, key, repository, read);
}

impl Domain {
    /// Admit and correlate a fresh forge read (domain/forge/keeping-up.md, 3).
    pub(crate) fn read_forge_call(
        domain: &mut Domain,
        limits: &Limits,
        to: ReplyTo,
        key: CallKey,
        repository: Repository,
        read: Read,
    ) {
        let right = to.into_token();
        if let Err(error) = queue_read(domain, limits, right, key, repository, read) {
            super::super::host_route::read(domain, ReplyTo::new(right), CallAnswer::ForgeRead(Box::new(Err(error))));
        }
    }
}

pub(super) fn queue_read(
    domain: &mut Domain,
    limits: &Limits,
    right: Token,
    key: CallKey,
    repository: Repository,
    read: Read,
) -> Result<(), Error> {
    let project = match domain.host_calls.render(&right) {
        Some(flight) => flight.project,
        None => None,
    };
    if let Err((layer, reason, answer)) = admit(domain, limits, project, repository, &read) {
        refused(domain, key, layer, reason, &answer);
        let CallAnswer::ForgeRead(result) = *answer else { unreachable!("forge read admission refusal") };
        return Err(result.expect_err("forge read admission refusal"));
    }
    let next = match domain.next_effect_owner.checked_add(1) {
        Some(serial) => match forge::root_read(serial) {
            Some(owner) => Some((serial, owner)),
            None => None,
        },
        None => None,
    };
    let Some((serial, owner)) = next else {
        let answer = CallAnswer::ForgeRead(Box::new(Err(Error::Busy)));
        refused(domain, key, "forge-route", "read correlation exhausted", &answer);
        return Err(Error::Busy);
    };
    domain.next_effect_owner = serial;
    let checks = if let Read::Checks { commit } = &read { Some(*commit) } else { None };
    assert!(
        domain.forge_reading.insert(owner, (ReplyTo::new(right), key, repository, checks)) == Ok(None),
        "one fresh read correlation"
    );
    domain.work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read { owner, repository, read })));
    Ok(())
}

pub(super) fn admit(
    domain: &Domain,
    limits: &Limits,
    project: Option<u32>,
    repository: Repository,
    read: &Read,
) -> Result<(), Refusal> {
    read_checks::admit(&domain.forge, limits, project, repository, read)
}

pub(in crate::route) fn refused(
    domain: &mut Domain,
    key: CallKey,
    layer: &'static str,
    reason: &'static str,
    answer: &CallAnswer,
) {
    let findings = if let CallAnswer::ToolDenied { findings, .. } = answer { findings.clone() } else { Box::new([]) };
    let error = if let CallAnswer::ForgeRead(result) = answer { result.as_ref().as_ref().err().copied() } else { None };
    super::super::diagnostics::read(domain, key, layer, reason, error, findings);
}

/// Only a change's current landing repair sees the receipt's candidate checks
/// (temper/docs/design/domain/forge/change/repairs.md, A landing's repair).
fn landing_failure(
    domain: &Domain,
    task: u64,
    requester: Option<super::tasks::Party>,
    repository: Repository,
    commit: api::Commit,
) -> Option<forge::LandingFailure> {
    read_checks::landing_failure(&domain.forge, task, requester, repository, commit)
}

/// Busy reads wait in the host's bounded backoff (temper/docs/design/domain/forge/keeping-up.md, 3).
pub(super) fn read_answer(domain: &mut Domain, owner: Token, result: Result<Answer, Error>) {
    let Some((to, key, repository, checks)) = domain.forge_reading.remove(&owner) else { return };
    let mut result = result;
    let right = to.into_token();
    let to = ReplyTo::new(right);
    // The forge client validates its answer's pins before the local overlays.
    if let Some(commit) = checks
        && let Ok(Answer::Checks(statuses)) = &mut result
    {
        let tiers = domain.forge.logged_tiers(repository, commit);
        let mut attempts = List::uncapped();
        for entry in tiers {
            let (run, check) = match &entry.verdict {
                forge::LoggedVerdict::Verifying => continue,
                forge::LoggedVerdict::Cleared { run, .. } => (*run, api::Check::Passed),
                forge::LoggedVerdict::Red { run, .. } => (*run, api::Check::Failed),
            };
            let kept = domain.forge.logged_attempts(repository, &entry.tier, run);
            forge::checks::append_attempt_checks(&mut attempts, &entry.tier, run, check, kept);
        }
        let flight = domain.host_calls.render(&right).expect("decoded read");
        let failure = landing_failure(domain, key.task, flight.requester, repository, commit);
        let cap = u32::try_from(smith_domain_run::HostAnswer::CAPACITY).expect("host cap fits u32");
        let tool_bytes = flight.tool.len();
        let bound = domain
            .limits
            .call_answer_bytes
            .min(domain.limits.journal.transcript_bytes)
            .saturating_sub(u32::try_from(tool_bytes).expect("admitted tool name"))
            .min(flight.reply_bound.unwrap_or(cap))
            .min(cap);
        forge::checks::append_tier_checks(
            statuses,
            tiers,
            attempts.as_slice(),
            failure,
            domain.limits.forge.client.rows,
            domain.limits.forge.client.op_bytes,
            bound,
        );
    }
    if let Err(error) = &result {
        let reason = if *error == Error::Busy { "read admission busy" } else { "forge read failed" };
        let answer = CallAnswer::ForgeRead(Box::new(Err(*error)));
        refused(domain, key, "forge-client", reason, &answer);
    }
    if let Some(flight) = domain.host_calls.render(&right)
        && let super::super::host_route::FlightRender::NamedTests(_) = flight.render
    {
        super::named_tests::answered(domain, right, key, result);
    } else if result == Err(Error::Busy) {
        let right = to.into_token();
        domain.host_calls.take_render(&right);
        crate::stopping::call(domain, ReplyTo::new(right));
    } else {
        super::super::host_route::read(domain, to, CallAnswer::ForgeRead(Box::new(result)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_branch_file_phase_discards_its_flight_without_rendering() {
        use crate::route::host_route::{Flight, FlightRender};
        let repository = Repository { forge: 1, repository: 1 };
        let render = FlightRender::ForgeRead(Box::new(Read::File {
            head: [7; 32],
            path: b"file".as_slice().into(),
            max_bytes: 2,
        }));
        let (mut domain, _) = crate::tests::resume_fixture::root();
        let right = Token::new(501);
        let owner = forge::root_read(1).expect("read owner");
        let key = CallKey { task: 1, attempt: 1, completion: 1, position: 1 };
        domain
            .host_calls
            .begin_render(right, Flight::new(key, b"call".as_slice().into(), b"read_forge".as_slice().into(), render))
            .unwrap();
        domain.forge_reading.insert(owner, (ReplyTo::new(right), key, repository, None)).unwrap();
        read_answer(&mut domain, owner, Err(Error::Busy));
        assert!(domain.host_calls.renders_empty(), "no partial context survives the host's full-call retry");
        assert!(domain.forge_reading.is_empty());
        let Some(Work::Engine(jig_domain_core::Event::Hosting(jig_domain_core::engine::host::Hosting::Answered {
            to,
            answer: None,
        }))) = domain.work.pop()
        else {
            panic!("Busy returns to the host, without a render")
        };
        assert_eq!(to.into_token(), right);
        assert!(domain.work.is_empty(), "no branch or file answer follows Busy");
    }
}
