//! A keyed client envelope reaches the core as one scoped party act.
use super::fixtures as f;
use crate::{Event, Message, Request, SecretsAnswer, SecretsRequest, ToApplication};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_core_vocabulary::{self as core, Carrying, settings};
use jig_domain_people::{self as p, PartyIntent};
use jig_domain_people::{
    ApplicationScope,
    operations::{Actor, Amending, Batch, MessageKind, Op, Proposed},
};
use skein_lib::{List, Secret, Set};

const PROJECT: ApplicationScope = ApplicationScope::Project(3);
const OWN: ApplicationScope = ApplicationScope::Own;
const DEPLOYMENT: ApplicationScope = ApplicationScope::Deployment;
const VALUE: &[u8] = b"fixture key";
const HELD: u64 = 67;

fn one(wire: w::Ask, scope: ApplicationScope, op: Op) -> (w::Ask, PartyIntent) {
    (wire, PartyIntent::one(scope, op))
}

#[expect(clippy::too_many_lines, reason = "one table names the ordinary wire requests and their exact operations")]
fn ordinary() -> List<(w::Ask, PartyIntent)> {
    let (create, expected) = f::create_ask();
    let w::Ask::Create(record) = &create else { panic!("batch fixture") };
    let Some(Op::Create { batch: Batch::People(batch) }) = expected.single() else { panic!("batch operation") };
    let delegate = one(
        w::Ask::Delegate(w::Delegate { project: record.project, task: 9, tasks: record.tasks.clone() }),
        expected.scope,
        Op::Delegate { task: 9, batch: batch.clone() },
    );
    let propose = one(
        w::Ask::Propose(w::Propose {
            project: record.project,
            action: w::ProposeAction::Batch(w::ProposeBatch { tasks: record.tasks.clone() }),
            reason: b"review".as_slice().into(),
        }),
        expected.scope,
        Op::Propose {
            proposed: Proposed::Batch(Batch::People(batch.clone())),
            reason: b"review".as_slice().into(),
            as_holder: false,
        },
    );
    let message = w::Message { project: 3, task: 8, words: b"talk".as_slice().into() };
    let compound = (
        f::compound(3, &[w::Operation::Message(message.clone())]),
        PartyIntent {
            scope: PROJECT,
            ops: List::from_boxed(Box::new([Op::Message {
                task: 8,
                kind: MessageKind::Words,
                words: message.words.clone(),
            }])),
            compound: true,
        },
    );
    let amendment =
        p::Amendment { tracked: Some(p::Tracking::Tracked { priority: u32::MAX }), ..f::person_unchanged(b"") };
    let mut cases = List::with_capacity(44);
    for row in f::other_asks() {
        cases.push(row).unwrap();
    }
    for row in [
        (create, expected),
        delegate,
        propose,
        compound,
        one(
            f::priority_amend(),
            PROJECT,
            Op::Amend {
                task: 8,
                revision: 0,
                change: Amending::People { amendment: Box::new(amendment), release: None },
            },
        ),
        one(w::Ask::Withdraw(w::Withdraw { project: 3, proposal: 9 }), PROJECT, Op::Withdraw { proposal: 9 }),
        one(
            w::Ask::SignIn(w::AskSignIn { holder: w::AskAccountHolder::Deployment, provider: 7 }),
            OWN,
            Op::AccountSignIn { holder: p::AccountHolder::Deployment, provider: 7 },
        ),
        one(
            w::Ask::SignOut(w::AskSignOut { holder: w::AskAccountHolder::Own, source: 17 }),
            OWN,
            Op::AccountSignOut { holder: p::AccountHolder::Own, source: 17 },
        ),
        one(
            w::Ask::Rename(w::Rename { project: 3, name: b"Changed".as_slice().into() }),
            PROJECT,
            Op::Rename { name: "Changed".into() },
        ),
        one(
            w::Ask::MakeProject(w::MakeProject { name: b"New".as_slice().into(), policy: 2 }),
            DEPLOYMENT,
            Op::MakeProject { name: "New".into(), policy: 2, maker: None },
        ),
        one(w::Ask::MoveToNewest(w::MoveToNewest { revision: 4 }), DEPLOYMENT, Op::MoveToNewest { revision: 4 }),
        one(
            w::Ask::Lift(w::Lift { hold: 6, revision: 7, with_tasks: true }),
            OWN,
            Op::Lift { hold: 6, revision: 7, with_tasks: true },
        ),
        one(
            w::Ask::RemoveProject(w::RemoveProject { project: 3, grace: None }),
            PROJECT,
            Op::RemoveProject { grace: None },
        ),
        one(
            w::Ask::Restore(w::Restore { revision: 5, reason: b"restore".as_slice().into() }),
            DEPLOYMENT,
            Op::Restore { revision: 5, reason: b"restore".as_slice().into() },
        ),
        one(
            w::Ask::SetVisibility(w::SetVisibility { project: 3, public: true }),
            PROJECT,
            Op::SetVisibility { public: true },
        ),
        one(
            w::Ask::ReadLists(w::ReadLists { provider: 2 }),
            OWN,
            Op::AccountChange { holder: p::AccountHolder::Own, change: p::AccountChange::ReadLists { provider: 2 } },
        ),
        one(w::Ask::Talk(message), PROJECT, Op::Talk { task: 8, words: b"talk".as_slice().into() }),
        one(w::Ask::Leave(w::Leave { project: 3, task: 8 }), PROJECT, Op::Leave { task: 8 }),
        one(w::Ask::Conclude(w::Conclude { project: 3, task: 8 }), PROJECT, Op::Conclude { task: 8 }),
        one(
            w::Ask::PauseWorker(w::PauseWorker { worker: 4, mode: w::WorkerPauseMode::Drain }),
            DEPLOYMENT,
            Op::PauseWorker { worker: 4, mode: jig_domain_link::PauseMode::Drain },
        ),
        one(w::Ask::ReissueService(w::ReissueService { party: 11 }), DEPLOYMENT, Op::ReissueService { party: 11 }),
        one(
            w::Ask::Measure(w::Measure { project: 3, task: 8, revision: f::revision(2) }),
            PROJECT,
            Op::Measure { task: 8, revision: 2 },
        ),
    ] {
        cases.push(row).unwrap();
    }
    cases
}

