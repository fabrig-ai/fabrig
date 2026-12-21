//! Worker payloads and values.
use crate::generated::worker_wire;
use alloc::boxed::Box;
use skein_codec::Reason;
use skein_lib::List;
use temper_protocol_worker_wire::{
    self as wire,
    v1::{self, Record},
};
use temper_service_core::worker_parts;
use temper_worker_domain::wire as worker;

pub use worker_parts::{preparation, work};

/// Encode the worker's typed read, with the run identity supplied by jig.
#[must_use]
pub fn ask(ask: worker::Ask) -> Box<[u8]> {
    let value = worker_wire::ask_to_record(&ask).expect("bounded check report counts");
    drop(ask);
    wire::ask(&value)
}

/// Decode a whole answer before handing its typed snapshot to the worker.
#[must_use]
pub fn answer(bytes: &[u8], limits: &v1::Limits) -> Option<worker::Answer> {
    let mut reader = skein_lib::Reader::new(bytes);
    let answer = v1::Answer::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    worker_wire::answer_to_domain(answer).ok()
}

pub(crate) fn head_to_domain(head: Box<[u8]>) -> Result<Box<[u8]>, Reason> {
    if !wire::red_head(&head) {
        return Err(Reason::Bound);
    }
    Ok(head)
}

/// The worker's decoded workspace with per-repository saved-work branches.
pub type Assigned = worker::Workspace;

#[must_use]
pub(crate) fn job_spec_to_domain(spec: v1::JobSpec) -> worker::JobSpec {
    worker::JobSpec {
        finish: None,
        write: None,
        trial: None,
        land: None,
        warm: None,
        command: spec.command,
        request: spec.request,
        refusal: spec.refusal,
        result: spec.result,
        outdated: spec.outdated,
    }
}

pub(crate) fn trial_request_to_domain(request: v1::TrialRequest) -> worker::TrialRequest {
    worker_wire::trial_request_to_domain(request)
}

pub(crate) fn trial_result_to_record(result: &worker::TrialResult) -> v1::TrialResult {
    worker_wire::trial_result_to_record(result)
}

/// Copy the workspace from its channel record, or give an empty workspace.
#[must_use]
pub fn workspace(items: Option<&v1::Items>) -> Assigned {
    match items {
        Some(items) => worker_parts::workspace(items.clone()),
        None => worker::Workspace {
            confined: false,
            hook_timeout_max_seconds: temper_service_core::limits::HOOK_TIMEOUT_MAX_DEFAULT,
            rerun: None,
            repositories: Box::new([]),
            documents: None,
            files: None,
        },
    }
}

pub(crate) fn offer_title_to_record(bytes: &[u8]) -> Box<[u8]> {
    offer_words(bytes, v1::CEILINGS.offer_facts_title)
}

pub(crate) fn offer_body_to_record(bytes: &[u8]) -> Box<[u8]> {
    offer_words(bytes, v1::CEILINGS.offer_facts_body)
}

#[expect(clippy::disallowed_methods, reason = "take only the valid UTF-8 prefix of a delivery field")]
fn offer_words(bytes: &[u8], limit: u32) -> Box<[u8]> {
    let bytes = match core::str::from_utf8(bytes) {
        Ok(text) => text.as_bytes(),
        Err(error) => bytes.get(..error.valid_up_to()).expect("valid prefix within the field"),
    };
    Box::from(skein_lib::bytes::utf8_prefix(bytes, skein_lib::usize_of(limit)))
}

/// The protocol spells the prepared object id in its full hexadecimal form.
#[must_use]
pub fn guides(read: Box<[worker::Guide]>) -> Box<[u8]> {
    let mut guides = List::with_capacity(u32::try_from(read.len()).expect("bounded guides"));
    for guide in read {
        let commit =
            temper_worker_protocol_git::invocation::hex(temper_worker_domain::checkout::git::Commit::new(guide.commit));
        guides
            .push(v1::Guide {
                repository: guide.repository.into_boxed_bytes(),
                commit,
                path: guide.path.into_boxed_bytes(),
                digest: guide.digest,
                bytes: guide.bytes,
                whole: guide.whole,
            })
            .expect("one row per guide read");
    }
    temper_protocol_worker_wire::guides(&v1::Guides { guides })
}

pub(crate) fn documents_landing_to_record(landing: &worker::Landing) -> v1::DocumentsLanding {
    match landing {
        worker::Landing::Landed { commit } => v1::DocumentsLanding::Landed(v1::Commit { commit: *commit }),
        worker::Landing::Moved => v1::DocumentsLanding::Moved,
        worker::Landing::Explained { failure } => {
            v1::DocumentsLanding::Explained(worker_parts::push_failure_to_record(failure))
        }
        worker::Landing::Failed => v1::DocumentsLanding::Failed,
        worker::Landing::Unchanged => v1::DocumentsLanding::Unchanged,
        worker::Landing::Conflicted { .. } | worker::Landing::Refused => {
            unreachable!("a told documents save has no conflict or admission refusal")
        }
    }
}

