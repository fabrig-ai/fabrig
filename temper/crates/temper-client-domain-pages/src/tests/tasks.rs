use super::fixtures::{chat, chats};
use crate::pages::tasks::kind;
use jig_client::contract as c;
use skein_lib::List;

#[test]
fn task_kind_prefers_the_live_name_to_its_binding() {
    const CHARTER: u32 = 1;
    const UNKNOWN_CHARTER: u32 = 2;
    const JOB_KIND: u32 = 4;
    let mut chip = chat::task().chip;
    let mut me = chats::me();
    me.charters = List::from_boxed(Box::new([c::MeCharter { number: CHARTER, name: Box::from(&b"planner"[..]) }]));
    let goal_scope = Some(Box::from(b"goal".as_slice()));
    let agent = |charter, scope, kind| c::ChipExecutor::Agent { charter, scope, kind };
    let cases = [
        (agent(CHARTER, goal_scope.clone(), Some(b"designer".as_slice().into())), b"designer".as_slice()),
        (agent(CHARTER, goal_scope, None), b"goal"),
        (agent(CHARTER, None, None), b"planner"),
        (agent(UNKNOWN_CHARTER, None, None), b"agent"),
        (c::ChipExecutor::Job { kind: JOB_KIND }, b"job"),
    ];
    for (executor, name) in cases {
        chip.executor = executor;
        assert_eq!(kind(&chip, Some(&me)), Some(name), "{:?}", chip.executor);
    }
}
