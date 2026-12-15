//! A delivery's commit fields and smith's delivery terminals (jig's
//! `domain/hosts/README.md`, sections 6 and 7). The fields arrive typed; this keeps
//! temper's policy over them, and translates a push's landings into smith's
//! terminal, push receipts in words (`temper/docs/design/domain/agent/README.md`,
//! section 5) and operator tails as data.

use alloc::boxed::Box;
use skein_lib::{Decimal, List, Writer, bytes};
use smith_host_domain as smith;

use crate::{checkout, wire};

// temper/docs/design/client/forge/repositories.md, 4.
const WORKFLOWS_REFUSAL: &[u8] = b"GitHub refused the push: this change edits `.github/workflows/`, and temper's App on this installation lacks the Workflows permission. Grant it on the App's page on GitHub, or leave the workflow change out.";

#[derive(Debug)]
pub(crate) struct Fields {
    pub(crate) title: Box<[u8]>,
    pub(crate) body: Box<[u8]>,
    pub(crate) way: Option<Box<[u8]>>,
    pub(crate) wake: bool,
}

const MESSAGE_REFUSAL: &[u8] = b"delivery needs bounded title and body";
const WAKE_REFUSAL: &[u8] = b"deliver: `wake` is `yes` or `no`; leave it out for no";

/// The message fits `limit`, the exit has 1 to 32 bytes if supplied, and
/// `wake` takes only `yes` or `no`.
pub(crate) fn fields(fields: smith::Fields, limit: u32) -> Result<Fields, &'static [u8]> {
    let mut title = None;
    let mut body = None;
    let mut way = None;
    let mut wake = None;
    for field in fields.into_value().fields {
        match field.name.as_ref() {
            b"title" if title.is_none() => title = Some(field.value),
            b"body" if body.is_none() => body = Some(field.value),
            // Finish keeps these lines in its result, not in the pushed commit.
            b"raised" => {}
            b"way" if way.is_none() && !field.value.is_empty() && field.value.len() <= 32 => way = Some(field.value),
            b"wake" => {
                let value = field.value.as_ref();
                if wake.is_some() || (value != b"yes" && value != b"no") {
                    return Err(WAKE_REFUSAL);
                }
                wake = Some(value == b"yes");
            }
            _ => return Err(MESSAGE_REFUSAL),
        }
    }
    let title = title.ok_or(MESSAGE_REFUSAL)?;
    let body = body.ok_or(MESSAGE_REFUSAL)?;
    let length = title.len().checked_add(body.len()).ok_or(MESSAGE_REFUSAL)?;
    let length = u32::try_from(length).ok().ok_or(MESSAGE_REFUSAL)?;
    if length > limit || title.is_empty() {
        return Err(MESSAGE_REFUSAL);
    }
    Ok(Fields { title, body, way, wake: wake.unwrap_or(false) })
}

/// jig carries the application's delivery context unchanged to the workspace.
pub(crate) fn context(way: Option<Box<[u8]>>, wake: bool) -> Option<Box<[u8]>> {
    if let Some(way) = way {
        Some(bytes::concat(&[&[u8::from(wake)], &way]))
    } else if wake {
        Some(Box::new([1]))
    } else {
        None
    }
}

pub(crate) fn read_context(context: Option<Box<[u8]>>) -> (Option<Box<[u8]>>, bool) {
    let Some(context) = context else { return (None, false) };
    let (wake, way) = context.split_first().expect("a delivery context begins with wake");
    (if way.is_empty() { None } else { Some(Box::from(way)) }, *wake == 1)
}

#[cfg(test)]
pub(crate) fn landings(
    landings: &[checkout::Landing],
    branches: &[Option<Box<[u8]>>],
    unchecked: bool,
) -> smith::Delivery {
    landings_with_documents(landings, branches, unchecked, None)
}

