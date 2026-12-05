//! Draw a pending batch over the last good tree (temper/docs/design/domain/forge/temper-dir.md, 4.1).
use super::{Decision, Domain, Env, Limits, inputs, page_reads};
use crate::{WaysBatchAnswer, WaysBatchRead};
use alloc::boxed::Box;
use jig_domain_core::{
    documents::Frame,
    engine::application::{Facts, Read},
};
use skein_lib::ReplyTo;
use temper_engine_domain_reporting::way_pages::batch::{self as preview, Composed};

pub(crate) fn compose(
    domain: &mut Domain,
    env: &Env<Limits>,
    batch: WaysBatchRead,
) -> Result<Composed, WaysBatchAnswer> {
    let prepared = preview::prepare(&domain.forge, batch)?;
    let names = prepared.missing_charters();
    if names.is_empty() {
        return Ok(prepared.compose(&[]));
    }
    let Facts::DeploymentCharterBases(charters) =
        super::super::application::facts(domain, env, Read::DeploymentCharterBases { names })
    else {
        unreachable!("deployment charter bases answer their read");
    };
    Ok(prepared.compose(&charters))
}

pub(in crate::route) fn read(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    frame: &Frame,
    batch: WaysBatchRead,
) {
    let delivery = match answer(domain, env, decision, frame, batch) {
        Some(answer) => {
            crate::Delivery::ForgeRead { reply, answer: crate::ForgeReadAnswer::WaysBatch(Box::new(answer)) }
        }
        None => crate::Delivery::Read {
            reply,
            answer: jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Unknown),
        },
    };
    super::super::emit(decision, &env.limits, delivery);
}

fn answer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    frame: &Frame,
    batch: WaysBatchRead,
) -> Option<WaysBatchAnswer> {
    let project = batch.project;
    let composed = match compose(domain, env, batch) {
        Ok(composed) => composed,
        Err(answer) => return Some(answer),
    };
    let facts = page_reads::project(domain, env, decision, frame.party, project)?;
    let inputs = inputs(domain, project, &facts, frame.kind, &[], None, None);
    Some(preview::draw(&domain.forge, composed, &inputs, &facts))
}
