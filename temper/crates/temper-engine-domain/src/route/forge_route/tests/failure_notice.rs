//! A failed producer's hold keeps its whole account; the notice to its requester is cut to the message bound.

use super::change_start_fixture;
use crate::route::forge_route::tasks;
use jig_domain_contract::ops::Op;
use jig_domain_contract::procedures::StepEnd;
use temper_engine_domain_procedures::delegates::hold_decision;

const REASON: &[u8] = b"the repository has no search UI: it is a table-printing command-line program; no files changed";
const REQUESTER: u64 = 93;

#[test]
fn a_hold_keeps_the_whole_account_and_its_notice_is_cut_to_the_message_bound() {
    let bound = usize::try_from(tasks::HOLD_ACCOUNT_BYTES).expect("hold bound");
    let mut whole = skein_lib::bytes::zeroed(bound);
    whole.fill(b'x');
    for (at, byte) in REASON.iter().enumerate() {
        whole[at] = *byte;
    }
    for (name, account) in [("a short account", Box::<[u8]>::from(REASON)), ("an account of the hold's bound", whole)] {
        let (mut domain, mut env, mut context) = change_start_fixture();
        env.limits.tasks.message_bytes = 128;
        let message = usize::try_from(env.limits.tasks.message_bytes).expect("message bound");
        context.requester = tasks::Party::Task(REQUESTER);
        domain.forge.keep_procedure_context(context.clone());
        let step = hold_decision(&domain.forge, 0, &env, context.task, tasks::Hold::EffectFailed, account.clone());
        let StepEnd::HoldFrom { source, .. } = &step.end else { panic!("{name}: a hold") };
        let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("{name}: an account") };
        assert_eq!(words, &account, "{name}: the hold keeps the account whole");
        let [Op::Message { task, kind: tasks::MessageKind::Words, words }] = step.ops.as_ref() else {
            panic!("{name}: one notice to the requester: {:?}", step.ops)
        };
        assert_eq!(*task, REQUESTER, "{name}");
        if account.len() <= message {
            assert_eq!(words, &account, "{name}: a short account is told whole");
        } else {
            assert_eq!(words.len(), message, "{name}");
            assert!(words.starts_with(REASON), "{name}");
            assert!(words.ends_with(b"..."), "{name}");
        }
    }
}
