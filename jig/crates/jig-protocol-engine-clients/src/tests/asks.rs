use super::fixtures::{self as f, Exchange};
use crate::{
    Request, ToApplication,
    translate::{Untranslatable, asks::ask},
};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_people as p;
use skein_lib::{ReplyTo, Token};
#[test]
fn a_message_record_becomes_the_cores_say() {
    let limits = f::wire();
    assert_eq!(
        ask(f::start(), &f::models(), &limits),
        Ok(jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(3),
            jig_domain_people::operations::Op::Message {
                task: 8,
                words: Box::from(b"hello".as_slice()),
                kind: jig_domain_people::operations::MessageKind::Words
            }
        ))
    );
}
#[test]
fn a_decision_record_keeps_its_revision() {
    let limits = f::wire();
    let cases = [
        (w::Decision::PassedUp, p::EscalationDecision::Pass),
        (w::Decision::Released(w::DecisionReleased { again: None }), p::EscalationDecision::Release),
    ];
    for (decision, expected) in cases {
        let value = f::decide(w::DecideOn::Escalation(w::DecideEscalation {
            task: 8,
            revision: f::revision(u64::MAX),
            decision,
        }));
        assert_eq!(
            ask(value, &f::models(), &limits),
            Ok(jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Project(3),
                jig_domain_people::operations::Op::DecideEscalation { task: 8, revision: u64::MAX, decision: expected }
            ))
        );
    }
}
#[test]
fn an_amendment_record_keeps_its_release_and_reason() {
    for (release, expected_release, reason) in
        [(None, None, b"".as_slice()), (Some(f::revision(4)), Some(4), b"supplied".as_slice())]
    {
        let amendment = p::Amendment {
            instructions: Some(Box::new([])),
            dependencies: Some(Box::new([])),
            ..f::person_unchanged(reason)
        };
        let expected = match expected_release {
            Some(revision) => {
                let mut operations = skein_lib::List::with_capacity(2);
                operations
                    .push(jig_domain_people::operations::Op::Amend {
                        task: 8,
                        revision: 6,
                        change: jig_domain_people::operations::Amending::People {
                            amendment: Box::new(amendment),
                            release: None,
                        },
                    })
                    .unwrap();
                operations.push(jig_domain_people::operations::Op::Release { task: 8, revision, again: None }).unwrap();
                jig_domain_people::PartyIntent {
                    scope: jig_domain_people::ApplicationScope::Project(3),
                    ops: operations,
                    compound: true,
                }
            }
            None => jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Project(3),
                jig_domain_people::operations::Op::Amend {
                    task: 8,
                    revision: 6,
                    change: jig_domain_people::operations::Amending::People {
                        amendment: Box::new(amendment),
                        release: None,
                    },
                },
            ),
        };
        assert_eq!(ask(f::amendment(release, reason), &f::models(), &f::wire()), Ok(expected));
    }
}
fn invalid() -> w::Ask {
    f::decide(w::DecideOn::Escalation(w::DecideEscalation {
        task: 8,
        revision: f::revision(6),
        decision: w::Decision::Accepted,
    }))
}
#[test]
fn an_ask_that_does_not_translate_reaches_no_core() {
    let value = invalid();
    assert_eq!(
        ask(value.clone(), &f::models(), &f::wire()),
        Err(Untranslatable { path: w::paths::DECIDE_ESCALATION_DECISION })
    );
    let mut exchange = Exchange::new();
    for bytes in [f::encode_ask(&value), f::encode_ask(&f::malformed_piece()), Box::new([255]), {
        let bytes = f::encode_ask(&f::start());
        let mut out = skein_lib::Writer::new(bytes.len().checked_add(1).expect("tail size"));
        out.put(&bytes).expect("ask");
        out.put(&[0]).expect("tail");
        out.finish()
    }] {
        let owner =
            exchange.send(crate::Message::Request(f::keyed(w::Owner::Jig, jig_client_protocol_wire::VERSION, bytes)));
        exchange.authenticate();
        assert!(exchange.out.is_empty());
        assert_eq!(exchange.response(owner), (400, b"".as_slice()));
    }
}
#[test]
fn an_application_record_is_routed_with_its_digest() {
    let mut exchange = Exchange::new();
    let family = w::Owner::Family(w::Family { number: 9 });
    exchange.send(crate::Message::Request(f::keyed(family, 2, Box::from(b"abc".as_slice()))));
    exchange.authenticate();
    let Some(Request::Application(ToApplication::Request { sign_in, key, family, version, record, digest, .. })) =
        exchange.out.pop()
    else {
        panic!("application request");
    };
    assert_eq!((sign_in, key, family, version, record.as_ref()), (41, [5; 16], 9, 2, b"abc".as_slice()));
    assert_eq!(
        digest,
        [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23, 0xb0, 0x03,
            0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad
        ]
    );
}
const SIGN_IN_ROOM: u32 = 2; // The stock and component fixture limit per sign-in.
const ACT: [u8; 16] = [5; 16];
const OTHER_ACT: [u8; 16] = [6; 16];

