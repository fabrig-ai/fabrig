//! Translate role files and deployment act answers.
use alloc::boxed::Box;
use jig_domain_contract::{ops::party, settings::Template};
use jig_domain_core::{people, tasks};
use skein_lib::{List, Map, Set, bytes, len_u64, sha256};
use temper_engine_domain_forge as forge;
use temper_protocol_temper_dir::{ROLES, RoleFile, read_role_file};

pub const MAX_ROLES: u32 = 64;
const TEMPLATE: u32 = 7;

#[must_use]
pub fn path(name: &[u8]) -> Box<[u8]> {
    bytes::concat(&[ROLES, b"/", name, b".toml"])
}

fn stem(path: &[u8]) -> Option<&[u8]> {
    path.strip_prefix(ROLES)?.strip_prefix(b"/")?.strip_suffix(b".toml")
}

#[must_use]
pub fn has_files(row: &forge::DotTemperRevision) -> bool {
    for file in &row.files {
        if stem(&file.path).is_some() {
            return true;
        }
    }
    false
}

#[must_use]
pub fn followers(row: &forge::DotTemperRevision) -> Box<[Box<[u8]>]> {
    let mut names = Set::with_capacity(MAX_ROLES);
    let mut followers = List::with_capacity(MAX_ROLES);
    for file in &row.files {
        if let Some(name) = stem(&file.path)
            && let Ok(parsed) = read_role_file(name, &file.bytes)
            && names.insert(parsed.charter.clone()).expect("at most one charter per role file")
        {
            followers.push(parsed.charter).expect("at most one follower per role file");
        }
    }
    followers.into_boxed()
}

#[expect(clippy::manual_find, reason = "step code scans the bounded revision without a closure")]
#[must_use]
pub fn entry<'a>(entries: &'a [forge::DotTemperRole], name: &[u8]) -> Option<&'a forge::DotTemperRole> {
    for role in entries {
        if role.name.as_ref() == name {
            return Some(role);
        }
    }
    None
}

#[must_use]
pub fn refusal_words(outcome: &people::Outcome) -> Box<[u8]> {
    if let Some(refusal) = outcome.party_refusal() {
        let words = match refusal {
            people::Refusal::Authority { lacking: people::Lack::Budget { needs, left }, .. } => {
                use crate::offered_goals::amount;
                return bytes::concat(&[
                    b"budget needs ",
                    &amount(u128::from(*needs)),
                    b"; ",
                    &amount(u128::from(*left)),
                    b" left",
                ]);
            }
            people::Refusal::Recipe { words } | people::Refusal::Judged { why: words, .. } => return words.clone(),
            people::Refusal::NotOffered => b"not offered".as_slice(),
            people::Refusal::Role { .. } => b"the person's role does not permit it",
            people::Refusal::Authority { .. } => b"beyond the person's authority",
            people::Refusal::Limit { .. } => b"at a limit",
            people::Refusal::NotWellFormed { .. } => b"not well formed",
            people::Refusal::Unknown => b"unknown task or project",
            people::Refusal::Ended { .. } => b"the task has ended",
            people::Refusal::KeyConflict => b"the key names another act",
            people::Refusal::NotRequester { .. } => b"not the requester",
            people::Refusal::QuestionAnswered { .. } => b"the question was answered",
            people::Refusal::Unlinked { .. } => b"the worker is not linked",
            people::Refusal::Concluded { .. } => b"the task has concluded",
            people::Refusal::NoTerminal => b"no terminal answer",
            people::Refusal::LoginUnderWay => b"sign-in is already under way",
            people::Refusal::NotLending => b"the account is not lending",
            people::Refusal::Forgotten { .. } => b"the revision was forgotten",
            people::Refusal::SignInRedirect { .. } => b"the sign-in redirect was refused",
            people::Refusal::Stale { .. } => b"the settings changed",
            people::Refusal::Full { .. } => b"no room for another revision",
            people::Refusal::NameTaken | people::Refusal::ProgramNameReserved => b"the name is taken",
            people::Refusal::AccountMove { .. } => b"the account cannot move",
            people::Refusal::Circle { .. } => b"the tasks would wait for one another",
            people::Refusal::Dependency { .. } => b"a dependency cannot be used",
            people::Refusal::Kept { .. } => b"the task is kept by its prerequisites",
            people::Refusal::Account { .. } => b"no usable account",
            people::Refusal::Moved { .. } => b"the subject changed",
            people::Refusal::Taken { .. } => b"another person has the task",
            people::Refusal::NotWaiting => b"the task is not waiting",
            people::Refusal::NoFurther => b"the task cannot be passed further",
            people::Refusal::Provider => b"the provider refused it",
            people::Refusal::NoEscalationHolder => b"nobody can receive its escalation",
            people::Refusal::Llm { .. } => b"the model choice was refused",
            people::Refusal::LiveTasks { .. } => b"the project still has live tasks",
            people::Refusal::NotAPerson { .. } => b"not a person",
        };
        return words.into();
    }
    let people::Outcome::Again(again) = outcome else { return b"jig did not make the act".as_slice().into() };
    match again {
        people::Again::NotReady => b"jig is not ready".as_slice(),
        people::Again::Busy | people::Again::Full { .. } | people::Again::TableFull(_) => b"jig has no room",
    }
    .into()
}