#[expect(clippy::too_many_lines, reason = "the delivery classifies every checkout terminal in workspace order")]
pub(crate) fn landings_with_documents(
    landings: &[checkout::Landing],
    branches: &[Option<Box<[u8]>>],
    unchecked: bool,
    documents: Option<(&checkout::documents::Saved, &[u8])>,
) -> smith::Delivery {
    let directory = u32::try_from(landings.len()).expect("bounded directories");
    let mut receipts =
        List::with_capacity(directory.checked_add(u32::from(documents.is_some())).expect("one extra mount"));
    let documents = if let Some((outcome, reference)) = documents {
        match document_delivery(directory, outcome, reference, unchecked) {
            Ok(receipt) => receipt,
            Err(delivery) => return delivery,
        }
    } else {
        None
    };
    let mut first = None;
    let mut moved = false;
    let mut standing = None;
    for (directory, landing) in landings.iter().enumerate() {
        let directory = u32::try_from(directory).expect("bounded directories");
        let failure = match landing {
            checkout::Landing::Landed { commit } => {
                receipts
                    .push(receipt(directory, &commit.raw(), branches, unchecked, None))
                    .expect("room for changed directories");
                None
            }
            checkout::Landing::Offered { commit, offer, copy_moved } => {
                let branch = if *copy_moved { Some(delivery_branch(directory, branches)) } else { None };
                let receipt = smith::Receipt::new(directory, offer_text(&commit.raw(), offer, branch, false));
                receipts.push(receipt.expect("bounded offer receipt")).expect("one receipt per directory");
                None
            }
            checkout::Landing::OfferStanding { commit, offer } => {
                if standing.is_none() {
                    standing = Some((commit, offer));
                }
                None
            }
            checkout::Landing::Prefixes { commit, branch } => {
                let receipt = smith::Receipt::new(directory, receipt_text(&commit.raw(), branch, false, None));
                receipts
                    .push(receipt.expect("prepare branch and commit validated at admission"))
                    .expect("one receipt per directory");
                None
            }
            checkout::Landing::CaughtUp { .. } => Some(refused(directory, None,
                b"a dependency you started from landed; its landing branch is merged into your checkout: deliver again")),
            checkout::Landing::CaughtUpConflict { files } => Some(refused(directory, first_path(files),
                b"a dependency you started from landed; settle the files in conflict with its landing branch and deliver again")),
            checkout::Landing::CaughtUpSaved { commit, tip } => {
                receipts.push(receipt(directory, &commit.raw(), branches, true, Some(&tip.raw())))
                    .expect("room for changed directories");
                None
            }
            checkout::Landing::DesignMerged { commit, tip } => {
                receipts
                    .push(receipt(directory, &commit.raw(), branches, unchecked, Some(&tip.raw())))
                    .expect("room for changed directories");
                None
            }
            checkout::Landing::Moved => {
                moved = true;
                None
            }
            checkout::Landing::Unchanged => None,
            checkout::Landing::Conflicted { files } => {
                Some(refused(directory, first_path(files), b"resolve conflict markers before delivering"))
            }
            checkout::Landing::DesignConflict { files } => {
                Some(refused(directory, first_path(files), b"settle the files in conflict and deliver again"))
            }
            checkout::Landing::DesignCode { path, goal_plan } => Some(match goal_plan {
                Some(why) => plan_refusal(directory, path, why.words()),
                None => refused(
                    directory,
                    Some(path),
                    b"a delivery to the goal branch carries Markdown only; code goes through a change",
                ),
            }),
            checkout::Landing::DesignMoving => {
                Some(refused(directory, None, b"the goal branch kept moving; deliver again"))
            }
            checkout::Landing::DesignUnchecked => {
                Some(refused(directory, None, b"the goal branch takes checked deliveries alone; deliver instead"))
            }
            checkout::Landing::Unadmitted { words } => Some(refused(directory, None, words)),
            checkout::Landing::Refused => {
                Some(failed(directory, smith::DeliveryReason::RefusedByTarget, &smith::Diagnostic::empty()))
            }
            checkout::Landing::Failed | checkout::Landing::Aborted => {
                Some(failed(directory, smith::DeliveryReason::Unknown, &smith::Diagnostic::empty()))
            }
            checkout::Landing::Explained { fault, diagnostic } => Some(explained(directory, *fault, diagnostic)),
        };
        if first.is_none() {
            first = failure;
        }
    }
    if let Some(receipt) = documents {
        receipts.push(receipt).expect("room for documents receipt");
    }
    if moved {
        smith::Delivery::Stale
    } else if let Some(failed) = first {
        failed
    } else if receipts.is_empty() {
        let why = if let Some((commit, offer)) = standing {
            Some(smith::NothingWhy::new(offer_text(&commit.raw(), offer, None, true)).expect("bounded standing offer"))
        } else {
            None
        };
        smith::Delivery::Nothing(why)
    } else {
        smith::Delivery::Delivered(
            smith::Delivered::new(receipts.into_boxed()).expect("one unique receipt per changed directory"),
        )
    }
}

