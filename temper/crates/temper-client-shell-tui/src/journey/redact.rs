//! TUI originals and fields (temper/docs/design/client/tui/journeys.md, 5).
use super::{FileRead, Framing, Kind, Line, Originals, Sent, Streamed, Unreadable};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use skein_lib::{
    Reader, Writer,
    base64::{self, Alphabet},
    bytes::find_from,
};
use skein_ui_screen_terminal::Key;
use std::collections::BTreeMap;
use temper_client_redaction::redact_field;
use temper_client_tui::BoxLine;

pub struct Redacted {
    pub recording: Box<[u8]>,
    pub originals: Originals,
    pub places: u32,
}

/// Every byte field, in record order, with the framing that counts its bytes.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one exhaustive match visits the journey's byte fields")]
pub fn fields_mut(line: &mut Line) -> Vec<(&mut Box<[u8]>, Framing)> {
    use Framing::{Framed, Text};
    match line {
        Line::Reply { bytes, .. } | Line::Part { bytes, .. } | Line::Credential(bytes) | Line::Erase(bytes) => {
            vec![(bytes, Framed)]
        }
        Line::Stored { key, bytes } | Line::Save { key, bytes } => vec![(key, Framed), (bytes, Framed)],
        Line::Streamed(streamed) => match streamed {
            Streamed::Record(bytes) => vec![(bytes, Framed)],
            Streamed::Heartbeat | Streamed::Full { .. } | Streamed::SignedOut => Vec::new(),
        },
        Line::Send { message, credential, .. } => {
            let mut fields = match message {
                Sent::Authorize(bytes)
                | Sent::ApprovalAsk(bytes)
                | Sent::ApprovalRead(bytes)
                | Sent::ApprovalDecide(bytes)
                | Sent::SignInApproval(bytes)
                | Sent::Request(bytes)
                | Sent::Read(bytes)
                | Sent::Batch(bytes)
                | Sent::Watch(bytes)
                | Sent::Unwatch(bytes)
                | Sent::StreamGone(bytes)
                | Sent::SignInLink(bytes) => vec![(bytes, Framed)],
                Sent::SignInService | Sent::SignOut => Vec::new(),
            };
            fields.extend(credential.iter_mut().map(|bytes| (bytes, Framed)));
            fields
        }
        Line::Stream(credential) | Line::Keep(credential) => {
            credential.iter_mut().map(|bytes| (bytes, Framed)).collect()
        }
        Line::Replacing { credential, stream } => {
            let mut fields: Vec<_> = credential.iter_mut().map(|bytes| (bytes, Framed)).collect();
            fields.push((stream, Framed));
            fields
        }
        Line::Key { key, event } => {
            let mut fields = match key {
                Key::Paste(bytes) => vec![(bytes, Text)],
                Key::Char(_)
                | Key::PasteTooLong
                | Key::Enter
                | Key::Tab
                | Key::BackTab
                | Key::Backspace
                | Key::AltBackspace
                | Key::Delete
                | Key::Up
                | Key::Down
                | Key::Left
                | Key::Right
                | Key::ControlLeft
                | Key::ControlRight
                | Key::AltLeft
                | Key::AltRight
                | Key::Home
                | Key::End
                | Key::PageUp
                | Key::PageDown
                | Key::AltPageUp
                | Key::AltPageDown
                | Key::Escape
                | Key::Control(_)
                | Key::ControlAlt(_)
                | Key::ControlUnderscore
                | Key::Alt(_) => Vec::new(),
            };
            fields.extend(event.iter_mut().map(|bytes| (bytes, Text)));
            fields
        }
        Line::Returned(returned) => {
            let mut fields = vec![(&mut returned.target, Text)];
            fields.extend(returned.host.iter_mut().map(|bytes| (bytes, Text)));
            fields
        }
        Line::Answer(crate::loopback::Answer::Redirect { to }) => vec![(to, Text)],
        Line::Found(bytes) => bytes.iter_mut().map(|bytes| (bytes, Text)).collect(),
        Line::FileRead { name, contents } => match contents {
            FileRead::Whole(bytes) => vec![(name, Text), (bytes, Text)],
            FileRead::Past(_) | FileRead::Unread => vec![(name, Text)],
        },
        Line::WriteFile { name, bytes, .. } => vec![(name, Text), (bytes, Text)],
        Line::FileWritten { written: Ok(path) | Err(path), .. } => vec![(path, Text)],
        Line::ReadFile(bytes)
        | Line::Lend { name: bytes, .. }
        | Line::BoxLog(bytes)
        | Line::WorkingDirectory(bytes)
        | Line::Site(bytes)
        | Line::BoxLine(bytes)
        | Line::BoxStage(bytes)
        | Line::Version(bytes)
        | Line::Address(bytes)
        | Line::Signed(bytes)
        | Line::Browse(bytes) => vec![(bytes, Text)],
        Line::Mark(print) | Line::End(print) => print.iter_mut().map(|bytes| (bytes, Text)).collect(),
        Line::Journey { .. }
        | Line::Front
        | Line::SetUp
        | Line::Local
        | Line::DownloadDirectory
        | Line::Noted(_)
        | Line::Project(_)
        | Line::Visited(_)
        | Line::Note(_)
        | Line::Read
        | Line::Seed(_)
        | Line::Clocks { .. }
        | Line::Screen { .. }
        | Line::Background(_)
        | Line::Plain
        | Line::Box
        | Line::Turn { .. }
        | Line::Start
        | Line::Due
        | Line::Resize(_)
        | Line::Unanswered(_)
        | Line::Done(_)
        | Line::Gone
        | Line::Wake
        | Line::Saved
        | Line::Unsaved
        | Line::Kept { .. }
        | Line::Listening(_)
        | Line::Listen
        | Line::Unlisten
        | Line::Answer(crate::loopback::Answer::NotFound)
        | Line::Handshake(_)
        | Line::Opened { .. }
        | Line::Unstream
        | Line::Quit
        | Line::StopBox
        | Line::StopBoxAgain
        | Line::Lent { .. }
        | Line::Unlend
        | Line::Deadline(_) => Vec::new(),
    }
}

