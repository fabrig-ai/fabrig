//! A direct start's source is read-only and belongs to a landing adoption
//! (temper/docs/design/domain/forge/change/opened.md, 2 and 3.1).
use super::{Env, Inputs, Limits, Refusal, StartWork as Start, forge, words};
use crate::change::OpenedInput;
use alloc::boxed::Box;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_ways::work::{WorkFrom, offers::check_direct_start};
use temper_protocol_temper_dir::{Take, Way};

#[derive(Debug)]
pub struct Selected {
    pub(super) repository: forge::Repository,
    pub(super) input: Input,
}

#[derive(Debug)]
pub(super) enum Input {
    Diff(OpenedInput),
    Branch(Box<[u8]>),
}

pub fn select(inputs: Inputs<'_>, env: &Env<Limits>, call: &Start, way: &Way) -> Result<Option<Selected>, Refusal> {
    check_direct_start(way, call.from.is_some())?;
    if let Some(from) = &call.from {
        return Ok(Some(resolve(inputs, env, call, from, &way.takes)?));
    }
    Ok(None)
}

fn resolve(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    call: &Start,
    from: &WorkFrom,
    takes: &[Take],
) -> Result<Selected, Refusal> {
    let repository = repository(inputs, call)?;
    let bound = env.limits.forge.name_bytes;
    if from.branch.len() > skein_lib::usize_of(bound) {
        return Err(Refusal::Words(bytes::concat(&[
            &from.branch,
            b" is past the forge's ",
            Decimal::of(u64::from(bound)).as_bytes(),
            b"-byte name bound",
        ])));
    }
    if forge::routing::copy_ref(&repository.prefix, &from.branch).is_some() {
        return Err(Refusal::Words(bytes::concat(&[
            &from.branch,
            b" is a copy ref and cannot be used as a change source",
        ])));
    }
    let parameter = match &from.at {
        Some(at) => bytes::concat(&[&from.branch, b":", at]),
        None => from.branch.clone(),
    };
    if from.branch.contains(&b':') || forge::routing::change_source(&parameter, bound).is_none() {
        return Err(words(b"--from: give BRANCH[@COMMIT]"));
    }
    let input = if takes.contains(&Take::Diff) {
        Input::Diff(OpenedInput::Pushed { parameter })
    } else {
        Input::Branch(parameter)
    };
    Ok(Selected { repository, input })
}

fn repository(inputs: Inputs<'_>, call: &Start) -> Result<forge::Repository, Refusal> {
    let repositories = inputs.forge.opening_repositories(call.project);
    let digits = Decimal::of(u64::from(call.project));
    let project = inputs.settings.project_name(call.project).unwrap_or(digits.as_bytes());
    if let Some(named) = &call.repository {
        for repository in &repositories {
            if repository.owner == named.owner && repository.name == named.name {
                return Ok((*repository).clone());
            }
        }
        return Err(Refusal::Words(bytes::concat(&[
            &named.owner,
            b"/",
            &named.name,
            b" is not a repository of project ",
            project,
        ])));
    }
    if let [repository] = repositories.as_ref() {
        return Ok((*repository).clone());
    }
    if repositories.is_empty() {
        return Err(Refusal::Words(bytes::concat(&[b"project ", project, b" has no repository a change lands into"])));
    }
    let mut pieces: List<&[u8]> = List::uncapped();
    for piece in [b"project ".as_slice(), project, b" has several repositories, "] {
        pieces.push(piece).expect("refusal prefix");
    }
    for (index, repository) in repositories.iter().enumerate() {
        if index != 0 {
            pieces.push(b", ").expect("separator per repository");
        }
        for piece in [repository.owner.as_ref(), b"/", repository.name.as_ref()] {
            pieces.push(piece).expect("repository name");
        }
    }
    pieces.push(b": name one with --repository").expect("refusal suffix");
    Err(Refusal::Words(bytes::concat(pieces.as_slice())))
}