#[test]
fn a_keyed_ask_past_sign_in_room_names_the_table() {
    // Pin the sign-in's room independently of the global exchange bound.
    let mut env = f::env();
    env.limits.exchanges_per_client = SIGN_IN_ROOM;
    let mut exchange = Exchange::with_env(env);
    let body = f::keyed(w::Owner::Jig, jig_client_protocol_wire::VERSION, f::encode_ask(&f::start()));
    for _ in 0..SIGN_IN_ROOM {
        exchange.send(crate::Message::Request(body.clone()));
        exchange.authenticate();
        let Some(Request::Party(_)) = exchange.out.pop() else {
            panic!("admitted ask");
        };
    }
    let owner = exchange.send(crate::Message::Request(body));
    exchange.authenticate();
    assert!(exchange.out.is_empty());
    assert_eq!(
        exchange.answer(owner),
        w::KeyedAnswer::TableFull(w::TableFull { table: w::FullTable::SignInExchanges, figure: SIGN_IN_ROOM })
    );
}

fn with_full_read_room(env: skein_lib::Env<crate::Limits>) -> Exchange {
    let mut exchange = Exchange::with_env(env);
    for _ in 0..SIGN_IN_ROOM {
        let (_, _held_reply, _) = exchange.read(&w::Read::Me);
    }
    exchange
}

#[test]
fn a_keyed_ask_is_admitted_above_two_held_reads() {
    let mut exchange = with_full_read_room(f::env());
    send_ask(&mut exchange, ACT);
    let _held_reply = take_ask(&mut exchange, ACT);
}

#[test]
fn only_one_keyed_ask_fits_above_held_reads() {
    let mut exchange = with_full_read_room(f::env());
    send_ask(&mut exchange, ACT);
    let _held_reply = take_ask(&mut exchange, ACT);
    let owner = send_ask(&mut exchange, OTHER_ACT);
    assert_eq!(
        exchange.answer(owner),
        w::KeyedAnswer::TableFull(w::TableFull { table: w::FullTable::SignInExchanges, figure: SIGN_IN_ROOM })
    );
}

#[test]
fn a_read_is_busy_beside_one_read_and_act() {
    let mut exchange = Exchange::new();
    let (_, _held_reply, _) = exchange.read(&w::Read::Me);
    send_ask(&mut exchange, ACT);
    let _held_reply = take_ask(&mut exchange, ACT);
    let owner =
        exchange.send(crate::Message::Read(f::owned_read(w::Owner::Jig, w::VERSION, f::encoded_read(&w::Read::Me))));
    exchange.authenticate();
    assert_eq!(exchange.read_answer(owner), f::read_none(w::ReadNone::Busy));
}