#[derive(Clone, Copy, Debug)]
enum Carries {
    Nothing,
    Key,
    Change,
    Proposed,
    Model,
}

fn carried() -> [(w::Ask, PartyIntent, Carries); 4] {
    let reason: Box<[u8]> = b"review settings".as_slice().into();
    let key = skein_lib::sha256::digest(VALUE);
    let act = w::Ask::AccountChange(w::AskAccountChange {
        holder: w::AskAccountHolder::Own,
        change: w::AccountChange::AddKey(w::AccountChangeAddKey { provider: 3, join: None, digest: key }),
    });
    let change =
        w::Ask::ChangeSettings(w::ChangeSettings { against: 5, items: f::pieces(&[]), running: w::Running::Stays });
    let proposed = w::Ask::Propose(w::Propose {
        project: 0,
        action: w::ProposeAction::Settings(w::ProposeSettings { against: 5, items: f::pieces(&[]) }),
        reason: reason.clone(),
    });
    let model =
        w::Ask::ChangeModel(w::ChangeModel { act: w::ModelAct::Picker(w::ModelPicker { number: 6, on: true }) });
    let digest = |record| skein_lib::sha256::digest(&f::encode_ask(record));
    let intent = PartyIntent::one(
        DEPLOYMENT,
        Op::ChangeSettings { against: 5, digest: digest(&change), projects: Box::new([]) },
    );
    let proposal = PartyIntent::one(
        DEPLOYMENT,
        Op::Propose {
            proposed: Proposed::Settings { against: 5, digest: digest(&proposed) },
            reason,
            as_holder: false,
        },
    );
    let picker =
        PartyIntent::one(DEPLOYMENT, Op::ChangeSettings { against: 0, digest: digest(&model), projects: Box::new([]) });
    [
        (
            act,
            PartyIntent::one(
                OWN,
                Op::AccountChange {
                    holder: p::AccountHolder::Own,
                    change: p::AccountChange::AddKey { provider: 3, join: None, digest: key },
                },
            ),
            Carries::Key,
        ),
        (change, intent, Carries::Change),
        (proposed, proposal, Carries::Proposed),
        (model, picker, Carries::Model),
    ]
}

#[test]
fn keyed_wire_requests_keep_their_acts_and_answers() {
    let mut tags = Set::with_capacity(41);
    for (wire, expected) in ordinary().into_boxed() {
        tags.insert(check(wire, expected, Carries::Nothing, &[])).unwrap();
    }
    for (wire, expected, carries) in carried() {
        tags.insert(check(wire, expected, carries, &[])).unwrap();
    }
    assert_eq!(tags.len(), 41, "all tags of the Jig request union");
    let (wire, expected) = named();
    check(wire, expected, Carries::Nothing, &[b"careful", b"quick"]);
}

fn named() -> (w::Ask, PartyIntent) {
    let (wire, mut expected) = f::authority_ask();
    let w::Ask::ChangePolicy(mut row) = wire else { panic!("policy fixture") };
    let w::PolicyEdit::Role(mut role) = row.edit else { panic!("role fixture") };
    role.value.authority.models = Some(w::ModelSet::Names(w::ModelSetNames {
        names: List::from_boxed(Box::new([b"quick".as_slice().into(), b"careful".as_slice().into()])),
    }));
    row.edit = w::PolicyEdit::Role(role);
    let Some(Op::ChangePolicy { change: p::PolicyChange::Role(role) }) = expected.ops.get_mut(0) else {
        panic!("role operation")
    };
    role.authority.models = Some(p::Models::Named(3));
    (w::Ask::ChangePolicy(row), expected)
}

