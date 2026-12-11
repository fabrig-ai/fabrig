//! Shared fixtures (smith/docs/design/testing.md, section 7; smith/docs/design/protocol/events.md, section 1).
//! Named typed inputs shared by projection and composition tests.

#![no_std]

extern crate alloc;

use alloc::boxed::Box;
use smith_domain::llm;

/// An ordinary main completion with an empty input and a named affinity.
#[must_use]
pub fn prompt(thread: u32) -> llm::Prompt {
    llm::Prompt {
        effort: Some(b"medium".as_slice().into()),
        speed: None,
        purpose: llm::Purpose::Ordinary { guard: None },
        endpoint: llm::Endpoint(0),
        affinity: llm::Affinity { key: [0; 16], thread },
        asker: llm::Asker::Main,
        model: b"model-7".as_slice().into(),
        system: Box::new([]),
        tools: smith_domain::tools::Grants { inspect: false, modify: false, shell: false },
        namespace: smith_domain::tools::Namespace::NoWorkspace,
        served: Box::new([]),
        choice: llm::ToolChoice::Only(Box::new([])),
        messages: Box::new([]),
        max_tokens: 7,
    }
}

/// A complete scalar destination with a one-second write deadline.
#[must_use]
pub fn event_limits() -> smith_protocol_events::EventLimits {
    smith_protocol_events::EventLimits {
        sinks: sinks::small(),
        capture: smith_protocol_events::sinks::Capture::None,
        front: false,
        write_deadline: skein_lib::Duration::from_secs(1),
    }
}

/// A finite report run with declared model prices and a full input window.
#[must_use]
pub fn priced_charter() -> smith_domain::run::Charter {
    use skein_lib::Duration;
    use smith_domain::run;
    run::Charter {
        check_timeout: None,
        more: None,
        mode: run::Mode::Finite,
        conversation: false,
        reserve: run::charter::Reserve { turns: 0, time: Duration::ZERO },
        instructions: Box::default(),
        brief: run::Brief {
            sections: Box::new([run::Section { title: Box::default(), text: b"Review the change.".as_slice().into() }]),
        },
        conventions: None,
        resume: false,
        waiting: Duration::from_secs(300),
        grants: run::charter::Grants {
            contract: 1,
            wait: true,
            deliver: None,
            save: false,
            agents: false,
            host_tools: Box::default(),
            tools: run::charter::Tools { inspect: false, modify: false, shell: false },
        },
        outcome: run::outcome::OutcomeSpec {
            change: None,
            verdicts: Box::default(),
            failure: None,
            report: Some(run::outcome::TextSpec { max: 4096, fields: Box::default() }),
        },
        budget: run::Budget { turns: 512, spend: 25_000_000, time: Duration::from_secs(3600) },
        llm: run::charter::Llm {
            context_reference: None,
            effort: None,
            speed: None,
            prices: run::Prices {
                input: 1_250_000,
                cached: 125_000,
                cache_write: None,
                output: 10_000_000,
                unit: 1_000_000,
            },
            account: Some(0),
            endpoint: run::charter::Endpoint(1),
            model: b"gpt-5".as_slice().into(),
            window: 2_097_152,
            output: 65_536,
            dialect: 1,
        },
        models: Box::default(),
    }
}

/// Small destinations and a deterministic IO peer for projection tests.
pub mod sinks;