#[test]
fn a_full_global_table_refuses_the_extra_act() {
    const GLOBAL_ROOM: u32 = SIGN_IN_ROOM + 1; // Both held reads and one parked act.
    let mut env = f::env();
    env.limits.exchanges = GLOBAL_ROOM;
    let mut exchange = with_full_read_room(env);
    let parked = send_ask(&mut exchange, ACT);
    let _parked_reply = take_ask(&mut exchange, ACT);
    cut(&mut exchange, parked);
    let owner = send_ask(&mut exchange, OTHER_ACT);
    assert_eq!(
        exchange.answer(owner),
        w::KeyedAnswer::TableFull(w::TableFull { table: w::FullTable::Exchanges, figure: GLOBAL_ROOM })
    );
}

fn cut(exchange: &mut Exchange, owner: Token) {
    exchange.component.down(
        &exchange.env,
        crate::Event::Transport(crate::FromTransport::ExchangeGone { exchange: owner }),
        &mut exchange.out,
    );
    assert!(exchange.out.is_empty(), "cutting a caller does not cancel the act");
}

fn send_ask(exchange: &mut Exchange, key: [u8; 16]) -> Token {
    let body =
        w::Keyed { key, owner: w::Owner::Jig, version: w::VERSION, request: f::encode_ask(&f::start()), value: None }
            .encode(&exchange.env.limits.wire)
            .expect("keyed ask");
    let owner = exchange.send(crate::Message::Request(body));
    exchange.authenticate();
    owner
}

fn take_ask(exchange: &mut Exchange, expected_key: [u8; 16]) -> ReplyTo {
    let Some(Request::Party(event)) = exchange.out.pop() else { panic!("ask reaches the core") };
    let jig_domain_core_vocabulary::engine::party::In::Act { act, carrying: None, .. } = *event else {
        panic!("core ask")
    };
    let jig_domain_people::operations::Actor::Party { reply: reply_to, sign_in, key, .. } = act.by else {
        panic!("core ask")
    };
    assert_eq!((sign_in, key), (f::NUMBER, expected_key));
    reply_to
}

#[test]
fn cutting_a_pending_ask_frees_its_sign_ins_exchange_at_once() {
    let mut exchange = Exchange::new();
    let (owner, _) = exchange.ask();
    assert_eq!(exchange.component.active(f::NUMBER), 1);
    cut(&mut exchange, owner);
    assert_eq!(exchange.component.active(f::NUMBER), 0);
}

#[test]
fn a_resend_takes_one_exchange_and_receives_the_parked_asks_answer() {
    let mut exchange = Exchange::new();
    let original = send_ask(&mut exchange, [5; 16]);
    let parked_reply = take_ask(&mut exchange, [5; 16]);
    cut(&mut exchange, original);

    let resend = send_ask(&mut exchange, [5; 16]);
    let resend_reply = take_ask(&mut exchange, [5; 16]);
    assert_ne!(parked_reply, resend_reply);
    assert_eq!(exchange.component.active(f::NUMBER), 1);
    let other = send_ask(&mut exchange, [6; 16]);
    let other_reply = take_ask(&mut exchange, [6; 16]);

    let answer = p::Reply::Outcome(p::Outcome::Said { task: 8, message: 9 });
    exchange.reply(parked_reply, answer.clone());
    assert!(exchange.out.is_empty());
    exchange.reply(resend_reply, answer);
    assert_eq!(exchange.final_answer(resend), f::started());

    let answer = p::Reply::Outcome(p::Outcome::Said { task: 8, message: 10 });
    let expected = f::translated(&answer, &exchange.env.limits.wire);
    exchange.reply(other_reply, answer);
    assert_eq!(exchange.final_answer(other), expected);
}

#[test]
fn a_parked_ask_can_fill_the_global_exchange_table() {
    const GLOBAL_ROOM: u32 = 1; // One parked exchange leaves no global credit.
    let mut env = f::env();
    env.limits.exchanges = GLOBAL_ROOM;
    let mut exchange = Exchange::with_env(env);
    let (owner, _) = exchange.ask();
    cut(&mut exchange, owner);
    let other = send_ask(&mut exchange, [6; 16]);
    assert!(exchange.out.is_empty(), "global limit keeps a new ask out of the core");
    assert_eq!(
        exchange.answer(other),
        w::KeyedAnswer::TableFull(w::TableFull { table: w::FullTable::Exchanges, figure: GLOBAL_ROOM })
    );
}

