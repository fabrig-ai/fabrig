use super::fixtures::{self as f, Exchange};
use crate::{Event, Request, SecretsRequest};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_people as p;
use skein_lib::{Reader, ReplyTo, Token};
#[test]
fn a_family_request_the_people_child_refuses_is_answered_under_jig_s_owner() {
    let mut exchange = Exchange::new();
    let (owner, to) = exchange.application();
    exchange.reply(to, p::Reply::Refused(p::Refusal::KeyConflict));
    assert_eq!(
        exchange.final_answer(owner),
        w::Final::Refused(w::Refused { at: None, refusal: w::Refusal::KeyConflict })
    );
    assert!(exchange.component.pending.exchanges.is_empty());
    assert!(exchange.out.is_empty());
}
#[test]
fn a_made_chat_is_answered_done_with_its_task() {
    let mut exchange = Exchange::new();
    let (owner, to) = exchange.ask();
    assert!(unanswered(&exchange, owner));
    exchange.reply(to, p::Reply::Outcome(p::Outcome::Said { task: 8, message: 9 }));
    assert_eq!(exchange.final_answer(owner), f::started());
    assert!(exchange.component.pending.exchanges.is_empty());
    assert!(exchange.out.is_empty());
}
#[test]
fn a_moved_hold_is_refused_with_its_facts() {
    let mut exchange = Exchange::new();
    let (owner, to) = exchange.ask();
    exchange.reply(
        to,
        p::Reply::Outcome(p::Outcome::refused(p::Refusal::Moved {
            now: p::Moved::Hold { revision: 31, reason: p::HoldReason::Dependency { task: 9 } },
        })),
    );
    assert_eq!(exchange.final_answer(owner), f::moved_hold());
}
#[test]
fn again_busy_is_answered_busy_and_not_kept() {
    let mut exchange = Exchange::new();
    for (reply, expected) in [
        (p::Reply::Again(p::Again::Busy), w::KeyedAnswer::Busy),
        (p::Reply::Outcome(p::Outcome::Again(p::Again::NotReady)), w::KeyedAnswer::NotReady),
    ] {
        let (owner, to) = exchange.ask();
        exchange.reply(to, reply);
        assert_eq!(exchange.answer(owner), expected);
        assert!(exchange.component.pending.exchanges.is_empty());
        assert!(exchange.out.is_empty());
        exchange.component.connections.remove(&owner);
    }
}
#[test]
fn an_ended_sign_in_is_answered_signed_out() {
    let mut exchange = Exchange::new();
    let (owner, to) = exchange.ask();
    exchange.component.down(&exchange.env, Event::SignInEnded { sign_in: f::NUMBER }, &mut exchange.out);
    assert_eq!(exchange.answer(owner), w::KeyedAnswer::SignedOut);
    let Some(Request::Secrets(SecretsRequest::Erase { owner: secret_owner })) = exchange.out.pop() else {
        panic!("erase digest");
    };
    assert_eq!(secret_owner, crate::SecretOwner::SignIn(41));
    assert!(exchange.component.pending.exchanges.is_empty());
    exchange.reply(to, p::Reply::Outcome(p::Outcome::Said { task: 8, message: 9 }));
    assert_eq!(exchange.answer(owner), w::KeyedAnswer::SignedOut);
    assert!(exchange.out.is_empty());
}
#[test]
fn an_application_outcome_is_carried_under_its_family() {
    let mut exchange = Exchange::new();
    let (owner, to) = exchange.application();
    let number = to.into_token();
    exchange
        .reply(ReplyTo::new(number), p::Reply::Outcome(p::Outcome::Applied { connector: 9, token: Token::new(91) }));
    assert!(unanswered(&exchange, owner));
    answer_application(&mut exchange, ReplyTo::new(number), Box::from(b"outcome".as_slice()));
    assert_eq!(exchange.answer(owner), f::application_answer());
    assert!(exchange.component.pending.exchanges.is_empty());
    assert!(exchange.out.is_empty());
}
#[test]
fn outcomes_keep_every_supplied_fact() {
    for to in [7, 91] {
        let final_answer = f::translated(&p::Reply::Outcome(p::Outcome::Proposed { proposal: 31, to }), &f::wire());
        let w::Final::Done(done) = final_answer else { panic!("done") };
        let w::Outcome::Document(owner) = &done.outcome else { panic!("owner outcome") };
        let w::DocumentOutcome::Proposed(row) = &owner.value else { panic!("proposal") };
        assert_eq!((row.proposal, row.to), (31, to));
    }
    let limits = f::wire();
    for cases in [f::outcomes().as_slice(), f::decision_outcomes().as_slice(), f::seen_outcomes().as_slice()] {
        for (reply, expected) in cases {
            assert_eq!(f::translated(reply, &limits), *expected);
        }
    }
}

