//! Retained procedure and resource hold accounts.
use crate as forge;
use crate::routing::{append, decimal};
use jig_domain_core_vocabulary::authority;
use jig_domain_core_vocabulary::effects::connector::EffectDescription;
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;

/// The executor's authority identity in words.
pub fn executor(words: &mut List<u8>, executor: authority::Executor) {
    append_executor(words, executor.contract());
}

fn append_executor(words: &mut List<u8>, executor: jig_domain_contract::ops::AuthorityExecutor) {
    let (kind, number) = executor.words();
    append(words, kind);
    append(words, b" ");
    append(words, &decimal(u64::from(number)));
}

pub fn findings(words: &mut List<u8>, findings: &[authority::Finding]) {
    for value in findings {
        append(words, b"; ");
        finding(words, value, None);
    }
}

fn finding(words: &mut List<u8>, value: &authority::Finding, role: Option<u32>) {
    let clause: &[u8] = match value {
        authority::Finding::Executor { source, executor: Some(executor) } => {
            executor_refusal(words, *source, *executor, role);
            return;
        }
        authority::Finding::Executor { executor: None, .. } => b"executor outside its delegation authority",
        authority::Finding::Authority { source, lacks, executor } => {
            let mut lacks = *lacks;
            if lacks.executors
                && let Some(executor) = executor
            {
                executor_refusal(words, *source, *executor, role);
                lacks.executors = false;
                authority_lacks(words, lacks, b"; lacks ");
            } else {
                authority_lacks(words, lacks, b"lacks ");
            }
            return;
        }
        authority::Finding::Tasks { .. } => b"no remaining task authority",
        authority::Finding::Oversized => b"request exceeds its configured bounds",
        authority::Finding::UnknownProject => b"project policy missing",
        authority::Finding::UnknownRole => b"role missing",
        authority::Finding::Spend { .. } | authority::Finding::RunBudget => b"insufficient spend for the delegate",
        authority::Finding::Grant { .. } => b"operation has no authority grant",
        authority::Finding::Required { .. } => b"required fact missing or pending",
        authority::Finding::Failed { .. } => b"required fact failed",
        authority::Finding::Unguarded { .. } => b"required fact cannot be guarded",
        authority::Finding::ResourceAccess => b"resource access refused",
        authority::Finding::ResourceUnavailable => b"resource unavailable",
        authority::Finding::Tool => b"tool family not granted",
        authority::Finding::Arithmetic => b"authority accounting overflow",
        authority::Finding::RunCap => b"run budget exceeds its cap",
        authority::Finding::Deadline => b"deadline passed",
        authority::Finding::Account => b"model account unusable",
        authority::Finding::Writer => b"resource has another writer",
        authority::Finding::Reference => b"task reference not granted",
        authority::Finding::Scope { .. } => b"note scope not granted",
        authority::Finding::Price { .. } => b"effect price exceeds its funding",
        authority::Finding::Unpermitted => b"request not permitted",
        authority::Finding::Undecidable => b"proposal decision not permitted",
        authority::Finding::PeriodSpend => b"period spend exceeds its ceiling",
    };
    append(words, clause);
}

fn executor_refusal(
    words: &mut List<u8>,
    source: authority::Source,
    executor: jig_domain_contract::ops::AuthorityExecutor,
    role: Option<u32>,
) {
    append_executor(words, executor);
    let clause: &[u8] = match source {
        authority::Source::Task => b" is outside this task's own delegation, kept from when it was made; a restart on a build that brings it adds it once the project's policy holds it",
        authority::Source::Role => {
            if let Some(role) = role {
                append(words, b" is outside role ");
                append(words, &decimal(u64::from(role)));
                b"'s delegation; the project's owners add it to the role"
            } else {
                b" is outside the project role's delegation; the project's owners add it to the role"
            }
        }
        authority::Source::Project => b" is outside the project's policy; its owners add it to the ceiling and the role",
        authority::Source::Deployment => b" is outside the deployment's rules; an owner of the deployment adds it to the rules",
    };
    append(words, clause);
}

fn authority_lacks(words: &mut List<u8>, lacks: authority::Lacks, prefix: &[u8]) {
    let mut first = true;
    for (missing, name) in [
        (lacks.tools, b"tool authority".as_slice()),
        (lacks.grants, b"resource grants"),
        (lacks.executors, b"executor authority"),
        (lacks.tasks, b"task capacity"),
        (lacks.depth, b"delegation depth"),
        (lacks.spend, b"spend"),
        (lacks.deadline, b"deadline authority"),
        (lacks.notes, b"note scopes"),
        (lacks.models, b"models"),
    ] {
        if missing {
            append(words, if first { prefix } else { b", " });
            append(words, name);
            first = false;
        }
    }
}

