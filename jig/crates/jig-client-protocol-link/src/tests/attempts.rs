use super::*;
#[test]
fn a_send_becomes_one_post_with_its_key() {
    let (mut h, _) = fixtures::Harness::sending();
    assert_eq!(h.out.len(), 1);
    let Request::Exchange { message: Message::Request(body), .. } = h.out.pop().unwrap() else {
        panic!("expected exchange")
    };
    let record = w::Keyed::decode(fixtures::limits().wire(), &mut Reader::new(&body)).unwrap();
    assert_eq!((&record.key), &fixtures::KEY);
    assert_eq!((&record.owner), &w::Owner::Jig);
    assert_eq!(record.version, jig_client_protocol_wire::VERSION);
}
#[test]
fn done_is_handed_up_final_with_its_outcome() {
    let (mut h, exchange) = fixtures::Harness::sending();
    h.answer(exchange, &fixtures::answer_done_chat(31));
    assert_eq!(
        h.answered(fixtures::ATTEMPT),
        Some((
            RequestEnvelope::Final,
            Some(&Answered::Jig(c::Answer::Done(c::Outcome::Made {
                what: c::Made::Tasks { tasks: fixtures::list([31]) }
            })))
        ))
    );
}
#[test]
fn the_client_domain_never_holds_a_service_credential() {
    let cases = [
        (fixtures::answer_done_service(&fixtures::SERVICE_CREDENTIAL), true),
        (fixtures::answer_done_service(&[]), false),
    ];
    for (body, shown) in cases {
        let (mut h, exchange) = fixtures::Harness::sending();
        h.answer(exchange, &body);
        assert_eq!(
            h.answered(fixtures::ATTEMPT),
            Some((
                RequestEnvelope::Final,
                Some(&Answered::Jig(c::Answer::Done(c::Outcome::Made { what: c::Made::Service { party: 7 } })))
            ))
        );
        assert_eq!(
            h.has(&Request::ServiceCredential {
                party: 7,
                credential: skein_lib::Secret::new(Box::new(fixtures::SERVICE_CREDENTIAL))
            }),
            shown
        );
        let count = if shown { 3 } else { 2 };
        assert_eq!(h.out.len(), count);
        h.answer(exchange, &body);
        assert_eq!(h.out.len(), count);
    }
}
#[test]
fn reissue_sends_the_party_and_hands_the_credential_to_the_host_before_the_answer() {
    for credential in [&fixtures::SERVICE_CREDENTIAL[..], &[]] {
        let mut h = fixtures::Harness::new(&fixtures::limits());
        let party = 7;
        let exchange = h.send(fixtures::ATTEMPT, fixtures::KEY, c::Ask::ReissueService { party });
        let Some(Request::Exchange { message: Message::Request(body), .. }) = h.out.pop() else {
            panic!("expected reissue exchange")
        };
        let limits = fixtures::limits();
        let keyed = w::Keyed::decode(limits.wire(), &mut Reader::new(&body)).expect("keyed ask");
        assert_eq!(keyed.key, fixtures::KEY);
        assert_eq!(keyed.version, w::VERSION);
        assert_eq!(keyed.owner, w::Owner::Jig);
        assert!(keyed.value.is_none());
        assert_eq!(
            w::Ask::decode(limits.wire(), &mut Reader::new(&keyed.request)),
            Ok(w::Ask::ReissueService(w::ReissueService { party }))
        );

        let body = fixtures::answer_reissued_service(credential);
        h.answer(exchange, &body);
        if !credential.is_empty() {
            assert_eq!(
                h.out.pop(),
                Some(Request::ServiceCredential { party, credential: skein_lib::Secret::new(Box::from(credential)) })
            );
        }
        assert_eq!(h.out.len(), 1, "only the answer remains");
        assert_eq!(
            h.answered(fixtures::ATTEMPT),
            Some((
                RequestEnvelope::Final,
                Some(&Answered::Jig(c::Answer::Done(c::Outcome::Made { what: c::Made::Reissued { party } })))
            ))
        );
        h.answer(exchange, &body);
        assert_eq!(h.out.len(), 1, "a repeated reply hands up nothing");
    }
}
#[test]
fn busy_is_handed_up_as_again_with_no_answer() {
    let (mut h, exchange) = fixtures::Harness::sending();
    h.answer(exchange, &fixtures::answer_busy());
    assert_eq!(h.answered(fixtures::ATTEMPT), Some((RequestEnvelope::Again, None)));
}
#[test]
fn a_full_table_is_retryable_with_its_figure() {
    use jig_client_domain::{FullTable, Retry, TableFull};
    const ROOM: u32 = 8; // This sign-in's reported exchange limit.
    let (mut h, exchange) = fixtures::Harness::sending();
    let answer = w::KeyedAnswer::TableFull(w::TableFull { table: w::FullTable::SignInExchanges, figure: ROOM });
    h.out.pop().expect("emitted exchange");
    h.answer(exchange, &fixtures::encoded_answer(&answer));
    let Some(Request::Answer { attempt, envelope, answer, why }) = h.out.pop() else {
        panic!("expected a keyed answer")
    };
    assert_eq!((attempt, envelope, answer), (fixtures::ATTEMPT, RequestEnvelope::Again, None));
    assert_eq!(why, Some(Retry::TableFull(TableFull { table: FullTable::SignInExchanges, figure: ROOM })));
}
#[test]
fn signed_out_is_handed_up_as_signed_out() {
    let (mut h, exchange) = fixtures::Harness::sending();
    h.answer(exchange, &fixtures::answer_signed_out());
    assert_eq!(h.answered(fixtures::ATTEMPT), Some((RequestEnvelope::SignedOut, None)));
}
#[test]
fn a_failed_exchange_is_handed_up_lost() {
    let (mut h, exchange) = fixtures::Harness::sending();
    h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
    h.link.settle(&mut h.out);
    h.lost();
}
#[test]
fn a_final_answer_that_does_not_decode_is_lost_and_reported() {
    let (mut h, exchange) = fixtures::Harness::sending();
    h.answer(exchange, &fixtures::malformed_final());
    h.lost();
    assert!(h.has(&Request::Fact { fact: Fact::UndecodableAnswer }));
}
#[test]
fn a_late_answer_cannot_answer_an_abandoned_attempt_twice() {
    let (mut h, exchange) = fixtures::Harness::sending();
    h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
    h.link.settle(&mut h.out);
    h.answer(exchange, &fixtures::answer_done_chat(31));
    assert_eq!(h.terminals(), 1);
    h.lost();
}
#[test]
fn malformed_outer_bodies_are_lost() {
    let (mut h, exchange) = fixtures::Harness::sending();
    h.answer(exchange, &[255]);
    h.lost();
}

