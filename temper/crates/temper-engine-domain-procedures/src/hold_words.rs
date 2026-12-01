//! Resource hold account words from the connector's retained facts.
use alloc::boxed::Box;
use forge::hold_words::{append_recovery, drift_change, effect, findings};
use forge::routing::{append, decimal};
use jig_domain_core::effects::connector::EffectDescription;
use jig_domain_core_vocabulary::{Model, authority, tasks};
use skein_lib::List;
use temper_engine_domain_forge as forge;

pub fn recovery(forge: &forge::Domain, task: u64, words: &mut List<u8>) {
    let previous = if let Some(context) = forge.procedure_context(task) {
        context.revisions.hold
    } else if let Some((_, revision, _)) = forge.task_hold(task) {
        *revision
    } else if let Some(context) = forge.holding_task_context(task) {
        context.revisions.hold
    } else {
        return;
    };
    append_recovery(task, previous.saturating_add(1), words);
}

/// Keep the operation and admission refusal together on the task's account.
#[must_use]
pub fn effect_refusal(
    forge: &forge::Domain,
    task: u64,
    description: &EffectDescription,
    why: jig_domain_core::effects::connector::EffectRefusal,
    findings_: &[authority::Finding],
) -> Box<[u8]> {
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    effect(&mut words, description);
    append(
        &mut words,
        match why {
            jig_domain_core::effects::connector::EffectRefusal::Authority => b" was vetoed by authority",
            jig_domain_core::effects::connector::EffectRefusal::Obsolete => {
                b" was refused: its procedure step or entry is no longer valid"
            }
            jig_domain_core::effects::connector::EffectRefusal::Description => {
                b" was refused: its connector description is invalid"
            }
            jig_domain_core::effects::connector::EffectRefusal::Capacity => {
                b" was refused: effect admission has no room"
            }
            jig_domain_core::effects::connector::EffectRefusal::Dependencies => {
                b" was refused: its dependency is still pending"
            }
            jig_domain_core::effects::connector::EffectRefusal::Proposal => {
                b" was refused: its proposal could not be admitted or addressed"
            }
            jig_domain_core::effects::connector::EffectRefusal::Unavailable => {
                b" was refused: effect admission is unavailable"
            }
        },
    );
    findings(&mut words, findings_);
    recovery(forge, task, &mut words);
    words.into_boxed()
}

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

#[must_use]
pub fn changed_charter_words(
    models: &[Model],
    role: &[u8],
    charter: u32,
    model_and_speed: Option<(u8, Option<skein_lib::Name<32>>)>,
) -> Option<Box<[u8]>> {
    const CHARTER: &[u8] = b", which charter ";
    const DISALLOWED: &[u8] = b" no longer allows";
    const REMEDY: &[u8] = b"; cancel the change or make it again";
    const AT_SPEED: &[u8] = b" at speed ";
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    let charter_number = decimal(u64::from(charter));
    append_hold(&mut words, b"the change's ");
    append_hold(&mut words, role);
    match model_and_speed {
        Some((model, speed)) => {
            append_hold(&mut words, b" choice names model ");
            match models.get(usize::from(model)) {
                Some(configured) => {
                    if let Some(speed) = speed {
                        // Leave room for the speed even when a long model name needs shortening.
                        let tail = AT_SPEED
                            .len()
                            .saturating_add(speed.as_bytes().len())
                            .saturating_add(CHARTER.len())
                            .saturating_add(charter_number.len())
                            .saturating_add(DISALLOWED.len())
                            .saturating_add(REMEDY.len());
                        let room = skein_lib::usize_of(words.room()).saturating_sub(tail);
                        append_hold_name(&mut words, &configured.name, room);
                    } else {
                        append_hold(&mut words, &configured.name);
                    }
                }
                None if speed.is_some() => append_hold(&mut words, &decimal(u64::from(model))),
                None => return None,
            }
            if let Some(speed) = speed {
                append_hold(&mut words, AT_SPEED);
                append_hold(&mut words, speed.as_bytes());
            }
            append_hold(&mut words, CHARTER);
            append_hold(&mut words, &charter_number);
            append_hold(&mut words, DISALLOWED);
        }
        None => {
            append_hold(&mut words, b" charter ");
            append_hold(&mut words, &charter_number);
            append_hold(&mut words, b" is no longer offered");
        }
    }
    append_hold(&mut words, REMEDY);
    Some(words.into_boxed())
}

fn append_hold_name(words: &mut List<u8>, name: &[u8], room: usize) {
    if name.len() <= room {
        append_hold(words, name);
    } else {
        const CUT: &[u8] = b"...";
        let prefix = skein_lib::bytes::utf8_prefix(name, room.saturating_sub(CUT.len()));
        append_hold(words, prefix);
        append_hold(words, CUT);
    }
}

#[must_use]
pub fn executor_refused(findings: &[authority::Finding]) -> bool {
    for finding in findings {
        if let authority::Finding::Executor { .. } = finding {
            return true;
        }
    }
    false
}

fn append_hold(words: &mut List<u8>, bytes: &[u8]) {
    for byte in bytes {
        if words.room() > 0 {
            words.push(*byte).expect("checked hold account room");
        }
    }
}
