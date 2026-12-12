//! Forge-side authority and capacity decisions for a staged read.
use alloc::boxed::Box;
use forge::routing::{effect_access, read_name};
use jig_domain_core::engine::host::CallCheck;
use jig_domain_core_vocabulary::{authority, tasks};
use skein_forge::api::{self, Error, Read, Repository};
use skein_lib::List;
use temper_engine_domain_boundary::Tool;
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_store::CallAnswer;
type Refusal = (&'static str, &'static str, Box<CallAnswer>);

/// Name every authority read before staged take-up. A file's commit is not
/// part of its authority name, so it needn't wait for the branch answer.
pub fn checks(
    forge: &forge::Domain,
    connector: u16,
    segments: u32,
    project: u32,
    tool: &Tool,
    checks: &mut List<CallCheck>,
) {
    let (repository, first, file) = if let Tool::ReadForge { repository, read } = tool {
        let Some(repository) = forge.repository(*repository).cloned() else { return };
        (repository, read.clone(), false)
    } else if let Tool::ReadNamed { repository, read } = tool {
        let Ok(adopted) = crate::change::named_repository(forge, project, repository.as_deref()) else {
            return;
        };
        let mut read = read.clone();
        if let Read::Branch { branch } | Read::Protection { branch } = &mut read
            && branch.is_empty()
        {
            branch.clone_from(&adopted.settings.default_branch);
        }
        (adopted, read, false)
    } else if let Tool::ReadNamedTests { repository, commit, .. } = tool {
        let Ok(adopted) = crate::change::named_repository(forge, project, repository.as_deref()) else {
            return;
        };
        // Landing outcomes and their artifacts share checks' repository authority.
        (adopted, Read::Checks { commit: *commit }, false)
    } else if let Tool::ReadBranchFile { repository, branch, .. } = tool {
        let Ok(adopted) = crate::change::named_repository(forge, project, repository.as_deref()) else {
            return;
        };
        let branch = if branch.is_empty() { adopted.settings.default_branch.clone() } else { branch.clone() };
        (adopted, Read::Branch { branch }, true)
    } else if let Tool::See { line, .. } = tool
        && let temper_engine_domain_see::Address::File { repository, branch, .. } =
            temper_engine_domain_see::address(line, project)
    {
        let Ok(adopted) = crate::change::named_repository(forge, project, Some(&repository)) else {
            return;
        };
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
    let Some(check) = effect(connector, segments, &repository, &first) else { return };
    checks.push(check).expect("first forge read");
    if file {
        // A file read has the repository authority name, independent of path and pin.
        let read = Read::File { head: [0; 32], path: Box::default(), max_bytes: 0 };
        if let Some(check) = effect(connector, segments, &repository, &read) {
            checks.push(check).expect("second forge read");
        }
    }
}

fn effect(connector: u16, segments: u32, repository: &forge::Repository, read: &Read) -> Option<CallCheck> {
    let name = read_name(repository, read, segments)?;
    Some(CallCheck::Read(Box::new(authority::Effect {
        connector,
        kind: 1,
        name,
        state: [0; 32],
        price: None,
        access: effect_access(repository, &forge::What::Repository, 1),
        additional: Box::new([]),
        guards: Box::new([]),
    })))
}

pub fn admit(
    forge: &forge::Domain,
    limits: &Limits,
    project: Option<u32>,
    repository: Repository,
    read: &Read,
) -> Result<(), Refusal> {
    let Some(adopted) = forge.repository(repository) else {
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

#[must_use]
pub fn local(reason: &'static str, error: Error) -> Refusal {
    ("forge-route", reason, Box::new(CallAnswer::ForgeRead(Box::new(Err(error)))))
}

/// Only a change's current landing repair sees the receipt's candidate checks
/// (temper/docs/design/domain/forge/change/repairs.md, A landing's repair).
fn landing_failure(
    forge: &forge::Domain,
    task: u64,
    requester: Option<tasks::Party>,
    repository: Repository,
    commit: api::Commit,
) -> Option<forge::LandingFailure> {
    let tasks::Party::Task(parent) = requester? else { return None };
    forge.landing_failure_at(parent, task, repository, commit)
}

/// Overlay landing and job evidence on checks whose commit pin is already validated
/// (temper/docs/design/domain/after-landing.md, 9).
#[expect(clippy::too_many_arguments, reason = "the validated read and the requesting task name the evidence")]
pub fn overlay(
    forge: &forge::Domain,
    limits: &Limits,
    task: u64,
    requester: Option<tasks::Party>,
    repository: Repository,
    commit: api::Commit,
    statuses: &mut Box<[api::Status]>,
    bound: u32,
) {
    let tiers = forge.logged_tiers(repository, commit);
    let mut attempts = List::uncapped();
    for entry in tiers {
        let (run, check) = match &entry.verdict {
            forge::LoggedVerdict::Verifying => continue,
            forge::LoggedVerdict::Cleared { run, .. } => (*run, api::Check::Passed),
            forge::LoggedVerdict::Red { run, .. } => (*run, api::Check::Failed),
        };
        let kept = forge.logged_attempts(repository, &entry.tier, run);
        forge::checks::append_attempt_checks(&mut attempts, &entry.tier, run, check, kept);
    }
    let failure = landing_failure(forge, task, requester, repository, commit);
    forge::checks::append_tier_checks(
        statuses,
        tiers,
        attempts.as_slice(),
        failure,
        limits.forge.client.rows,
        limits.forge.client.op_bytes,
        bound,
    );
}