/// Read sign-in records through the wire, leaving refused bodies to the last scan.
#[must_use]
#[expect(clippy::too_many_lines, reason = "classify every journey record when collecting originals")]
pub fn originals(lines: &[Line], given: &[Box<[u8]>]) -> Originals {
    let mut candidates = Vec::new();
    for line in lines {
        match line {
            Line::Credential(bytes) | Line::Keep(Some(bytes)) => candidates.push((Kind::Credential, bytes.clone())),
            Line::Send { message, credential, .. } => {
                match message {
                    Sent::SignInApproval(bytes) => {
                        if let Ok(value) = w::ApprovalSignIn::decode(&w::CEILINGS, &mut Reader::new(bytes)) {
                            candidates.push((Kind::Approval, value.secret.into_exposed()));
                            candidates.extend(value.grant.map(|grant| (Kind::Approval, grant.into_exposed())));
                        }
                    }
                    Sent::SignInLink(bytes) => {
                        if let Ok(value) = w::LinkSignIn::decode(&w::CEILINGS, &mut Reader::new(bytes)) {
                            candidates.push((Kind::Link, value.secret.into_exposed()));
                        }
                    }
                    Sent::Authorize(_)
                    | Sent::ApprovalAsk(_)
                    | Sent::ApprovalRead(_)
                    | Sent::ApprovalDecide(_)
                    | Sent::Request(_)
                    | Sent::Read(_)
                    | Sent::Batch(_)
                    | Sent::Watch(_)
                    | Sent::Unwatch(_)
                    | Sent::StreamGone(_)
                    | Sent::SignInService
                    | Sent::SignOut => {}
                }
                if let Some(bytes) = credential {
                    candidates.push((Kind::Bearer, bytes.clone()));
                }
            }
            Line::Stream(Some(bytes)) | Line::Replacing { credential: Some(bytes), .. } => {
                candidates.push((Kind::Bearer, bytes.clone()));
            }
            Line::Returned(returned) => {
                candidates.extend(
                    crate::loopback::target_grant(&returned.target).map(|grant| (Kind::Approval, grant.into_exposed())),
                );
            }
            Line::Found(Some(bytes)) => {
                candidates.extend(link_original(bytes));
            }
            Line::BoxLine(bytes) => {
                if let Some(BoxLine::Link { url }) = BoxLine::read(bytes) {
                    candidates.extend(link_original(url.expose()));
                }
            }
            Line::Found(None)
            | Line::FileRead { .. }
            | Line::WriteFile { .. }
            | Line::FileWritten { .. }
            | Line::ReadFile(_)
            | Line::Journey { .. }
            | Line::Front
            | Line::SetUp
            | Line::BoxStage(_)
            | Line::BoxLog(_)
            | Line::Site(_)
            | Line::Local
            | Line::DownloadDirectory
            | Line::WorkingDirectory(_)
            | Line::Noted(_)
            | Line::Project(_)
            | Line::Visited(_)
            | Line::Note(_)
            | Line::Read
            | Line::Seed(_)
            | Line::Clocks { .. }
            | Line::Screen { .. }
            | Line::Background(_)
            | Line::Plain
            | Line::Version(_)
            | Line::Box
            | Line::Address(_)
            | Line::Stored { .. }
            | Line::Turn { .. }
            | Line::Start
            | Line::Due
            | Line::Key { .. }
            | Line::Resize(_)
            | Line::Reply { .. }
            | Line::Part { .. }
            | Line::Unanswered(_)
            | Line::Done(_)
            | Line::Streamed(_)
            | Line::Gone
            | Line::Wake
            | Line::Saved
            | Line::Unsaved
            | Line::Kept { .. }
            | Line::Listening(_)
            | Line::Listen
            | Line::Unlisten
            | Line::Answer(_)
            | Line::Handshake(_)
            | Line::Opened { .. }
            | Line::Stream(None)
            | Line::Replacing { credential: None, .. }
            | Line::Unstream
            | Line::Save { .. }
            | Line::Erase(_)
            | Line::Keep(None)
            | Line::Signed(_)
            | Line::Browse(_)
            | Line::Quit
            | Line::StopBox
            | Line::StopBoxAgain
            | Line::Lend { .. }
            | Line::Lent { .. }
            | Line::Unlend
            | Line::Deadline(_)
            | Line::Mark(_)
            | Line::End(_) => {}
        }
    }
    // Shared redaction seeks equal bytes once under their first kind. Keep the kinds
    // with extra encodings first, so a grant or link also carried elsewhere keeps its URL form.
    candidates.sort_by_key(|(kind, _)| match kind {
        Kind::Link => 0,
        Kind::Approval => 1,
        Kind::Stored | Kind::Typed | Kind::Given | Kind::Credential | Kind::Bearer => 2,
    });
    Originals::new(candidates, given)
}

