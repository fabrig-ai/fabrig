//! The checkpoint act's framing and both terminal forms (temper/docs/design/protocol/checkpoints.md, 3).
use crate::v1 as w;
use crate::v1::Record;
use skein_lib::Reader;

// Zero-based positions in client-wire-v1.schema's Request and Outcome enums.
const CHECKPOINT_TAG: u8 = 25;
const CHECKPOINT_REFUSED_TAG: u8 = 39;

#[test]
fn checkpoints_carry_the_request_and_both_terminal_forms_at_current_version() {
    let request = w::Requesting { request: w::Request::Checkpoint };
    let [high, low] = w::VERSION.to_be_bytes();
    let request_bytes = [high, low, CHECKPOINT_TAG];
    assert_eq!(crate::requesting(&request).as_ref(), request_bytes);
    assert_eq!(crate::decode_requesting(&request_bytes, &w::CEILINGS), Some(request));
    let checkpoint =
        w::Checkpointed::decode(&w::CEILINGS, &mut Reader::new(super::fixed_value("record_checkpointed_smallest.bin")))
            .unwrap();
    let success = w::Outcome::Checkpointed(checkpoint);
    let fixed_value = super::fixed_value("enum_outcome_checkpointed_smallest.bin");
    let mut writer = skein_lib::Writer::new(fixed_value.len().checked_add(2).unwrap());
    writer.put(&[high, low]).unwrap();
    writer.put(fixed_value).unwrap();
    let success_bytes = writer.finish();
    let refused = w::Outcome::CheckpointRefused(w::CheckpointRefused { why: w::CheckpointWhy::NotOwner });
    let refused_bytes = Box::from([high, low, CHECKPOINT_REFUSED_TAG, 0]);
    for (outcome, bytes) in [(success, success_bytes), (refused, refused_bytes)] {
        let answer = w::Answer { outcome };
        assert_eq!(crate::answer(&answer).as_ref(), bytes.as_ref());
        let mut reader = Reader::new(&bytes);
        assert_eq!(w::Answer::decode(&w::CEILINGS, &mut reader), Ok(answer));
        assert!(reader.is_empty());
    }
    let [high, low] = w::VERSION.checked_sub(1).unwrap().to_be_bytes();
    assert_eq!(
        crate::decode_requesting(&[high, low, CHECKPOINT_TAG], &w::CEILINGS),
        None,
        "the previous client layout is not bridged"
    );
}
