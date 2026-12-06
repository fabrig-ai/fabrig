//! The made repository's connector act (temper/docs/design/domain/forge/adoption.md, 9;
//! jig/docs/design/domain/people/acts.md, 3).
use super::{Domain, Work, forge, forge_route, people};
use alloc::boxed::Box;
use jig_domain_contract::{
    Connector,
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_core::engine::application;
use skein_lib::ReplyTo;
use temper_engine_domain_procedures::making as steps;

pub(super) fn act(
    domain: &mut Domain,
    key: forge::MakingKey,
    act: [u8; 16],
    adoption: forge::Adoption,
    repository: skein_forge::api::Repository,
) {
    let Some((project, adoption)) = forge_route::adoption_parts(adoption, repository, domain.config.forge_connector)
    else {
        domain.work.push(Work::Forge(steps::failed(
            key,
            forge::MakeFailure::Other,
            b"invalid made repository adoption".as_slice().into(),
        )));
        return;
    };
    // Share the root's internal reply sequence with playground acts.
    let token = domain.playground_calls.next_reply("internal act reply sequence");
    domain.making_replies.insert(token, key).expect("one act per making row");
    domain.work.push(Work::Engine(jig_domain_core::Event::Application(application::In::Act {
        act: Box::new(Act::one(
            Actor::Deployment {
                connector: Connector(domain.config.forge_connector),
                key: act,
                reply: Some(ReplyTo::new(token)),
            },
            ApplicationScope::Project(project),
            Op::Adopt { adoption },
        )),
        carrying: None,
        models: Box::new([]),
    })));
}

pub(super) fn asked(
    domain: &Domain,
    project: u32,
    adoption: &people::Adoption,
) -> Option<(forge::Adoption, skein_forge::api::Repository)> {
    steps::asked(&domain.forge, domain.config.forge_connector, project, adoption)
}

pub(super) fn acted(domain: &mut Domain, key: forge::MakingKey, outcome: people::Outcome) {
    domain.work.push(Work::Forge(steps::acted(key, outcome)));
}