#[expect(clippy::manual_find, reason = "step code looks up the template without a closure")]
#[must_use]
pub fn template(templates: &[Template]) -> Option<&Template> {
    for template in templates {
        if template.number == TEMPLATE {
            return Some(template);
        }
    }
    None
}

fn contract(contract: &tasks::Contract) -> Option<party::Contract> {
    match contract {
        tasks::Contract::Report { words } => Some(party::Contract::Report { words: *words }),
        tasks::Contract::Change { connector, kind, words, .. } => {
            Some(party::Contract::Change { connector: *connector, kind: *kind, words: *words })
        }
        tasks::Contract::Verdict { choices } => {
            let mut given = List::uncapped();
            for choice in choices {
                let mut fields = List::uncapped();
                for field in &choice.fields {
                    fields.push(party::FieldRule { name: field.name.clone(), max: field.max }).ok()?;
                }
                given
                    .push(party::Verdict {
                        code: choice.code,
                        words: choice.words,
                        followups: choice.followups,
                        fields: fields.into_boxed(),
                    })
                    .ok()?;
            }
            Some(party::Contract::Verdict { choices: given.into_boxed() })
        }
        tasks::Contract::Job { .. } | tasks::Contract::Approval { .. } => None,
    }
}

#[must_use]
pub fn live_phase(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Ended(_) => false,
        tasks::Phase::Active(_) | tasks::Phase::Waiting | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => true,
    }
}

#[must_use]
pub fn member(
    authority: &jig_domain_core_vocabulary::authority::Authority,
    charter: u32,
    template: &Template,
    file: &RoleFile,
) -> Option<party::Member> {
    use jig_domain_contract::recipes::TemplateDeadline;
    let mut authority = jig_domain_core_vocabulary::translate::authority_to_people(authority)?;
    authority.delegation.depth = authority.delegation.depth.saturating_sub(template.shallower.checked_sub(1)?);
    authority.spend = file.budget;
    authority.deadline = None;
    authority.models = None;
    Some(party::Member {
        charter: None,
        recipe: None,
        recipes: None,
        executor: party::TaskExecutor::Agent { charter },
        words: file.spec.clone(),
        parameters: Box::new([]),
        inputs: Box::new([]),
        contract: contract(&template.contract)?,
        authority,
        budget: people::Budget::Named,
        deadline: match template.deadline {
            TemplateDeadline::None | TemplateDeadline::Given => party::Deadline::Named,
            TemplateDeadline::Span(span) => party::Deadline::Span(span),
        },
        wake: None,
        dependencies: Box::new([]),
        named: Box::new([]),
        symbols: template.resources.clone(),
        tracked: template.tracked,
        label: template.label,
        flags: party::Flags {
            ended_by: party::EndedBy::Standing,
            conversation: template.flags.conversation,
            listed: template.flags.listed,
            retention: match template.flags.retention {
                tasks::Retention::Kept => party::Retention::Kept,
                tasks::Retention::ForgottenOnceRead => party::Retention::ForgottenOnceRead,
            },
        },
        llm: match &template.llm {
            Some(choice) => temper_engine_domain_ways::work::models::party(choice.clone()),
            None => None,
        },
        cadence: file.cadence.or(template.cadence),
    })
}