#[expect(clippy::result_large_err, reason = "smith's fixed diagnostic travels inline")]
fn document_delivery(
    directory: u32,
    saved: &checkout::documents::Saved,
    reference: &[u8],
    unchecked: bool,
) -> Result<Option<smith::Receipt>, smith::Delivery> {
    use checkout::{Landing, documents::Saved};
    let landing = match saved {
        Saved::Invalid(invalid) => return Err(refused(directory, Some(&invalid.name), &invalid.words())),
        Saved::Landing(landing) => landing.as_ref(),
        Saved::Untold { words } => {
            return Err(failed(directory, smith::DeliveryReason::RefusedByTarget, &smith::Diagnostic::new(words, 0)));
        }
    };
    match landing {
        Landing::Landed { commit } => Ok(Some(
            smith::Receipt::new(directory, receipt_text(&commit.raw(), reference, unchecked, None))
                .expect("bounded documents ref and commit"),
        )),
        Landing::Unchanged => Ok(None),
        Landing::Moved => Err(smith::Delivery::Stale),
        Landing::Unadmitted { words } => Err(refused(directory, None, words)),
        Landing::Failed | Landing::Aborted => {
            Err(failed(directory, smith::DeliveryReason::Unknown, &smith::Diagnostic::empty()))
        }
        Landing::Explained { fault, diagnostic } => Err(explained(directory, *fault, diagnostic)),
        Landing::Refused
        | Landing::Conflicted { .. }
        | Landing::Prefixes { .. }
        | Landing::CaughtUp { .. }
        | Landing::CaughtUpSaved { .. }
        | Landing::CaughtUpConflict { .. }
        | Landing::DesignMerged { .. }
        | Landing::DesignConflict { .. }
        | Landing::DesignCode { .. }
        | Landing::DesignMoving
        | Landing::DesignUnchecked
        | Landing::Offered { .. }
        | Landing::OfferStanding { .. } => unreachable!("documents do not merge, project branches or offer"),
    }
}

fn plan_refusal(directory: u32, path: &[u8], why: &[u8]) -> smith::Delivery {
    let prefix = b"a goal's .goal/ holds regular Markdown files at its top level, within bounds: ".as_slice();
    let fixed = prefix.len().checked_add(why.len()).expect("fixed refusal words");
    let room = smith::DeliveryRefusal::CAPACITY.checked_sub(fixed).expect("fixed refusal fits");
    // The marker still names the full path with a checkout path cap above the explanation's room.
    let (name, separator): (&[u8], &[u8]) =
        if path.len() <= room.saturating_sub(2) { (path, b": ") } else { (b"", b"") };
    let size = fixed
        .checked_add(name.len())
        .expect("bounded refusal name")
        .checked_add(separator.len())
        .expect("bounded refusal separator");
    let parts = [prefix, name, separator, why];
    let mut text = Writer::new(size);
    for part in parts {
        text.put(part).expect("bounded refusal words");
    }
    refused(directory, Some(path), &text.finish())
}

fn first_path(files: &[Box<[u8]>]) -> Option<&[u8]> {
    match files.first() {
        Some(path) => Some(path),
        None => None,
    }
}

fn refused(directory: u32, path: Option<&[u8]>, words: &[u8]) -> smith::Delivery {
    let marker = match path {
        Some(path) => Some(smith::Marker::new(directory, path.into()).expect("validated checkout path")),
        None => None,
    };
    smith::Delivery::Refused(smith::DeliveryRefusal::new(marker, words.into()).expect("bounded delivery feedback"))
}

