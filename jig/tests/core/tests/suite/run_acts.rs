//! The two entrances of a run's act (jig/docs/design/domain/operations.md, 1 and 3).
use crate::settings_support::{proposing_run, read, run_charter};
use jig_core_world::{
    fixtures,
    world::{Setup, World},
};
use jig_domain_contract::ops::{
    MessageKind, Op, Proposed,
    party::{Proposer, Seen},
};
use jig_domain_core::{CallPart, Carrying, documents, reads, settings};
use skein_lib::{ReplyTo, Token};

const COMPLETION: u32 = 7;
const REPLY: Token = Token::new(8807);
const WORDS: &[u8] = b"check the result";

fn message_world() -> (World, u64) {
    let mut world = World::new(Setup::default());
    world.hold_procedures = true;
    world.delegate();
    let task = world.procedure.expect("delegated child");
    (world, task)
}

#[test]
fn decoded_and_translated_run_acts_decide_alike_and_replay() {
    let (mut host, target) = message_world();
    let input = format!(r#"{{"target":{target},"form":"words","words":"check the result"}}"#);
    host.tool_call_at(COMPLETION, b"message", input.as_bytes(), true);
    let key = host.call_key(COMPLETION);
    let first = host.domain.core().call_record(key).expect("decoded act's call record");
    assert!(matches!(first.part, CallPart::Sent { .. }));
    let sent = host.host_answers.last().expect("host answer").1.clone();

    let (mut root, other_target) = message_world();
    assert_eq!((root.call_key(COMPLETION), other_target), (key, target));
    let op = Op::Message { task: target, kind: MessageKind::Words, words: WORDS.into() };
    root.send(root.run_act(key, ReplyTo::new(REPLY), op, None));
    assert_eq!(root.answers.last(), Some(&(REPLY, key, first.part.clone())));
    let translated = root.domain.core().call_record(key).expect("translated act's call record");
    assert_eq!(translated.part, first.part);
    assert_eq!(fixtures::live_row(&host, target).inbox, fixtures::live_row(&root, target).inbox);
    assert_eq!(fixtures::live_row(&root, target).inbox.last().expect("delivered words").words.as_ref(), WORDS);

    let applied = host.store.applied;
    let answers = host.host_answers.len();
    host.tool_call_at(COMPLETION, b"message", input.as_bytes(), true);
    assert_eq!(host.host_answers.len(), answers + 1, "the same call was answered again");
    assert_eq!(host.host_answers.last().expect("replayed answer").1, sent);
    assert_eq!(host.store.applied, applied, "replay did not decide a second message");
    assert_eq!(host.domain.core().call_record(key), Some(first));
}

#[test]
fn a_run_act_the_table_does_not_offer_keeps_no_call_record() {
    let (mut world, target) = message_world();
    let key = world.call_key(COMPLETION);
    let applied = world.store.applied;
    world.send(world.run_act(key, ReplyTo::new(REPLY), Op::Seen { seen: Seen::Results { through: target } }, None));
    assert_eq!(world.answers.last(), Some(&(REPLY, key, CallPart::Unavailable)));
    assert_eq!(world.store.applied, applied);
    assert_eq!(world.domain.core().call_record(key), None);

    // An offered operation under the same key can still make a decision.
    let op = Op::Message { task: target, kind: MessageKind::Words, words: WORDS.into() };
    world.send(world.run_act(key, ReplyTo::new(REPLY), op, None));
    assert!(matches!(world.answers.last(), Some((REPLY, found, CallPart::Sent { .. })) if *found == key));
}

#[test]
fn a_run_act_carries_and_proposes_the_named_settings_set() {
    let (mut world, signed, task) = proposing_run(true);
    let item = run_charter(&world, WORDS);
    let settings::Edit::Set(expected) = &item.edit else { panic!("a proposed charter edit") };
    let key = world.call_key(COMPLETION);
    let (op, carrying) =
        settings::Proposed { against: 1, items: Box::new([item.clone()]), reason: WORDS.into() }.into_act_parts();
    let Op::Propose { proposed: Proposed::Settings { against: 1, digest }, .. } = &op else {
        panic!("an operation naming the settings set")
    };
    let Carrying::Proposed(set) = &carrying else { panic!("the set travels beside the operation") };
    assert_eq!(*digest, skein_lib::state_digest(set.as_ref()));
    assert_eq!(set.items.as_ref(), std::slice::from_ref(&item));
    world.send(world.run_act(key, ReplyTo::new(REPLY), op, Some(carrying)));
    let Some((REPLY, answered, CallPart::Proposed { proposal, .. })) = world.answers.last() else {
        panic!("settings proposed: {:?}", world.answers.last());
    };
    assert_eq!(*answered, key);
    let proposal = *proposal;
    let proposer = Proposer::Task(task);
    let reads::Answer::Document(document) = read(&mut world, signed, reads::Read::Proposal { proposer, proposal })
    else {
        panic!("read the run's settings proposal")
    };
    let documents::Document::Proposal(document) = *document else { panic!("proposal document") };
    assert_eq!(document.proposer, proposer);
    let documents::ProposalAction::Settings { against: 1, review: Some(review), .. } = document.action else {
        panic!("settings proposal review")
    };
    assert_eq!(review.items.len(), 1);
    let found = review.items.get(0).expect("proposed item");
    assert_eq!(found.setting, item.setting);
    assert_eq!(found.would_be.as_ref(), Some(expected));

    // Finish the live run before the restart oracle compares the pending review.
    world.end(
        jig_domain_tasks::End::Finished {
            result: jig_domain_tasks::TaskResult::Report {
                raised: Box::new([]),
                words: b"review requested".as_slice().into(),
            },
            cancel_delegates: false,
        },
        0,
    );
}
