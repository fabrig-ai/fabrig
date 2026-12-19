//! A run holding no forge tool family cannot ask the forge for a write.
use super::host_ports::{arrival, claim_offering, next};
use crate::{CallAnswer, Delivery, HostDelivery, Request, Tool, WorkerRequest};
use jig_domain_authority::Finding;

#[test]
fn a_run_without_the_forge_tools_is_denied_its_forge_write() {
    let effect = jig_domain_core::ToolFamilies::JIG.effect.0;
    for (add, denied) in [(0, true), (effect, false)] {
        let (mut root, env, task) = claim_offering(0, add, None, &[], 0);
        let write = skein_forge::api::Write::Status {
            commit: [1; 32],
            context: b"tester-without-authority".as_slice().into(),
            check: skein_forge::api::Check::Passed,
            description: Box::new([]),
            link: Box::new([]),
        };
        let tool = Tool::EffectForge {
            repository: skein_forge::api::Repository { forge: 1, repository: 1 },
            resource: temper_engine_domain_forge::What::Repository,
            write: Box::new(write),
        };
        crate::try_step(&mut root, &env, arrival(task, super::guides::ATTEMPT, b"effect_forge", tool)).unwrap();
        let Request::Worker(WorkerRequest::Deliver(Delivery::Host(host))) = next(&mut root, &env) else {
            panic!("the call's first output is its answer")
        };
        let HostDelivery::Render { answer, .. } = *host else { panic!("a typed answer: {host:?}") };
        let refused = if let CallAnswer::ToolDenied { findings, .. } = &answer {
            findings.as_ref() == [Finding::Tool]
        } else {
            false
        };
        assert_eq!(refused, denied, "the effect family offered: {}: {answer:?}", add != 0);
    }
}
