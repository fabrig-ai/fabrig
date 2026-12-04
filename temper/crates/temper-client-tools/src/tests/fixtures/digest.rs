//! Common supplied rows for page/window comparisons.
use super::*;
/// Below the window bound, no row should be omitted; smaller misses its edge.
pub(crate) const SHORT_WINDOW: u32 = crate::limits::ROWS - 1;
/// A full window distinguishes its last row from a supplied row beyond the bound.
pub(crate) const FULL_WINDOW: u32 = crate::limits::ROWS;
/// One extra supplied row must set more without entering the hashed rows.
pub(crate) const OVER_WINDOW: u32 = crate::limits::ROWS + 1;
/// Each pair includes every nibble value, checking fixed width and lower case.
pub(crate) const DIGEST_BYTES: [u8; 8] = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
pub(crate) fn tasks_first_window(rows: u32, more: bool) -> (c::TaskPage, c::Tasks) {
    let mut live = List::with_capacity(rows);
    let mut supplied = task_line();
    supplied.chip.phase = c::Phase::Preparing;
    supplied.chip.details.phase = c::ChipPhase::Active(c::RunStage::Preparing);
    for index in 0..rows {
        let mut row = supplied.clone();
        row.chip.task = TASK.checked_add(u64::from(index)).expect("bounded task identity");
        live.push(row).expect("bounded rows");
    }
    let page = c::TaskPage {
        ended_mark: 0,
        live: live.clone(),
        live_after: if more { Some(cursor()) } else { None },
        ended: c::EndedGroup::None,
    };
    (page, c::Tasks { live_tail: None, rows: live, more, ended_mark: 0 })
}
pub(crate) fn json_without_digest(bytes: &[u8]) -> Box<[u8]> {
    let at = skein_lib::bytes::find(bytes, b",\"digest\":").expect("digest last");
    let mut out = skein_lib::Writer::new(at.checked_add(b"}".len()).expect("bounded JSON"));
    out.put(bytes.get(..at).expect("subject fields")).expect("measured fields");
    out.put(b"}").expect("closing object");
    out.finish()
}
pub(crate) fn printed_digest(bytes: &[u8]) -> [u8; 16] {
    let marker = b",\"digest\":\"";
    let mut at = None;
    for (index, window) in bytes.windows(marker.len()).enumerate().rev() {
        if window == marker {
            at = Some(index);
            break;
        }
    }
    let start = at.expect("printed digest").checked_add(marker.len()).expect("bounded JSON");
    let end = start.checked_add(16).expect("bounded digest");
    let digest: [u8; 16] = bytes.get(start..end).expect("printed digest digits").try_into().expect("sixteen digits");
    for digit in digest {
        assert!(digit.is_ascii_digit() || (b'a'..=b'f').contains(&digit), "lowercase hex digit");
    }
    assert_eq!(bytes.get(end..).expect("digest closure"), b"\"}", "digest is last");
    digest
}

pub(crate) fn limits() -> crate::jig::Limits {
    crate::limits::tools()
}

/// Two update rows leave one outside a 31-needs first window; one misses truncation.
pub(crate) const WINDOW_UPDATES: u32 = 2;
/// The next opaque cursor must differ without changing whether more rows follow.
pub(crate) const OTHER_CURSOR: &[u8] = &[0x33, 0x44];
pub(crate) fn inbox_first_window(total: u32) -> (c::InboxPage, c::Inbox) {
    let needs = total.checked_sub(WINDOW_UPDATES).expect("window includes both groups");
    let watched = inbox_window(needs, WINDOW_UPDATES, false);
    let page = jig_client::contract::InboxPage {
        rows: {
            let mut rows = watched.needs.clone();
            for row in &watched.updates {
                rows.push(row.clone()).unwrap();
            }
            rows
        },
        before: None,
        after: if watched.next.is_some() { Some(cursor()) } else { None },
        cut: false,
        selection: None,
    };
    (page, watched)
}
/// The fake engine's first window, independently of the read's group pages.
pub(crate) fn inbox_window(needs: u32, updates: u32, more: bool) -> c::Inbox {
    let c::ReadResult::Value(c::ReadValue::Inbox(needs_page)) = inbox_rows(c::InboxReadGroup::Needs, needs, false)
    else {
        panic!("needs page")
    };
    let c::ReadResult::Value(c::ReadValue::Inbox(updates_page)) = inbox_rows(c::InboxReadGroup::Updates, updates, more)
    else {
        panic!("updates page")
    };
    let mut rows = List::with_capacity(crate::limits::ROWS);
    for row in needs_page
        .rows
        .as_slice()
        .iter()
        .chain(updates_page.rows.as_slice())
        .take(usize::try_from(crate::limits::ROWS).expect("window bound"))
    {
        rows.push(row.clone()).expect("bounded first window");
    }
    {
        let counts = c::Needs { questions: needs, proposals: 0, escalations: 0, person_tasks: 0, words: 0 };
        crate::tests::documents::inbox(
            rows,
            counts
                .questions
                .saturating_add(counts.proposals)
                .saturating_add(counts.escalations)
                .saturating_add(counts.person_tasks),
            c::Count { value: updates, limited: false },
            0,
            more || needs.checked_add(updates).expect("two pages") > crate::limits::ROWS,
        )
    }
}
pub(crate) fn inbox_watch() -> client::Watchable {
    client::Watchable::Jig(c::Subject::Inbox {
        window: crate::limits::ROWS,
        project: None,
        parts: List::with_capacity(0),
    })
}
/// Print a first inbox page while preserving its real group continuations.
pub(crate) fn inbox_json_answer(needs: u32, updates: u32, more: bool) -> crate::jig::Printed {
    let argv = extended(INBOX_CALL, &["--json"]);
    let (mut root, call) = read_call(argv.as_slice());
    root.serve(call, inbox_rows(c::InboxReadGroup::Needs, needs, false));
    root.serve(call, inbox_rows(c::InboxReadGroup::Updates, updates, more));
    root.deliver_subject(&inbox_watch(), c::Delivery::Inbox(Box::new(inbox_window(needs, updates, more))));
    root.answer(call).expect("inbox answered")
}

