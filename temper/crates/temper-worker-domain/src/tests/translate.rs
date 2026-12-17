//! Every smith limit keeps its configured value and its classification.
use jig_domain_host as host;
use smith_host_domain as agent;

#[test]
fn every_smith_limit_names_a_hold_or_stays_a_model_failure() {
    use agent::{Cap, Limit};
    use host::Bound;
    let rows = [
        ("reasoning", Limit::Path(Cap::Reasoning), Some(Bound::Reasoning)),
        ("metadata", Limit::Path(Cap::Metadata), Some(Bound::Metadata)),
        ("output items", Limit::Path(Cap::OutputItems), Some(Bound::Items)),
        ("answer", Limit::Path(Cap::Answer), Some(Bound::Answer)),
        ("tools", Limit::Path(Cap::Tools), Some(Bound::Tools)),
        ("history items", Limit::Path(Cap::HistoryItems), Some(Bound::HistoryItems)),
        ("output", Limit::Path(Cap::Output), Some(Bound::Output)),
        ("history", Limit::History, Some(Bound::History)),
        ("window", Limit::Window, Some(Bound::Window)),
        ("pool", Limit::Pool { reservation: 4096 }, None),
        ("call", Limit::Call, None),
        ("message", Limit::Message, None),
        ("request", Limit::Path(Cap::Request), None),
        ("request head", Limit::Path(Cap::RequestHead), None),
        ("response head", Limit::Path(Cap::ResponseHead), None),
        ("response fields", Limit::Path(Cap::ResponseFields), None),
        ("skip", Limit::Path(Cap::Skip), None),
        ("field", Limit::Path(Cap::Field), None),
        ("retained", Limit::Path(Cap::Retained), None),
        ("tokens", Limit::Path(Cap::Tokens), None),
        ("depth", Limit::Path(Cap::Depth), None),
        ("strings", Limit::Path(Cap::Strings), None),
        ("number", Limit::Path(Cap::Number), None),
        ("error body", Limit::Path(Cap::ErrorBody), None),
        ("access token", Limit::Path(Cap::AccessToken), None),
    ];
    for (name, which, bound) in rows {
        let failure = agent::RunFailure::Model(agent::ModelFault::Completion {
            failure: agent::CompletionFailure::Limit { which, bound: 2048 },
            evidence: agent::CompletionEvidence::Response { status: Some(200) },
            model: 1,
            attempts: 1,
            report: agent::Report::none(),
        });
        let expected = match bound {
            Some(bound) => host::RunFailure::Exceeded(host::Exceeded { bound, value: 2048 }),
            None => host::RunFailure::Model,
        };
        assert_eq!(crate::translate::run_failure(&failure), expected, "{name}");
        let mut h = super::harness::Harness::new();
        let (_, source) = h.decode(Box::new([]));
        let start = super::fixtures::start(super::fixtures::RUN, &source);
        let names = crate::hand_out::model_names(&start, Box::new([b"anthropic".as_slice().into()]));
        let mut failure = failure;
        let agent::RunFailure::Model(agent::ModelFault::Completion { model, .. }) = &mut failure else {
            panic!("completion")
        };
        *model = 0;
        let result = agent::RunResult::Failed { failure };
        let crate::hand_out::Finish::Failed { failure, model } = crate::hand_out::Finish::of(&result, &names) else {
            panic!("failed")
        };
        assert_eq!(failure, expected);
        assert_eq!(model.is_some(), bound.is_none(), "only a Model failure names the call: {name}");
    }
}

#[test]
fn a_conflicted_preparation_is_permanent_with_its_resource_and_tag() {
    use crate::{checkout, wire};
    use skein_lib::Token;
    let head = [3; 32];
    let failure = crate::translate::failure(
        checkout::Failure::Conflicted { repository: 1, head: checkout::git::Commit::new(head) },
        &[7, 9],
        None,
    );
    assert_eq!(failure, wire::Preparation::Conflicted { tag: 9, head });
    let resource = Token::new(5);
    assert_eq!(
        crate::translate::preparation(failure, resource),
        host::Preparation::Permanent { resource: Some(resource) }
    );
}

#[test]
fn a_runs_checkout_spec_lets_its_repositories_be_copied_from_their_bases() {
    let spec = crate::translate::spec(7, 7, 1, super::fixtures::items(&[b"work"]));
    assert!(spec.bases);
}