#[must_use]
pub fn amendment(context: &tasks::RunContext, template: &Template, file: &RoleFile) -> Box<party::Amendment> {
    let mut authority = jig_domain_core_vocabulary::translate::authority_to_people(
        &jig_domain_core_vocabulary::translate::tasks_authority(&context.authority),
    )
    .expect("a live authority fits the party's carrier");
    authority.spend = file.budget;
    authority.models = None;
    Box::new(party::Amendment {
        tracked: None,
        addressed: None,
        instructions: None,
        spec: Some(party::Spec {
            words: file.spec.clone(),
            parameters: Box::new([]),
            inputs: Box::new([]),
            asks: context.spec.asks,
        }),
        wake: None,
        dependencies: None,
        authority: Some(authority),
        llm: None,
        reason: path(&file.name),
        cadence: file.cadence.or(template.cadence),
        name: None,
    })
}

#[must_use]
pub fn desired(row: &forge::DotTemperRevision) -> Option<Map<Box<[u8]>, Desired>> {
    let mut desired = Map::with_capacity(MAX_ROLES);
    for file in &row.files {
        if let Some(name) = stem(&file.path) {
            let parsed = read_role_file(name, &file.bytes).ok()?;
            let digest = sha256::digest(&file.bytes);
            desired.insert(parsed.name.clone(), Desired { file: parsed, digest }).expect("bounded role files");
        }
    }
    Some(desired)
}

#[derive(Debug)]
pub struct Desired {
    pub file: RoleFile,
    pub digest: [u8; 32],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Change {
    Start { file: [u8; 32], replacing: Option<u64> },
    Amend { task: u64, file: [u8; 32] },
    TakeOver { task: u64, file: [u8; 32] },
    Close { task: u64 },
}

#[must_use]
pub fn act_key(project: u32, revision: u64, name: &[u8], change: Change) -> [u8; 16] {
    let mut hash = sha256::Sha256::new();
    hash.update(b"temper role");
    let kind = match change {
        Change::Start { .. } => b"start".as_slice(),
        Change::Amend { .. } => b"amend",
        Change::TakeOver { .. } => b"take-over",
        Change::Close { .. } => b"close",
    };
    hash.update(kind);
    hash.update(&project.to_be_bytes());
    hash.update(&len_u64(name.len()).to_be_bytes());
    hash.update(name);
    hash.update(&revision.to_be_bytes());
    match change {
        Change::Start { file, replacing } => {
            hash.update(&file);
            if let Some(task) = replacing {
                hash.update(&task.to_be_bytes());
            }
        }
        Change::Amend { file, .. } => hash.update(&file),
        Change::TakeOver { task, .. } | Change::Close { task } => hash.update(&task.to_be_bytes()),
    }
    let mut key = [0; 16];
    for (slot, byte) in key.iter_mut().zip(hash.finish()) {
        *slot = byte;
    }
    key
}

#[must_use]
pub fn applied(change: Change, outcome: &people::Outcome, name: &[u8]) -> Option<Option<forge::DotTemperRole>> {
    match (change, outcome) {
        (Change::Start { file, .. }, people::Outcome::Created { first, last, .. }) if first == last => {
            Some(Some(forge::DotTemperRole { name: name.into(), task: *first, file }))
        }
        (
            Change::Amend { task, file } | Change::TakeOver { task, file },
            people::Outcome::Amended { task: amended, .. },
        ) if task == *amended => Some(Some(forge::DotTemperRole { name: name.into(), task, file })),
        (Change::Close { .. }, people::Outcome::Compound { .. }) => Some(None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_role_file_makes_its_charter_a_follower() {
        const TRIAGER: &[u8] = b"triager";
        let files = [
            forge::DotTemperFile {
                path: b".temper/charters/triager.md".as_slice().into(),
                bytes: b"Read and label open issues.".as_slice().into(),
            },
            forge::DotTemperFile {
                path: b".temper/roles/issue-triage.toml".as_slice().into(),
                bytes: b"charter = 'triager'\nbrief = 'Triage issues.'\nbudget = '25'\n".as_slice().into(),
            },
        ];
        let mut row = forge::DotTemperRevision {
            project: 1,
            number: 1,
            home: skein_forge::api::Repository { forge: 1, repository: 1 },
            commit: Some([1; 32]),
            method: true,
            delivery_hook: false,
            files: Box::default(),
            roles: Box::default(),
            observed: 1,
            refused: None,
        };
        for (files, names) in [(&files[..0], &[][..]), (&files[..1], &[][..]), (&files[..], &[Box::from(TRIAGER)][..])]
        {
            row.files = files.into();
            assert_eq!(has_files(&row), !names.is_empty());
            assert_eq!(followers(&row).as_ref(), names);
        }
    }
}
