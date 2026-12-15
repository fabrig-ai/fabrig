//! Terminal result words and raised lines (temper/docs/design/client/ctl/results.md, 1).
use super::Text;
use crate::jig::render::Parts;
use jig_client::contract as c;

pub(super) fn text(result: &c::Result, vocabulary: &dyn Parts, out: &mut Text) {
    out.put(b"result: ");
    let words = match &result.ending {
        c::Ending::Done => done(result.value.as_ref(), &result.task.executor, vocabulary, out),
        c::Ending::Task(ending) => match ending.as_ref() {
            c::ChipEnding::Done(value) => done(Some(value), &result.task.executor, vocabulary, out),
            c::ChipEnding::Failed(reason) => said(b"Failed", Some(reason.bytes()), out),
            c::ChipEnding::Cancelled { reason, .. } => said(b"Cancelled", Some(reason.bytes()), out),
        },
        c::Ending::Failed { reason } => said(b"Failed", reason_bytes(reason.as_ref()), out),
        c::Ending::Cancelled { reason, .. } => said(b"Cancelled", reason_bytes(reason.as_ref()), out),
        c::Ending::Withdrawn { reason } => said(b"Cancelled", Some(reason.bytes()), out),
        c::Ending::Deleted => ended(result.value.as_ref(), vocabulary, out),
        c::Ending::Decided { how, .. } => {
            out.put(b"Ended");
            if let Some(value) = &result.value {
                value_words(value, vocabulary, out)
            } else if let Some(how) = how {
                let mut measure = Text::measure();
                decision(how, &mut measure);
                let mut words = Text::writing_exact(measure);
                decision(how, &mut words);
                out.result_words(&words.finish());
                true
            } else {
                false
            }
        }
    };
    if !result.raised.bytes().is_empty() {
        if words {
            out.words(b"\n");
        }
        out.words(b"\n  Raised:");
        let raised = result.raised.bytes();
        let mut from = 0;
        for (at, byte) in raised.iter().chain(core::iter::once(&b'\n')).enumerate() {
            if *byte == b'\n' {
                out.words(b"\n  - ");
                out.words(raised.get(from..at).expect("line within raised text"));
                from = at.checked_add(1).expect("bounded result");
            }
        }
    }
    out.put(b"\n");
}
fn said(state: &[u8], words: Option<&[u8]>, out: &mut Text) -> bool {
    out.put(state);
    if let Some(words) = words {
        out.result_words(words);
        !words.is_empty()
    } else {
        false
    }
}
fn done(value: Option<&c::ResultValue>, executor: &c::ChipExecutor, vocabulary: &dyn Parts, out: &mut Text) -> bool {
    if let Some(c::ResultValue::Change { kind, part, words }) = value {
        vocabulary.change(*kind, part, words, out);
        !words.bytes().is_empty()
    } else {
        out.put(b"Completed");
        if let Some(c::ResultValue::Report(words)) = value
            && let c::ChipExecutor::Job { .. } = executor
            && words.bytes().is_empty()
        {
            out.result_words(b"job");
            true
        } else if let Some(value) = value {
            value_words(value, vocabulary, out)
        } else {
            false
        }
    }
}
fn ended(value: Option<&c::ResultValue>, vocabulary: &dyn Parts, out: &mut Text) -> bool {
    out.put(b"Ended");
    if let Some(value) = value { value_words(value, vocabulary, out) } else { false }
}
fn value_words(value: &c::ResultValue, vocabulary: &dyn Parts, out: &mut Text) -> bool {
    let mut measure = Text::measure();
    value_text(value, vocabulary, &mut measure);
    let mut words = Text::writing_exact(measure);
    value_text(value, vocabulary, &mut words);
    let words = words.finish();
    out.result_words(&words);
    !words.is_empty()
}
fn value_text(value: &c::ResultValue, vocabulary: &dyn Parts, out: &mut Text) {
    match value {
        c::ResultValue::Report(words)
        | c::ResultValue::Change { words, .. }
        | c::ResultValue::Failure(words)
        | c::ResultValue::Words(words) => out.put(words.bytes()),
        c::ResultValue::OwnerVerdict { verdict, words, .. } | c::ResultValue::Verdict { verdict, words, .. } => {
            out.put(b"verdict ");
            out.number(u64::from(*verdict));
            separated(words.bytes(), true, out);
        }
        c::ResultValue::Approved { state, words } => {
            out.put(state);
            if let Some(words) = words {
                separated(words.bytes(), !state.is_empty(), out);
            }
        }
        c::ResultValue::Choice { option, reason, .. } => {
            out.put(b"option ");
            out.number(u64::from(*option));
            separated(reason.bytes(), true, out);
        }
        c::ResultValue::Connector { summary, part } => {
            out.put(summary.bytes());
            if !summary.bytes().is_empty() {
                out.put(b" \xc2\xb7 ");
            }
            vocabulary.part(part, out);
        }
    }
}
fn separated(words: &[u8], prior: bool, out: &mut Text) {
    if !words.is_empty() {
        if prior {
            out.put(b" \xc2\xb7 ");
        }
        out.put(words);
    }
}
fn decision(how: &c::Decision, out: &mut Text) {
    match how {
        c::Decision::Accepted => out.put(b"accepted"),
        c::Decision::Rejected { reason } => {
            out.put(b"rejected");
            separated(reason.bytes(), true, out);
        }
        c::Decision::PassedUp => out.put(b"passed up"),
        c::Decision::Released { again } => {
            out.put(b"released");
            match again {
                Some(true) => out.put(b" \xc2\xb7 try again"),
                Some(false) => out.put(b" \xc2\xb7 do not try again"),
                None => {}
            }
        }
        c::Decision::LeftHeld { reason } => {
            out.put(b"left held");
            separated(reason.bytes(), true, out);
        }
    }
}