fn link_original(url: &[u8]) -> Option<(Kind, Box<[u8]>)> {
    let mapping = jig_client_protocol_http::Mapping::with_page(b"/jig", temper_client_domain::sign_in::LINK_PAGE)
        .expect("temper mapping");
    jig_client_protocol_http::printed(&mapping, url).ok().map(|link| (Kind::Link, link.secret.into_exposed()))
}

/// Replace every original's forms and digests in every field, then write the lines.
pub fn redact(recording: &[u8], given: &[Box<[u8]>]) -> Result<Redacted, Unreadable> {
    let mut lines = super::lines(recording)?;
    let originals = originals(&lines, given);
    let forms = encoded_forms(&originals);
    let mut places = 0_u32;
    let mut recording = Vec::new();
    for line in &mut lines {
        for (field, framing) in fields_mut(line) {
            places = places.checked_add(redact_encoded(field, &forms)).expect("replacement count fits u32");
            places = places.checked_add(redact_field(field, framing, &originals)).expect("replacement count fits u32");
        }
        line.write(&mut recording);
    }
    Ok(Redacted { recording: recording.into(), originals, places })
}

/// Canonical URL-base64 for approvals and links, and decimal byte elements for a Typed link.
pub(super) struct EncodedForm {
    bytes: Box<[u8]>,
    hidden: Box<[u8]>,
    decimal: bool,
}