/// The worker's value, once its login and author fields pass their rules.
#[must_use]
pub fn value(identity: &v1::Identity) -> Option<crate::identities::Value> {
    use crate::identities::{Entry, Value};
    if !wire::valid(identity) {
        return None;
    }
    Some(match &identity.kind {
        v1::Kind::Forgejo(value) => Value::Forgejo(temper_worker_protocol_git::Identity {
            token: value.token.clone(),
            login: identity.login.clone(),
            name: identity.name.clone(),
            email: identity.email.clone(),
        }),
        v1::Kind::Github(value) => {
            let mut entries = List::with_capacity(value.entries.len());
            for entry in &value.entries {
                entries
                    .push(Entry { account: entry.account, token: entry.token.clone() })
                    .expect("one entry per decoded installation");
            }
            Value::GitHub {
                login: identity.login.clone(),
                name: identity.name.clone(),
                email: identity.email.clone(),
                entries,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_reports_keep_each_tag_and_only_whole_paths_within_left() {
        use temper_protocol_worker_wire::{self as payload, v1::Record};
        // With these fields, 65,536 - (8 + 41 + 2*12) bytes remain for paths;
        // each one puts 4 bytes of length before its 255 bytes.
        const PATH_COUNT: u32 = 512;
        const PATH_BYTES: usize = 255;
        const FIT: usize = 252;
        let mut conflicts = List::with_capacity(PATH_COUNT);
        for index in 0..PATH_COUNT {
            let mut name = [b'x'; PATH_BYTES];
            let digits = skein_lib::Decimal::of(u64::from(index));
            let bytes = digits.as_bytes();
            for (slot, byte) in name.iter_mut().zip(bytes) {
                *slot = *byte;
            }
            conflicts.push(name.as_slice().into()).expect("one path per index");
        }
        let first = worker::Replayed { tag: 17, conflicts: conflicts.into_boxed() };
        let second = worker::Replayed { tag: 28, conflicts: first.conflicts.clone() };
        let work = worker::Work {
            unhanded: Box::new([]),
            unhanded_more: 0,
            documents: None,
            landed: Box::new([worker::Landed { tag: 39, commit: [3; 32], checked: true }]),
            replayed: Box::new([first, second]),
            saved: None,
        };
        let (left, _) = super::work(&work);
        let bytes = payload::left(&left);
        assert!(bytes.len() <= skein_lib::usize_of(payload::LEFT_BYTES));
        let decoded = v1::Left::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("report decodes");
        let rows = decoded.replayed.into_boxed();
        let [first, second] = rows.as_ref() else { panic!("a row for each replay") };
        assert_eq!((first.tag, second.tag), (17, 28));
        assert_eq!(first.conflicts.files.as_slice(), &work.replayed[0].conflicts[..FIT]);
        assert!(second.conflicts.files.is_empty());
    }

    #[test]
    fn documents_end_encodes_the_workers_push_failure() {
        let bytes = ask(worker::Ask::Documents(worker::DocumentsEnd {
            phase: Some(worker::DocumentsSavePhase::RunEnd),
            landing: worker::Landing::Explained {
                failure: worker::PushFailure {
                    repository: None,
                    reason: worker::PushReason::Unreachable,
                    diagnostic: worker::PushDiagnostic::new(b"connection lost", 8),
                },
            },
        }));
        let mut reader = skein_lib::Reader::new(&bytes);
        assert_eq!(
            v1::Ask::decode(&v1::CEILINGS, &mut reader).unwrap(),
            v1::Ask::Documents(v1::DocumentsEnd {
                phase: Some(v1::DocumentsSavePhase::RunEnd),
                landing: v1::DocumentsLanding::Explained(v1::PushFailure {
                    repository: None,
                    reason: v1::PushReason::Unreachable,
                    diagnostic: v1::Diagnostic { output: b"connection lost".as_slice().into(), cut: 8 },
                }),
            })
        );
        assert!(reader.is_empty());
    }

    #[test]
    fn offer_words_stop_before_a_character_that_crosses_either_bound() {
        use temper_protocol_worker_wire::{self as payload, v1::Record};
        let mut title = "t".repeat(skein_lib::usize_of(v1::CEILINGS.offer_facts_title) - 1);
        let mut body = "b".repeat(skein_lib::usize_of(v1::CEILINGS.offer_facts_body) - 1);
        let title_len = title.len();
        let body_len = body.len();
        title.push('é');
        body.push('é');
        let ask = worker::Ask::Admit {
            documents_parent: None,
            merge_base: None,
            finish_hook: false,
            claims: None,
            documents: None,
            tag: 17,
            branch: b"offer".as_slice().into(),
            expected: Some([2; 32]),
            commit: [3; 32],
            rewind: false,
            offer: Some(worker::OfferFacts {
                wake: false,
                goals: temper_worker_domain_checkout::goals::Delivery::NotRead,
                way: Some(b"land".as_slice().into()),
                hook: Some(Box::from([b'f'; 64])),
                title: title.as_bytes().into(),
                body: body.as_bytes().into(),
                finish: worker::FinishHook::Same,
            }),
        };
        let record = worker_wire::ask_to_record(&ask).expect("bounded ask");
        let bytes = payload::ask(&record);
        let v1::Ask::Admit(admit) =
            v1::Ask::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("ask decodes")
        else {
            panic!("offer ask")
        };
        let facts = admit.offer.expect("offer facts");
        assert_eq!(&*facts.title, &title.as_bytes()[..title_len]);
        assert_eq!(&*facts.body, &body.as_bytes()[..body_len]);
        assert_eq!(facts.way.as_deref(), Some(b"land".as_slice()));
        assert_eq!(facts.hook.as_deref(), Some([b'f'; 64].as_slice()));
    }

    fn items_with_access(access: v1::Access) -> v1::Items {
        let repository = v1::Repository {
            copy: false,
            admit: false,
            tag: 7,
            name: b"work".as_slice().into(),
            remote: b"org/work".as_slice().into(),
            git: None,
            start: v1::Start::Commit(v1::Commit { commit: [1; 32] }),
            access,
            identity: 3,
            account: None,
            save: None,
        };
        let mut repositories = List::with_capacity(1);
        repositories.push(repository).expect("fixture repository");
        v1::Items {
            confined: false,
            files: None,
            offer_answers: false,
            check_offer_way: false,
            read_goals: false,
            read_offer_wake: false,
            documents: None,
            repositories,
            rerun: None,
            hook_timeout_max_seconds: 3600,
        }
    }

    #[test]
    fn writable_access_carries_the_tasks_own_delivery_to_the_domain() {
        for delivered in [None, Some([7; 32])] {
            let access = v1::Access::Writable(v1::Writable {
                offer: None,
                push: b"change/7".as_slice().into(),
                expected: None,
                landing: None,
                delivered,
                pin: None,
            });
            let bytes = wire::items(&items_with_access(access));
            let decoded = v1::Items::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("wire items");
            let translated = workspace(Some(&decoded));
            assert_eq!(
                translated.repositories.first().expect("repository").access,
                temper_worker_domain::wire::Access::Writable {
                    offer: None,
                    push: b"change/7".as_slice().into(),
                    expected: None,
                    landing: None,
                    delivered,
                    pin: None,
                },
            );
        }
    }

    #[test]
    fn a_named_pin_reaches_the_workers_workspace_items() {
        for pin in [None, Some([8; 32])] {
            let access = v1::Access::Writable(v1::Writable {
                offer: None,
                push: b"change/7".as_slice().into(),
                expected: None,
                landing: None,
                delivered: Some([7; 32]),
                pin,
            });
            let bytes = wire::items(&items_with_access(access));
            let decoded = v1::Items::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("wire items");
            let translated = workspace(Some(&decoded));
            assert_eq!(
                translated.repositories.first().expect("repository").access,
                temper_worker_domain::wire::Access::Writable {
                    offer: None,
                    push: b"change/7".as_slice().into(),
                    expected: None,
                    landing: None,
                    delivered: Some([7; 32]),
                    pin,
                }
            );
        }
    }

    #[test]
    fn prefix_access_keeps_every_branch_in_wire_order_without_a_writable_push() {
        let mut branches = List::with_capacity(3);
        for branch in [b"prefix-1".as_slice(), b"prefix-2", b"prefix-3"] {
            branches.push(Box::from(branch)).expect("fixture branches");
        }
        let access = v1::Access::Prefixes(v1::Prefixes { branches });
        let bytes = wire::items(&items_with_access(access));
        let decoded = v1::Items::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("wire items");
        let translated = workspace(Some(&decoded));
        assert_eq!(
            translated.repositories[0].access,
            temper_worker_domain::wire::Access::Prefixes {
                branches: Box::new([
                    Box::from(b"prefix-1".as_slice()),
                    Box::from(b"prefix-2".as_slice()),
                    Box::from(b"prefix-3".as_slice())
                ]),
            }
        );
    }
}