#[test]
fn a_parked_asks_answer_without_a_resend_is_dropped_and_frees_global_room() {
    let mut env = f::env();
    env.limits.exchanges = 1;
    let mut exchange = Exchange::with_env(env);
    let (owner, reply) = exchange.ask();
    cut(&mut exchange, owner);
    exchange.reply(reply, p::Reply::Outcome(p::Outcome::Said { task: 8, message: 9 }));
    assert!(!exchange.component.up(&exchange.env, &mut exchange.out));
    assert!(exchange.out.is_empty(), "a parked caller takes no answer");
    let other = send_ask(&mut exchange, [6; 16]);
    let other_reply = take_ask(&mut exchange, [6; 16]);
    exchange.reply(other_reply, p::Reply::Outcome(p::Outcome::Said { task: 8, message: 9 }));
    assert_eq!(exchange.final_answer(other), f::started());
}

#[test]
fn every_other_ask_family_keeps_its_supplied_fields() {
    let limits = f::wire();
    let cases = f::other_asks();
    for (wire, expected) in cases {
        assert_eq!(ask(wire, &f::models(), &limits), Ok(expected));
    }
}

#[test]
fn policy_authority_keeps_every_length_prefixed_grant_and_resource() {
    let limits = f::wire();
    let (wire, expected) = f::authority_ask();
    assert_eq!(ask(wire.clone(), &f::models(), &limits), Ok(expected));
}
#[test]
fn a_piece_past_its_decoded_sum_is_refused() {
    let limits = f::wire();
    let (wire, _) = f::authority_ask();
    let small = w::Limits { authority_grants: 19, ..limits };
    assert_eq!(ask(wire, &f::models(), &small), Err(Untranslatable { path: w::paths::AUTHORITY_GRANTS }));
}

#[test]
fn an_undecodable_application_record_is_answered_bad_request() {
    let mut exchange = Exchange::new();
    let family = w::Owner::Family(w::Family { number: 9 });
    let owner = exchange.send(crate::Message::Request(f::keyed(family, 2, Box::new([255]))));
    exchange.authenticate_until(skein_lib::Wall::from_nanos(1));
    let _renewal = exchange.take_renewal(f::NUMBER);
    let Some(Request::Application(ToApplication::Request { reply_to, .. })) = exchange.out.pop() else {
        panic!("application request");
    };
    exchange.component.down(
        &exchange.env,
        crate::Event::Application(crate::FromApplication::Undecodable { to: reply_to }),
        &mut exchange.out,
    );
    assert_eq!(exchange.response(owner), (400, b"".as_slice()));
    assert!(exchange.out.is_empty());
}

