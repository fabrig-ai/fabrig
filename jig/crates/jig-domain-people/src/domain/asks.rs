//! Request shape and payload validation (domain/people/acts.md, 1).
use crate::{ApplicationScope, LimitKind, Limits, Malformed, NameRule, PartyIntent, Refusal, Seen};
use alloc::boxed::Box;
use jig_domain_contract::ops::{Amending, Batch, MessageKind, NotePlace, Op, Proposed, TASK_NAME_BYTES};

/// Shape refusals precede lookup; the operation's actor/form was checked at the core entrance.
pub(super) fn shape(limits: &Limits, intent: &PartyIntent) -> Option<Refusal> {
    if intent.compound {
        if intent.named_project().is_none() || intent.ops.is_empty() || intent.ops.len() > limits.operations {
            return Some(Refusal::Limit { which: LimitKind::Operations });
        }
        for op in &intent.ops {
            if !crate::compound::allowed(op) {
                return Some(Refusal::Limit { which: LimitKind::Operations });
            }
        }
        for op in &intent.ops {
            if let Some(why) = oversized_name(op) {
                return Some(why);
            }
            if let Some(why) = crate::compound::oversized(limits, op) {
                return Some(why);
            }
            if !valid_op(limits, intent.scope, op) {
                return Some(invalid_op(limits, op));
            }
        }
        return None;
    }
    let Some(op) = intent.single() else { return Some(Refusal::Limit { which: LimitKind::Operations }) };
    if !valid_scope(intent.scope, op) {
        return Some(Refusal::Unknown);
    }
    if let Some(why) = oversized_name(op) {
        return Some(why);
    }
    if !valid_op(limits, intent.scope, op) {
        return Some(invalid_op(limits, op));
    }
    None
}

// A receipt keeps the original request, so no oversized name enters a keyed flight.
// The core checks the requester's standing and the shape of names that fit.
fn oversized_name(op: &Op) -> Option<Refusal> {
    if let Op::Rename { name, .. } | Op::MakeProject { name, .. } = op
        && name.len() > crate::NAME_BYTES
    {
        return Some(Refusal::NotWellFormed { at: 0, why: Malformed::Name(NameRule::Long) });
    }
    if let Op::Amend { change: Amending::People { amendment, .. }, .. } = op
        && let Some(name) = &amendment.name
        && name.len() > TASK_NAME_BYTES
    {
        return Some(Refusal::NotWellFormed { at: 0, why: Malformed::Name(NameRule::Long) });
    }
    if let Op::Propose { proposed: Proposed::Amend { amendment, .. }, .. } = op
        && let Some(name) = &amendment.name
        && name.len() > TASK_NAME_BYTES
    {
        return Some(Refusal::NotOffered);
    }
    None
}

/// Recipes and recipe names are supplied by applications, never by the keyed client request.
pub(super) fn client_recipes(intent: &PartyIntent) -> Option<Refusal> {
    if let Some(
        Op::Create { batch: Batch::People(batch) }
        | Op::Delegate { batch, .. }
        | Op::Propose { proposed: Proposed::Batch(Batch::People(batch)), .. },
    ) = intent.single()
    {
        for member in batch {
            if member.recipes.is_some() || member.recipe.is_some() {
                return Some(Refusal::Recipe { words: Box::from(b"only the application supplies recipes".as_slice()) });
            }
        }
    }
    None
}

