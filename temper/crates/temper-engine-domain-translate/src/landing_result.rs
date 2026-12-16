//! Landing results in the task's words (temper/docs/design/domain/root-translation.md, 1).
use alloc::boxed::Box;
use skein_lib::List;
use temper_engine_domain_forge::{self as forge, change_words::landing_words, commit_text, routing::append};

/// Render the landing identity, verification and report within the task's window.
#[must_use]
pub fn words(
    forge: &forge::Domain,
    task: u64,
    merge: &skein_forge::api::Commit,
    pull: Option<u64>,
    bound: u32,
    cancelled: bool,
) -> Box<[u8]> {
    let row = forge.change(task).expect("landed change");
    let verification = verification_words(forge, row, merge, bound, cancelled);
    let mut out = change_landing_identity(forge, row, merge, pull, bound, &verification);
    let digits = commit_text(merge);
    let short = digits.get(..12).expect("a commit has at least 40 hexadecimal digits");
    let mut line = List::uncapped();
    if let Some(pull) = pull {
        if skein_lib::bytes::find(out.as_slice(), b"\npull request #").is_some() {
            append(&mut line, b"\nLanded: pull request #");
            append(&mut line, skein_lib::Decimal::of(pull).as_bytes());
            append(&mut line, b" merged into ");
        }
    } else {
        let method =
            if let Some(temper_engine_domain_forge_change::DirectLand::Landed { merged: Some(false), .. }) = row.land {
                b"\nLanded: squashed into ".as_slice()
            } else {
                b"\nLanded: merged into "
            };
        append(&mut line, method);
    }
    if !line.is_empty() {
        append(&mut line, &row.base);
        append(&mut line, b" as ");
        append(&mut line, short);
        append(&mut line, b".");
        if line.len() <= out.room() {
            append(&mut out, line.as_slice());
        }
    }
    let room = out.room().saturating_sub(1);
    let evidence = if pull.is_some() {
        let Some(head) = row.change.last_head else { return out.into_boxed() };
        row.result.reported(&row.report, &head, bound)
    } else {
        row.result.direct_words(bound)
    };
    if let Some(evidence) = evidence.fitted(room) {
        append(&mut out, b"\n");
        append(&mut out, &evidence);
    }
    out.into_boxed()
}

/// Describe the landing's verification, within the task's window.
#[must_use]
pub fn verification_words(
    forge: &forge::Domain,
    row: &forge::ChangeRow,
    merge: &skein_forge::api::Commit,
    bound: u32,
    cancelled: bool,
) -> Box<[u8]> {
    forge::change_words::verification_words(
        &row.change.state,
        forge.landing_verification(row.repository, merge),
        forge.change_ends_at_landing(row.task),
        forge.change_waits_landed(row.task),
        cancelled,
        bound,
    )
}

/// Put verification inside the task document's window before spending room on the pull.
fn change_landing_identity(
    forge: &forge::Domain,
    row: &forge::ChangeRow,
    merge: &skein_forge::api::Commit,
    pull: Option<u64>,
    bound: u32,
    verification: &[u8],
) -> List<u8> {
    let repository = forge.repository(row.repository);
    let configured = forge.configured(row.repository.forge);
    let reserve = verification.len().saturating_add(1);
    let digits = commit_text(merge);
    let keep_verification =
        !verification.is_empty() && digits.len().saturating_add(reserve) <= skein_lib::usize_of(bound);
    let identity_bound = if keep_verification {
        bound.saturating_sub(u32::try_from(reserve).expect("verification within bound"))
    } else {
        bound
    };
    let identity = if let Some(pull) = pull {
        landing_words(merge, identity_bound, repository, pull, configured)
    } else {
        let end = digits.len().min(skein_lib::usize_of(identity_bound));
        Box::from(digits.get(..end).expect("bounded commit text"))
    };
    let mut out = List::with_capacity(bound);
    let id_end = skein_lib::bytes::find(&identity, b"\n").unwrap_or(identity.len());
    append(&mut out, identity.get(..id_end).expect("id within landing words"));
    if keep_verification {
        append(&mut out, b"\n");
        append(&mut out, verification);
    }
    append(&mut out, identity.get(id_end..).expect("pull within landing words"));
    out
}
