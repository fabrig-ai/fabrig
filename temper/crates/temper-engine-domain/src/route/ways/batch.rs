//! Draw a pending batch over the last good tree.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::resume_fixture;
    use jig_domain_core::{CoreRecord, Record, settings};
    use skein_lib::Queue;
    use temper_engine_domain_forge as forge;
    use temper_engine_step_kit::temper_dir::{repository, restore_home};

    #[test]
    fn batch_composition_reads_deployment_bases_not_overlays() {
        const PROJECT: u32 = 1;
        const PATH: &[u8] = b".temper/charters/implementer.md";
        const BASE: &[u8] = b"Build it.";
        const OVERLAY: &[u8] = b"Use the box.";
        let mut config = resume_fixture::config(7);
        let implementer = config.core.defaults.charters.first_mut().unwrap();
        implementer.name = Some(b"implementer".as_slice().into());
        implementer.policy.instructions = BASE.into();
        implementer.parts = Box::default();
        let mut overlay = settings::Overlay::empty();
        overlay.instructions = OVERLAY.into();
        let edit = settings::Record::Changed {
            setting: settings::Setting::Charter(implementer.number),
            changed: settings::Changed { revision: 1, value: Some(settings::Value::Overlay(Box::new(overlay))) },
        };
        let records = [crate::Record::Core(Record::Core(CoreRecord::Settings(edit)))];
        let (mut domain, env) = resume_fixture::root_with_records(config, &resume_fixture::limits(), &records);
        let forge_env = env.with(env.limits.forge);
        domain.forge.restore_begin(env.wall);
        restore_home(&mut domain.forge, &forge_env, repository(PROJECT, true, 1, b"home"), Some(&[]));
        forge::step(
            &mut domain.forge,
            &forge_env,
            forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
            &mut Queue::uncapped(),
        );
        let batch = WaysBatchRead {
            project: PROJECT,
            offer: Box::new([b"change".as_slice().into()]),
            default: None,
            files: Box::default(),
        };
        let composed = compose(&mut domain, &env, batch).unwrap();
        for file in composed.written() {
            if file.path.as_ref() == PATH {
                assert_eq!(file.bytes.as_ref(), b"Build it.\n");
                return;
            }
        }
        panic!("the batch fills its missing implementer charter");
    }
}
