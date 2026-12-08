//! Task show's copy and documents holding lines (temper/docs/design/domain/copies/holdings.md, 7).
use crate::readout::{copy_text, documents_text};
use settings_form::Text;
use skein_lib::List;
use temper_client_protocol_wire::v1 as w;

#[test]
fn task_show_names_live_copy_and_documents_holdings() {
    let mut copy = w::CopyAnswer {
        branch: b"copy".as_slice().into(),
        head: [0; 32],
        base: [0; 32],
        saved: None,
        conflicts: List::uncapped(),
        offer: None,
        change: Some(w::CopyChange { task: 41, state: b"Waiting".as_slice().into(), applying_repair: None }),
        asks: List::uncapped(),
        state: w::CopyState::Pairing,
        exits: List::uncapped(),
        offers: List::uncapped(),
        started: List::uncapped(),
        attended: true,
        sent_files: List::with_capacity(0),
        handed_files: List::with_capacity(0),
        repair_holding: Some(w::FindingHeld {
            task: 12,
            generation: 1,
            since: 10,
            state: w::FindingHoldingState::Delivered,
            raised: false,
        }),
    };
    assert_copy_line(&copy, b"holding: repair of change 41, generation 1, unheard since 10");
    copy.repair_holding.as_mut().expect("repair holding").state =
        w::FindingHoldingState::Heard(w::FindingHeard { attempt: 3, at: 20 });
    assert_copy_line(&copy, b"holding: repair of change 41, generation 1, owed: heard by attempt 3 at 20");

    let mut documents = w::DocumentsSummary {
        reference: b"refs/temper/documents".as_slice().into(),
        head: None,
        saved: None,
        unsaved_holding: Some(w::FindingHeld {
            task: 12,
            generation: 2,
            since: 10,
            state: w::FindingHoldingState::Blocked,
            raised: true,
        }),
    };
    assert_documents_line(
        &documents,
        b"holding: unsaved documents, generation 2, blocked since 10, raised: not heard in six hours",
    );
    let held = documents.unsaved_holding.as_mut().expect("unsaved holding");
    held.state = w::FindingHoldingState::Deferred(w::FindingDeferred {
        until: w::FindingDeferUntil::Task(w::FindingTaskCondition { task: 42 }),
        words: b"waiting for the review".as_slice().into(),
    });
    held.raised = false;
    assert_documents_line(
        &documents,
        b"holding: unsaved documents, generation 2, deferred until task 42 ends, because waiting for the review",
    );
}

fn assert_copy_line(copy: &w::CopyAnswer, expected: &[u8]) {
    let mut measure = Text::bounded(1024, 0);
    copy_text(copy, &mut measure);
    let mut out = measure.writing(1024, 0);
    copy_text(copy, &mut out);
    assert_holding_line(out, expected);
}

fn assert_documents_line(documents: &w::DocumentsSummary, expected: &[u8]) {
    let mut measure = Text::bounded(1024, 0);
    documents_text(Some(documents), &mut measure);
    let mut out = measure.writing(1024, 0);
    documents_text(Some(documents), &mut out);
    assert_holding_line(out, expected);
}

fn assert_holding_line(out: Text, expected: &[u8]) {
    let words = out.finish();
    let mut remaining = words.as_ref();
    let mut holding = None;
    while let Some(end) = skein_lib::bytes::find(remaining, b"\n") {
        let (line, rest) = remaining.split_at_checked(end).expect("located line end");
        remaining = rest.strip_prefix(b"\n").expect("line end");
        if line.starts_with(b"holding: ") {
            assert!(holding.replace(line).is_none(), "one holding line in this section");
        }
    }
    assert_eq!(holding, Some(expected));
}