pub fn effect(words: &mut List<u8>, description: &EffectDescription) {
    append(
        words,
        match description.effect.kind {
            3 => b"open pull request",
            4 => b"merge pull request",
            5 => b"post review",
            6 => b"set status",
            7 => b"post comment",
            8 => b"create issue",
            9 => b"create branch",
            10 => b"edit pull request",
            11 => b"update pull request",
            12 => b"close or reopen pull request",
            13 => b"edit issue",
            14 => b"set reviewers",
            15 => b"delete branch",
            16 => b"dispatch workflow",
            17 => b"rerun job",
            19 => b"fast-forward branch",
            _ => b"forge effect",
        },
    );
    append(words, b" on ");
    for (index, segment) in description.effect.name.segments.iter().enumerate() {
        if index > 0 {
            append(words, b"/");
        }
        append(words, segment);
    }
    if words.len() > 180 {
        words.truncate(177);
        append(words, b"...");
    }
}

const FINDING_SEPARATOR: &[u8] = b"; ";
const CUT: &[u8] = b"...";

/// Keep whole findings in order where they fit, reserving both the cut mark and recovery commands.
/// Task steps draw authority from their task, not a role; a role-backed caller supplies its checked role.
pub fn findings_with_recovery(
    task: u64,
    revision: u64,
    words: &mut List<u8>,
    findings: &[authority::Finding],
    role: Option<u32>,
) {
    let tail = recovery_tail(task, revision);
    let room = room_before_recovery(&tail);
    if words.len() > room {
        cut_at_character(words, room);
    } else {
        let start = words.len();
        let mut left = findings;
        let mut clause = List::uncapped();
        while let Some((value, rest)) = left.split_first() {
            clause.truncate(0);
            append(&mut clause, FINDING_SEPARATOR);
            finding(&mut clause, value, role);
            let available = room.saturating_sub(words.len());
            let limit = if rest.is_empty() { available } else { available.saturating_sub(3) };
            if clause.len() <= limit {
                append(words, clause.as_slice());
                left = rest;
                continue;
            }
            if words.len() == start {
                append(words, clause.as_slice());
                cut_at_character(words, room);
            } else {
                append(words, CUT);
            }
            break;
        }
    }
    append(words, tail.as_slice());
}

pub fn append_recovery(task: u64, revision: u64, words: &mut List<u8>) {
    let tail = recovery_tail(task, revision);
    let room = room_before_recovery(&tail);
    if words.len() > room {
        cut_at_character(words, room);
    }
    append(words, tail.as_slice());
}

fn recovery_tail(task: u64, revision: u64) -> List<u8> {
    let mut tail = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut tail, b"; resolve this reason, then task release ");
    append(&mut tail, &decimal(task));
    append(&mut tail, b" --hold ");
    append(&mut tail, &decimal(revision));
    append(&mut tail, b"; or task cancel ");
    append(&mut tail, &decimal(task));
    append(&mut tail, b" REASON");
    tail
}

fn room_before_recovery(tail: &List<u8>) -> u32 {
    tasks::HOLD_ACCOUNT_BYTES.checked_sub(tail.len()).expect("recovery fits the account")
}

fn cut_at_character(words: &mut List<u8>, room: u32) {
    let room = skein_lib::usize_of(room).saturating_sub(CUT.len());
    let prefix = skein_lib::bytes::utf8_prefix(words.as_slice(), room);
    words.truncate(u32::try_from(prefix.len()).expect("bounded hold account"));
    append(words, CUT);
}

