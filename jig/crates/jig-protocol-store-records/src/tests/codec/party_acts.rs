//! Retained party acts keep the v17 row layout (jig/docs/design/domain/operations.md, 5).
use super::people_limits;
use crate::codec::people;
use jig_domain_contract::ops::{Amending, Batch, MessageKind, NotePlace, Op, Proposed};
use jig_domain_contract::requests::ApplicationScope::{Deployment, Own, Project};
use jig_domain_people::{self as p, Outcome, PartyIntent, Refusal, RequestKey, Stored};
use skein_lib::{Duration, List, Reader, Wall};

const KEY: RequestKey = RequestKey { person: 8, key: [2; 16] };

fn words() -> Box<[u8]> {
    Box::from(b"words".as_slice())
}

fn amendment() -> p::Amendment {
    p::Amendment {
        cadence: None,
        name: None,
        tracked: Some(p::Tracking::Tracked { priority: 2 }),
        addressed: None,
        instructions: Some(words()),
        spec: None,
        wake: None,
        dependencies: Some(Box::new([3, 4])),
        authority: None,
        llm: None,
        reason: words(),
    }
}

fn work_rows() -> [(&'static str, PartyIntent); 17] {
    [
        ("create", PartyIntent::one(Project(7), Op::Create { batch: Batch::People(Box::new([])) })),
        ("delegate", PartyIntent::one(Project(7), Op::Delegate { task: 5, batch: Box::new([]) })),
        ("conclude", PartyIntent::one(Project(7), Op::Conclude { task: 5 })),
        ("say", PartyIntent::one(Project(7), Op::Message { task: 5, kind: MessageKind::Words, words: words() })),
        (
            "answer_question",
            PartyIntent::one(
                Project(7),
                Op::Message { task: 5, kind: MessageKind::Answer { question: 9 }, words: words() },
            ),
        ),
        ("talk", PartyIntent::one(Project(7), Op::Talk { task: 5, words: words() })),
        ("leave", PartyIntent::one(Project(7), Op::Leave { task: 5 })),
        (
            "amend",
            PartyIntent::one(
                Project(7),
                Op::Amend {
                    task: 5,
                    revision: 2,
                    change: Amending::People { amendment: Box::new(amendment()), release: Some(3) },
                },
            ),
        ),
        (
            "cancel",
            PartyIntent::one(Project(7), Op::Cancel { task: 5, reason: words(), grace: Some(Duration::from_secs(2)) }),
        ),
        ("release", PartyIntent::one(Project(7), Op::Release { task: 5, revision: 3, again: Some(false) })),
        ("measure", PartyIntent::one(Project(7), Op::Measure { task: 5, revision: 3 })),
        ("stop", PartyIntent::one(Project(7), Op::Stop { task: 5, reason: words() })),
        ("move", PartyIntent::one(Project(7), Op::Move { task: 5, reason: words() })),
        ("move_to_newest", PartyIntent::one(Deployment, Op::MoveToNewest { revision: 3 })),
        ("lift", PartyIntent::one(Own, Op::Lift { hold: 9, revision: 3, with_tasks: true })),
        ("mark_seen", PartyIntent::one(Own, Op::Seen { seen: p::Seen::Conversation { task: 5, through: 9 } })),
        (
            "pause_worker",
            PartyIntent::one(Deployment, Op::PauseWorker { worker: 9, mode: jig_domain_link::PauseMode::Drain }),
        ),
    ]
}

fn proposal_person_and_note_rows() -> [(&'static str, PartyIntent); 10] {
    [
        (
            "propose_batch",
            PartyIntent::one(
                Project(7),
                Op::Propose {
                    proposed: Proposed::Batch(Batch::People(Box::new([]))),
                    reason: words(),
                    as_holder: false,
                },
            ),
        ),
        (
            "propose_amend",
            PartyIntent::one(
                Project(7),
                Op::Propose {
                    proposed: Proposed::Amend { task: 5, revision: 3, amendment: Box::new(amendment()) },
                    reason: words(),
                    as_holder: false,
                },
            ),
        ),
        (
            "propose_settings",
            PartyIntent::one(
                Deployment,
                Op::Propose {
                    proposed: Proposed::Settings { against: 3, digest: [4; 32] },
                    reason: words(),
                    as_holder: false,
                },
            ),
        ),
        ("withdraw", PartyIntent::one(Project(7), Op::Withdraw { proposal: 8 })),
        (
            "decide_proposal",
            PartyIntent::one(
                Project(7),
                Op::DecideProposal {
                    proposer: p::Proposer::Party(5),
                    proposal: 8,
                    decision: p::ProposalDecision::Reject { reason: words() },
                    running: None,
                },
            ),
        ),
        (
            "decide_escalation",
            PartyIntent::one(
                Project(7),
                Op::DecideEscalation {
                    task: 5,
                    revision: 2,
                    decision: p::EscalationDecision::Reject { reason: words() },
                },
            ),
        ),
        ("take_person", PartyIntent::one(Project(7), Op::TakePerson { task: 5 })),
        ("hand_back_person", PartyIntent::one(Project(7), Op::HandBackPerson { task: 5 })),
        (
            "answer_person",
            PartyIntent::one(
                Project(7),
                Op::AnswerPerson { task: 5, revision: 2, result: p::PersonResult::Verdict { code: 9, words: words() } },
            ),
        ),
        (
            "edit_note",
            PartyIntent::one(
                Project(7),
                Op::EditNote {
                    name: 8,
                    place: Box::new(NotePlace::People(p::NoteScope::Project)),
                    change: Box::new(p::NoteChange::Delete { recalled: 2 }),
                },
            ),
        ),
    ]
}

fn administration_application_and_compound_rows() -> [(&'static str, PartyIntent); 20] {
    [
        (
            "change_settings",
            PartyIntent::one(
                Deployment,
                Op::ChangeSettings { against: 3, digest: [4; 32], projects: Box::new([7, 9]) },
            ),
        ),
        ("restore", PartyIntent::one(Deployment, Op::Restore { revision: 2, reason: words() })),
        ("make_project", PartyIntent::one(Deployment, Op::MakeProject { name: "new".into(), policy: 4, maker: None })),
        ("rename", PartyIntent::one(Project(7), Op::Rename { name: "changed".into() })),
        ("remove_project", PartyIntent::one(Project(7), Op::RemoveProject { grace: Some(Duration::from_secs(2)) })),
        ("set_visibility", PartyIntent::one(Project(7), Op::SetVisibility { public: true })),
        (
            "set_roles",
            PartyIntent::one(
                Project(7),
                Op::SetRoles { holdings: Box::new([p::Holding { person: 8, role: p::Role::Owner }]) },
            ),
        ),
        ("set_pool", PartyIntent::one(Project(7), Op::SetPool { person: 8, budget: 9 })),
        (
            "change_policy",
            PartyIntent::one(
                Project(7),
                Op::ChangePolicy { change: p::PolicyChange::ProjectSpend { period_spend: 97 } },
            ),
        ),
        (
            "adopt",
            PartyIntent::one(
                Project(7),
                Op::Adopt {
                    adoption: p::Adoption {
                        resource: p::ResourceName { connector: 2, path: Box::new([words()]) },
                        role: p::ResourceRole::Owned,
                        options: Box::new([words()]),
                    },
                },
            ),
        ),
        ("make_service", PartyIntent::one(Project(7), Op::MakeService { name: words(), role: p::Role::Member })),
        ("reissue_service", PartyIntent::one(Deployment, Op::ReissueService { party: 4 })),
        ("account_sign_in", PartyIntent::one(Own, Op::AccountSignIn { holder: p::AccountHolder::Own, provider: 7 })),
        (
            "account_sign_out",
            PartyIntent::one(Own, Op::AccountSignOut { holder: p::AccountHolder::Deployment, source: 3 }),
        ),
        (
            "account_change",
            PartyIntent::one(
                Own,
                Op::AccountChange {
                    holder: p::AccountHolder::Own,
                    change: p::AccountChange::AddKey { provider: 7, join: Some(2), digest: [4; 32] },
                },
            ),
        ),
        ("application_own", PartyIntent::one(Own, Op::Application { connector: 5, digest: [4; 32] })),
        ("application_project", PartyIntent::one(Project(7), Op::Application { connector: 5, digest: [4; 32] })),
        ("application_deployment", PartyIntent::one(Deployment, Op::Application { connector: 5, digest: [4; 32] })),
        (
            "compound_one",
            PartyIntent {
                scope: Project(7),
                compound: true,
                ops: List::from_boxed(Box::new([Op::Release { task: 5, revision: 3, again: Some(false) }])),
            },
        ),
        (
            "compound",
            PartyIntent {
                scope: Project(7),
                compound: true,
                ops: List::from_boxed(Box::new([
                    Op::Cancel { task: 5, reason: words(), grace: Some(Duration::from_secs(2)) },
                    Op::Message { task: 6, kind: MessageKind::Words, words: words() },
                ])),
            },
        ),
    ]
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the test links the captured answer rows")]
fn retained_party_acts_keep_the_ask_bytes() {
    // The fixture holds full answer rows, each prefixed by its u16 length.
    let limits = people_limits();
    let mut fixtures = Reader::new(include_bytes!("party_acts_v17.bin"));
    let rows = work_rows()
        .into_iter()
        .chain(proposal_person_and_note_rows())
        .chain(administration_application_and_compound_rows());
    for (name, intent) in rows {
        let len = fixtures.u16().expect("fixture for every case");
        let expected = fixtures.bytes(u32::from(len)).expect("whole fixture row");
        let row = Stored::Answer {
            key: KEY,
            intent: Box::new(intent),
            models: Box::new([]),
            outcome: Outcome::refused(Refusal::Unknown),
            at: Wall::from_nanos(3),
        };
        let bytes = people::encode(&row, &limits, &[]).expect("bounded answer");
        assert_eq!(bytes.as_ref(), expected, "{name}");
        assert_eq!(people::decode(expected, &limits, &[]), Ok(row), "{name}");
    }
    assert!(fixtures.is_empty());
}
