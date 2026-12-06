use crate::files::{Batch, Bound, File, Gesture, Picker, Read, Report, Source};

const BOUND: Bound = Bound { files: 2, bytes: 16 };

#[test]
fn only_files_are_taken_and_plain_text_wins_in_a_paste() {
    for (types, drop, paste) in [
        (&[][..], false, false),
        (&["Files"][..], true, true),
        (&["text/uri-list"][..], false, false),
        (&["text/plain"][..], false, false),
        (&["text/plain", "Files"][..], true, false),
        (&["Files", "text/plain"][..], true, false),
        (&["text/html", "Files"][..], true, true),
    ] {
        assert_eq!((Gesture::Drop.takes(types), Gesture::Paste.takes(types)), (drop, paste), "types {types:?}");
    }
}

fn file(name: &[u8], kind: &[u8], size: u64, read: Read) -> File {
    File { name: name.into(), kind: kind.into(), size, read }
}

#[test]
fn a_drop_reports_in_order_without_reading_past_either_bound() {
    let mut batch = Batch::new(Source::Gesture(Gesture::Drop), 3, BOUND, |index| match index {
        0 => (file(b"short.txt", b"text/plain", 5, Read::Unread), "short"),
        1 => (file(b"large", b"", 17, Read::Unread), "large"),
        _ => panic!("a file past the count bound is not even looked up"),
    });
    let (index, handle) = batch.next().expect("one read within both bounds");
    assert_eq!(handle, "short");
    batch.whole(index, 5, || b"hello".as_slice().into());
    assert_eq!(batch.next(), None, "no read past the size bound");
    assert_eq!(
        batch.report(),
        Report::Dropped {
            files: [
                file(b"short.txt", b"text/plain", 5, Read::Whole(b"hello".as_slice().into())),
                file(b"large", b"", 17, Read::Past),
            ]
            .into(),
            more: 1,
        }
    );
}

#[test]
fn a_paste_keeps_failed_reads_and_includes_a_file_at_the_bound() {
    let mut batch = Batch::new(Source::Gesture(Gesture::Paste), 2, BOUND, |index| match index {
        0 => (file(b"lost", b"", 3, Read::Unread), "failed"),
        1 => (file(b"exact", b"application/octet-stream", 16, Read::Unread), "at the bound"),
        _ => unreachable!("two files"),
    });
    let (index, handle) = batch.next().expect("first read");
    assert_eq!(handle, "failed");
    batch.whole(index, 2, || panic!("a partial buffer must not be copied"));
    let (index, handle) = batch.next().expect("the batch continues after failure");
    assert_eq!(handle, "at the bound");
    let bytes = b"abcdefghijklmnop";
    batch.whole(index, 16, || bytes.as_slice().into());
    assert_eq!(batch.next(), None);
    assert_eq!(
        batch.report(),
        Report::Pasted {
            files: [
                file(b"lost", b"", 3, Read::Unread),
                file(b"exact", b"application/octet-stream", 16, Read::Whole(bytes.as_slice().into())),
            ]
            .into(),
            more: 0,
        }
    );
}

#[test]
fn a_pick_refuses_inactive_and_busy_requests_then_cancels_only_its_open_token() {
    let picker = Picker::default();
    assert_eq!(picker.request(1, BOUND, false), Err(Report::Refused { token: 1 }));
    assert_eq!(picker.request(2, BOUND, true), Ok(()));
    assert_eq!(picker.request(3, Bound { files: 1, bytes: 1 }, true), Err(Report::Refused { token: 3 }));
    assert_eq!(picker.cancel(), Some(Report::Refused { token: 2 }));
    assert_eq!(picker.cancel(), None);
    assert_eq!(picker.request(4, BOUND, true), Ok(()));
    let pick = picker.take().expect("the chosen pick");
    assert_eq!(pick.bound, BOUND);
    assert!(picker.take().is_none(), "one terminal event takes the request");
    let mut batch = Batch::new(Source::Pick(pick.token), 1, pick.bound, |_| (file(b"empty", b"", 0, Read::Unread), ()));
    let (index, ()) = batch.next().expect("an empty file is still read");
    batch.whole(index, 0, || [].into());
    assert_eq!(
        batch.report(),
        Report::Picked { token: 4, files: [file(b"empty", b"", 0, Read::Whole([].into()))].into(), more: 0 }
    );
}