#[test]
fn a_service_result_contains_its_party_and_no_credential() {
    let answer = crate::translate::answers::answer(
        &p::Reply::Outcome(p::Outcome::ServiceMade { person: 7 }),
        &f::models(),
        &f::wire(),
    )
    .expect("service answer");
    let mut out = skein_lib::Writer::new(25);
    answer.write(&jig_client_protocol_wire::CEILINGS, &mut out).expect("25-byte party-only answer");
    assert_eq!(out.finish().as_ref(), &f::SERVICE_ANSWER);
}
#[test]
fn an_account_sign_in_is_answered_with_its_source_and_address() {
    let limits = w::Limits { owned_record: 4096, ..f::wire() };
    for length in [0, 1, usize::try_from(p::ADDRESS).unwrap()] {
        let address: Box<[u8]> = skein_lib::bytes::zeroed(length);
        let outcome = p::Outcome::AccountSignInStarted { source: u32::MAX, address: address.clone() };
        let expected =
            w::DocumentOutcome::AccountSignInStarted(w::OutcomeAccountSignInStarted { source: u32::MAX, address });
        assert_eq!(f::translated(&p::Reply::Outcome(outcome), &limits), account_sign_in_done(expected));
    }
}
#[test]
fn an_account_sign_out_is_answered_with_whether_it_was_confirmed() {
    let limits = f::wire();
    for confirmed in [false, true] {
        let expected = w::DocumentOutcome::AccountSignedOut(w::OutcomeAccountSignedOut {
            confirmed,
            failed_hosts: skein_lib::List::with_capacity(0),
        });
        assert_eq!(
            f::translated(
                &p::Reply::Outcome(p::Outcome::AccountSignedOut { confirmed, failed_hosts: Box::new([]) }),
                &limits
            ),
            account_sign_in_done(expected)
        );
    }
}
#[test]
fn the_account_bounds_are_admission_limits() {
    for (source, expected) in [
        (p::LimitKind::Accounts, w::AdmissionLimit::Accounts),
        (p::LimitKind::HolderAccounts, w::AdmissionLimit::HolderAccounts),
        (p::LimitKind::Sources, w::AdmissionLimit::Sources),
        (p::LimitKind::SignIns, w::AdmissionLimit::SignIns),
    ] {
        assert_eq!(
            crate::translate::refusals::refusal(p::Refusal::Limit { which: source }, &f::wire()).unwrap(),
            f::admission_refusal(expected)
        );
    }
}
fn unanswered(exchange: &Exchange, owner: Token) -> bool {
    exchange.component.connections.get(&owner).expect("owner").response.is_none()
}

