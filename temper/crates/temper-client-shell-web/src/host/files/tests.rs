use super::*;
use crate::host::{Host, Report};
use jig_client_shell_web::adapter::Asked;
use skein_lib::{Time, Wall};
use temper_client_domain::Request;

fn host() -> Host {
    Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, temper_client_view::sign_in::Ways::NONE)
}

#[test]
fn given_files_keep_order_read_outcomes_and_more() {
    const PAST_SIZE: u64 = 5_000_000_000;
    fn batch() -> Box<[File]> {
        Box::new([
            File {
                name: b"a.png".as_slice().into(),
                kind: b"image/png".as_slice().into(),
                size: 3,
                read: Read::Whole([0, 1, 255].as_slice().into()),
            },
            File { name: b"b".as_slice().into(), kind: Box::default(), size: PAST_SIZE, read: Read::Past },
            File { name: b"c".as_slice().into(), kind: Box::default(), size: 9, read: Read::Unread },
        ])
    }
    let report = files::Report::Picked { token: 7, files: batch(), more: 3 };
    let Some(Event::Files { files, more }) = FileReport::Given(report).event() else {
        panic!("a picked batch must become Files");
    };
    assert_eq!(more, 3);
    let [Given::Whole { name: whole, bytes }, Given::Past { name: past, size }, Given::Unread { name: unread }] =
        files.as_slice()
    else {
        panic!("the three read outcomes must be kept in the order reported");
    };
    assert_eq!(whole.as_ref(), b"a.png");
    assert_eq!(bytes.as_ref(), &[0, 1, 255]);
    assert_eq!(past.as_ref(), b"b");
    assert_eq!(*size, PAST_SIZE);
    assert_eq!(unread.as_ref(), b"c");
    for report in
        [files::Report::Dropped { files: batch(), more: 0 }, files::Report::Pasted { files: batch(), more: 1 }]
    {
        assert!(
            FileReport::Given(report).event().is_none(),
            "a file dropped or pasted on the page must not reach the root while no page draws the composer's files"
        );
    }
}

#[test]
fn a_refused_pick_gives_no_root_event() {
    assert!(FileReport::Given(files::Report::Refused { token: 7 }).event().is_none());
}

#[test]
fn pick_is_carried_in_its_report_before_transport() {
    let mut host = host();
    // The view does not draw Attach yet; stand in for the root's requests on its press.
    host.out.push(Request::Client { request: jig_client::Request::CloseStream });
    host.out.push(Request::Pick { files: 2, bytes: 301 });
    let mut picked = Vec::new();
    let duties = host.report(Report::Start).carry_files(
        |bound| picked.push(bound),
        |_, _| panic!("no download was requested"),
        |_| panic!("the picker reports through its own inbox"),
    );
    assert_eq!(picked, [Bound { files: 2, bytes: 301 }], "carry the requested pick before transporting the duties");
    assert!(matches!(duties.asked.as_slice(), [Asked::CloseStream]));
    assert!(host.report(Report::Start).files.is_empty(), "the next turn does not repeat the pick");
}

#[test]
fn download_is_handed_back_to_its_task_and_number_after_the_click() {
    let mut host = host();
    let name = b"notes.txt";
    let bytes = b"\x00\xffnotes\n";
    host.out.push(Request::Save { task: 71, number: 12, name: name.as_slice().into(), bytes: bytes.as_slice().into() });
    let handed = std::cell::Cell::new(false);
    let mut reports = Vec::new();
    let duties = host.report(Report::Start).carry_files(
        |_| panic!("no pick was requested"),
        |actual_name, actual_bytes| {
            assert_eq!(actual_name, name);
            assert_eq!(actual_bytes, bytes);
            assert!(!handed.replace(true), "download once");
        },
        |report| {
            assert!(handed.get(), "answer only after handing the download to the browser");
            reports.push(report);
        },
    );
    assert!(duties.asked.is_empty(), "a download is not a transport request");
    assert_eq!(reports.len(), 1);
    for report in reports {
        assert!(matches!(report.event(), Some(Event::Saved { task: 71, number: 12, saved: Saved::Handed })));
    }
}
