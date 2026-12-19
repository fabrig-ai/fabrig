//! A change call's producer and model choices, judged by the caller's authority and the charters' offers.
use super::{change_choice_world, choice};
use crate::route::forge_route::tasks;
use skein_lib::List;
use temper_engine_domain_boundary::{ChangeCall, ChangeLlm};
use temper_engine_domain_procedures::{
    change::ChangeRefused,
    recipe_terms::{Binding, tool_values},
};
use temper_protocol_ways::{CatchUp, Into, Questions, ResolvedLanding, WayChange};

const CHAT: u32 = 1;
const PRODUCER: u32 = 6;
const REVIEW: u32 = 4;

fn recipe() -> WayChange {
    WayChange {
        into: Into::Parent,
        producer: None,
        producer_recipe: None,
        handed: false,
        producer_llm: None,
        producer_doing: None,
        questions: Questions::Up,
        landing: ResolvedLanding { ci: false, up_to_date: false, approvals: Box::new([]) },
        gates: Box::new([]),
        rules: Box::new([]),
        priority: None,
        share: None,
        catch_up: CatchUp::WhenNeeded,
    }
}

/// What a change call's choices come to: those kept and the notices of those dropped, or the refusal.
#[derive(Debug, PartialEq, Eq)]
enum Judged {
    Kept { llm: Box<ChangeLlm>, notices: Box<[Box<[u8]>]> },
    Refused(tasks::Refusal),
}

/// Judge a call for a caller that may delegate to the charters `delegable` names.
fn judged(producer: Option<u32>, llm: ChangeLlm, delegable: &[u32]) -> Judged {
    let (mut domain, _env, mut context) = change_choice_world();
    let facts = crate::tests::settings_facts(&domain);
    domain.work_settings.revision(&facts);
    let mut kinds = List::uncapped();
    for kind in &context.authority.delegation.kinds {
        if let tasks::AuthorityExecutor::Charter(number) = kind
            && !delegable.contains(number)
        {
            continue;
        }
        kinds.push(*kind).expect("an unbounded list");
    }
    context.authority.delegation.kinds = kinds.into_boxed();
    let mut change = ChangeCall::words(b"Small fix".as_slice().into(), None);
    change.producer = producer;
    change.llm = llm;
    let mut ignored = List::uncapped();
    let binding = Binding { project: 1, way: b"way", revision: 1 };
    match tool_values(
        &domain.forge,
        &domain.work_settings,
        &domain.models,
        binding,
        &context,
        &change,
        &mut recipe(),
        &mut ignored,
    ) {
        Ok(llm) => Judged::Kept { llm: Box::new(llm), notices: ignored.into_boxed() },
        Err(ChangeRefused::Refusal(why)) => Judged::Refused(why),
        Err(ChangeRefused::Words(words)) => panic!("refused in words: {words:?}"),
    }
}

fn notice(role: &[u8], model: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::concat(&[
        b"Ignored ",
        role,
        b" llm: model ",
        model,
        b" is not offered by its charter or authority.",
    ])
}

fn kept(llm: ChangeLlm, notices: Box<[Box<[u8]>]>) -> Judged {
    Judged::Kept { llm: Box::new(llm), notices }
}

#[test]
fn a_change_calls_producer_and_model_choices_are_kept_dropped_or_refused() {
    // The models are the catalogue's numbers: the chat's 0, the producer charter's 1, the review charter's 2.
    let both = ChangeLlm { producer: Some(choice(1, None)), review: Some(choice(2, None)) };
    let all = [CHAT, PRODUCER, REVIEW];
    let rows = [
        // The charter offers its model: both choices are kept and nothing is said.
        (Some(PRODUCER), both.clone(), &all[..], kept(both.clone(), Box::new([]))),
        // A producer choice its charter does not offer is dropped with its notice; the review's is kept.
        (
            Some(CHAT),
            both.clone(),
            &all[..],
            kept(
                ChangeLlm { producer: None, review: both.review.clone() },
                Box::new([notice(b"producer", b"producer")]),
            ),
        ),
        (
            Some(PRODUCER),
            ChangeLlm { producer: both.producer.clone(), review: Some(choice(0, None)) },
            &all[..],
            kept(
                ChangeLlm { producer: both.producer.clone(), review: None },
                Box::new([notice(b"review", b"scripted")]),
            ),
        ),
        // A producer charter the caller may not delegate to, or none offered, is refused whole.
        (Some(PRODUCER), both.clone(), &[CHAT, REVIEW][..], Judged::Refused(tasks::Refusal::Executor)),
        (Some(9), both.clone(), &all[..], Judged::Refused(tasks::Refusal::Executor)),
        (None, ChangeLlm::default(), &[CHAT, REVIEW][..], kept(ChangeLlm::default(), Box::new([]))),
    ];
    for (producer, llm, delegable, expected) in rows {
        assert_eq!(judged(producer, llm.clone(), delegable), expected, "{producer:?} {llm:?} {delegable:?}");
    }
}
