//! One guarded read at a time, with no chat host, live stream or store (temper/docs/design/client/web/handed-preview.md, 1–3).
use jig_client::contract::ReadNone;
use jig_client_protocol_link::{Message, translate::reads};
use jig_client_protocol_wire::{self as j, Record as _};
use jig_client_shell_web::adapter;
use skein_lib::{Reader, Time};
use skein_ui_web::fetch::{self, Exchange};
use temper_client_domain::{
    forge::{
        self,
        files::{self, Download, Taken},
    },
    pages::chat::files::{DownloadBackoff, FILE_BYTES},
};
use temper_client_protocol_wire as wire;

#[cfg(test)]
#[path = "host_tests_handed_preview.rs"]
mod tests;
#[cfg(target_arch = "wasm32")]
pub(crate) mod web;

// One piece, its name/digest/offsets and the two enclosing records.
const ANSWER_BYTES: u32 = files::PIECE + 4096;

struct Preview {
    task: u64,
    number: u64,
    visit: Option<Visit>,
    serial: u32,
}

struct Visit {
    download: Download,
    pending: Pending,
    wait: DownloadBackoff,
}

#[derive(Clone, Copy)]
enum Pending {
    Reading(u32),
    Retry(Time),
}

// No duty can save or record a read. Only a verified projection can reach the painter.
enum Next {
    None,
    Fetch(Exchange),
    Clear { abandon: Option<u32> },
    SignedOut,
    Refused(Why),
    Show(Frame),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Past,
    Dropped,
    Unknown,
    Unavailable,
    Lost,
    Unchecked,
    NotHtml,
    Unsupported,
}

impl Why {
    fn words(self) -> &'static str {
        match self {
            Self::Past => "This file is too large to preview.",
            Self::Dropped => "This file is no longer kept.",
            Self::Unknown => "This file is not available.",
            Self::Unavailable => "The preview could not read this file.",
            Self::Lost => "The preview lost its read. Reload to try again.",
            Self::Unchecked => "The preview could not verify this file.",
            Self::NotHtml => "This file does not have an .html name.",
            Self::Unsupported => "This file is not supported static HTML in UTF-8.",
        }
    }
}

impl Preview {
    const fn new(task: u64, number: u64) -> Self {
        Self { task, number, visit: None, serial: 0 }
    }

    fn enter(&mut self) -> Next {
        assert!(self.visit.is_none(), "a new visit follows departure");
        let download = Download::numbered(self.task, self.number, Some(FILE_BYTES));
        let (exchange, pending) = ask(&mut self.serial, &download);
        self.visit = Some(Visit { download, pending, wait: DownloadBackoff::default() });
        Next::Fetch(exchange)
    }

    fn leave(&mut self) -> Next {
        let abandon = match self.visit.take().map(|visit| visit.pending) {
            Some(Pending::Reading(id)) => Some(id),
            Some(Pending::Retry(_)) | None => None,
        };
        Next::Clear { abandon }
    }

    fn deadline(&self) -> Option<Time> {
        match self.visit.as_ref().map(|visit| visit.pending) {
            Some(Pending::Retry(at)) => Some(at),
            Some(Pending::Reading(_)) | None => None,
        }
    }

    fn fire(&mut self, now: Time) -> Next {
        if let Some(visit) = &mut self.visit
            && let Pending::Retry(at) = visit.pending
            && at <= now
        {
            let (exchange, pending) = ask(&mut self.serial, &visit.download);
            visit.pending = pending;
            return Next::Fetch(exchange);
        }
        Next::None
    }

    fn heard(&mut self, now: Time, report: fetch::Report) -> Next {
        let (id, body) = match report {
            fetch::Report::Answered { exchange, status, body, .. } => (exchange, (status == 200).then_some(body)),
            fetch::Report::Failed { exchange } => (exchange, None),
            // This transport only admits whole answers, not piece reports or streams.
            fetch::Report::Opened { .. }
            | fetch::Report::Piece { .. }
            | fetch::Report::Ended { .. }
            | fetch::Report::StreamOpened
            | fetch::Report::StreamRefused { .. }
            | fetch::Report::StreamPiece { .. }
            | fetch::Report::StreamEnded
            | fetch::Report::StreamLetGo => return Next::None,
        };
        let Some(visit) = &mut self.visit else { return Next::None };
        if !matches!(visit.pending, Pending::Reading(current) if id == current) {
            return Next::None;
        }
        let next = match body {
            Some(body) => match answer(&body) {
                Ok(j::ReadAnswer::Value(owned)) => visit.take(&owned.record, &mut self.serial),
                Ok(j::ReadAnswer::None(none)) => match reads::none(&none.value) {
                    ReadNone::Busy => {
                        visit.pending = Pending::Retry(visit.wait.busy(now));
                        return Next::None;
                    }
                    ReadNone::SignedOut => Next::SignedOut,
                    ReadNone::Unknown => Next::Refused(Why::Unknown),
                    ReadNone::Unreachable => Next::Refused(Why::Lost),
                    ReadNone::TooLarge { .. } => Next::Refused(Why::Past),
                    ReadNone::Malformed => Next::Refused(Why::Unchecked),
                    ReadNone::Refused | ReadNone::Gone | ReadNone::TooLinked { .. } => Next::Refused(Why::Unavailable),
                },
                Ok(j::ReadAnswer::NotServed(_)) => Next::Refused(Why::Unavailable),
                Err(why) => Next::Refused(why),
            },
            None => Next::Refused(Why::Lost),
        };
        if !matches!(next, Next::Fetch(_)) {
            self.visit = None;
        }
        next
    }