fn valid_scope(scope: ApplicationScope, op: &Op) -> bool {
    match op {
        Op::Application { .. } | Op::Propose { proposed: Proposed::Settings { .. }, .. } => true,
        Op::PauseWorker { .. }
        | Op::Restore { .. }
        | Op::ChangeSettings { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::MakeProject { .. }
        | Op::ReissueService { .. } => scope == ApplicationScope::Deployment,
        Op::Seen { .. }
        | Op::Lift { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. } => scope == ApplicationScope::Own,
        Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Amend { .. }
        | Op::Cancel { .. }
        | Op::Release { .. }
        | Op::Measure { .. }
        | Op::Stop { .. }
        | Op::Move { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::DecideProposal { .. }
        | Op::DecideEscalation { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::EditNote { .. }
        | Op::Rename { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::Adopt { .. }
        | Op::MakeService { .. } => match scope {
            ApplicationScope::Project(_) => true,
            ApplicationScope::Own | ApplicationScope::Deployment => false,
        },
        Op::Introduce { .. }
        | Op::MarkRead { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. } => false,
    }
}

pub(super) fn valid_adoption(limits: &Limits, adoption: &crate::Adoption) -> bool {
    let Some(items) = adoption.resource.path.len().checked_add(adoption.options.len()) else { return false };
    let Some(mut bytes) = items.checked_mul(size_of::<Box<[u8]>>()) else { return false };
    for segment in &adoption.resource.path {
        let Some(next) = bytes.checked_add(segment.len()) else { return false };
        bytes = next;
    }
    for option in &adoption.options {
        let Some(next) = bytes.checked_add(option.len()) else { return false };
        bytes = next;
    }
    !adoption.resource.path.is_empty() && bytes <= skein_lib::length::usize_of(limits.amendment_bytes)
}

pub(super) fn note_pattern_bytes(pattern: &crate::Pattern) -> Option<usize> {
    let mut bytes = pattern.segments.len().checked_mul(size_of::<Box<[u8]>>())?;
    for segment in &pattern.segments {
        bytes = bytes.checked_add(segment.len())?;
    }
    let last = match &pattern.last {
        crate::Last::Exact(bytes) | crate::Last::Open(bytes) => bytes.len(),
    };
    bytes.checked_add(last)
}

fn valid_note(limits: &Limits, name: u64, scope: &crate::NoteScope, change: &crate::NoteChange) -> bool {
    if name == 0 {
        return false;
    }
    let scope_bytes = match scope {
        crate::NoteScope::Deployment | crate::NoteScope::Project | crate::NoteScope::Party { .. } => 0,
        crate::NoteScope::Goal { goal } => {
            if *goal == 0 {
                return false;
            }
            0
        }
        crate::NoteScope::Resources { pattern, .. } => {
            let Some(bytes) = note_pattern_bytes(pattern) else { return false };
            bytes
        }
    };
    let change_bytes = match change {
        crate::NoteChange::Correct { description, body, references, recalled } => {
            if *recalled == 0 {
                return false;
            }
            for number in references {
                if *number == 0 {
                    return false;
                }
            }
            let Some(bytes) = description.len().checked_add(body.len()) else { return false };
            let Some(ref_bytes) = references.len().checked_mul(size_of::<u64>()) else { return false };
            let Some(total) = bytes.checked_add(ref_bytes) else { return false };
            total
        }
        crate::NoteChange::Delete { recalled } => {
            if *recalled == 0 {
                return false;
            }
            0
        }
    };
    match scope_bytes.checked_add(change_bytes) {
        Some(bytes) => bytes <= skein_lib::length::usize_of(limits.amendment_bytes),
        None => false,
    }
}

fn valid_person_result(limits: &Limits, result: &crate::PersonResult) -> bool {
    let bound = skein_lib::length::usize_of(limits.words);
    match result {
        crate::PersonResult::Report { words } | crate::PersonResult::Verdict { words, .. } => words.len() <= bound,
        crate::PersonResult::Failure { reason } => reason.len() <= bound,
        crate::PersonResult::Approved { state, words } => {
            let words = match words {
                Some(words) => words.len(),
                None => 0,
            };
            match state.len().checked_add(words) {
                Some(bytes) => bytes <= bound,
                None => false,
            }
        }
    }
}

#[expect(clippy::too_many_lines, reason = "one exhaustive entrance bounds every party request shape")]
fn valid_op(limits: &Limits, scope: ApplicationScope, op: &Op) -> bool {
    if !crate::words::valid(op) {
        return false;
    }
    match op {
        Op::Restore { reason, .. } => reason.len() <= skein_lib::length::usize_of(limits.words),
        Op::Seen { seen } => match seen {
            Seen::Results { .. } => true,
            Seen::Conversation { task, .. } | Seen::Words { task, .. } => *task != 0,
        },
        Op::AccountChange {
            change: crate::AccountChange::DeclareProgram { name, .. } | crate::AccountChange::LoginProgram { name, .. },
            ..
        } => jig_domain_link::SourceName::new(name).is_some(),
        Op::AccountChange { change: crate::AccountChange::SetUses { uses: Some(uses), .. }, .. } => {
            uses.len() <= skein_lib::length::usize_of(crate::USES)
                && match uses.len().checked_mul(size_of::<crate::Use>()) {
                    Some(bytes) => bytes <= skein_lib::length::usize_of(limits.words),
                    None => false,
                }
        }
        Op::ReissueService { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::ChangeSettings { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Application { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. } => true,
        Op::EditNote { name, place, change } => match place.as_ref() {
            NotePlace::People(scope) => valid_note(limits, *name, scope, change),
            NotePlace::Notes(_) => false,
        },
        Op::MakeService { name, .. } => {
            let Some(bytes) = name.len().checked_add(size_of::<u64>()) else {
                return false;
            };
            !name.is_empty()
                && name.len() <= skein_lib::length::usize_of(limits.words)
                && bytes <= skein_lib::length::usize_of(limits.identity_bytes)
        }
        Op::Move { task, reason, .. } | Op::Cancel { task, reason, .. } => {
            *task != 0 && reason.len() <= skein_lib::length::usize_of(limits.words)
        }
        Op::Stop { task, reason, .. } => {
            *task != 0 && !reason.is_empty() && reason.len() <= skein_lib::length::usize_of(limits.words)
        }
        Op::Lift { hold, .. } => *hold != 0,
        Op::TakePerson { task, .. }
        | Op::HandBackPerson { task, .. }
        | Op::Conclude { task, .. }
        | Op::Leave { task, .. }
        | Op::Measure { task, .. }
        | Op::Release { task, .. } => *task != 0,
        Op::AnswerPerson { task, result, .. } => *task != 0 && valid_person_result(limits, result),
        Op::Adopt { adoption, .. } => valid_adoption(limits, adoption),
        Op::SetRoles { holdings, .. } => holdings.len() <= skein_lib::length::usize_of(limits.holdings),
        Op::Rename { name, .. } | Op::MakeProject { name, .. } => name.len() <= crate::NAME_BYTES,
        Op::ChangePolicy { change, .. } => match crate::policy_change_bytes(change) {
            Some(bytes) => bytes <= u64::from(limits.amendment_bytes),
            None => false,
        },
        Op::SetPool { person, .. } => *person != 0,
        Op::Create { batch: Batch::People(batch) } | Op::Delegate { batch, .. } => crate::batch::valid(limits, batch),
        Op::Propose { proposed: Proposed::Batch(Batch::People(batch)), reason, .. } => {
            crate::batch::valid(limits, batch) && reason.len() <= skein_lib::length::usize_of(limits.words)
        }
        Op::Propose { proposed: Proposed::Amend { task, amendment, .. }, reason, .. } => {
            *task != 0
                && reason.len() <= skein_lib::length::usize_of(limits.words)
                && crate::amendment::valid(limits, amendment)
        }
        Op::Propose { proposed: Proposed::Settings { .. }, reason, .. } => {
            scope == ApplicationScope::Deployment && reason.len() <= skein_lib::length::usize_of(limits.words)
        }
        Op::Withdraw { proposal, .. } => *proposal != 0,
        Op::Talk { task, words, .. } | Op::Message { task, kind: MessageKind::Words, words } => {
            *task != 0 && !words.is_empty() && words.len() <= skein_lib::length::usize_of(limits.words)
        }
        Op::Message { task, kind: MessageKind::Answer { question }, words } => {
            *task != 0
                && *question != 0
                && !words.is_empty()
                && words.len() <= skein_lib::length::usize_of(limits.words)
        }
        Op::Amend { task, change: Amending::People { amendment, .. }, .. } => {
            *task != 0 && crate::amendment::valid(limits, amendment)
        }
        Op::DecideEscalation { task, revision, decision, .. } => {
            *task != 0
                && *revision != 0
                && match decision {
                    crate::EscalationDecision::Release | crate::EscalationDecision::Pass => true,
                    crate::EscalationDecision::Reject { reason } => {
                        reason.len() <= skein_lib::length::usize_of(limits.words)
                    }
                }
        }
        Op::DecideProposal { proposer, proposal, decision, running, .. } => {
            (running.is_none() || *decision == crate::ProposalDecision::Accept)
                && proposer.number() != 0
                && *proposal != 0
                && match decision {
                    crate::ProposalDecision::Accept | crate::ProposalDecision::Pass => true,
                    crate::ProposalDecision::Reject { reason } => {
                        reason.len() <= skein_lib::length::usize_of(limits.words)
                    }
                }
        }
        Op::Create { batch: Batch::Tasks(_) }
        | Op::Propose {
            proposed: Proposed::Batch(Batch::Tasks(_)) | Proposed::Goal { .. } | Proposed::Task(_), ..
        }
        | Op::Introduce { .. }
        | Op::MarkRead { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. }
        | Op::Amend { change: Amending::Tasks { .. }, .. }
        | Op::AskAbove { .. }
        | Op::Message { .. } => false,
    }
}

pub(super) fn invalid_context(limits: &Limits, intent: &PartyIntent) -> Refusal {
    if let Some(op) = intent.single() { invalid_op(limits, op) } else { Refusal::Unknown }
}

// Admission identifies the bounded payload before any keyed flight is made.
fn invalid_op(limits: &Limits, op: &Op) -> Refusal {
    let which = match op {
        Op::Move { task, .. } | Op::Cancel { task, .. } | Op::AnswerPerson { task, .. } => {
            if *task == 0 {
                return Refusal::Unknown;
            }
            LimitKind::Words
        }
        Op::Seen { .. }
        | Op::ReissueService { .. }
        | Op::Application { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::Conclude { .. }
        | Op::Lift { .. }
        | Op::Leave { .. }
        | Op::Measure { .. }
        | Op::Release { .. }
        | Op::SetPool { .. }
        | Op::Withdraw { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::EditNote { name: 0, .. } => return Refusal::Unknown,
        Op::EditNote { .. } => LimitKind::Notes,
        Op::MakeService { name, .. } if name.is_empty() => LimitKind::Empty,
        Op::MakeService { .. } => LimitKind::Identity,
        Op::Adopt { .. } => LimitKind::Resource,
        Op::SetRoles { .. } => LimitKind::Roles,
        Op::ChangePolicy { .. } => LimitKind::Policy,
        Op::Create { batch: Batch::People(batch) }
        | Op::Delegate { batch, .. }
        | Op::Propose { proposed: Proposed::Batch(Batch::People(batch)), .. } => crate::batch::invalid(limits, batch),
        Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::Restore { .. }
        | Op::Rename { .. }
        | Op::MakeProject { .. }
        | Op::ChangeSettings { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::AccountChange { .. }
        | Op::Propose { proposed: Proposed::Amend { .. } | Proposed::Settings { .. }, .. } => LimitKind::Words,
        Op::Talk { task, words, .. }
        | Op::Message { task, kind: MessageKind::Words, words }
        | Op::Stop { task, reason: words, .. } => {
            if *task == 0 {
                return Refusal::Unknown;
            }
            if words.is_empty() { LimitKind::Empty } else { LimitKind::Words }
        }
        Op::Message { task, kind: MessageKind::Answer { question }, words } => {
            if *task == 0 || *question == 0 {
                return Refusal::Unknown;
            }
            if words.is_empty() { LimitKind::Empty } else { LimitKind::Words }
        }
        Op::Amend { task, .. } => {
            if *task == 0 {
                return Refusal::Unknown;
            }
            LimitKind::Spec
        }
        Op::DecideEscalation { task, revision, .. } => {
            if *task == 0 {
                return Refusal::Unknown;
            }
            if *revision == 0 { LimitKind::Revision } else { LimitKind::Words }
        }
        Op::DecideProposal { proposer, proposal, decision, running, .. } => {
            if running.is_some() && *decision != crate::ProposalDecision::Accept {
                return Refusal::NotWellFormed { at: 0, why: Malformed::Running };
            }
            if proposer.number() == 0 || *proposal == 0 {
                return Refusal::Unknown;
            }
            LimitKind::Words
        }
        Op::Create { batch: Batch::Tasks(_) }
        | Op::Propose {
            proposed: Proposed::Batch(Batch::Tasks(_)) | Proposed::Goal { .. } | Proposed::Task(_), ..
        }
        | Op::Introduce { .. }
        | Op::MarkRead { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. } => return Refusal::NotOffered,
    };
    Refusal::Limit { which }
}

#[cfg(test)]
mod classifications {
    use super::*;
    use crate::tests::{LIMITS, ask_classes};
    use crate::{Domain, Holding, Identity, IdentityKey, Outcome, RequestKey, Role};
    use skein_lib::{Env, List, Queue, Time, Wall};

    #[test]
    fn ask_classes_keep_all_three_scopes_and_answer_reservations() {
        for (ask, scope, reserved) in ask_classes() {
            let intent = ask;
            assert_eq!(intent.scope, scope, "{intent:?}");
            let (project, capacity, deletion) = match scope {
                ApplicationScope::Project(project) => (project, Some(project), Some(project)),
                ApplicationScope::Deployment => (crate::DEPLOYMENT, Some(crate::DEPLOYMENT), None),
                ApplicationScope::Own => (crate::DEPLOYMENT, None, None),
            };
            assert_eq!(intent.project(), project, "{intent:?}");
            assert_eq!(crate::capacity::project(&intent), capacity, "{intent:?}");
            assert_eq!(intent.named_project(), deletion, "{intent:?}");
            assert_eq!(super::super::requests::reserves_answer(&intent), reserved, "{intent:?}");
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "step tests use ordinary Rust to read expected roster members from every table row"
    )]
    fn every_ask_only_applies_rosters_with_their_exact_members() {
        for (ask, _, _) in ask_classes() {
            let expected = match ask.single() {
                Some(Op::SetRoles { holdings }) => Some((ask.project(), holdings.clone())),
                _ => None,
            };
            let expected_roster = expected.as_ref().map(|(project, holdings)| (*project, holdings.as_ref()));
            let intent = ask.clone();
            assert_eq!(intent.roster(), expected_roster, "{ask:?}");
            let mut domain = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
            let env = Env { limits: LIMITS, now: Time::ZERO, wall: Wall::EPOCH };
            domain.start_restore(env.wall);
            assert!(domain.start_link());
            domain.start_sweep();
            assert!(domain.start_complete(&env));
            domain.roles.insert(7, Box::new([Holding { person: 9, role: Role::Owner }])).unwrap();
            for person in [8, 9] {
                domain
                    .people
                    .insert(
                        person,
                        Identity {
                            key: IdentityKey { provider: 0, subject: Box::new([u8::try_from(person).unwrap()]) },
                            login: Box::new([]),
                            name: Box::new([]),
                        },
                    )
                    .unwrap();
            }
            let id = domain
                .pending
                .insert(super::super::requests::Pending::Party(super::super::requests::PartyPending {
                    key: RequestKey { person: 9, key: [8; 16] },
                    intent,
                    models: Box::new([]),
                    replies: List::with_capacity(0),
                    part: None,
                }))
                .unwrap();
            let mut out = Queue::uncapped();
            let result = super::super::parties::apply_roles(&mut domain, &env, id.token(), &mut out);
            match expected {
                Some((project, holdings)) => {
                    assert_eq!(result, Ok(()), "{ask:?}");
                    assert_eq!(domain.roles.get(&project), Some(&holdings));
                }
                None => {
                    assert_eq!(result, Err(Outcome::refused(Refusal::Unknown)), "{ask:?}");
                    assert!(out.pop().is_none());
                }
            }
        }
    }
}