pub(super) fn encoded_forms(originals: &Originals) -> Vec<EncodedForm> {
    let mut forms = Vec::new();
    for original in originals.sought() {
        if matches!(original.kind(), Kind::Link | Kind::Approval) {
            let bytes = url_base64(original.forms().first().expect("an original has its bytes"));
            let hidden = url_base64(&vec![b'x'; original.len()]);
            if original.kind() == Kind::Link {
                forms.push(EncodedForm { bytes: decimal(&bytes), hidden: decimal(&hidden), decimal: true });
            }
            forms.push(EncodedForm { bytes, hidden, decimal: false });
        }
    }
    forms
}

fn url_base64(bytes: &[u8]) -> Box<[u8]> {
    let len = base64::encoded_len(Alphabet::Url, u32::try_from(bytes.len()).expect("original length fits u32"))
        .expect("encoded original length fits u32");
    let mut writer = Writer::new(usize::try_from(len).expect("encoded length fits usize"));
    base64::encode(Alphabet::Url, bytes, &mut writer).expect("measured URL-base64");
    writer.finish()
}

fn decimal(bytes: &[u8]) -> Box<[u8]> {
    bytes.iter().map(u8::to_string).collect::<Vec<_>>().join(", ").into_bytes().into()
}

impl EncodedForm {
    pub(super) fn occurrences(&self, field: &[u8]) -> Vec<(usize, usize)> {
        if !self.decimal {
            // The welcome and /sign-in note wrap links at their own column
            // (temper/docs/design/client/tui/journeys.md, 8.3).
            let mut joined = Vec::new();
            let mut positions = Vec::new();
            let mut offset = 0_usize;
            for row in field.split(|byte| *byte == b'\n') {
                let start = row.iter().take_while(|byte| byte.is_ascii_whitespace()).count();
                let end = row.len() - row.iter().rev().take_while(|byte| byte.is_ascii_whitespace()).count();
                for (at, byte) in row.iter().enumerate().take(end).skip(start) {
                    joined.push(*byte);
                    positions.push(offset + at);
                }
                offset += row.len() + 1;
            }
            let mut found = Vec::new();
            let mut from = 0;
            while let Some(at) = find_from(&joined, &self.bytes, from) {
                let end = at + self.bytes.len();
                found.push((positions[at], positions[end - 1] + 1));
                from = at + 1;
            }
            return found;
        }
        let mut found = Vec::new();
        let mut from = 0;
        while let Some(at) = find_from(field, &self.bytes, from) {
            let end = at.checked_add(self.bytes.len()).expect("found form fits field");
            if (field[..at].ends_with(b"[") || field[..at].ends_with(b", "))
                && (field[end..].starts_with(b"]") || field[end..].starts_with(b","))
            {
                found.push((at, end));
            }
            from = at.checked_add(1).expect("found form is nonempty");
        }
        found
    }
}

fn redact_encoded(field: &mut Box<[u8]>, forms: &[EncodedForm]) -> u32 {
    let mut replacements = BTreeMap::new();
    for form in forms {
        for (at, end) in form.occurrences(field) {
            if replacements.range(..end).next_back().is_none_or(|(_, (prior_end, _))| *prior_end <= at) {
                let hidden = if form.decimal {
                    form.hidden.to_vec()
                } else {
                    let mut bytes = form.hidden.iter();
                    field[at..end]
                        .iter()
                        .map(|byte| {
                            if byte.is_ascii_whitespace() {
                                *byte
                            } else {
                                *bytes.next().expect("one hidden byte per encoded byte")
                            }
                        })
                        .collect()
                };
                replacements.insert(at, (end, hidden));
            }
        }
    }
    let places = u32::try_from(replacements.len()).expect("field replacement count fits u32");
    if places != 0 {
        let mut output = Vec::with_capacity(field.len());
        let mut from = 0;
        for (at, (end, hidden)) in replacements {
            output.extend_from_slice(&field[from..at]);
            output.extend_from_slice(&hidden);
            from = end;
        }
        output.extend_from_slice(&field[from..]);
        *field = output.into();
    }
    places
}

#[cfg(test)]
pub(super) mod tests;
