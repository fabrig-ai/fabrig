//! Render forge resource hold accounts (temper/docs/design/domain/forge/branches.md, 1,
//! and temper/docs/design/domain/forge/change/drift.md, 1).
use alloc::boxed::Box;
use forge::hold_words::drift_change;
use forge::routing::{append, decimal};
use jig_domain_core_vocabulary::tasks as tasks;
use skein_lib::List;
use temper_engine_domain_forge as forge;

#[must_use]
pub fn taken_words(forge: &forge::Domain, resource: &forge::Name, by: u64) -> Box<[u8]> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    resource_words(forge, resource, &mut words);
    append(&mut words, b" is taken by holder ");
    append(&mut words, &decimal(by));
    words.into_boxed()
}

#[must_use]
pub fn drift_words(forge: &forge::Domain, resource: &forge::Name, recorded: Option<&forge::Drift>) -> List<u8> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, b"Resource drift");
    if let Some(drift) = recorded {
        append(&mut words, b" at ");
        append(&mut words, &decimal(drift.at.as_nanos()));
        append(&mut words, b" ns since Unix epoch: ");
        drift_change(&mut words, &drift.change);
        if let forge::DriftChange::Branch { .. } = drift.change
            && let Some(entry) = forge.nearest_write(resource)
        {
            forge::hold_account::last_write(&mut words, entry);
        }
    }
    append(&mut words, b"; ");
    resource_words(forge, resource, &mut words);
    words
}

#[must_use]
pub fn make_words(forge: &forge::Domain, resource: &forge::Name, reason: &[u8]) -> Box<[u8]> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    resource_words(forge, resource, &mut words);
    append(&mut words, b" could not be made: ");
    append(&mut words, reason);
    words.into_boxed()
}

#[must_use]
pub fn lost_words(forge: &forge::Domain, task: u64, attempt: u64, resource: &forge::Name, reason: &[u8]) -> Box<[u8]> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, b"task ");
    append(&mut words, &decimal(task));
    append(&mut words, b"'s ");
    resource_words(forge, resource, &mut words);
    append(&mut words, b" could not be read again after run ");
    append(&mut words, &decimal(attempt));
    append(&mut words, b" ended: ");
    append(&mut words, reason);
    words.into_boxed()
}

#[must_use]
pub fn refused_words(
    forge: &forge::Domain,
    task: Option<u64>,
    operation: &[u8],
    resource: Option<&forge::Name>,
    cause: forge::RefusalCause,
) -> Box<[u8]> {
    let mut context = None;
    if let forge::RefusalCause::Limit { .. } = cause
        && let Some(task) = task
        && let Some(row) = forge.change(task)
    {
        let use_branch = match resource {
            None => true,
            Some(name) => match name.what {
                forge::What::Repository => {
                    name.forge == row.repository.forge && name.repository == row.repository.repository
                }
                forge::What::Branch(_) | forge::What::Pull(_) | forge::What::Issue(_) => false,
            },
        };
        if use_branch {
            context = Some(forge::branch_name(row.repository, &row.branch));
        }
    }
    let resource = context.as_ref().or(resource);
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, operation);
    if let Some(resource) = resource {
        append(&mut words, b" on ");
        resource_words(forge, resource, &mut words);
    }
    let reason = cause.words();
    if let forge::RefusalCause::Limit { .. } = cause {
        let room = tasks::HOLD_ACCOUNT_BYTES
            .saturating_sub(u32::try_from(reason.len()).expect("bounded refusal words"))
            .saturating_sub(2);
        if words.len() > room {
            words.truncate(room.saturating_sub(3));
            append(&mut words, b"...");
        }
    }
    append(&mut words, b": ");
    append(&mut words, &reason);
    words.into_boxed()
}

fn resource_words(forge: &forge::Domain, resource: &forge::Name, words: &mut List<u8>) {
    match &resource.what {
        forge::What::Branch(segments) => {
            append(words, b"branch ");
            for (index, segment) in segments.iter().enumerate() {
                if index > 0 {
                    append(words, b"/");
                }
                append(words, segment);
            }
        }
        forge::What::Repository => append(words, b"repository"),
        forge::What::Pull(number) | forge::What::Issue(number) => {
            append(words, b"item ");
            append(words, &decimal(*number));
        }
    }
    append(words, b" in ");
    let provider = skein_forge::api::Repository { forge: resource.forge, repository: resource.repository };
    if let Some(repository) = forge.repository(provider) {
        append(words, &repository.owner);
        append(words, b"/");
        append(words, &repository.name);
    } else {
        append(words, b"forge ");
        append(words, &decimal(u64::from(resource.forge)));
        append(words, b" repository ");
        append(words, &decimal(u64::from(resource.repository)));
    }
}