fn receipt(
    directory: u32,
    commit: &[u8; 32],
    branches: &[Option<Box<[u8]>>],
    unchecked: bool,
    merged: Option<&[u8; 32]>,
) -> smith::Receipt {
    let branch = delivery_branch(directory, branches);
    smith::Receipt::new(directory, receipt_text(commit, branch, unchecked, merged)).expect("bounded commit receipt")
}

fn delivery_branch(directory: u32, branches: &[Option<Box<[u8]>>]) -> &[u8] {
    branches
        .get(skein_lib::usize_of(directory))
        .expect("every item has a branch slot")
        .as_deref()
        .expect("a landed repository is writable")
}

fn head_width(commit: &[u8; 32]) -> usize {
    if commit.get(20..).expect("fixed id") == [0; 12] { 20 } else { 32 }
}

fn put_head(text: &mut Writer, commit: &[u8; 32]) {
    for byte in commit.get(..head_width(commit)).expect("fixed id") {
        let high = *b"0123456789abcdef".get(usize::from(byte >> 4_u8)).expect("hex nibble");
        let low = *b"0123456789abcdef".get(usize::from(byte & 15)).expect("hex nibble");
        text.put(&[high, low]).expect("two characters per commit byte");
    }
}

const TO_BRANCH: &[u8] = b" to branch ";
const DETACHED: &[u8] = b"; your checkout stays detached, as expected";

fn offer_text(commit: &[u8; 32], offer: &checkout::Offer, branch: Option<&[u8]>, standing: bool) -> Box<[u8]> {
    let number = Decimal::of(u64::from(offer.number));
    let (way_prefix, way, way_suffix): (&[u8], &[u8], &[u8]) = match &offer.way {
        Some(way) => (b", way `", way, b"`"),
        None => (b"", b"", b""),
    };
    let name = b"offer ".as_slice();
    let digits = number.as_bytes();
    let label = [name, digits, way_prefix, way, way_suffix];
    let (prefix, between, suffix, cap): (&[u8], &[u8], &[u8], usize) = if standing {
        (b"", b", already stands at ", b" with these documents: nothing new was offered", smith::NothingWhy::CAPACITY)
    } else if branch.is_some() {
        (b"pushed ", b"; ", DETACHED, smith::Receipt::CAPACITY)
    } else {
        (b"", b", at ", DETACHED, smith::Receipt::CAPACITY)
    };
    let mut base = head_width(commit).checked_mul(2).expect("fixed commit digits");
    for part in [prefix, between, suffix, name, digits, way_prefix, way, way_suffix] {
        base = base.checked_add(part.len()).expect("bounded offer words");
    }
    let (branch_prefix, branch): (&[u8], &[u8]) = match branch {
        Some(branch) if branch.len() <= cap.saturating_sub(base).saturating_sub(TO_BRANCH.len()) => (TO_BRANCH, branch),
        Some(_) | None => (b"", b""),
    };
    let len = base
        .checked_add(branch_prefix.len())
        .expect("bounded branch prefix")
        .checked_add(branch.len())
        .expect("bounded offer words");
    let mut text = Writer::new(len);
    if prefix.is_empty() {
        for part in label {
            text.put(part).expect("measured offer label");
        }
        text.put(between).expect("measured offer separator");
        put_head(&mut text, commit);
    } else {
        text.put(prefix).expect("measured receipt prefix");
        put_head(&mut text, commit);
        for part in [branch_prefix, branch, between] {
            text.put(part).expect("measured receipt branch and separator");
        }
        for part in label {
            text.put(part).expect("measured offer label");
        }
    }
    text.put(suffix).expect("measured offer suffix");
    text.finish()
}