#[test]
fn refusal_facts_keep_every_sparse_entrance_category() {
    let limits = f::wire();
    for cases in [f::refusals().as_slice(), f::extra_refusals().as_slice()] {
        for (source, expected) in cases {
            assert_eq!(crate::translate::refusals::refusal(source.clone(), &limits).expect("refusal fits"), *expected);
        }
    }
}
#[test]
fn moved_holds_keep_every_cause_and_revision() {
    let limits = f::wire();
    for (source, expected) in f::holds() {
        let source = p::Refusal::Moved { now: p::Moved::Hold { revision: 31, reason: source } };
        assert_eq!(crate::translate::refusals::refusal(source, &limits).expect("hold fits"), f::hold_refusal(expected));
    }
}
#[test]
fn ended_refusals_keep_one_sparse_row_and_its_wall_time() {
    let limits = f::wire();
    for (source, expected) in f::endings() {
        let actual =
            crate::translate::refusals::refusal(p::Refusal::Ended { how: source }, &limits).expect("ending fits");
        assert_eq!(actual, expected);
        if source == p::Ending::Done {
            done_ending_round_trips(&limits);
        }
    }
}
fn done_ending_round_trips(limits: &w::Limits) {
    let refusal =
        crate::translate::refusals::refusal(p::Refusal::Ended { how: p::Ending::Done }, limits).expect("ending fits");
    let value = w::Final::Refused(w::Refused { at: None, refusal });
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    value.write(&jig_client_protocol_wire::CEILINGS, &mut out).expect("final answer");
    let owned = w::Owned { owner: w::Owner::Jig, version: jig_client_protocol_wire::VERSION, record: out.finish() };
    assert_eq!(
        jig_client_protocol_link::translate::answers::answer(w::KeyedAnswer::FinalAnswer(owned), &f::client_limits()),
        Ok(jig_client_domain::contract::Answer::Refused {
            refusal: jig_client_domain::contract::Refusal::Ended { how: jig_client_domain::contract::Ending::Done },
            at: None
        })
    );
}
#[test]
fn an_answer_past_its_bound_is_lost_without_a_partial_response() {
    let mut exchange = Exchange::new();
    for (bound, expected) in f::response_bounds() {
        let (owner, to) = exchange.application();
        exchange.env.limits.wire.owned_record = bound;
        answer_application(&mut exchange, to, Box::new([3; 257]));
        assert!(exchange.component.pending.exchanges.is_empty());
        match expected {
            Some(expected) => assert_eq!(exchange.answer(owner), expected),
            None => {
                assert!(unanswered(&exchange, owner));
            }
        }
        assert!(exchange.out.is_empty());
        exchange.component.connections.remove(&owner);
    }
}
fn answer_application(exchange: &mut Exchange, to: ReplyTo, record: Box<[u8]>) {
    exchange.component.down(
        &exchange.env,
        Event::Application(crate::FromApplication::Answered { to, family: 9, record }),
        &mut exchange.out,
    );
}

#[test]
fn admission_refusals_keep_the_category_without_a_guessed_bound() {
    let limits = f::wire();
    for cases in [f::admission_0().as_slice(), f::admission_1().as_slice()] {
        for (source, expected) in cases {
            assert_eq!(
                crate::translate::refusals::refusal(p::Refusal::Limit { which: *source }, &limits).expect("limit fits"),
                f::admission_refusal(expected.clone())
            );
        }
    }
}
#[test]
fn authority_refusals_keep_the_known_facts_and_optional_proposal_verdict() {
    // The 21 entrance lack cases and ten ceiling cases share every proposal verdict.
    const AUTHORITY_REFUSAL_CASES: u32 = 31;
    let limits = f::wire();
    let mut cases = skein_lib::List::with_capacity(AUTHORITY_REFUSAL_CASES);
    for case in f::lacks() {
        cases.push(case).expect("entrance lack cases fit");
    }
    for case in f::ceiling_lacks() {
        cases.push(case).expect("ceiling cases fit");
    }
    for (proposable, boolean) in
        [(None, None), (Some(p::Accepter::Nobody), Some(false)), (Some(p::Accepter::Role(0)), Some(true))]
    {
        for (source, expected) in &cases {
            let source = p::Refusal::Authority { lacking: *source, proposable };
            let expected =
                w::Refusal::Authority(w::RefusalAuthority { lacking: expected.clone(), proposable: boolean });
            assert_eq!(crate::translate::refusals::refusal(source, &limits).expect("authority fits"), expected);
        }
    }
}
#[test]
fn an_absent_sign_in_is_answered_signed_out_without_a_saved_answer() {
    let mut exchange = Exchange::new();
    for reply in [p::Reply::SignedOut, p::Reply::Outcome(p::Outcome::SignedOut)] {
        let (owner, to) = exchange.ask();
        exchange.reply(to, reply);
        assert_eq!(exchange.answer(owner), w::KeyedAnswer::SignedOut);
        assert!(exchange.component.pending.exchanges.is_empty());
        assert!(exchange.out.is_empty());
        exchange.component.connections.remove(&owner);
    }
}
#[test]
fn a_sparse_ending_past_its_piece_bound_is_refused() {
    let limits = w::Limits { ending_rows: 5, ..f::wire() };
    assert_eq!(
        crate::translate::refusals::refusal(p::Refusal::Ended { how: p::Ending::Done }, &limits),
        Err(w::Problem { path: w::paths::ENDING_ROWS, reason: skein_codec::Reason::Bound })
    );
}

