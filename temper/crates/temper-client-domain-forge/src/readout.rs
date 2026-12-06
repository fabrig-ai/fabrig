//! Presentation of the forge's copy and documents records (temper/docs/design/domain/copies/README.md, 6).
use alloc::boxed::Box;
use settings_form::Text;
use skein_json::writer::Encoder;
use skein_lib::{Wall, bytes};
use temper_client_protocol_wire::v1 as w;

pub mod follow;
pub mod holding;

/// Append the copy section of the task's text document.
pub fn copy_text(copy: &w::CopyAnswer, out: &mut Text) {
    out.put(b"copy: ");
    out.put(&copy.branch);
    out.put(b" at ");
    short(&copy.head, out);
    out.put(b" on ");
    short(&copy.base, out);
    if let Some(saved) = &copy.saved {
        let at = Wall::from_nanos(saved.at).utc_second();
        let minute = at.get(11..16).expect("UTC time to the minute");
        match saved.outcome {
            w::CopySaveOutcome::Landed | w::CopySaveOutcome::Unchanged => {
                out.put(b", saved ");
                out.put(minute);
            }
            w::CopySaveOutcome::Conflicted
            | w::CopySaveOutcome::Explained
            | w::CopySaveOutcome::Moved
            | w::CopySaveOutcome::Failed
            | w::CopySaveOutcome::Refused => {
                out.put(b", edits since ");
                out.put(minute);
                out.put(b" are on the worker alone");
            }
        }
    }
    out.put(b"\n");
    for exit in &copy.exits {
        exit_text(exit, out);
    }
    for offer in copy.offer.iter().chain(copy.offers.iter()) {
        offer_text(offer, exit_headline(copy.exits.as_slice(), offer.way.as_deref()), out);
    }
    for work in &copy.started {
        out.put(b"offer ");
        out.number(u64::from(work.offer));
        out.put(b" (");
        out.single_line_words(&work.way);
        out.put(b") started: task ");
        out.number(work.task);
        out.put(b", ");
        out.put(&work.state);
        out.put(b"\n");
        work_text(work, out);
    }
    if let Some(change) = &copy.change {
        out.put(b"change: task ");
        out.number(change.task);
        out.put(b", ");
        out.put(&change.state);
        out.put(b"\n");
    }
    for ask in &copy.asks {
        out.put(b"asks: task ");
        out.number(ask.task);
        out.put(b" hold ");
        out.number(ask.revision);
        out.put(b": ");
        out.single_line_words(&ask.words);
        out.put(b"\n");
    }
    if !copy.conflicts.is_empty() {
        let mut separator = b"conflicts: ".as_slice();
        for path in &copy.conflicts {
            out.put(separator);
            out.single_line_words(&bytes::utf8_replaced(path));
            separator = b", ";
        }
        out.put(b"\n");
    }
    out.put(b"state: ");
    out.put(state(&copy.state));
    out.put(b"\nattended: ");
    out.put(if copy.attended { b"yes" } else { b"no" });
    out.put(b"\n");
    if let Some(held) = &copy.repair_holding
        && let Some(change) = &copy.change
    {
        let subject = bytes::concat(&[b"repair of change ", skein_lib::Decimal::of(change.task).as_bytes()]);
        holding::work_holding(&subject, held, out);
    }
}

fn work_text(work: &w::CopyStarted, out: &mut Text) {
    if let Some(milestone) = &work.milestone {
        out.put(b"  goals ");
        out.number(u64::from(milestone.goals));
        out.put(b", landed ");
        out.number(u64::from(milestone.landed));
        out.put(b"\n");
    }
    for red in &work.reds {
        out.put(b"  red: ");
        out.single_line_words(&bytes::utf8_replaced(&red.key));
        out.put(b"\n");
    }
    for question in &work.questions {
        out.put(b"  question ");
        out.number(question.number);
        out.put(b" of task ");
        out.number(question.task);
        if let Some(suggestion) = &question.suggestion {
            out.put(b": suggested: ");
            out.single_line_words(&bytes::utf8_replaced(&suggestion.took));
            out.put(b" (");
            out.single_line_words(&bytes::utf8_replaced(&suggestion.why));
            out.put(b")");
        }
        out.put(b"\n");
    }
    if work.answered != 0 {
        out.put(b"  answered for you: ");
        out.number(u64::from(work.answered));
        out.put(b"\n");
    }
    if work.cut {
        out.put(b"  more reds or questions not shown\n");
    }
}