#[test]
fn a_decide_on_an_escalation_reaches_the_people_child_with_its_revision() {
    let limits = f::wire();
    let target = w::DecideEscalation { task: 8, revision: f::revision(u64::MAX), decision: w::Decision::PassedUp };
    assert_eq!(
        ask(f::decide(w::DecideOn::Escalation(target)), &f::models(), &limits),
        Ok(jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(3),
            jig_domain_people::operations::Op::DecideEscalation {
                task: 8,
                revision: u64::MAX,
                decision: p::EscalationDecision::Pass
            }
        ))
    );
}
#[test]
fn a_cancel_with_a_grace_reaches_the_people_child_with_its_span() {
    const GRACE: skein_lib::Duration = skein_lib::Duration::from_millis(200);
    let limits = f::wire();
    let cancel = w::Cancel { project: 3, task: 8, reason: b"enough".as_slice().into(), grace: Some(GRACE) };
    assert_eq!(
        ask(w::Ask::Cancel(cancel), &f::models(), &limits),
        Ok(jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(3),
            jig_domain_people::operations::Op::Cancel {
                task: 8,
                reason: b"enough".as_slice().into(),
                grace: Some(GRACE)
            }
        ))
    );
}
#[test]
fn a_priority_only_amend_names_no_revision() {
    assert_eq!(
        ask(f::priority_amend(), &f::models(), &f::wire()),
        Ok(jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(3),
            jig_domain_people::operations::Op::Amend {
                task: 8,
                revision: 0,
                change: jig_domain_people::operations::Amending::People {
                    amendment: Box::new(p::Amendment {
                        tracked: Some(p::Tracking::Tracked { priority: u32::MAX }),
                        ..f::person_unchanged(b"")
                    }),
                    release: None
                }
            }
        ))
    );
}
#[test]
fn a_policy_change_of_template_overrides_reaches_the_people_child() {
    assert_eq!(
        ask(f::template_change(), &f::models(), &f::wire()),
        Ok(jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(3),
            jig_domain_people::operations::Op::ChangePolicy {
                change: p::PolicyChange::Templates {
                    overrides: Box::new([p::TemplateOverride {
                        template: 2,
                        executor: Some(p::TemplateExecutor::Chosen),
                        budget: Some(p::TemplateBudget::Given),
                        deadline: Some(p::TemplateDeadline::None),
                        priority: Some(u32::MAX)
                    }])
                }
            }
        ))
    );
}

#[test]
fn a_propose_of_an_amendment_reaches_the_people_child_with_its_reason() {
    let limits = f::wire();
    let action = w::ProposeAction::Amendment(Box::new(w::ProposeAmendment {
        task: 8,
        revision: f::revision(9),
        change: f::empty_amendment(None),
    }));
    let value = w::Ask::Propose(w::Propose { project: 3, action, reason: b"more work".as_slice().into() });
    assert_eq!(
        ask(value, &f::models(), &limits),
        Ok(jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(3),
            jig_domain_people::operations::Op::Propose {
                reason: b"more work".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_people::operations::Proposed::Amend {
                    task: 8,
                    revision: 9,
                    amendment: Box::new(f::person_unchanged(b"more work"))
                }
            }
        ))
    );
}

#[test]
fn a_sign_in_ask_is_made_a_people_ask_for_its_holder() {
    let limits = f::wire();
    for (holder, expected) in [
        (w::AskAccountHolder::Own, p::AccountHolder::Own),
        (w::AskAccountHolder::Deployment, p::AccountHolder::Deployment),
    ] {
        let wire = w::Ask::SignIn(w::AskSignIn { holder: holder.clone(), provider: u32::MAX });
        assert_eq!(
            ask(wire, &f::models(), &limits),
            Ok(jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Own,
                jig_domain_people::operations::Op::AccountSignIn { holder: expected, provider: u32::MAX }
            ))
        );
        let wire = w::Ask::SignOut(w::AskSignOut { holder, source: u32::MAX });
        assert_eq!(
            ask(wire, &f::models(), &limits),
            Ok(jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Own,
                jig_domain_people::operations::Op::AccountSignOut { holder: expected, source: u32::MAX }
            ))
        );
    }
}

#[test]
fn project_records_reach_people_with_their_whole_name_and_policy() {
    let limits = f::wire();
    for (record, expected) in [
        (
            w::Ask::Rename(w::Rename { project: 3, name: b"Tally".as_slice().into() }),
            jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Project(3),
                jig_domain_people::operations::Op::Rename { name: "Tally".into() },
            ),
        ),
        (
            w::Ask::MakeProject(w::MakeProject { name: b"Tally".as_slice().into(), policy: 7 }),
            jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Deployment,
                jig_domain_people::operations::Op::MakeProject { name: "Tally".into(), policy: 7, maker: None },
            ),
        ),
    ] {
        assert_eq!(ask(record, &f::models(), &limits), Ok(expected));
    }
}