#[test]
fn a_final_refusal_keeps_its_revision_and_whole_hold_facts() {
    let (mut h, exchange) = fixtures::Harness::sending();
    h.answer(exchange, &fixtures::refusal_with_hold(fixtures::fact_bytes(&fixtures::hold_budget_fact())));
    let expected = c::Answer::Refused {
        refusal: c::Refusal::Moved {
            now: c::Revision { value: u64::MAX },
            what: c::Moved::Hold {
                reason: Some(c::CurrentHold::Document(Box::new(c::HoldReason::Budget { spent: u64::MAX, limit: 16 }))),
            },
        },
        at: None,
    };
    assert_eq!(h.answered(fixtures::ATTEMPT), Some((RequestEnvelope::Final, Some(&Answered::Jig(expected)))));
}
#[test]
fn malformed_piece_lengths_in_a_final_refusal_are_lost_and_reported() {
    for rows in [Box::from([0, 0, 0].as_slice()), Box::from([0, 0, 0, 3, 1].as_slice())] {
        let (mut h, exchange) = fixtures::Harness::sending();
        h.answer(exchange, &fixtures::refusal_with_hold(rows));
        h.lost();
        assert!(h.has(&Request::Fact { fact: Fact::UndecodableAnswer }));
    }
}
#[test]
fn an_invalid_client_limit_literal_is_refused() {
    let base = fixtures::limits();
    let client = jig_client_domain::Limits { document_bytes: 16_777_217, ..*base.client() };
    assert_eq!(Limits::new(client, base.exchanges()), Err(Unusable::Limits));
}

#[test]
fn a_not_served_answer_holds_its_request_for_its_owner() {
    let (mut h, exchange) = fixtures::Harness::sending_family();
    h.answer(exchange, &fixtures::encoded_answer(&w::KeyedAnswer::NotServed(fixtures::not_served())));
    assert!(h.has(&Request::Hello { family: Some(19), served: false }));
    assert_eq!(h.answered(fixtures::ATTEMPT), Some((RequestEnvelope::Again, None)));
}