const REFUSED_WATCH: u64 = 71;

fn unserved_versions() -> [(w::Owner, u32); 4] {
    let family = w::Owner::Family(w::Family { number: 9 });
    // A version of another owner is not a match, even when this engine serves it.
    [(w::Owner::Jig, 43), (w::Owner::Jig, 2), (family.clone(), 1), (family, w::VERSION)]
}

#[test]
fn a_keyed_request_of_another_version_is_answered_not_served() {
    for (owner, version) in unserved_versions() {
        let mut exchange = Exchange::new();
        let call = exchange.send(crate::Message::Request(f::keyed(owner.clone(), version, Box::new([255]))));
        exchange.authenticate();
        assert_eq!(exchange.answer(call), w::KeyedAnswer::NotServed(f::not_served(owner)));
        assert!(exchange.out.is_empty());
    }
}
#[test]
fn a_read_of_another_version_names_the_served_ranges() {
    for (owner, version) in unserved_versions() {
        let mut exchange = Exchange::new();
        let call = exchange.send(crate::Message::Read(f::owned_read(owner.clone(), version, Box::new([255]))));
        exchange.authenticate();
        assert_eq!(exchange.read_answer(call), w::ReadAnswer::NotServed(f::not_served(owner)));
        assert!(exchange.out.is_empty());
    }
}
#[test]
fn an_opening_of_another_version_is_answered_not_served() {
    for (owner, version) in unserved_versions() {
        let mut exchange = Exchange::new();
        let stream = exchange.open_stream();
        let subject = w::Owned { owner: owner.clone(), version, record: Box::new([255]) };
        let call = exchange.open_record(stream, REFUSED_WATCH, subject);
        assert_eq!(
            w::OpenAnswer::decode(&f::wire(), &mut Reader::new(exchange.response(call).1)),
            Ok(w::OpenAnswer::NotServed(f::not_served(owner)))
        );
        assert!(exchange.out.is_empty());
    }
}

fn account_sign_in_done(value: w::DocumentOutcome) -> w::Final {
    let outcome = w::Outcome::Document(w::OutcomeDocument { value });
    w::Final::Done(w::Done { outcome })
}

#[test]
fn an_account_sign_in_answer_over_the_address_bound_is_refused_at_its_address() {
    let outcome = p::Outcome::AccountSignInStarted { source: 7, address: skein_lib::bytes::zeroed(2049) };
    let result = crate::translate::answers::answer(&p::Reply::Outcome(outcome), &f::models(), &f::wire());
    assert_eq!(
        result.err(),
        Some(w::Problem {
            path: w::paths::OUTCOME_ACCOUNT_SIGN_IN_STARTED_ADDRESS,
            reason: skein_codec::Reason::Bound
        })
    );
}

#[test]
fn dependency_refusals_keep_all_names_and_outcomes_through_the_client() {
    use jig_client_domain::contract as c;
    use skein_lib::List;
    let mut names = List::with_capacity(2);
    names.push(7).unwrap();
    names.push(5).unwrap();
    for (why, expected) in [
        (
            p::Refusal::Circle { tasks: Box::new([7, 5]), cut: true },
            c::Refusal::Circle { tasks: names.clone(), cut: true },
        ),
        (p::Refusal::Kept { pending: Box::new([7, 5]) }, c::Refusal::Kept { pending: names }),
        (
            p::Refusal::Dependency { dependency: 7, how: p::DependencyStatus::Failed },
            c::Refusal::Dependency { dependency: 7, how: c::TaskStatus::Failed },
        ),
        (
            p::Refusal::Dependency { dependency: 5, how: p::DependencyStatus::Cancelled },
            c::Refusal::Dependency { dependency: 5, how: c::TaskStatus::Cancelled },
        ),
    ] {
        let reply = p::Reply::Outcome(p::Outcome::refused(why));
        let record = crate::translate::answers::answer(&reply, &[], &f::wire()).unwrap();
        assert_eq!(
            jig_client_protocol_link::translate::answers::answer(record, &f::client_limits()),
            Ok(c::Answer::Refused { at: None, refusal: expected })
        );
    }
}

