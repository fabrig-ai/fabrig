//! Finished outcomes that temper cannot read, as words on the invalid end
//! (`temper/docs/design/protocol/llm.md`, 5). No outcome or state is kept here.
use jig_domain_core::tasks;
use skein_codec::Reason;
use skein_lib::bytes;
use smith_charter::Form;
use smith_protocol_translate::{DecodeResultError, ResultPart};
use temper_engine_smith::Problem;

pub(super) fn decode(error: DecodeResultError) -> tasks::End {
    match error {
        DecodeResultError::Record(problem) => {
            let reason: &[u8] = match problem.reason {
                Reason::Short => b"short",
                Reason::Bound => b"bound",
                Reason::Tag => b"tag",
                Reason::Bool => b"bool",
                Reason::Utf8 => b"utf8",
                Reason::Version => b"version",
                Reason::Trailing => b"trailing",
                Reason::Malformed => b"malformed",
            };
            invalid(&[b"the record does not decode at ", problem.path.name().as_bytes(), b": ", reason])
        }
        DecodeResultError::UnexpectedPart { form, part } => {
            let form: &[u8] = match form {
                Form::Change => b"change",
                Form::Report => b"report",
                Form::Failure => b"failure",
                Form::Verdict => b"verdict",
            };
            let part: &[u8] = match part {
                ResultPart::Label => b"a label",
                ResultPart::Text => b"text",
                ResultPart::Items => b"items",
            };
            invalid(&[b"a ", form, b" result carries ", part])
        }
        DecodeResultError::MissingVerdictLabel => invalid(&[b"a verdict result carries no label"]),
    }
}

pub(super) fn translate(problem: Problem) -> tasks::End {
    const PREFIX: &[u8] = b"it does not translate: ";
    match problem {
        Problem::Malformed => invalid(&[PREFIX, b"the result is malformed"]),
        Problem::TooLarge => invalid(&[PREFIX, b"the result fields are too large"]),
        Problem::Missing(b"resource") => invalid(&[PREFIX, b"the change has no settled resource"]),
        Problem::Missing(member) => invalid(&[PREFIX, member, b" is missing"]),
        Problem::Needs { kind, member } => invalid(&[PREFIX, kind, b" needs ", member]),
        Problem::Type(member) => invalid(&[PREFIX, member, b" has the wrong type"]),
        Problem::Range(member) => invalid(&[PREFIX, member, b" is out of range"]),
        Problem::BesideStart(member) => invalid(&[PREFIX, member, b" belongs in each start, not beside batch"]),
        Problem::Beside(member) => invalid(&[PREFIX, member, b" belongs in each change, not beside changes"]),
        Problem::ActMember { tool, member } => {
            invalid(&[PREFIX, tool, b": member ", &member, b" does not belong to this act"])
        }
        Problem::QuestionRoute => invalid(&[PREFIX, b"questions always go up; host call member refused: questions"]),
        Problem::UnknownTool => invalid(&[PREFIX, b"unknown tool"]),
        Problem::Unasked(kind) => invalid(&[PREFIX, kind.as_bytes(), b" is an unasked kind"]),
    }
}

fn invalid(parts: &[&[u8]]) -> tasks::End {
    let words = bytes::concat(parts);
    let words = if bytes::is_utf8(&words) { words } else { bytes::utf8_replaced(&words) };
    let bound = skein_lib::usize_of(tasks::REASON_BYTES);
    let reason = if words.len() <= bound { words } else { bytes::copy_of(bytes::utf8_prefix(&words, bound)) };
    tasks::End::FailedWithReason { class: tasks::Class::Invalid, reason }
}

#[cfg(test)]
mod tests {
    use super::{invalid, tasks};

    #[test]
    fn invalid_result_words_stop_at_a_character_boundary() {
        const TWO_BYTES: &str = "é";
        let bound = usize::try_from(tasks::REASON_BYTES).unwrap();
        let prefix = TWO_BYTES.repeat(bound / TWO_BYTES.len() - 1);
        for (tail, expected_tail) in [(TWO_BYTES, TWO_BYTES), ("界", ""), ("é!", TWO_BYTES)] {
            let end = invalid(&[prefix.as_bytes(), tail.as_bytes()]);
            assert_eq!(
                end,
                tasks::End::FailedWithReason {
                    class: tasks::Class::Invalid,
                    reason: skein_lib::bytes::concat(&[prefix.as_bytes(), expected_tail.as_bytes()]),
                }
            );
        }
    }
}
