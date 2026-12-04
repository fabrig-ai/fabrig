//! A direct start's source is read-only and belongs to a landing adoption
//! (temper/docs/design/domain/forge/change/opened.md, 2 and 3.1).
use super::{Domain, Env, Limits, Refusal, Start, forge};
use crate::route::forge_route::OpenedInput;
use alloc::boxed::Box;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_ways::work::WorkFrom;
use temper_protocol_temper_dir::Take;

pub(super) struct Selected {
    pub repository: forge::Repository,
    pub input: Input,
}

pub(super) enum Input {
    Diff(OpenedInput),
    Branch(Box<[u8]>),
}

pub(super) fn resolve(
    domain: &Domain,
    env: &Env<Limits>,
    call: &Start,
    from: &WorkFrom,
    takes: &[Take],
) -> Result<Selected, Refusal> {
    let repository = match crate::route::opened::repository(domain, call.project, call.repository.as_ref()) {
        Ok(repository) => repository,
        Err(why) => return Err(repository_refusal(domain, call, why)),
    };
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
        return Err(super::words(b"--from: give BRANCH[@COMMIT]"));
    }
    let input = if takes.contains(&Take::Diff) {
        Input::Diff(OpenedInput::Pushed { parameter, handed: None })
    } else {
        Input::Branch(parameter)
    };
    Ok(Selected { repository, input })
}

fn repository_refusal(domain: &Domain, call: &Start, why: forge::OpenRefusal) -> Refusal {
    let digits = Decimal::of(u64::from(call.project));
    let project = super::offers::project_name(domain, call.project, &digits);
    let words = match why {
        forge::OpenRefusal::NoRepository => {
            bytes::concat(&[b"project ", project, b" has no repository a change lands into"])
        }
        forge::OpenRefusal::NotARepository => {
            let named = call.repository.as_ref().expect("only a named repository can fail to match");
            bytes::concat(&[&named.owner, b"/", &named.name, b" is not a repository of project ", project])
        }
        forge::OpenRefusal::Several(names) => {
            let mut pieces: List<&[u8]> = List::uncapped();
            for piece in [b"project ".as_slice(), project, b" has several repositories, "] {
                pieces.push(piece).expect("refusal prefix");
            }
            for (index, named) in names.iter().enumerate() {
                if index != 0 {
                    pieces.push(b", ").expect("separator per repository");
                }
                for piece in [named.owner.as_ref(), b"/", named.name.as_ref()] {
                    pieces.push(piece).expect("repository name");
                }
            }
            pieces.push(b": name one with --repository").expect("refusal suffix");
            bytes::concat(pieces.as_slice())
        }
        forge::OpenRefusal::UnderPrefix { .. }
        | forge::OpenRefusal::NamePast { .. }
        | forge::OpenRefusal::CopyRef { .. } => {
            unreachable!("repository selection only refuses the choice of repository")
        }
    };
    Refusal::Words(words)
}