#[test]
fn remove_project_decodes_to_the_people_ask() {
    let limits = f::wire();
    for project in [0, 3, u32::MAX] {
        for grace in [None, Some(skein_lib::Duration::from_millis(5000))] {
            let value = w::Ask::RemoveProject(w::RemoveProject { project, grace });
            assert_eq!(
                ask(value.clone(), &f::models(), &limits),
                Ok(jig_domain_people::PartyIntent::one(
                    jig_domain_people::ApplicationScope::Project(project),
                    jig_domain_people::operations::Op::RemoveProject { grace }
                ))
            );
            let mut exchange = Exchange::new();
            exchange.send(crate::Message::Request(f::keyed(
                w::Owner::Jig,
                jig_client_protocol_wire::VERSION,
                f::encode_ask(&value),
            )));
            exchange.authenticate();
            let Some(Request::Party(event)) = exchange.out.pop() else { panic!("core request") };
            let jig_domain_core_vocabulary::engine::party::In::Act { act, carrying: None, .. } = *event else {
                panic!("people ask")
            };
            let jig_domain_people::operations::Actor::Party { sign_in, key, .. } = act.by else { panic!("people ask") };
            let ask = jig_domain_people::PartyIntent { scope: act.scope, ops: act.ops, compound: act.compound };
            assert_eq!(
                ask,
                jig_domain_people::PartyIntent::one(
                    jig_domain_people::ApplicationScope::Project(project),
                    jig_domain_people::operations::Op::RemoveProject { grace }
                )
            );
            assert_eq!(key, [5; 16]);
            assert_eq!(sign_in, f::NUMBER);
            assert!(exchange.out.is_empty());
        }
    }
}

#[test]
fn set_visibility_reaches_the_people_child_as_sent() {
    let limits = f::wire();
    for project in [0, 3, u32::MAX] {
        for public in [false, true] {
            let value = w::Ask::SetVisibility(w::SetVisibility { project, public });
            assert_eq!(
                ask(value.clone(), &f::models(), &limits),
                Ok(jig_domain_people::PartyIntent::one(
                    jig_domain_people::ApplicationScope::Project(project),
                    jig_domain_people::operations::Op::SetVisibility { public }
                ))
            );
            let mut exchange = Exchange::new();
            exchange.send(crate::Message::Request(f::keyed(
                w::Owner::Jig,
                jig_client_protocol_wire::VERSION,
                f::encode_ask(&value),
            )));
            exchange.authenticate();
            let Some(Request::Party(event)) = exchange.out.pop() else { panic!("core request") };
            let jig_domain_core_vocabulary::engine::party::In::Act { act, carrying: None, .. } = *event else {
                panic!("people ask")
            };
            let jig_domain_people::operations::Actor::Party { sign_in, key, .. } = act.by else { panic!("people ask") };
            let ask = jig_domain_people::PartyIntent { scope: act.scope, ops: act.ops, compound: act.compound };
            assert_eq!(
                ask,
                jig_domain_people::PartyIntent::one(
                    jig_domain_people::ApplicationScope::Project(project),
                    jig_domain_people::operations::Op::SetVisibility { public }
                )
            );
            assert_eq!(key, [5; 16]);
            assert_eq!(sign_in, f::NUMBER);
            assert!(exchange.out.is_empty());
        }
    }
}

fn tasks_scope() -> w::NoteScope {
    w::NoteScope::Tasks(w::NoteScopeTasks { project: 3 })
}

#[test]
fn an_edit_naming_tasks_is_refused() {
    let limits = f::wire();
    let value = w::Ask::EditNote(w::EditNote {
        project: 3,
        note: 8,
        scope: tasks_scope(),
        revision: f::revision(1),
        description: Box::new([]),
        body: Box::new([]),
        references: skein_lib::List::with_capacity(0),
    });
    assert_eq!(ask(value, &f::models(), &limits), Err(Untranslatable { path: w::paths::EDIT_NOTE_SCOPE }));
}