/// Different clocks make an accidental environment-dependent hash observable.
pub(crate) const OTHER_CLOCK: u64 = 17;
/// Another live me changes the text's identity lookup, while task facts stay fixed.
pub(crate) const DIGEST_OTHER_PARTY: u64 = PARTY + 1;
/// A composite task has exactly these three independently watchable subjects.
pub(crate) const SUBJECT_PARTS: usize = 3;
pub(crate) fn subject_json(part: &crate::jig::render::Part<'_>) -> Box<[u8]> {
    let limits = limits();
    let bounds = skein_json::writer::Limits { depth: JSON_DEPTH, length: crate::limits::TEXT };
    let mut measure = skein_json::writer::Encoder::measure(&bounds);
    crate::jig::render::document::subjects::encode(part, &limits, true, &mut measure);
    let mut out = skein_json::writer::Encoder::write(measure.measured().expect("subject fits"), &bounds);
    crate::jig::render::document::subjects::encode(part, &limits, true, &mut out);
    out.finish()
}
/// The shipped renderer uses this nesting ceiling; less could reject owner chips.
const JSON_DEPTH: u32 = 32;
pub(crate) fn task_under(party: u64, clock: u64) -> crate::jig::Printed {
    let mut root = signed_in(party);
    root.now = Time::from_nanos(clock);
    root.wall = Wall::from_nanos(clock);
    let call = root.submit(TASK_JSON_CALL);
    root.serve(call, task_result(goal(TASK, waiting_on_me())));
    root.answer(call).expect("task answered")
}
pub(crate) fn non_subject_reads() -> [(List<&'static str>, c::ReadResult); NON_SUBJECT_READS] {
    [
        (extended(INBOX_CALL, &["--project", "shop"]), inbox_page(true)),
        (extended(INBOX_CALL, &["--kind", "questions"]), inbox_page(true)),
        (extended(INBOX_CALL, &["--root", TASK_CALL[2]]), inbox_page(true)),
        (extended(INBOX_CALL, &["--after", "001122"]), inbox_page(true)),
        (extended(TASKS_CALL, &["--after", "1122"]), task_page_with_cursor()),
        (extended(TASKS_CALL, &["--ended"]), ended_page()),
        (extended(ACTIVITY_CALL, &[]), activity_too_large()),
        (extended(TURN_CALL, &[]), turn_call(None)),
    ]
}
/// Four inbox flags, two tasks exclusions, activity and turn cover non-subject reads.
const NON_SUBJECT_READS: usize = 8;
pub(crate) const WATCH_QUERY_FILTERS: &[&[&str]] =
    &[&["--label", "chat"], &["--tracked"], &["--mine"], &["--order", "activity"]];
pub(crate) fn owner_first_window(rows: u32, more: bool) -> (c::InboxPage, c::Inbox) {
    let mut entries = List::with_capacity(rows);
    for index in 0..rows {
        let task = TASK.checked_add(u64::from(index)).expect("fixture identity");
        let object = c::InboxObject::Question { message: u64::from(index) };
        entries
            .push(c::InboxEntry {
                parts: List::with_capacity(0),
                card: None,
                projects: List::with_capacity(0),
                reply: None,
                task: c::TaskLink::Stored { number: task, status: None },
                project: Some(PROJECT),
                object,
                activity: None,
                at: Some(Wall::EPOCH),
                bound: None,
                unread: Some(false),
                cursor: c::InboxCursor::Inbox { task, object, at: Some(Wall::EPOCH) },
            })
            .expect("bounded owner rows");
    }
    let page = c::InboxPage {
        rows: entries.clone(),
        after: if more { Some(cursor()) } else { None },
        before: None,
        cut: false,
        selection: None,
    };
    let client::Latest::Jig(c::Delivery::Inbox(mut watched)) = owner_inbox_counts(ONE_NEED, ONE_NEED) else {
        panic!("owner inbox fixture")
    };
    if more {
        watched.next = Some(c::InboxCursor::Number { number: TASK });
    }
    watched.needs = entries;
    (page, *watched)
}
/// Two revisions of one escalation share a card address but have distinct raw identities.
pub(crate) const ROW_REVISION: u64 = 1;
pub(crate) const OTHER_ROW_REVISION: u64 = ROW_REVISION + 1;

/// Allowed, proposed, refused and bounded are distinct supplied admission documents.
pub(crate) const NO_TOOL_CASES: u32 = 4;
pub(crate) const WINDOW_CASES: &[(u32, bool, u32, &[u8])] = &[
    (SHORT_WINDOW, false, SHORT_WINDOW, b"\"more\":false"),
    (FULL_WINDOW, false, FULL_WINDOW, b"\"more\":false"),
    (FULL_WINDOW, true, FULL_WINDOW, b"\"more\":true"),
    (OVER_WINDOW, false, FULL_WINDOW, b"\"more\":true"),
];
pub(crate) fn occurrences(bytes: &[u8], needle: &[u8]) -> usize {
    let mut count = 0usize;
    for window in bytes.windows(needle.len()) {
        if window == needle {
            count = count.checked_add(1).expect("bounded byte occurrences");
        }
    }
    count
}