fn reason_bytes(reason: Option<&c::Text>) -> Option<&[u8]> {
    match reason {
        Some(reason) => Some(reason.bytes()),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jig::test_parts::Parts;
    use skein_json::writer::{Encoder, Limits};
    use skein_lib::{List, Wall};

    fn report(words: &[u8], raised: &[u8]) -> c::Result {
        let at = Wall::from_nanos(10);
        let value = c::ResultValue::Report(c::DocumentText::complete(c::Text::new(words.into(), 16).unwrap()));
        c::Result {
            task: c::Chip {
                task: 41,
                title: c::DocumentText::complete(c::Text::empty()),
                executor: c::ChipExecutor::Agent { charter: 1, scope: None, kind: None },
                phase: c::Phase::Done,
                details: Box::new(c::ChipPhaseFacts {
                    phase: c::ChipPhase::Ended,
                    details: Box::new(c::ChipDetails {
                        dependencies: List::with_capacity(0),
                        project: 1,
                        executor: c::Executor::Agent { charter: 1 },
                        phase_since: at,
                        run_since: None,
                        attempt: None,
                        retry: None,
                        wake: c::WakePolicy {
                            words: c::WakeRule::Never,
                            notices: c::WakeRule::Never,
                            news: c::WakeRule::Never,
                            results: c::ResultsWake::Never,
                            questions: false,
                            answers: false,
                            timers: false,
                        },
                        person_wait: None,
                        hold: None,
                        budget: c::Budget {
                            numbers: c::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 },
                            left: 0,
                            funder: c::Funder::Task(40),
                            deadline: None,
                        },
                        activity: 0,
                        resources: List::with_capacity(0),
                        resources_cut: false,
                        resources_observed: false,
                        procedure: None,
                        live_delegates: 0,
                        closing_connectors: None,
                        ending: None,
                        ended_at: Some(at),
                        observation: None,
                    }),
                }),
            },
            ending: c::Ending::Task(Box::new(c::ChipEnding::Done(value.clone()))),
            value: Some(value),
            raised: c::Text::new(raised.into(), 16).unwrap(),
            at: Some(at),
            details: None,
            acts: List::with_capacity(0),
        }
    }

    #[test]
    fn task_show_indents_raised_lines_after_result_words() {
        for (words, raised, expected) in [
            (
                b"Done.".as_slice(),
                b"a\nb".as_slice(),
                b"result: Completed \xc2\xb7 Done.\n\n  Raised:\n  - a\n  - b\n".as_slice(),
            ),
            (b"", b"a\nb", b"result: Completed\n  Raised:\n  - a\n  - b\n"),
            (b"Done.", b"", b"result: Completed \xc2\xb7 Done.\n"),
        ] {
            const LIMIT: u32 = 256;
            let result = report(words, raised);
            let mut measure = Text::measure();
            text(&result, &Parts, &mut measure);
            let structural = measure.structural();
            let mut measure = Text::bounded(LIMIT, structural);
            text(&result, &Parts, &mut measure);
            let mut out = measure.writing(LIMIT, structural);
            text(&result, &Parts, &mut out);
            assert_eq!(out.finish().as_ref(), expected);
        }
    }

    #[test]
    fn task_show_json_carries_raised_as_an_array_of_strings() {
        for (raised, expected) in [(b"a\nb".as_slice(), br#""raised":["a","b"]"#.as_slice()), (b"", br#""raised":[]"#)]
        {
            let limits = Limits { depth: 32, length: 4_096 };
            let result = report(b"Done.", raised);
            let mut measure = Encoder::measure(&limits);
            super::super::encode_result(&result, &mut measure, &mut super::super::Cut::whole());
            let mut out = Encoder::write(measure.measured().unwrap(), &limits);
            super::super::encode_result(&result, &mut out, &mut super::super::Cut::whole());
            assert!(skein_lib::bytes::find(&out.finish(), expected).is_some());
        }
    }
}
