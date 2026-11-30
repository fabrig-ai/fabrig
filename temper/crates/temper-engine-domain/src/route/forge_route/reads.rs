//! Forge read admission and refusals (temper/docs/design/domain/agent/agents.md).
//! Authority findings reach both the tool result and volatile operator facts.
use super::{
    CallAnswer, CallKey, Decision, Domain, Env, Limits, List, ReplyTo, Token, Work, authority, effect_access, forge,
    read_name,
};
use alloc::boxed::Box;
use skein_forge::api::{self, Answer, Error, Read, Repository};

type Refusal = (&'static str, &'static str, Box<CallAnswer>);

/// Name every authority read before staged take-up. A file's commit is not
/// part of its authority name, so it needn't wait for the branch answer.
pub(in crate::route) fn checks(
    domain: &Domain,
    project: u32,
    tool: &crate::Tool,
    checks: &mut List<jig_domain_core::engine::host::CallCheck>,
) {
    let (repository, first, file) = if let crate::Tool::ReadForge { repository, read } = tool {
        let Some(repository) = domain.forge.repository(*repository).cloned() else { return };
        (repository, read.clone(), false)
    } else if let crate::Tool::ReadNamed { repository, read } = tool {
        let Ok(adopted) = super::named_repository(domain, project, repository.as_deref()) else { return };
        let mut read = read.clone();
        if let Read::Branch { branch } | Read::Protection { branch } = &mut read
            && branch.is_empty()
        {
            branch.clone_from(&adopted.settings.default_branch);
        }
        (adopted, read, false)
    } else if let crate::Tool::ReadBranchFile { repository, branch, .. } = tool {
        let Ok(adopted) = super::named_repository(domain, project, repository.as_deref()) else { return };
        let branch = if branch.is_empty() { adopted.settings.default_branch.clone() } else { branch.clone() };
        (adopted, Read::Branch { branch }, true)
    } else if let crate::Tool::See { line, .. } = tool
        && let super::super::see::Address::File { repository, branch, .. } = super::super::see::address(line, project)
    {
        let Ok(adopted) = super::named_repository(domain, project, Some(&repository)) else { return };
        let branch = match branch {
            Some(branch) => branch,
            None => adopted.settings.default_branch.clone(),
        };
        (adopted, Read::Branch { branch }, true)
    } else {
        return;
    };
    if repository.project != project || !repository.kinds.read {
        return;
    }
    let Some(check) = effect(domain, &repository, &first) else { return };
    checks.push(check).expect("first forge read");
    if file {
        // A file read has the repository authority name, independent of path and pin.
        let read = Read::File { head: [0; 32], path: Box::default(), max_bytes: 0 };
        if let Some(check) = effect(domain, &repository, &read) {
            checks.push(check).expect("second forge read");
        }
    }
}

fn effect(
    domain: &Domain,
    repository: &forge::Repository,
    read: &Read,
) -> Option<jig_domain_core::engine::host::CallCheck> {
    let name = read_name(repository, read, domain.limits.authority.segments)?;
    Some(jig_domain_core::engine::host::CallCheck::Read(Box::new(authority::Effect {
        connector: domain.config.forge_connector,
        kind: 1,
        name,
        state: [0; 32],
        price: None,
        access: effect_access(repository, &forge::What::Repository, 1),
        additional: Box::new([]),
        guards: Box::new([]),
    })))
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
        let to = ReplyTo::new(right);
        let project = match domain.call_renders.get(&right) {
            Some(flight) => flight.project,
            None => None,
        };
        if let Err((layer, reason, answer)) = admit(domain, limits, project, repository, &read) {
            refused(domain, key, layer, reason, &answer);
            return super::super::host_route::read(domain, to, *answer);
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
            return super::super::host_route::read(domain, to, answer);
        };
        domain.next_effect_owner = serial;
        let checks = if let Read::Checks { commit } = &read { Some(*commit) } else { None };
        assert!(
            domain.forge_reading.insert(owner, (to, key, repository, checks)) == Ok(None),
            "one fresh read correlation"
        );
        domain.work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read {
            owner,
            repository,
            read,
        })));
    }
}

fn local(reason: &'static str, error: Error) -> Refusal {
    ("forge-route", reason, Box::new(CallAnswer::ForgeRead(Box::new(Err(error)))))
}

fn admit(
    domain: &Domain,
    limits: &Limits,
    project: Option<u32>,
    repository: Repository,
    read: &Read,
) -> Result<(), Refusal> {
    let Some(adopted) = domain.forge.repository(repository) else {
        return Err(local("repository not adopted", Error::Missing));
    };
    let Some(project) = project else {
        return Err(local("task context missing", Error::Forbidden));
    };
    if project != adopted.project {
        return Err(local("repository belongs to another project", Error::Forbidden));
    }
    if !adopted.kinds.read {
        return Err(local("repository reads disabled", Error::Forbidden));
    }
    if read_name(adopted, read, limits.authority.segments).is_none() {
        return Err(local("read name exceeds authority bounds", Error::Forbidden));
    }
    Ok(())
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
    let super::tasks::Party::Task(parent) = requester? else { return None };
    domain.forge.landing_failure_at(parent, task, repository, commit)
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
        let flight = domain.call_renders.get(&right).expect("decoded read");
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
    if result == Err(Error::Busy) {
        let right = to.into_token();
        domain.call_renders.remove(&right);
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
            .call_renders
            .insert(right, Flight::new(key, b"call".as_slice().into(), b"read_forge".as_slice().into(), render))
            .unwrap();
        domain.forge_reading.insert(owner, (ReplyTo::new(right), key, repository, None)).unwrap();
        read_answer(&mut domain, owner, Err(Error::Busy));
        assert!(domain.call_renders.is_empty(), "no partial context survives the host's full-call retry");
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