#[test]
fn a_deletion_naming_tasks_is_refused() {
    let limits = f::wire();
    let value =
        w::Ask::DeleteNote(w::DeleteNote { project: 3, note: 8, scope: tasks_scope(), revision: f::revision(1) });
    assert_eq!(ask(value, &f::models(), &limits), Err(Untranslatable { path: w::paths::DELETE_NOTE_SCOPE }));
}

#[test]
fn talk_and_leave_from_the_link_decode_to_the_people_acts() {
    use jig_client_domain::contract as c;
    use skein_lib::{Reader, Writer};
    let limits = f::wire();
    for (source, expected) in [
        (
            c::Ask::Talk { project: 3, task: 8, words: c::Text::new(b"hello".as_slice().into(), 32).unwrap() },
            jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Project(3),
                jig_domain_people::operations::Op::Talk { task: 8, words: b"hello".as_slice().into() },
            ),
        ),
        (
            c::Ask::Leave { project: 3, task: 8 },
            jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Project(3),
                jig_domain_people::operations::Op::Leave { task: 8 },
            ),
        ),
    ] {
        let record = jig_client_protocol_link::translate::asks::ask(&source, &limits).unwrap();
        let mut bytes = Writer::new(
            usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        record.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
        let record = w::Ask::decode(&limits, &mut Reader::new(&bytes.finish())).unwrap();
        assert_eq!(ask(record.clone(), &f::models(), &limits), Ok(expected));
    }
}

#[test]
fn measure_crosses_the_keyed_wire_and_answers_as_release() {
    use crate::Message;
    use jig_client_domain::contract as c;
    use skein_lib::Reader;
    let limits = f::client_limits();
    let ask = c::Ask::Measure { project: 2, task: u64::MAX, revision: c::Revision { value: 11 } };
    let wire = jig_client_protocol_link::translate::asks::ask(&ask, limits.wire()).unwrap();
    let encoded = f::encode_ask(&wire);
    w::Operation::decode(limits.wire(), &mut Reader::new(&encoded)).expect_err("measure is not a compound operation");
    let mut exchange = Exchange::new();
    exchange.send(Message::Request(f::keyed(w::Owner::Jig, w::VERSION, encoded)));
    exchange.authenticate();
    let Some(Request::Party(event)) = exchange.out.pop() else { panic!("core entrance") };
    let jig_domain_core_vocabulary::engine::party::In::Act { act, carrying: None, .. } = *event else {
        panic!("keyed people request")
    };
    let jig_domain_people::operations::Actor::Party { sign_in, key, .. } = act.by else {
        panic!("keyed people request")
    };
    let ask = jig_domain_people::PartyIntent { scope: act.scope, ops: act.ops, compound: act.compound };
    assert_eq!(sign_in, 41);
    assert_eq!(key, [5; 16]);
    assert_eq!(
        ask,
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(2),
            jig_domain_people::operations::Op::Measure { task: u64::MAX, revision: 11 }
        )
    );
    assert_eq!(
        f::translated(&p::Reply::Outcome(p::Outcome::Released { task: u64::MAX }), limits.wire()),
        w::Final::Done(w::Done {
            outcome: w::Outcome::Document(w::OutcomeDocument {
                value: w::DocumentOutcome::Released(w::OutcomeReleased { task: u64::MAX }),
            }),
        }),
    );
}

#[test]
fn the_core_receives_a_wire_amendments_optional_task_name() {
    let limits = f::wire();
    for name in [Some(b"Away mode".as_slice()), None] {
        let w::Ask::Amend(mut wire) = f::amendment(None, b"Chat renamed") else { panic!("amendment fixture") };
        wire.revision = None;
        wire.change.name = match name {
            Some(name) => Some(Box::from(name)),
            None => None,
        };
        let intent = ask(w::Ask::Amend(wire), &f::models(), &limits).unwrap();
        let [p::operations::Op::Amend { revision, change: p::operations::Amending::People { amendment, .. }, .. }] =
            intent.ops.as_slice()
        else {
            panic!("one party amendment")
        };
        assert_eq!(*revision, 0);
        assert_eq!(amendment.name.as_deref(), name);
    }
}