fn check(wire: w::Ask, expected: PartyIntent, carries: Carries, names: &[&[u8]]) -> u8 {
    let mut env = f::env();
    env.limits.message_bytes = 8192;
    env.limits.wire.keyed_request = 8192;
    let mut exchange = f::Exchange::with_env(env);
    let request = f::encode_ask(&wire);
    let tag = *request.first().expect("wire tag");
    let value = if let Carries::Key = carries { Some(Secret::new(VALUE.into())) } else { None };
    let record = w::Keyed { key: [5; 16], version: w::VERSION, owner: w::Owner::Jig, request, value };
    let owner = exchange.send(Message::Request(record.encode(&exchange.env.limits.wire).unwrap()));
    exchange.authenticate();
    if let Carries::Key = carries {
        let Some(Request::Secrets(SecretsRequest::Carry { exchange: token, value, .. })) = exchange.out.pop() else {
            panic!("keep key before its act")
        };
        assert_eq!(value.expose(), VALUE);
        exchange.component.down(
            &exchange.env,
            Event::Secrets(SecretsAnswer::Carried { exchange: token, number: Some(HELD) }),
            &mut exchange.out,
        );
    }
    let Some(Request::Party(event)) = exchange.out.pop() else { panic!("core act for {wire:?}") };
    let jig_domain_core_vocabulary::engine::party::In::Act { act, carrying, models } = *event else {
        panic!("act for {wire:?}")
    };
    let Actor::Party { reply, sign_in, key } = act.by else { panic!("party actor for {wire:?}") };
    assert_eq!((sign_in, key), (f::NUMBER, [5; 16]));
    assert_eq!(PartyIntent { scope: act.scope, ops: act.ops, compound: act.compound }, expected, "{wire:?}");
    assert_eq!(models.len(), names.len(), "{wire:?}");
    for (name, expected) in models.iter().zip(names) {
        assert_eq!(name.as_ref(), *expected, "{wire:?}");
    }
    match (carries, carrying) {
        (Carries::Nothing, None)
        | (Carries::Model, Some(Carrying::Model(settings::catalogue::ModelAct::Picker { number: 6, on: true }))) => {}
        (Carries::Key, Some(Carrying::Key(key))) => {
            assert_eq!(key, core::Carried { number: HELD, digest: skein_lib::sha256::digest(VALUE) });
        }
        (Carries::Change, Some(Carrying::Settings(change))) => {
            assert_eq!((change.against, change.running), (5, settings::Running::Stays));
            assert!(change.items.is_empty());
        }
        (Carries::Proposed, Some(Carrying::Proposed(change))) => {
            assert_eq!(change.against, 5);
            assert_eq!(&*change.reason, b"review settings");
            assert!(change.items.is_empty());
        }
        other => panic!("carrying for {wire:?}: {other:?}"),
    }
    let at = if expected.compound { Some(0) } else { None };
    let reply_value = if expected.compound {
        p::Reply::Outcome(p::Outcome::refused_at(Some(0), p::Refusal::Unknown))
    } else {
        p::Reply::Refused(p::Refusal::Unknown)
    };
    exchange.reply(reply, reply_value);
    assert_eq!(
        exchange.final_answer(owner),
        w::Final::Refused(w::Refused { refusal: w::Refusal::Unknown, at }),
        "{wire:?}"
    );
    tag
}

#[test]
fn an_application_envelope_preserves_the_party_key_until_its_owner_builds_the_act() {
    let mut exchange = f::Exchange::new();
    let owner = exchange.send(Message::Request(f::keyed(
        w::Owner::Family(w::Family { number: 9 }),
        2,
        b"abc".as_slice().into(),
    )));
    exchange.authenticate();
    let Some(Request::Application(ToApplication::Request {
        reply_to,
        sign_in,
        key,
        family,
        version,
        scope,
        record,
        digest,
        carried,
    })) = exchange.out.pop()
    else {
        panic!("typed application handoff")
    };
    assert_eq!((sign_in, key, family, version), (f::NUMBER, [5; 16], 9, 2));
    assert_eq!(scope, OWN);
    assert_eq!(&*record, b"abc");
    assert_eq!(digest, skein_lib::sha256::digest(b"abc"));
    assert!(carried.is_none());
    assert!(exchange.out.is_empty(), "only the owner can name a connector for the act");
    exchange.reply(reply_to, p::Reply::Refused(p::Refusal::Unknown));
    assert_eq!(exchange.final_answer(owner), w::Final::Refused(w::Refused { refusal: w::Refusal::Unknown, at: None }));
}