    fn google(&self, ways: &temper_client_view::sign_in::Ways) -> Option<String> {
        if !ways.google {
            return None;
        }
        let origin = ways.origin.as_deref()?;
        let path = temper_client_domain::address::print_handed_preview(self.task, self.number);
        let address = temper_client_view::sign_in::google(origin, &path);
        String::from_utf8(address.into_vec()).ok()
    }
}

impl Visit {
    fn take(&mut self, record: &[u8], serial: &mut u32) -> Next {
        let limits = forge::wire_limits(&crate::limits::client().forge).expect("fixed file decoder bounds");
        match self.download.take(record, &limits) {
            Taken::More => {
                self.wait = DownloadBackoff::default();
                let (exchange, pending) = ask(serial, &self.download);
                self.pending = pending;
                Next::Fetch(exchange)
            }
            Taken::Whole { name, bytes } => match Frame::prepare(name, &bytes) {
                Ok(frame) => Next::Show(frame),
                Err(why) => Next::Refused(why),
            },
            Taken::Past => Next::Refused(Why::Past),
            Taken::Dropped => Next::Refused(Why::Dropped),
            Taken::Unknown => Next::Refused(Why::Unknown),
            Taken::Malformed | Taken::Disagrees | Taken::Sha256 => Next::Refused(Why::Unchecked),
        }
    }
}

fn ask(serial: &mut u32, download: &Download) -> (Exchange, Pending) {
    *serial = serial.checked_add(1).expect("preview exchange tickets fit");
    let body = reads::owned(download.read(), &j::CEILINGS)
        .and_then(|owned| owned.encode(&j::CEILINGS))
        .expect("a numbered read fits the wire");
    let mapping = jig_client_protocol_http::Mapping::new(b"/jig").expect("jig mapping");
    // Transport sign-in: the browser's same-origin /jig cookie authenticates each read.
    // There is no separate login probe or stream hello, and the URL grants nothing.
    let call = jig_client_protocol_http::exchange(&mapping, None, Message::Read(body));
    let exchange = adapter::requests(vec![adapter::Asked::Exchange {
        id: *serial,
        call,
        bound: ANSWER_BYTES,
        pieces: None,
        cache: fetch::Cache::NoStore,
        keep: &[],
    }])
    .exchanges
    .pop()
    .expect("one guarded browser exchange");
    (exchange, Pending::Reading(*serial))
}

fn answer(body: &[u8]) -> Result<j::ReadAnswer, Why> {
    let mut reader = Reader::new(body);
    let value = j::ReadAnswer::decode(&j::CEILINGS, &mut reader).map_err(|_| Why::Unchecked)?;
    if !reader.is_empty() {
        return Err(Why::Unchecked);
    }
    if let j::ReadAnswer::Value(owned) = &value
        && (owned.owner != j::Owner::Family(j::Family { number: wire::FORGE }) || owned.version != wire::CLIENT_VERSION)
    {
        return Err(Why::Unchecked);
    }
    Ok(value)
}

struct Frame {
    title: String,
    document: Box<str>,
}

impl Frame {
    fn prepare(name: Box<[u8]>, bytes: &[u8]) -> Result<Self, Why> {
        let title = String::from_utf8(name.into_vec()).map_err(|_| Why::Unchecked)?;
        let suffix = title.as_bytes().last_chunk::<5>();
        if !suffix.is_some_and(|suffix| suffix.eq_ignore_ascii_case(b".html")) {
            return Err(Why::NotHtml);
        }
        let document = crate::handed_document::prepare(bytes).ok_or(Why::Unsupported)?;
        Ok(Self { title, document })
    }

    fn mount(self, page: &mut impl Mount) {
        page.clear();
        let mut frame = page.detached_iframe();
        page.attribute(&mut frame, "sandbox", "");
        page.attribute(&mut frame, "class", "temper-handed-preview");
        page.attribute(&mut frame, "title", "Static preview");
        page.attribute(&mut frame, "srcdoc", &self.document);
        page.attach(frame);
        page.title_text(&self.title);
    }
}

trait Mount {
    type Frame;
    fn clear(&mut self);
    fn detached_iframe(&mut self) -> Self::Frame;
    fn attribute(&mut self, frame: &mut Self::Frame, name: &str, value: &str);
    fn attach(&mut self, frame: Self::Frame);
    fn title_text(&mut self, title: &str);
}

fn clear(page: &mut impl Mount) {
    page.clear();
    page.title_text("temper");
}
