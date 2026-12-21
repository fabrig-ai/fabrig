//! Cross-domain checks of kind 12.
//! Landing targets use the adoption.
use alloc::boxed::Box;
use jig_domain_contract::settings::Facts;
use skein_lib::{Decimal, List};
use temper_client_protocol_wire::v1::Record;
use temper_engine_domain_forge::{
    Role,
    settings::{self, FollowOwner},
};

pub fn defaults(forge: &temper_engine_domain_forge::Domain, edit: &mut settings::Edit) {
    let settings::Edit::Set(value) = edit else { return };
    let settings::Value::Follow(follow) = &mut value.value else { return };
    if follow.source.branch.is_empty()
        && let Some(source) = forge.repository(follow.source.repository)
    {
        follow.source.branch.clone_from(&source.landing);
    }
    if follow.target.branch.is_empty()
        && let Some(target) = forge.repository(follow.target.repository)
    {
        follow.target.branch.clone_from(&target.landing);
    }
    if follow.way.as_deref() == Some(b"") {
        follow.way = None;
    }
    if let Some(record) = settings::follow_record(follow) {
        value.size =
            record.measure(&temper_client_protocol_wire::v1::CEILINGS).expect("admitted follow within ceilings");
    }
}

fn copy_source<'a>(
    forge: &'a temper_engine_domain_forge::Domain,
    source: &'a settings::FollowSource,
) -> Option<&'a [u8]> {
    let repository = forge.repository(source.repository)?;
    let branch = if source.branch.is_empty() { &repository.landing } else { &source.branch };
    temper_engine_domain_forge::routing::copy_ref(&repository.prefix, branch)?;
    Some(branch)
}

pub(crate) fn refusal(
    facts: &Facts,
    forge: &temper_engine_domain_forge::Domain,
    asked: &settings::Asked,
    standing_owner: bool,
) -> Option<Box<[u8]>> {
    let settings::Edit::Set(value) = &asked.edit else { return None };
    let settings::Value::Follow(follow) = &value.value else { return None };
    let source = follow.source.repository;
    let target = follow.target.repository;
    if let Some(branch) = copy_source(forge, &follow.source) {
        return Some(words(asked.number, &[b"its source ", branch, b" is a copy ref"]));
    }
    let project = Decimal::of(u64::from(asked.scope));
    if forge.repository_role(asked.scope, source) != Some(Role::Context) {
        let forge = Decimal::of(u64::from(source.forge));
        let repository = Decimal::of(u64::from(source.repository));
        return Some(words(
            asked.number,
            &[
                b"its source ",
                forge.as_bytes(),
                b"/",
                repository.as_bytes(),
                b" is not adopted by project ",
                project.as_bytes(),
                b" as context",
            ],
        ));
    }
    let mut writable = false;
    for repository in forge.writable_repositories(asked.scope) {
        writable |= repository.provider == target;
    }
    if forge.repository_role(asked.scope, target) != Some(Role::Owned) || !writable {
        let forge = Decimal::of(u64::from(target.forge));
        let repository = Decimal::of(u64::from(target.repository));
        return Some(words(
            asked.number,
            &[
                b"its target ",
                forge.as_bytes(),
                b"/",
                repository.as_bytes(),
                b" is not a repository project ",
                project.as_bytes(),
                b" owns and temper writes",
            ],
        ));
    }
    match follow.owner {
        FollowOwner::Person(owner) => {
            let person = match super::member(facts, asked.scope, owner) {
                Some(member) => member.kind == jig_domain_core_vocabulary::people::Kind::Person,
                None => false,
            };
            if !person {
                let owner = Decimal::of(owner);
                return Some(words(
                    asked.number,
                    &[b"its owner ", owner.as_bytes(), b" is not a person of project ", project.as_bytes()],
                ));
            }
        }
        FollowOwner::Task(owner) => {
            if !standing_owner {
                let owner = Decimal::of(owner);
                return Some(words(
                    asked.number,
                    &[
                        b"its owner task ",
                        owner.as_bytes(),
                        b" is not a live standing role of project ",
                        project.as_bytes(),
                    ],
                ));
            }
        }
    }
    if let Some(current) = forge.follow(asked.scope, asked.number)
        && (current.source.repository != source
            || current.source.branch != follow.source.branch
            || current.target != follow.target)
    {
        return Some(words(asked.number, &[&settings::Refusal::FollowFixed.words()]));
    }
    None
}