/// Append the copy member of the task's JSON document.
pub fn copy_json(copy: &w::CopyAnswer, out: &mut Encoder) {
    out.key(b"copy");
    out.object_start();
    out.key(b"branch");
    out.string(&bytes::utf8_replaced(&copy.branch));
    out.key(b"head");
    out.string(&hex(&copy.head));
    out.key(b"base");
    out.string(&hex(&copy.base));
    out.key(b"saved");
    if let Some(saved) = &copy.saved {
        out.object_start();
        out.key(b"at");
        out.unsigned(saved.at);
        out.key(b"outcome");
        out.string(save_outcome(&saved.outcome));
        out.object_end();
    } else {
        out.null();
    }
    out.key(b"exits");
    out.array_start();
    for exit in &copy.exits {
        exit_json(exit, out);
    }
    out.array_end();
    out.key(b"offers");
    out.array_start();
    for offer in copy.offer.iter().chain(copy.offers.iter()) {
        offer_json(offer, exit_headline(copy.exits.as_slice(), offer.way.as_deref()), out);
    }
    out.array_end();
    out.key(b"started");
    out.array_start();
    for work in &copy.started {
        out.object_start();
        out.key(b"offer");
        out.unsigned(u64::from(work.offer));
        out.key(b"way");
        out.string(&work.way);
        out.key(b"task");
        out.unsigned(work.task);
        out.key(b"state");
        out.string(&work.state);
        work_json(work, out);
        out.object_end();
    }
    out.array_end();
    links_json(copy, out);
    out.key(b"attended");
    out.boolean(copy.attended);
    if let Some(held) = &copy.repair_holding {
        out.key(b"holding");
        holding::json(Some(&w::FindingDelivery::Held(held.clone())), out);
    }
    out.object_end();
}

/// Append a chat's handed and sent files after its documents line.
pub fn files_text(copy: &w::CopyAnswer, out: &mut Text) {
    for file in &copy.handed_files {
        file_text(b"handed file ", file.number, &file.name, file.size, out);
        out.put(b", run ");
        out.number(file.run);
        out.put(b"\n");
    }
    for file in &copy.sent_files {
        file_text(b"sent file ", file.number, &file.name, file.size, out);
        match &file.state {
            w::SentFileState::Incoming(row) => {
                out.put(b", incoming, ");
                out.number(u64::from(row.received));
                out.put(b" bytes so far");
            }
            w::SentFileState::Waiting => out.put(b", waiting"),
            w::SentFileState::Sent(row) => {
                out.put(b", in run ");
                out.number(row.run);
                out.put(b"'s workspace");
            }
        }
        out.put(b"\n");
    }
}

/// The text prefix shared by `task show` and `task message --file`.
pub fn file_text(prefix: &[u8], number: u64, name: &[u8], size: u32, out: &mut Text) {
    out.put(prefix);
    out.number(number);
    out.put(b": ");
    // The engine admits only single-line names; the whole name is part of the row.
    out.put(name);
    out.put(b", ");
    out.number(u64::from(size));
    out.put(b" bytes");
}

/// Append the two file lists to the task's JSON object in wire order.
pub fn files_json(copy: &w::CopyAnswer, out: &mut Encoder) {
    out.key(b"handed_files");
    out.array_start();
    for file in &copy.handed_files {
        out.object_start();
        file_json(file.number, &file.name, file.size, out);
        file_details_json(&file.sha256, file.at, out);
        out.key(b"run");
        out.unsigned(file.run);
        out.object_end();
    }
    out.array_end();
    out.key(b"sent_files");
    out.array_start();
    for file in &copy.sent_files {
        out.object_start();
        file_json(file.number, &file.name, file.size, out);
        file_details_json(&file.sha256, file.at, out);
        out.key(b"state");
        match &file.state {
            w::SentFileState::Incoming(row) => {
                out.string(b"incoming");
                out.key(b"received");
                out.unsigned(u64::from(row.received));
            }
            w::SentFileState::Waiting => out.string(b"waiting"),
            w::SentFileState::Sent(row) => {
                out.string(b"sent");
                out.key(b"run");
                out.unsigned(row.run);
            }
        }
        out.object_end();
    }
    out.array_end();
}