pub fn drift_change(words: &mut List<u8>, change: &forge::DriftChange) {
    match change {
        forge::DriftChange::Branch { expected, observed } => {
            append(words, b"expected ");
            append(words, &forge::commit_text(expected));
            match observed {
                Some(head) => {
                    append(words, b", found ");
                    append(words, &forge::commit_text(head));
                }
                None => append(words, b", found deletion"),
            }
        }
        forge::DriftChange::PullClosed { number } => {
            append(words, b"pull request closed: ");
            append(words, &decimal(*number));
        }
        forge::DriftChange::Retargeted { before, after, .. } => {
            append(words, b"retargeted from ");
            append(words, before);
            append(words, b" to ");
            append(words, after);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use authority::{Executor, Finding, Source};

    const TAIL: &[u8] = b"; resolve this reason, then task release 70 --hold 8; or task cancel 70 REASON";

    #[test]
    fn each_missing_executor_names_the_holder_and_who_can_widen_it() {
        for (source, executor, expected) in [
            (Source::Task, Some(Executor::Charter(2).contract()), b"; charter 2 is outside this task's own delegation, kept from when it was made; a restart on a build that brings it adds it once the project's policy holds it".as_slice()),
            (Source::Role, Some(Executor::Procedure(3).contract()), b"; procedure 3 is outside role 17's delegation; the project's owners add it to the role"),
            (Source::Project, Some(Executor::Role(4).contract()), b"; role 4 is outside the project's policy; its owners add it to the ceiling and the role"),
            (Source::Deployment, Some(Executor::Job(5).contract()), b"; job 5 is outside the deployment's rules; an owner of the deployment adds it to the rules"),
            (Source::Task, None, b"; executor outside its delegation authority"),
        ] {
            let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
            let finding = Finding::Executor { source, executor };
            findings_with_recovery(70, 8, &mut words, &[finding], Some(17));
            assert_eq!(words.as_slice().strip_suffix(TAIL), Some(expected));
        }
    }

    #[test]
    fn a_ceiling_hold_names_the_missing_executor_before_other_lacks() {
        let charter = Some(Executor::Charter(19).contract());
        for (source, executor, mixed, expected) in [
            (Source::Project, charter, false, b"; charter 19 is outside the project's policy; its owners add it to the ceiling and the role".as_slice()),
            (Source::Deployment, charter, false, b"; charter 19 is outside the deployment's rules; an owner of the deployment adds it to the rules"),
            (Source::Role, charter, false, b"; charter 19 is outside the project role's delegation; the project's owners add it to the role"),
            (Source::Deployment, charter, true, b"; charter 19 is outside the deployment's rules; an owner of the deployment adds it to the rules; lacks tool authority, task capacity"),
            (Source::Deployment, None, false, b"; lacks executor authority"),
            (Source::Deployment, None, true, b"; lacks tool authority, executor authority, task capacity"),
        ] {
            let lacks = authority::Lacks {
                tools: mixed, grants: false, executors: true, tasks: mixed, depth: false,
                spend: false, deadline: false, notes: false, models: false,
            };
            let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
            findings(&mut words, &[Finding::Authority { source, lacks, executor }]);
            assert_eq!(words.as_slice(), expected);
        }
    }

    #[test]
    fn each_effect_kind_names_its_operation_and_its_resource() {
        for (kind, operation) in [
            (3, "open pull request"),
            (4, "merge pull request"),
            (6, "set status"),
            (9, "create branch"),
            (12, "close or reopen pull request"),
            (15, "delete branch"),
            (16, "dispatch workflow"),
            (17, "rerun job"),
            (19, "fast-forward branch"),
            (u16::MAX, "forge effect"),
        ] {
            let description = EffectDescription {
                connector: 0,
                purpose: 1,
                effect: authority::Effect {
                    connector: 0,
                    kind,
                    name: authority::Name {
                        segments: Box::new([
                            b"forge".as_slice().into(),
                            b"org".as_slice().into(),
                            b"repo".as_slice().into(),
                        ]),
                    },
                    state: [0; 32],
                    price: None,
                    access: authority::EffectAccess::Owned,
                    additional: Box::new([]),
                    guards: Box::new([]),
                },
            };
            let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
            effect(&mut words, &description);
            assert_eq!(words.as_slice(), format!("{operation} on forge/org/repo").as_bytes(), "kind {kind}");
        }
    }

    #[test]
    fn a_full_account_keeps_whole_findings_then_the_way_out() {
        let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
        let prefix = b"Delegate refused";
        append(&mut words, prefix);
        let lack = b"; job 4294967295 is outside this task's own delegation, kept from when it was made; a restart on a build that brings it adds it once the project's policy holds it";
        let finding = Finding::Executor { source: Source::Task, executor: Some(Executor::Job(u32::MAX).contract()) };
        findings_with_recovery(70, 8, &mut words, &[finding; 4], None);
        let mut rest = words.as_slice();
        for part in [prefix.as_slice(), lack, lack, CUT, TAIL] {
            rest = rest.strip_prefix(part).expect("whole account part");
        }
        assert_eq!(rest, []);
        assert!(words.len() <= tasks::HOLD_ACCOUNT_BYTES);
    }

    #[test]
    fn a_cut_at_the_recovery_boundary_keeps_whole_characters() {
        let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
        let room = usize::try_from(tasks::HOLD_ACCOUNT_BYTES).unwrap() - TAIL.len();
        let bytes = [b'x'; 512];
        let prefix = bytes.get(..room - CUT.len() - 1).unwrap();
        append(&mut words, prefix);
        append(&mut words, "é and a long reason".as_bytes());
        append_recovery(70, 8, &mut words);
        let cut = words.as_slice().strip_suffix(TAIL).expect("uncut recovery");
        assert_eq!(cut.strip_suffix(CUT), Some(prefix));
    }
}
