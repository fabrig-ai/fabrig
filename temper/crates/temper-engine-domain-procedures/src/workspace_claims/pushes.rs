//! Apply a fenced attempt's workspace writes at the forge boundary.
use skein_forge::api::Commit;
use skein_lib::{Env, Queue, Wall};
use temper_engine_domain_boundary::wire::Answer;
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::branch_what;

#[must_use]
pub fn unadmitted(words: &[u8]) -> Answer {
    Answer::Unadmitted { words: words.into() }
}

#[expect(clippy::too_many_arguments, reason = "the worker's proposed write stays beside its fenced sender")]
#[must_use]
pub fn admit(
    forge: &mut forge::Domain,
    env: &Env<forge::Limits>,
    name: &forge::Name,
    sender: forge::Sender,
    expected: Option<Commit>,
    commit: Commit,
    copy: forge::CopyPush,
    delivery: Option<forge::writes::DeliveryFacts>,
    out: &mut Queue<forge::Request>,
) -> Answer {
    match forge.admit_worker_push(env, name, expected, commit, sender, copy, delivery, out) {
        Ok(Some(offer)) => Answer::Offered { number: offer.number, way: offer.way, standing: offer.standing },
        Ok(None) => Answer::Admitted,
        Err(words) => Answer::Unadmitted { words },
    }
}

#[derive(Debug)]
pub struct DocumentsPush<'a> {
    pub tag: u64,
    pub reference: &'a [u8],
    pub expected: Option<Commit>,
    pub documents_parent: Option<Commit>,
    pub commit: Commit,
    pub change: forge::DocumentsChange,
}

pub fn documents_name(
    destination: Option<forge::Name>,
    bound: u32,
    proposal: &DocumentsPush<'_>,
) -> Result<forge::Name, &'static [u8]> {
    let DocumentsPush { tag, reference, .. } = *proposal;
    let Some(name) = destination else {
        return Err(b"this task's attempt has no writable documents assignment".as_slice());
    };
    if tag != forge::tag(name.forge, name.repository) || branch_what(reference, bound).as_ref() != Some(&name.what) {
        return Err(b"this documents reference is not assigned to the task's attempt".as_slice());
    }
    Ok(name)
}

#[must_use]
pub fn admit_documents(
    forge: &mut forge::Domain,
    limits: &forge::Limits,
    name: &forge::Name,
    sender: forge::Sender,
    proposal: DocumentsPush<'_>,
    out: &mut Queue<forge::Request>,
) -> Answer {
    let DocumentsPush { expected, documents_parent, commit, change, .. } = proposal;
    match forge.admit_documents_push(limits, name, expected, documents_parent, commit, sender, change, out) {
        Ok(()) => Answer::Admitted,
        Err(words) => Answer::Unadmitted { words },
    }
}

#[must_use]
pub fn told_documents(
    forge: &mut forge::Domain,
    wall: Wall,
    name: Option<forge::Name>,
    sender: forge::Sender,
    outcome: forge::CopyLanding,
    phase: Option<forge::DocumentsSavePhase>,
    out: &mut Queue<forge::Request>,
) -> Answer {
    if let Some(name) = name {
        match forge.tell_documents_push(wall, &name, sender, outcome, phase, out) {
            Ok(()) => Answer::Kept,
            Err(words) => unadmitted(words),
        }
    } else {
        unadmitted(b"no documents push awaits its end")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_pushes_require_the_assigned_writable_ref() {
        const REF: &[u8] = b"refs/temper/temper/7/d7";
        const BRANCH: &[u8] = b"temper/7/g7";
        const FORGE: u16 = 1;
        const REPO: u32 = 2;
        const OTHER_REPO: u32 = 3;
        let bound = temper_engine_step_kit::start::limits().forge.name_bytes;
        let name = forge::Name { forge: FORGE, repository: REPO, what: branch_what(REF, bound).unwrap() };
        let tag = forge::tag(FORGE, REPO);
        let wrong_ref = b"this documents reference is not assigned to the task's attempt".as_slice();
        for (destination, tag, reference, refusal) in [
            (None, tag, REF, b"this task's attempt has no writable documents assignment".as_slice()),
            (Some(name.clone()), tag, BRANCH, wrong_ref),
            (Some(name), forge::tag(FORGE, OTHER_REPO), REF, wrong_ref),
        ] {
            let proposal = DocumentsPush {
                tag,
                reference,
                expected: None,
                documents_parent: None,
                commit: [1; 32],
                change: forge::DocumentsChange::default(),
            };
            assert_eq!(documents_name(destination, bound, &proposal), Err(refusal), "{tag} {reference:?}");
        }
    }
}