/// The identity and size shared by file list entries and send receipts.
pub fn file_json(number: u64, name: &[u8], size: u32, out: &mut Encoder) {
    out.key(b"number");
    out.unsigned(number);
    out.key(b"name");
    out.string(&bytes::utf8_replaced(name));
    out.key(b"size");
    out.unsigned(u64::from(size));
}

fn file_details_json(sha256: &[u8; 32], at: u64, out: &mut Encoder) {
    out.key(b"sha256");
    out.string(&hex(sha256));
    out.key(b"at");
    out.unsigned(at);
}

fn work_json(work: &w::CopyStarted, out: &mut Encoder) {
    if let Some(milestone) = &work.milestone {
        out.key(b"milestone");
        out.object_start();
        out.key(b"goals");
        out.unsigned(u64::from(milestone.goals));
        out.key(b"landed");
        out.unsigned(u64::from(milestone.landed));
        out.object_end();
    }
    if !work.reds.is_empty() {
        out.key(b"reds");
        out.array_start();
        for red in &work.reds {
            out.object_start();
            out.key(b"goal");
            out.unsigned(red.goal);
            out.key(b"key");
            out.string(&bytes::utf8_replaced(&red.key));
            out.object_end();
        }
        out.array_end();
    }
    if !work.questions.is_empty() {
        out.key(b"questions");
        out.array_start();
        for question in &work.questions {
            out.object_start();
            out.key(b"task");
            out.unsigned(question.task);
            out.key(b"number");
            out.unsigned(question.number);
            if let Some(suggestion) = &question.suggestion {
                out.key(b"suggestion");
                out.object_start();
                out.key(b"took");
                out.string(&bytes::utf8_replaced(&suggestion.took));
                out.key(b"why");
                out.string(&bytes::utf8_replaced(&suggestion.why));
                out.object_end();
            }
            out.object_end();
        }
        out.array_end();
    }
    if work.answered != 0 {
        out.key(b"answered");
        out.unsigned(u64::from(work.answered));
    }
    if work.cut {
        out.key(b"cut");
        out.boolean(true);
    }
}

/// Append the documents section of the task's text document.
pub fn documents_text(documents: Option<&w::DocumentsSummary>, out: &mut Text) {
    out.put(b"documents: ");
    let Some(documents) = documents else {
        out.put(b"none\n");
        return;
    };
    out.single_line_words(&documents.reference);
    out.put(b" at ");
    if let Some(head) = &documents.head {
        out.put(&commit(head));
    } else {
        out.put(b"no head");
    }
    if let Some(saved) = &documents.saved {
        out.put(b", last save ");
        out.put(save_outcome(&saved.outcome));
        out.put(b" at ");
        out.put(&Wall::from_nanos(saved.at).utc_second());
    } else {
        out.put(b", no save");
    }
    out.put(b"\n");
    if let Some(held) = &documents.unsaved_holding {
        holding::work_holding(b"unsaved documents", held, out);
    }
}

/// Append the documents member of the task's JSON document.
pub fn documents_json(documents: Option<&w::DocumentsSummary>, out: &mut Encoder) {
    out.key(b"documents");
    let Some(documents) = documents else {
        out.null();
        return;
    };
    out.object_start();
    out.key(b"ref");
    out.string(&bytes::utf8_replaced(&documents.reference));
    out.key(b"head");
    commit_json(documents.head.as_ref(), out);
    out.key(b"saved");
    if let Some(saved) = &documents.saved {
        out.object_start();
        out.key(b"at");
        out.unsigned(saved.at);
        out.key(b"outcome");
        out.string(save_outcome(&saved.outcome));
        out.object_end();
    } else {
        out.null();
    }
    if let Some(held) = &documents.unsaved_holding {
        out.key(b"holding");
        holding::json(Some(&w::FindingDelivery::Held(held.clone())), out);
    }
    out.object_end();
}

