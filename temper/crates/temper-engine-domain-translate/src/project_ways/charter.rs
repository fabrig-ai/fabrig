//! A charter card reads its order and wake policy (temper/docs/design/client/pages/chat/conversation.md, 3).
use super::{ProjectFacts, fact, forge, inputs, not_drawn, ways};
use alloc::boxed::Box;
use skein_lib::{Decimal, bytes};

/// Draw the charter's capabilities, models and wake policy.
#[must_use]
pub fn charter_card(
    facts: &ProjectFacts,
    forge: &forge::Domain,
    connector: u16,
    project: u32,
    kind: jig_domain_core_vocabulary::people::Kind,
    number: u32,
) -> ways::View {
    let Some(charter) = super::agents::charter(facts, number) else {
        return not_drawn(&[b"no charter ", Decimal::of(u64::from(number)).as_bytes(), b"."]);
    };
    let inputs = inputs(facts, forge, connector, project, kind, &[], None, None);
    let path = ways::derive(&inputs);
    let mut name = bytes::concat(&[b"charter ", Decimal::of(u64::from(number)).as_bytes()]);
    for stop in &path.stops {
        let named = match stop.opens {
            ways::Opens::Charter(charter) => charter == number,
            ways::Opens::Gate { .. } => stop.step == ways::Step::Review && inputs.reviewer == number,
            ways::Opens::Nothing
            | ways::Opens::Recipe(_)
            | ways::Opens::Rule { .. }
            | ways::Opens::Tier(_)
            | ways::Opens::Queue
            | ways::Opens::Turn => false,
        };
        if named {
            name.clone_from(&stop.card.name);
            break;
        }
    }
    ways::View::Charter {
        charter: number,
        card: ways::Card {
            who: b"an agent".as_slice().into(),
            name,
            facts: Box::new([
                fact(b"Models", &models(facts, charter)),
                fact(
                    b"Can",
                    ways::can(
                        charter.workspace.inspect,
                        charter.workspace.modify,
                        charter.workspace.shell,
                        charter.agents,
                        charter.workspace.tools.0 & jig_domain_core::ToolFamilies::JIG.settings != 0,
                    ),
                ),
                fact(b"Wakes", &wakes(charter.wake)),
                ways::Fact {
                    label: b"Asked to".as_slice().into(),
                    value: ways::first_sentence(&charter.instructions.bytes, ways::ASKED),
                },
            ]),
        },
    }
}

fn models(facts: &ProjectFacts, charter: &jig_domain_core::reads::CharterFacts) -> Box<[u8]> {
    let mut words = Box::from(b"".as_slice());
    for model in core::iter::once(&charter.model).chain(charter.alternatives.iter()) {
        let mut name = &model.name;
        for row in &facts.models {
            if row.model.name == model.name
                && let Some(shown) = &row.shown
            {
                name = shown;
            }
        }
        words = bytes::concat(&[&words, if words.is_empty() { b"" } else { b", " }, name]);
        if let Some(effort) = model.default_effort() {
            words = bytes::concat(&[&words, " · ".as_bytes(), effort]);
        }
    }
    if charter.rest {
        words = bytes::concat(&[&words, b", then the rest"]);
    }
    words
}

fn wakes(policy: jig_domain_core_vocabulary::tasks::WakePolicy) -> Box<[u8]> {
    use jig_domain_core_vocabulary::tasks::ResultsWake;
    if policy == jig_domain_core_vocabulary::tasks::WakePolicy::DEFAULT {
        return b"at once on words, results, failures and questions".as_slice().into();
    }
    let mut words = bytes::concat(&[
        b"words: ",
        &wake_rule(policy.words),
        b"; notices: ",
        &wake_rule(policy.notices),
        b"; news: ",
        &wake_rule(policy.news),
    ]);
    let results = match policy.results {
        ResultsWake::Never => b"never".as_slice(),
        ResultsWake::Each => b"each".as_slice(),
        ResultsWake::LastOrFailure => b"last or failure".as_slice(),
    };
    words = bytes::concat(&[&words, b"; results: ", results]);
    for (name, enabled) in [
        (b"questions".as_slice(), policy.questions),
        (b"answers".as_slice(), policy.answers),
        (b"timers".as_slice(), policy.timers),
    ] {
        words = bytes::concat(&[&words, b"; ", name, if enabled { b": at once" } else { b": never" }]);
    }
    words
}

fn wake_rule(rule: jig_domain_core_vocabulary::tasks::WakeRule) -> Box<[u8]> {
    use jig_domain_core_vocabulary::tasks::WakeRule;
    match rule {
        WakeRule::Never => b"never".as_slice().into(),
        WakeRule::Immediate => b"at once".as_slice().into(),
        WakeRule::Batch { count, age } => bytes::concat(&[
            b"batch ",
            Decimal::of(u64::from(count)).as_bytes(),
            b" or after ",
            Decimal::of(age.as_nanos()).as_bytes(),
            b" ns",
        ]),
        WakeRule::Paced { span } => bytes::concat(&[b"paced every ", Decimal::of(span.as_nanos()).as_bytes(), b" ns"]),
    }
}
