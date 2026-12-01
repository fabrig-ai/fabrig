use super::{AdmissionDetail, CallCheck, Env, judge};
use crate::tests::{fixtures::CurrentFixtures, fixtures::query_fixture};
use crate::{CallKey, ToolFamilies, ToolFamily, ToolKind};
use jig_domain_authority as authority;
use jig_domain_contract::ops;
use skein_lib::{Time, Wall};

const KEY: CallKey = CallKey { task: 1, attempt: 1, completion: 1, position: 0 };
const MESSAGE: u64 = ToolFamilies::JIG.message.0;
const CONTROL: u64 = ToolFamilies::JIG.control.0;

fn check(with_answer: bool) -> CallCheck {
    CallCheck::CharterTool {
        charter: 1,
        tool: ToolKind::Control,
        instead: with_answer.then_some(ToolKind::Message { target: KEY.task }),
    }
}

#[test]
fn a_charter_tool_alternate_needs_both_grants() {
    let (mut core, limits) = query_fixture();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    for (charter, task, with_answer, admitted) in [
        (MESSAGE, MESSAGE, true, true),
        (MESSAGE, 0, true, false),
        (0, MESSAGE, true, false),
        (MESSAGE, MESSAGE, false, false),
    ] {
        core.settings.current_mut().test_charter_mut(1).policy.tools = ops::Tools(charter);
        let mut caller = super::super::caller(&core, &env.limits, KEY.task).expect("agent caller");
        caller.delegation.authority.tools = ops::Tools(task);
        // Prepend a normal check to pin the refusal's exact position.
        let input = Box::new([CallCheck::Tool(ToolKind::Control), check(with_answer)]);
        let got = judge(&core, &env, KEY, &caller, input);
        if admitted {
            assert_eq!(got, None);
        } else {
            let refusal = got.expect("the charter does not offer Control");
            assert_eq!(refusal.check_position, 1);
            assert_eq!(refusal.detail, AdmissionDetail::Tool(ToolFamily::Control));
            assert_eq!(
                refusal.refused.why,
                ops::Why::Denied { answer: authority::Answer::Refuse, findings: Box::new([authority::Finding::Tool]) },
            );
        }
    }
}

#[test]
fn a_charter_tool_uses_ordinary_judgement_with_control_or_another_executor() {
    let (mut core, limits) = query_fixture();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut caller = super::super::caller(&core, &env.limits, KEY.task).expect("agent caller");
    let ordinary = judge(&core, &env, KEY, &caller, Box::new([CallCheck::Tool(ToolKind::Control)]));
    assert!(ordinary.is_none(), "the fixture's ordinary Control is allowed");
    core.settings.current_mut().test_charter_mut(1).policy.tools = ops::Tools(CONTROL);
    assert_eq!(judge(&core, &env, KEY, &caller, Box::new([check(false)])), ordinary);
    core.settings.current_mut().test_charter_mut(1).policy.tools = ops::Tools(0);
    // These are facts consumed by the charter guard, independent of how each executor enters the fence.
    for executor in [
        ops::Executor::Agent { charter: 2 },
        ops::Executor::Person(ops::PersonAddress::Person(1)),
        ops::Executor::Procedure { connector: u16::MAX, code: 2 },
    ] {
        caller.context.executor = executor;
        assert_eq!(judge(&core, &env, KEY, &caller, Box::new([check(true)])), ordinary, "{executor:?}");
    }
}