fn commit_json(digest: Option<&[u8; 32]>, out: &mut Encoder) {
    if let Some(digest) = digest {
        out.string(&commit(digest));
    } else {
        out.null();
    }
}

fn exit_json(exit: &w::ChatExit, out: &mut Encoder) {
    out.object_start();
    out.key(b"name");
    out.string(&exit.name);
    out.key(b"kind");
    out.string(kind(&exit.kind));
    out.key(b"headline");
    out.string(&exit.headline);
    out.key(b"line");
    optional_json(exit.line.as_deref(), out);
    out.key(b"takes");
    out.array_start();
    for input in &exit.takes {
        out.string(take(input));
    }
    out.array_end();
    out.object_end();
}

fn exit_headline<'a>(exits: &'a [w::ChatExit], way: Option<&[u8]>) -> Option<&'a [u8]> {
    let way = way?;
    for exit in exits {
        if exit.name.as_ref() == way {
            return Some(&exit.headline);
        }
    }
    None
}

fn offer_json(offer: &w::StandingOffer, headline: Option<&[u8]>, out: &mut Encoder) {
    out.object_start();
    out.key(b"number");
    out.unsigned(u64::from(offer.number));
    out.key(b"way");
    optional_json(offer.way.as_deref(), out);
    out.key(b"headline");
    optional_json(headline, out);
    out.key(b"commit");
    out.string(&hex(&offer.commit));
    out.key(b"title");
    out.string(&offer.title);
    out.key(b"saves_after");
    out.unsigned(u64::from(offer.saves_after));
    out.key(b"prompt");
    optional_json(offer.prompt.as_deref(), out);
    out.key(b"documents");
    commit_json(offer.documents.as_ref(), out);
    out.key(b"goals");
    out.array_start();
    for goal in &offer.goals {
        out.object_start();
        out.key(b"name");
        out.string(&goal.name);
        out.key(b"title");
        out.string(&goal.title);
        out.key(b"after");
        out.array_start();
        for wait in &goal.after {
            out.string(wait);
        }
        out.array_end();
        out.key(b"budget");
        out.unsigned(goal.budget);
        out.object_end();
    }
    out.array_end();
    out.object_end();
}

fn links_json(copy: &w::CopyAnswer, out: &mut Encoder) {
    out.key(b"change");
    if let Some(change) = &copy.change {
        out.object_start();
        out.key(b"task");
        out.unsigned(change.task);
        out.key(b"state");
        out.string(&change.state);
        out.object_end();
    } else {
        out.null();
    }
    out.key(b"asks");
    out.array_start();
    for ask in &copy.asks {
        out.object_start();
        out.key(b"task");
        out.unsigned(ask.task);
        out.key(b"revision");
        out.unsigned(ask.revision);
        out.key(b"words");
        out.string(&ask.words);
        out.object_end();
    }
    out.array_end();
    out.key(b"conflicts");
    out.array_start();
    for path in &copy.conflicts {
        out.string(&bytes::utf8_replaced(path));
    }
    out.array_end();
    out.key(b"state");
    out.string(state(&copy.state));
}

fn optional_json(words: Option<&[u8]>, out: &mut Encoder) {
    match words {
        Some(words) => out.string(words),
        None => out.null(),
    }
}

fn save_outcome(outcome: &w::CopySaveOutcome) -> &'static [u8] {
    match outcome {
        w::CopySaveOutcome::Conflicted => b"conflicted",
        w::CopySaveOutcome::Explained => b"explained",
        w::CopySaveOutcome::Landed => b"landed",
        w::CopySaveOutcome::Moved => b"moved",
        w::CopySaveOutcome::Failed => b"failed",
        w::CopySaveOutcome::Refused => b"refused",
        w::CopySaveOutcome::Unchanged => b"unchanged",
    }
}

