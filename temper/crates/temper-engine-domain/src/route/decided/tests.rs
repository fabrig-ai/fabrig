use super::{person, tasks};
use alloc::boxed::Box;
use jig_domain_contract::ops::{AncestorContext, ChatContext};
use jig_domain_core::test_access;

#[test]
fn a_chat_requested_changes_delegate_does_not_decide_for_the_chats_person() {
    let (domain, _, task) = crate::tests::live_task(None, tasks::Executor::Agent { charter: 1 });
    let mut caller = test_access::core(&domain.engine).tasks.run_context(task).expect("caller facts");
    let forge = domain.config.forge_connector;
    let change = task + 1;
    let chat = task + 2;
    caller.requester = tasks::Party::Task(change);
    caller.lineage = Box::new([AncestorContext {
        task: change,
        executor: tasks::Executor::Procedure { connector: forge, code: crate::route::forge_route::CHANGE_CODE },
        contract: caller.contract.clone(),
        requester: tasks::Party::Task(chat),
        work: None,
        flags: caller.flags,
    }]);
    caller.served_chat = Some(ChatContext { task: chat, requester: tasks::Party::Person(9) });
    assert_eq!(person(forge, &caller), None);

    caller.lineage[0].executor = tasks::Executor::Agent { charter: 1 };
    assert_eq!(person(forge, &caller), Some(9), "other delegates still use their served chat");
}
