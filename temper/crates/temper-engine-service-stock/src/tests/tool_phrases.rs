//! Stock tool coverage for chat runs (temper/docs/design/client/pages/chat/conversation.md, 1).

use jig_client::contract as c;
use skein_lib::{Duration, Wall};
use smith_domain::{llm, run::outcome, tools};
use smith_protocol_llm::{Stated, schemas_for_contract};
use temper_client_view_kit as view;
use temper_client_view_parts::shared::{Run, RunStatus};

#[test]
fn every_offered_tool_has_a_phrase() {
    let words = view::words();
    // Host declarations come from the full registry, not one charter's offer.
    for tool in &temper_engine_smith::tools(Duration::ZERO) {
        assert_phrase(&tool.name, &words);
    }

    let stated = Stated::from_tools(&smith_domain_tools_fixtures::SMALL, u32::MAX).expect("stated tool limits");
    let contract = outcome::OutcomeSpec {
        change: None,
        verdicts: Box::new([]),
        report: Some(outcome::TextSpec { max: u32::MAX, fields: Box::new([]) }),
        failure: None,
    };
    let delivery = outcome::ChangeSpec { checks_must_pass: false, fields: Box::new([]) };
    // The sub-agent offers are alternatives with the same tool name. Host tools are checked above.
    for sub_agent in [llm::Served::SubAgent, llm::Served::InspectAgent] {
        let prompt = llm::Prompt {
            purpose: llm::Purpose::Ordinary { guard: None },
            asker: llm::Asker::Main,
            endpoint: llm::Endpoint(1),
            affinity: llm::Affinity { key: [0; 16], thread: 0 },
            model: b"test".as_slice().into(),
            effort: None,
            speed: None,
            system: Box::new([]),
            tools: tools::Grants { inspect: true, modify: true, shell: true },
            namespace: tools::Namespace::One,
            served: Box::new([
                llm::Served::Finish,
                llm::Served::Deliver,
                llm::Served::Save,
                llm::Served::Wait,
                sub_agent,
            ]),
            choice: llm::ToolChoice::Auto,
            messages: Box::new([]),
            max_tokens: 16,
        };
        let smith = schemas_for_contract(&prompt, &stated, &contract, Some(&delivery), u32::MAX)
            .expect("Smith's tool inventory");
        for tool in &smith {
            assert_phrase(&tool.name, &words);
        }
    }
}

fn assert_phrase(tool: &[u8], words: &temper_client_view_parts::words::Words) {
    const INPUT: &[u8] = br#"{"address":"goals","task":3}"#;
    let c::Block::Call(call) = view::first_run::call(1, tool, INPUT, None) else { panic!("call fixture") };
    let mut run = Run::with_capacity(1);
    run.call(&call, Wall::EPOCH, None);
    let line = run.line(None, RunStatus::Ended, false, words).expect("a run with one call");
    assert_ne!(line.name.as_ref(), tool, "no phrase for {}", tool.escape_ascii());
}