fn exit_text(exit: &w::ChatExit, out: &mut Text) {
    out.put(b"exit: ");
    out.single_line_words(&exit.name);
    out.put(b" (");
    out.put(kind(&exit.kind));
    out.put(b"), ");
    out.single_line_words(&exit.headline);
    if let Some(words) = &exit.line {
        out.put(b"\n  ");
        out.single_line_words(words);
    }
    let mut separator = b"\n  takes: ".as_slice();
    for input in &exit.takes {
        out.put(separator);
        out.put(take(input));
        separator = b", ";
    }
    out.put(b"\n");
}

fn kind(kind: &w::ExitKind) -> &'static [u8] {
    match kind {
        w::ExitKind::Landing => b"landing",
        w::ExitKind::Delegate => b"delegate",
    }
}

fn take(take: &w::ExitTake) -> &'static [u8] {
    match take {
        w::ExitTake::Diff => b"diff",
        w::ExitTake::Branch => b"branch",
        w::ExitTake::Words => b"words",
        w::ExitTake::Documents => b"documents",
    }
}

fn offer_text(offer: &w::StandingOffer, headline: Option<&[u8]>, out: &mut Text) {
    out.put(b"offer ");
    out.number(u64::from(offer.number));
    if let Some(way) = &offer.way {
        out.put(b" for ");
        out.single_line_words(way);
    }
    out.put(b": ");
    if let Some(headline) = headline {
        out.single_line_words(headline);
        out.put(b", ");
    }
    out.put(b"\"");
    out.single_line_words(&offer.title);
    out.put(b"\"\n  ");
    short(&offer.commit, out);
    out.put(b", ");
    out.number(u64::from(offer.saves_after));
    out.put(if offer.saves_after == 1 { b" save after it; documents: " } else { b" saves after it; documents: " });
    if let Some(digest) = &offer.documents {
        out.put(&commit(digest));
    } else {
        out.put(b"none");
    }
    out.put(b"\n  ");
    out.single_line_words(offer.prompt.as_deref().unwrap_or(b"landing requirements unavailable"));
    out.put(b"\n");
    for goal in &offer.goals {
        out.put(b"  goal ");
        out.single_line_words(&goal.name);
        out.put(b": ");
        out.single_line_words(&goal.title);
        if !goal.after.is_empty() {
            let mut separator = b", after ".as_slice();
            for wait in &goal.after {
                out.put(separator);
                out.single_line_words(wait);
                separator = b" and ";
            }
        }
        out.put(b", budget ");
        out.amount(goal.budget);
        out.put(b"\n");
    }
}

fn short(commit: &[u8; 32], out: &mut Text) {
    let digits = hex(commit);
    out.put(digits.get(..7).expect("seven digits of a commit"));
}

fn state(state: &w::CopyState) -> &'static [u8] {
    match state {
        w::CopyState::Pairing => b"pairing",
        w::CopyState::Paused => b"paused",
        w::CopyState::AsksYou => b"asks you",
        w::CopyState::Landing => b"landing",
        w::CopyState::Landed => b"landed",
        w::CopyState::Closed => b"closed",
    }
}

/// Format the complete stored digest.
#[must_use]
pub fn hex(bytes: &[u8; 32]) -> [u8; 64] {
    let mut digits = [0; 64];
    for (i, digit) in digits.iter_mut().enumerate() {
        let byte = *bytes.get(i / 2).expect("64 digits in 32 bytes");
        let nibble = if i % 2 == 0 { byte >> 4_u8 } else { byte & 15 };
        *digit = *b"0123456789abcdef".get(usize::from(nibble)).expect("hex nibble");
    }
    digits
}

/// Format hashes at their forge width, as used in file links.
#[must_use]
pub fn commit(digest: &[u8; 32]) -> Box<[u8]> {
    let digits = hex(digest);
    for &byte in digest.get(20..).expect("the SHA-256 tail") {
        if byte != 0 {
            return Box::from(digits.as_slice());
        }
    }
    Box::from(digits.get(..40).expect("SHA-1 digits"))
}