#[test]
fn live_task_refusals_round_trip_the_client_wire() {
    use jig_client_domain::contract as c;
    use skein_lib::{List, Reader, Writer};
    let limits = f::wire();
    let reply = p::Reply::Outcome(p::Outcome::refused(p::Refusal::LiveTasks { tasks: Box::new([12, 15]), more: 2 }));
    let record = crate::translate::answers::answer(&reply, &[], &limits).unwrap();
    let mut writer = Writer::new(
        usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    let bytes = writer.finish();
    let record = w::KeyedAnswer::decode(&limits, &mut Reader::new(&bytes)).unwrap();
    let mut tasks = List::with_capacity(2);
    tasks.push(12).unwrap();
    tasks.push(15).unwrap();
    assert_eq!(
        jig_client_protocol_link::translate::answers::answer(record, &f::client_limits()),
        Ok(c::Answer::Refused { refusal: c::Refusal::LiveTasks { tasks, more: 2 }, at: None })
    );
}

#[test]
fn a_roster_refusal_carries_the_party_through_the_client_wire() {
    use jig_client_domain::contract as c;
    const PARTY: u64 = 0x0123_4567_89ab_cdef;
    let refusal = w::Refusal::NotAPerson(w::RefusalNotAPerson { party: PARTY });
    let limits = f::wire();
    assert_eq!(refusal.encode(&limits).unwrap().as_ref(), b"\x24\x01\x23\x45\x67\x89\xab\xcd\xef");
    let reply = p::Reply::Refused(p::Refusal::NotAPerson { party: PARTY });
    let wire = crate::translate::answers::answer(&reply, &[], &limits).unwrap();
    let bytes = wire.encode(&limits).unwrap();
    let record = w::KeyedAnswer::decode(&limits, &mut Reader::new(&bytes)).unwrap();
    assert_eq!(
        jig_client_protocol_link::translate::answers::answer(record, &f::client_limits()),
        Ok(c::Answer::Refused { refusal: c::Refusal::NotAPerson { party: PARTY }, at: None })
    );
}

#[test]
fn project_outcomes_keep_the_project_number() {
    let limits = f::wire();
    for (outcome, expected) in [
        (p::Outcome::Renamed { project: 3 }, w::DocumentOutcome::Renamed(w::OutcomeRenamed { project: 3 })),
        (p::Outcome::ProjectMade { project: 4 }, w::DocumentOutcome::ProjectMade(w::OutcomeProjectMade { project: 4 })),
    ] {
        let expected =
            w::Final::Done(w::Done { outcome: w::Outcome::Document(w::OutcomeDocument { value: expected }) });
        assert_eq!(f::translated(&p::Reply::Outcome(outcome), &limits), expected);
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "ordinary test builds typed refusal cases")]
fn project_refusals_keep_their_facts() {
    let limits = f::wire();
    let mut cases = vec![
        (p::Refusal::NameTaken, w::Refusal::NameTaken),
        (
            p::Refusal::Limit { which: p::LimitKind::Projects },
            w::Refusal::Limit(w::RefusalLimit {
                which: w::Limit::Admission(w::LimitAdmission { which: w::AdmissionLimit::Projects }),
            }),
        ),
    ];
    for (rule, expected) in [
        (p::NameRule::Empty, w::NameRule::Empty),
        (p::NameRule::Long, w::NameRule::Long),
        (p::NameRule::Control, w::NameRule::Control),
        (p::NameRule::Space, w::NameRule::Space),
        (p::NameRule::Digits, w::NameRule::Digits),
        (p::NameRule::Character, w::NameRule::Character),
        (p::NameRule::Reserved, w::NameRule::Reserved),
    ] {
        cases.push((
            p::Refusal::NotWellFormed { at: 0, why: p::Malformed::Name(rule) },
            w::Refusal::Malformed(w::RefusalMalformed {
                at: 0,
                why: w::Malformed::Name(w::MalformedName { rule: expected }),
            }),
        ));
    }
    for (why, expected) in cases {
        let w::Final::Refused(value) = f::translated(&p::Reply::Refused(why), &limits) else { panic!("refused") };
        assert_eq!((&value.refusal), &expected);
    }
}

// Three retained answers; the oldest expires one day after the epoch.
const FULL_HELD: u32 = 3;
const FULL_ROOM: skein_lib::Wall = skein_lib::Wall::from_nanos(86_400_000_000_000);
#[test]
fn answers_full_carries_its_facts_on_the_current_wire() {
    let mut exchange = Exchange::new();
    let (owner, to) = exchange.ask();
    exchange.reply(to, p::Reply::Again(p::Again::Full { held: FULL_HELD, room_at: FULL_ROOM }));
    let w::KeyedAnswer::AnswersFull(value) = exchange.answer(owner) else { panic!("answers full") };
    assert_eq!((value.held, value.room_at), (FULL_HELD, FULL_ROOM.as_nanos()));
}

#[test]
fn creation_flight_pressure_keeps_its_table_on_the_wire() {
    const FLIGHT_ROOM: u32 = 3; // The people's pending limit bounds creation flights.
    let mut exchange = Exchange::new();
    let (owner, to) = exchange.ask();
    exchange.reply(
        to,
        p::Reply::Again(p::Again::TableFull(p::TableFull {
            table: p::FullTable::CreationFlights,
            figure: FLIGHT_ROOM,
        })),
    );
    assert_eq!(
        exchange.answer(owner),
        w::KeyedAnswer::TableFull(w::TableFull { table: w::FullTable::CreationFlights, figure: FLIGHT_ROOM })
    );
}

#[test]
fn project_removed_encodes_as_its_owner_outcome() {
    for project in [0, 3, u32::MAX] {
        let mut exchange = Exchange::new();
        let (owner, to) = exchange.ask();
        exchange.reply(to, p::Reply::Outcome(p::Outcome::ProjectRemoved { project }));
        let expected = w::DocumentOutcome::ProjectRemoved(w::OutcomeProjectRemoved { project });
        assert_eq!(
            exchange.final_answer(owner),
            w::Final::Done(w::Done { outcome: w::Outcome::Document(w::OutcomeDocument { value: expected }) })
        );
        assert!(exchange.component.pending.exchanges.is_empty());
        assert!(exchange.out.is_empty());
    }
}

#[test]
fn visibility_set_answers_as_its_document_outcome() {
    for public in [false, true] {
        let project = u32::MAX;
        let mut exchange = Exchange::new();
        let (owner, to) = exchange.ask();
        exchange.reply(to, p::Reply::Outcome(p::Outcome::VisibilitySet { project, public }));
        let expected = w::DocumentOutcome::VisibilitySet(w::OutcomeVisibilitySet { project, public });
        assert_eq!(
            exchange.final_answer(owner),
            w::Final::Done(w::Done { outcome: w::Outcome::Document(w::OutcomeDocument { value: expected }) })
        );
        assert!(exchange.component.pending.exchanges.is_empty());
        assert!(exchange.out.is_empty());
    }
}

#[test]
fn a_reserved_program_name_reaches_the_client() {
    use jig_client_domain::contract as c;
    let reply = p::Reply::Outcome(p::Outcome::refused(p::Refusal::ProgramNameReserved));
    let record = crate::translate::answers::answer(&reply, &[], &f::wire()).expect("reservation answer");
    assert_eq!(
        jig_client_protocol_link::translate::answers::answer(record, &f::client_limits()),
        Ok(c::Answer::Refused { at: None, refusal: c::Refusal::ProgramNameReserved })
    );
}
