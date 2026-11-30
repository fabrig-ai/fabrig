//! The joined copy and documents sections of `task show` (temper/docs/design/domain/copies/README.md, 6).
use crate::jig::render::{TaskDetails, Text};
use jig_client::{Family, Readable, Readout, Watchable, contract as c};
use skein_json::writer::Encoder;
use skein_lib::{Reader, Wall, bytes};
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

pub(super) fn read(project: u32, task: u64) -> Readable {
    let bytes = wire::reading(&w::Reading { read: w::Read::TaskDetails(w::TaskDetailsRead { task }) });
    Readable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 1, after: None },
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
    }
}

pub(super) fn watch(task: u64) -> Watchable {
    let bytes = wire::watching(&w::Watching { watch: w::Watch::Copy(w::CopySubject { task }) });
    Watchable::Family {
        scope: c::Scope::Deployment,
        window: c::Window { rows: 1, after: None },
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
    }
}

pub(super) fn offered(record: &Family) -> bool {
    let Some(copy) = watched_copy(record) else { return false };
    copy.offer.is_some() || !copy.offers.is_empty()
}

fn watched_copy(record: &Family) -> Option<w::CopyAnswer> {
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    wire::decode_copy_answer(&record.bytes, &w::CEILINGS)
}

fn read_details(page: &Readout) -> Option<w::TaskDetailsAnswer> {
    let Readout::Family { family: wire::FORGE, record: Some(record) } = page else { return None };
    let mut reader = Reader::new(record);
    let answer = w::TaskDetailsAnswer::decode(&w::CEILINGS, &mut reader).ok()?;
    reader.is_empty().then_some(answer)
}

pub(super) fn present(page: &Readout) -> Option<bool> {
    Some(read_details(page)?.copy.is_some())
}

// The copy chat's recipe and conversation flags remain after its work record goes.
// See temper/docs/design/domain/copies/README.md, 6.
pub(super) fn recorded_chat(task: &c::Task) -> bool {
    task.flags.conversation && task.flags.ended_by == c::EndedBy::Result && task.recipe.as_deref() == Some(b"chat")
}

pub(super) fn text(details: TaskDetails<'_>, out: &mut Text) {
    match details {
        TaskDetails::Read(page) => {
            let Some(details) = read_details(page) else { return };
            if let Some(copy) = details.copy {
                copy_text(&copy, out);
            }
            documents_text(details.documents.as_ref(), out);
        }
        TaskDetails::Watched(record) => {
            if let Some(copy) = watched_copy(record) {
                copy_text(&copy, out);
            }
        }
    }
}

