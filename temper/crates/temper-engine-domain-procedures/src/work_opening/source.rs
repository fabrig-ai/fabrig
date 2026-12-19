//! A direct start's source is read-only and belongs to a landing adoption.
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

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::{Queue, Time, Wall};
    use temper_engine_domain_settings::work::WorkSettings;

    use temper_engine_step_kit::{project_charters::owned_repository, start::limits};

    /// Project 5 has `org/repo` and `org/extra`; project 6 has `org/other`; project 7 has none.
    fn adopted(env: &Env<Limits>) -> forge::Domain {
        let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
        let mut configured = List::with_capacity(3);
        for number in [1, 3, 4] {
            let row = forge::Configured {
                admin_connect: false,
                bot: Box::new([]),
                owned: None,
                git: Box::new([]),
                web: None,
                read_only: false,
                number,
                kind: forge::Kind::Forgejo,
                mode: forge::Mode::Owned,
                asked: true,
            };
            configured.push(row).expect("bounded forges");
        }
        let configured = configured.into_boxed();
        let mut forge =
            forge::Domain::new(&env.limits.forge, 7, config, &[], &configured, false).expect("bounded forge fixture");
        forge.restore_begin(env.wall);
        let extra = forge::Repository { name: b"extra".as_slice().into(), ..owned_repository(3) };
        let other = forge::Repository { project: 6, name: b"other".as_slice().into(), ..owned_repository(4) };
        for row in [owned_repository(1), extra, other] {
            let record = forge::Event::Restore { record: forge::Stored::Repository(row) };
            forge::step(&mut forge, &env.with(env.limits.forge), record, &mut Queue::uncapped());
        }
        let restored = forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic };
        forge::step(&mut forge, &env.with(env.limits.forge), restored, &mut Queue::uncapped());
        forge
    }

    /// A start, and the repository name it selects or the words it is refused in.
    type Row<'a> = (Start, Result<&'a [u8], &'a [u8]>);

    #[expect(clippy::manual_map, reason = "step code allows no closures: a match")]
    fn call(project: u32, repository: Option<(&[u8], &[u8])>, branch: &[u8]) -> Start {
        let repository = match repository {
            Some((owner, name)) => Some(forge::DraftRepository { owner: owner.into(), name: name.into() }),
            None => None,
        };
        Start {
            project,
            way: None,
            words: b"Fix the docs".as_slice().into(),
            repository,
            into: None,
            from: Some(WorkFrom { branch: branch.into(), at: None }),
            after: Box::new([]),
            values: temper_engine_domain_ways::WorkValues::EMPTY,
            llm: None,
        }
    }

    /// The words a person's start is refused in, by the project's repositories and the branch it hands in.
    #[test]
    fn a_start_names_its_repository_and_source_or_refuses_in_words() {
        let mut limits = limits();
        limits.forge.repositories = 4;
        limits.forge.client.repositories = 4;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let forge = adopted(&env);
        let settings = WorkSettings::new(&jig_test_profile::start_values::core_config(1, 1).defaults);
        let inputs = Inputs { forge: &forge, settings: &settings, models: &[], model_offer: &[], connector: 1 };
        let bound = env.limits.forge.name_bytes;
        let mut long = List::with_capacity(bound + 1);
        for _ in 0..=bound {
            long.push(b'x').expect("one slot per byte");
        }
        let long = long.into_boxed();
        let past = bytes::concat(&[
            &long,
            b" is past the forge's ",
            Decimal::of(u64::from(bound)).as_bytes(),
            b"-byte name bound",
        ]);
        let rows: [Row<'_>; 8] = [
            (call(6, None, b"docs/x"), Ok(b"other")),
            (call(5, Some((b"org", b"extra")), b"docs/x"), Ok(b"extra")),
            (call(7, None, b"docs/x"), Err(b"project 7 has no repository a change lands into")),
            (
                call(5, None, b"docs/x"),
                Err(b"project 5 has several repositories, org/repo, org/extra: name one with --repository"),
            ),
            (
                call(5, Some((b"elsewhere", b"repo")), b"docs/x"),
                Err(b"elsewhere/repo is not a repository of project 5"),
            ),
            (call(6, None, &long), Err(&past)),
            (call(6, None, b"temper/7/p7"), Err(b"temper/7/p7 is a copy ref and cannot be used as a change source")),
            (call(6, None, b"temper/7/o7"), Err(b"temper/7/o7 is a copy ref and cannot be used as a change source")),
        ];
        for (call, expected) in rows {
            let from = call.from.clone().expect("a branch is handed in");
            let found = resolve(inputs, &env, &call, &from, &[]);
            match (found, expected) {
                (Ok(selected), Ok(name)) => assert_eq!(selected.repository.name.as_ref(), name, "{call:?}"),
                (Err(Refusal::Words(words)), Err(expected)) => assert_eq!(words.as_ref(), expected, "{call:?}"),
                (found, expected) => panic!("{call:?}: {found:?}, expected {expected:?}"),
            }
        }
    }
}
