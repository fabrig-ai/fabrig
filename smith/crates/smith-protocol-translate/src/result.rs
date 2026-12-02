//! Concrete accepted result decoding (smith/docs/design/protocol/charter.md, section 5;
//! smith/docs/design/protocol/channel.md, section 5). No state or policy is kept here.
use crate::generated::charter as mapped;
use crate::{DecodeResultError, Error, ResultPart};
use alloc::boxed::Box;
use skein_lib::{List, Reader};
use smith_charter as wire;
use smith_charter::Record;
use smith_domain::run;

/// Decode the accepted outcome body after the host channel has bounded it.
pub fn decode_declared(bytes: &[u8], limits: &wire::v5::Limits) -> Result<run::outcome::Declared, DecodeResultError> {
    let mut reader = Reader::new(bytes);
    let record = match wire::RunResult::decode(limits, &mut reader) {
        Ok(record) => record,
        Err(problem) => return Err(DecodeResultError::Record(problem)),
    };
    if record.form != wire::Form::Verdict {
        let part = if record.label.is_some() {
            Some(ResultPart::Label)
        } else if record.form == wire::Form::Change && !record.text.is_empty() {
            Some(ResultPart::Text)
        } else if !record.items.is_empty() {
            Some(ResultPart::Items)
        } else {
            None
        };
        if let Some(part) = part {
            return Err(DecodeResultError::UnexpectedPart { form: record.form, part });
        }
    }
    let fields = decode_fields(record.fields);
    let declared = match record.form {
        wire::Form::Change => run::outcome::Declared::Change(run::outcome::Change { fields }),
        wire::Form::Report => run::outcome::Declared::Report(run::outcome::Report { text: record.text, fields }),
        wire::Form::Failure => {
            run::outcome::Declared::Failure(run::outcome::DeclaredFailure { reason: record.text, fields })
        }
        wire::Form::Verdict => {
            let Some(label) = record.label else { return Err(DecodeResultError::MissingVerdictLabel) };
            let mut items = List::with_capacity(record.items.len());
            for item in record.items.into_boxed() {
                assert!(items.push(mapped::item_to_domain(item)).is_ok(), "one output per item");
            }
            run::outcome::Declared::Verdict(run::outcome::Verdict {
                name: label,
                text: record.text,
                fields,
                items: items.into_boxed(),
            })
        }
    };
    Ok(declared)
}

fn decode_fields(source: List<wire::Field>) -> Box<[run::outcome::Field]> {
    let mut fields = List::with_capacity(source.len());
    for field in source.into_boxed() {
        assert!(fields.push(mapped::field_to_domain(field)).is_ok(), "one output per field");
    }
    fields.into_boxed()
}

/// Write an accepted domain result in the current charter family.
pub fn encode_result(result: &run::outcome::Declared, limits: &wire::v5::Limits) -> Result<Box<[u8]>, Error> {
    let mut fields = List::with_capacity(limits.run_result_fields);
    let mut items = List::with_capacity(limits.run_result_items);
    let (form, label, text, values) = match result {
        run::outcome::Declared::Change(change) => (wire::Form::Change, None, &[][..], &change.fields[..]),
        run::outcome::Declared::Verdict(verdict) => {
            for item in &verdict.items {
                if item.fields.len() > skein_lib::usize_of(limits.item_fields) {
                    return Err(Error::Capacity);
                }
                let item = mapped::item_to_record(item).or(Err(Error::Capacity))?;
                if items.push(item).is_err() {
                    return Err(Error::Capacity);
                }
            }
            (wire::Form::Verdict, Some(verdict.name.clone()), &verdict.text[..], &verdict.fields[..])
        }
        run::outcome::Declared::Report(report) => (wire::Form::Report, None, &report.text[..], &report.fields[..]),
        run::outcome::Declared::Failure(failure) => {
            (wire::Form::Failure, None, &failure.reason[..], &failure.fields[..])
        }
    };
    copy_fields(values, &mut fields)?;
    let record = wire::RunResult { form, label, text: Box::from(text), fields, items };
    match record.encode(limits) {
        Ok(bytes) => Ok(bytes),
        Err(problem) => Err(Error::CharterBody(problem)),
    }
}

fn copy_fields(values: &[run::outcome::Field], target: &mut List<wire::Field>) -> Result<(), Error> {
    for field in values {
        if target.push(mapped::field_to_record(field)).is_err() {
            return Err(Error::Capacity);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::decode_declared;
    use crate::{DecodeResultError, ResultPart};
    use alloc::boxed::Box;
    use skein_codec::Reason;
    use skein_lib::List;
    use smith_charter::{CEILINGS, Form, Item, Record, RunResult, v5::paths};
    use smith_domain::run;

    #[test]
    fn an_unread_result_keeps_the_codec_problem() {
        let version = smith_charter::wire::VERSION.to_be_bytes();
        for (bytes, problem) in [
            (b"".as_slice(), paths::RUN_RESULT_VERSION.problem(Reason::Short)),
            (version.as_slice(), paths::FORM_TAG.problem(Reason::Short)),
        ] {
            assert_eq!(decode_declared(bytes, &CEILINGS), Err(DecodeResultError::Record(problem)));
        }
    }

    #[test]
    fn a_result_with_the_wrong_shape_names_its_part() {
        let mut items = List::with_capacity(CEILINGS.run_result_items);
        items.push(Item { kind: b"followup".as_slice().into(), fields: List::with_capacity(0) }).unwrap();
        for (form, label, text, items, expected) in [
            (
                Form::Change,
                None,
                b"change words".as_slice(),
                List::with_capacity(0),
                DecodeResultError::UnexpectedPart { form: Form::Change, part: ResultPart::Text },
            ),
            (
                Form::Report,
                Some(b"label".as_slice().into()),
                b"".as_slice(),
                List::with_capacity(0),
                DecodeResultError::UnexpectedPart { form: Form::Report, part: ResultPart::Label },
            ),
            (
                Form::Failure,
                None,
                b"".as_slice(),
                items,
                DecodeResultError::UnexpectedPart { form: Form::Failure, part: ResultPart::Items },
            ),
            (Form::Verdict, None, b"".as_slice(), List::with_capacity(0), DecodeResultError::MissingVerdictLabel),
        ] {
            let record = RunResult { form, label, text: text.into(), fields: List::with_capacity(0), items };
            let bytes = record.encode(&CEILINGS).expect("the codec accepts this record shape");
            assert_eq!(decode_declared(&bytes, &CEILINGS), Err(expected));
        }
    }

    #[test]
    fn a_change_and_report_decode_from_the_agent_result_body() {
        let change = run::outcome::Declared::Change(run::outcome::Change {
            fields: Box::from([run::outcome::Field {
                name: Box::from(&b"title"[..]),
                value: Box::from(&b"Commit"[..]),
            }]),
        });
        let bytes = crate::encode_result(&change, &CEILINGS).expect("change bytes");
        assert_eq!(decode_declared(&bytes, &CEILINGS), Ok(change));
        let report = run::outcome::Declared::Report(run::outcome::Report {
            text: Box::from(&b"finished"[..]),
            fields: Box::new([]),
        });
        let bytes = crate::encode_result(&report, &CEILINGS).expect("report bytes");
        assert_eq!(decode_declared(&bytes, &CEILINGS), Ok(report));
    }
}