/// A refusal naming its follow by number.
#[must_use]
pub fn words(number: u32, parts: &[&[u8]]) -> Box<[u8]> {
    let number = Decimal::of(u64::from(number));
    let mut words = List::uncapped();
    for part in [b"follow ".as_slice(), number.as_bytes(), b": "] {
        for &byte in part {
            words.push(byte).expect("follow refusal prefix");
        }
    }
    for part in parts {
        for &byte in *part {
            words.push(byte).expect("follow refusal");
        }
    }
    words.into_boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_contract::settings::rules as a;
    use skein_forge::api::Repository;
    use skein_lib::{Env, List, Queue, Time, Wall};
    use temper_client_protocol_wire::v1 as w;
    use temper_engine_domain_forge as forge;
    use temper_engine_step_kit::temper_dir;

    #[test]
    fn a_follow_requires_context_adoption_in_its_own_project() {
        const PROJECT: u32 = 2;
        const SOURCE_PROJECT: u32 = 1;
        const FOLLOW: u32 = 1;
        const SOURCE: Repository = Repository { forge: 1, repository: 3 };
        const TARGET: Repository = Repository { forge: 1, repository: 4 };
        const REFUSAL: &[u8] = b"follow 1: its source 1/3 is not adopted by project 2 as context";
        let limits = temper_engine_forge_world::LIMITS;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
        let mut forge = forge::Domain::new(&limits, 7, config, &[], &[], false).expect("bounded connector");
        forge.restore_begin(env.wall);
        for repository in [
            temper_dir::repository(SOURCE_PROJECT, true, SOURCE.repository, b"vsr"),
            temper_dir::repository(PROJECT, true, TARGET.repository, b"vsr-rs"),
        ] {
            let record = forge::Stored::Repository(repository);
            forge::step(&mut forge, &env, forge::Event::Restore { record }, &mut Queue::uncapped());
        }
        let facts = Facts::rules_only(
            1,
            a::Rules {
                ceiling: a::Authority {
                    tools: a::Tools(0),
                    models: a::Models::Named(0),
                    grants: Box::new([]),
                    delegation: a::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
                    budget: a::Budget { spend: 20, deadline: None },
                    notes: a::Scopes(0),
                    note_resources: Box::new([]),
                },
                period_spend: 20,
                minimum_run_spend: 0,
                maximum_run_spend: 20,
                implies: a::Implies::new(Box::new([]), 0).expect("no kind implications"),
                requirements: Box::new([]),
            },
        );
        let follow = settings::follow_from(w::Follow {
            source: w::FollowSource {
                repository: w::FollowRepository { forge: SOURCE.forge, repository: SOURCE.repository },
                branch: b"main".as_slice().into(),
                paths: List::with_capacity(0),
            },
            target: w::FollowTarget {
                repository: w::FollowRepository { forge: TARGET.forge, repository: TARGET.repository },
                branch: b"main".as_slice().into(),
            },
            owner: w::FollowOwner::Task(w::FollowOwnerTask { task: 10 }),
            start: w::FollowStart::Owner,
            way: None,
            verification: w::FollowCheck {
                workflow: b"test.yml".as_slice().into(),
                artifact: b"results".as_slice().into(),
                format: w::FollowFormat::Lines,
            },
        });
        let asked = settings::Asked {
            kind: 12,
            scope: PROJECT,
            number: FOLLOW,
            edit: settings::Edit::Set(settings::SizedValue { size: 128, value: settings::Value::Follow(follow) }),
        };
        assert_eq!(refusal(&facts, &forge, &asked, true).as_deref(), Some(REFUSAL));
    }
}