#[test]
fn a_jig_refusal_of_a_family_request_is_handed_up_final() {
    let (mut h, exchange) = fixtures::Harness::sending_family();
    h.answer(exchange, &fixtures::answer_key_conflict());
    assert_eq!(
        h.answered(fixtures::ATTEMPT),
        Some((
            RequestEnvelope::Final,
            Some(&Answered::Jig(c::Answer::Refused { refusal: c::Refusal::KeyConflict, at: None }))
        ))
    );
    assert!(!h.has(&Request::Fact { fact: Fact::UndecodableAnswer }));
}

#[test]
fn a_jig_done_for_a_family_request_is_lost_and_reported() {
    let (mut h, exchange) = fixtures::Harness::sending_family();
    h.answer(exchange, &fixtures::answer_done_chat(31));
    h.lost();
    assert!(h.has(&Request::Fact { fact: Fact::UndecodableAnswer }));
}

#[test]
fn a_family_answer_reaches_its_owner_as_bytes_only_for_its_own_owner_and_version() {
    let (mut h, exchange) = fixtures::Harness::sending_family();
    h.answer(exchange, &fixtures::answer_family(19, 23));
    assert_eq!(
        h.answered(fixtures::ATTEMPT),
        Some((RequestEnvelope::Final, Some(&Answered::Family(fixtures::family_read()))))
    );
    for (family, version) in [(19, 24), (20, 23)] {
        let (mut h, exchange) = fixtures::Harness::sending_family();
        h.answer(exchange, &fixtures::answer_family(family, version));
        h.lost();
        assert!(h.has(&Request::Fact { fact: Fact::UndecodableAnswer }));
    }
}

#[test]
fn a_family_answer_to_a_jig_request_is_lost_and_reported() {
    let (mut h, exchange) = fixtures::Harness::sending();
    h.answer(exchange, &fixtures::answer_family(19, 23));
    h.lost();
    assert!(h.has(&Request::Fact { fact: Fact::UndecodableAnswer }));
}

#[test]
fn a_seen_over_a_conversation_names_its_task() {
    let mut harness = fixtures::Harness::new(&fixtures::limits());
    harness.send(
        fixtures::ATTEMPT,
        fixtures::KEY,
        c::Ask::Seen { through: c::SeenThrough::Conversation { task: u64::MAX, through: u64::MAX } },
    );
    let Request::Exchange { message: Message::Request(bytes), .. } = harness.out.pop().expect("exchange") else {
        panic!("request bytes")
    };
    let keyed = w::Keyed::decode(fixtures::limits().wire(), &mut Reader::new(&bytes)).expect("keyed request");
    let request =
        w::Ask::decode(fixtures::limits().wire(), &mut Reader::new(keyed.request.as_ref())).expect("jig request");
    let w::Ask::Seen(seen) = request else { panic!("seen") };
    let w::SeenThrough::Conversation(conversation) = &seen.through else { panic!("conversation") };
    assert_eq!((conversation.task, conversation.through), (u64::MAX, u64::MAX));
}

const TEMPLATE_ROWS: [(u32, u32); 3] = [(2, 2), (16, 16), (32, 16)];
#[test]
fn template_overrides_keep_the_wire_ceiling_when_the_client_accepts_more_rows() {
    for (rows, expected) in TEMPLATE_ROWS {
        let mut client = *fixtures::limits().client();
        client.rows = rows;
        let limits = match Limits::new(client, 4) {
            Ok(value) => value,
            Err(error) => panic!("client rows {rows}: {error:?}"),
        };
        assert_eq!(limits.wire().policy_edit_templates_overrides, expected, "client rows {rows}");
    }
}

// The list classes stop at 32 and field text at 65,536
// (jig/docs/design/client/domain/client/README.md, 11; skein/docs/design/data/codec/README.md, 4).
const PAST_LIST_CLASS: u32 = 33;
const PAST_TEXT_CLASS: u32 = 65_537;
#[test]
fn knobs_past_their_wire_class_ceilings_are_refused() {
    let base = fixtures::limits();
    let cases = [
        jig_client_domain::Limits { rows: PAST_LIST_CLASS, ..*base.client() },
        jig_client_domain::Limits { segments: PAST_LIST_CLASS, ..*base.client() },
        jig_client_domain::Limits { authority: PAST_LIST_CLASS, ..*base.client() },
        jig_client_domain::Limits {
            text: PAST_TEXT_CLASS,
            turn_text: PAST_TEXT_CLASS,
            turn_bytes: PAST_TEXT_CLASS,
            ..*base.client()
        },
    ];
    for client in cases {
        assert_eq!(Limits::new(client, base.exchanges()), Err(Unusable::Limits), "{client:?}");
    }
}