fn copy_text(copy: &w::CopyAnswer, out: &mut Text) {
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
        offer_text(offer, out);
    }
    for work in &copy.started {
        out.put(b"offer ");
        out.number(u64::from(work.offer));
        out.put(b" (");
        line(&work.way, out);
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
        line(&ask.words, out);
        out.put(b"\n");
    }
    if !copy.conflicts.is_empty() {
        let mut separator = b"conflicts: ".as_slice();
        for path in &copy.conflicts {
            out.put(separator);
            line(&bytes::utf8_replaced(path), out);
            separator = b", ";
        }
        out.put(b"\n");
    }
    out.put(b"state: ");
    out.put(state(&copy.state));
    out.put(b"\nattended: ");
    out.put(crate::attention::yes_no(copy.attended));
    out.put(b"\n");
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
        line(&bytes::utf8_replaced(&red.key), out);
        out.put(b"\n");
    }
    for question in &work.questions {
        out.put(b"  question ");
        out.number(question.number);
        out.put(b" of task ");
        out.number(question.task);
        if let Some(suggestion) = &question.suggestion {
            out.put(b": suggested: ");
            line(&bytes::utf8_replaced(&suggestion.took), out);
            out.put(b" (");
            line(&bytes::utf8_replaced(&suggestion.why), out);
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

pub(super) fn json(details: TaskDetails<'_>, out: &mut Encoder) {
    match details {
        TaskDetails::Read(page) => {
            let Some(details) = read_details(page) else { return };
            if let Some(copy) = details.copy {
                copy_json(&copy, out);
            }
            documents_json(details.documents.as_ref(), out);
        }
        TaskDetails::Watched(record) => {
            if let Some(copy) = watched_copy(record) {
                copy_json(&copy, out);
            }
        }
    }
}

fn copy_json(copy: &w::CopyAnswer, out: &mut Encoder) {
    out.key(b"copy");
    out.object_start();
    out.key(b"branch");
    out.string(&bytes::utf8_replaced(&copy.branch));
    out.key(b"head");
    out.string(&crate::landing::hex(&copy.head));
    out.key(b"base");
    out.string(&crate::landing::hex(&copy.base));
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
        offer_json(offer, out);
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
    out.object_end();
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

fn documents_text(documents: Option<&w::DocumentsSummary>, out: &mut Text) {
    out.put(b"documents: ");
    let Some(documents) = documents else {
        out.put(b"none\n");
        return;
    };
    line(&documents.reference, out);
    out.put(b" at ");
    if let Some(head) = &documents.head {
        out.put(&crate::documents::commit(head));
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
}

fn documents_json(documents: Option<&w::DocumentsSummary>, out: &mut Encoder) {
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
    out.object_end();
}

fn commit_json(commit: Option<&[u8; 32]>, out: &mut Encoder) {
    if let Some(commit) = commit {
        out.string(&crate::documents::commit(commit));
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

fn offer_json(offer: &w::StandingOffer, out: &mut Encoder) {
    out.object_start();
    out.key(b"number");
    out.unsigned(u64::from(offer.number));
    out.key(b"way");
    optional_json(offer.way.as_deref(), out);
    out.key(b"commit");
    out.string(&crate::landing::hex(&offer.commit));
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
    line(&exit.name, out);
    out.put(b" (");
    out.put(kind(&exit.kind));
    out.put(b"), ");
    line(&exit.headline, out);
    if let Some(words) = &exit.line {
        out.put(b"\n  ");
        line(words, out);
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

fn offer_text(offer: &w::StandingOffer, out: &mut Text) {
    out.put(b"offer ");
    out.number(u64::from(offer.number));
    if let Some(way) = &offer.way {
        out.put(b" for ");
        line(way, out);
    }
    out.put(b": ");
    short(&offer.commit, out);
    out.put(b" \"");
    line(&offer.title, out);
    out.put(b"\", ");
    out.number(u64::from(offer.saves_after));
    out.put(if offer.saves_after == 1 { b" save after it, " } else { b" saves after it, " });
    line(offer.prompt.as_deref().unwrap_or(b"landing requirements unavailable"), out);
    out.put(b"; documents: ");
    if let Some(commit) = &offer.documents {
        out.put(&crate::documents::commit(commit));
    } else {
        out.put(b"none");
    }
    out.put(b"\n");
    for goal in &offer.goals {
        out.put(b"  goal ");
        line(&goal.name, out);
        out.put(b": ");
        line(&goal.title, out);
        if !goal.after.is_empty() {
            let mut separator = b", after ".as_slice();
            for wait in &goal.after {
                out.put(separator);
                line(wait, out);
                separator = b" and ";
            }
        }
        out.put(b", budget ");
        crate::jig::render::amount(goal.budget, out);
        out.put(b"\n");
    }
}

fn line(words: &[u8], out: &mut Text) {
    let mut from = 0;
    for (at, byte) in words.iter().enumerate() {
        if byte.is_ascii_control() {
            out.words(words.get(from..at).expect("position in words"));
            out.words(b" ");
            from = at.checked_add(1).expect("one control byte");
        }
    }
    out.words(words.get(from..).expect("position in words"));
}

fn short(commit: &[u8; 32], out: &mut Text) {
    let digits = crate::landing::hex(commit);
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