fn receipt_text(commit: &[u8; 32], branch: &[u8], unchecked: bool, merged: Option<&[u8; 32]>) -> Box<[u8]> {
    let prefix: &[u8] = if unchecked { b"saved " } else { b"pushed " };
    let suffix: &[u8] =
        if unchecked { b", unchecked: no check ran; your checkout stays detached, as expected" } else { DETACHED };
    let merge_prefix: &[u8] = if unchecked { b", merging the landing tip " } else { b", merging its tip " };
    let width = head_width(commit);
    let merged_size = match merged {
        Some(tip) => merge_prefix
            .len()
            .checked_add(head_width(tip).checked_mul(2).expect("fixed digits"))
            .expect("fixed merge prefix")
            .checked_add(b" first".len())
            .expect("fixed merge suffix"),
        None => 0,
    };
    let base = width
        .checked_mul(2)
        .expect("fixed commit digits")
        .checked_add(prefix.len())
        .expect("fixed receipt prefix")
        .checked_add(suffix.len())
        .expect("fixed receipt suffix")
        .checked_add(merged_size)
        .expect("fixed merged tip");
    let room = smith::Receipt::CAPACITY
        .checked_sub(base)
        .expect("fixed receipt fits")
        .checked_sub(TO_BRANCH.len())
        .expect("branch prefix fits");
    let branch = if branch.len() <= room { Some(branch) } else { None };
    let len = match branch {
        Some(branch) => base
            .checked_add(TO_BRANCH.len())
            .expect("branch prefix fits")
            .checked_add(branch.len())
            .expect("checked branch fits"),
        None => base,
    };
    let mut text = Writer::new(len);
    text.put(prefix).expect("measured receipt prefix");
    put_head(&mut text, commit);
    if let Some(branch) = branch {
        text.put(TO_BRANCH).expect("measured branch prefix");
        text.put(branch).expect("measured branch");
    }
    if let Some(tip) = merged {
        text.put(merge_prefix).expect("measured merge prefix");
        put_head(&mut text, tip);
        text.put(b" first").expect("measured merge suffix");
    }
    text.put(suffix).expect("measured receipt suffix");
    text.finish()
}

fn failed(directory: u32, reason: smith::DeliveryReason, diagnostic: &smith::Diagnostic) -> smith::Delivery {
    smith::Delivery::Failed(smith::DeliveryFailure { directory, reason, diagnostic: *diagnostic })
}

fn explained(
    directory: u32,
    fault: checkout::git::Fault,
    diagnostic: &checkout::git::PushDiagnostic,
) -> smith::Delivery {
    let output = diagnostic.output();
    let cut = diagnostic.cut();
    let diagnostic = if fault == checkout::git::Fault::Workflows {
        let room = smith::Diagnostic::CAPACITY
            .checked_sub(WORKFLOWS_REFUSAL.len())
            .expect("the workflow refusal fits")
            .checked_sub(1)
            .expect("room for the newline");
        let kept = output.len().min(room);
        let dropped = output.len().checked_sub(kept).expect("bounded diagnostic prefix");
        let cut = cut.saturating_add(u64::try_from(dropped).expect("a byte length fits in u64"));
        let words = bytes::concat(&[WORKFLOWS_REFUSAL, b"\n", output.get(..kept).expect("bounded diagnostic prefix")]);
        smith::Diagnostic::new(&words, cut)
    } else {
        smith::Diagnostic::new(output, cut)
    };
    failed(directory, reason(crate::translate::push_reason(fault)), &diagnostic)
}

fn reason(reason: wire::PushReason) -> smith::DeliveryReason {
    match reason {
        wire::PushReason::MissingRepository | wire::PushReason::MissingBranch | wire::PushReason::MissingCommit => {
            smith::DeliveryReason::Missing
        }
        wire::PushReason::Refused | wire::PushReason::Workflows => smith::DeliveryReason::RefusedByTarget,
        wire::PushReason::Unreachable => smith::DeliveryReason::Unreachable,
        wire::PushReason::Broken => smith::DeliveryReason::Broken,
        wire::PushReason::TimedOut => smith::DeliveryReason::TimedOut,
        wire::PushReason::Cancelled => smith::DeliveryReason::Cancelled,
        wire::PushReason::Unavailable => smith::DeliveryReason::Unavailable,
        wire::PushReason::Busy => smith::DeliveryReason::Busy,
        wire::PushReason::TooLarge => smith::DeliveryReason::TooLarge,
        wire::PushReason::Nothing | wire::PushReason::Unknown => smith::DeliveryReason::Unknown,
    }
}
