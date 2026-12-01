//! Complete accounts watch translation and independent nested limits.
use super::fixtures;
use crate::translate::{accounts, watches};
use jig_client_protocol_wire as w;
use jig_domain_accounts as a;
use jig_domain_core_vocabulary::documents as d;
use jig_domain_people::CapacityAction as A;
use skein_lib::{Duration, List, Wall};
fn source_lines() -> List<d::SourceLine> {
    List::from_boxed(Box::new([
        d::SourceLine {
            name: None,
            place: 2,
            number: 11,
            kind: a::Kind::SignIn,
            state: d::AccountState::Granted,
            usable: true,
            expiring: false,
            attention: true,
            spent_until: Some(Wall::from_nanos(101)),
        },
        d::SourceLine {
            name: None,
            place: 5,
            number: 12,
            kind: a::Kind::Key,
            state: d::AccountState::Later { until: None },
            usable: false,
            expiring: true,
            attention: false,
            spent_until: None,
        },
    ]))
}
fn document(end: Option<a::End>) -> d::Accounts {
    d::Accounts {
        lendable: false,
        lending: None,
        lent_end: None,
        readiness: List::with_capacity(0),
        readiness_cut: false,
        program_hosts: List::with_capacity(0),
        accounts: List::from_boxed(Box::new([
            d::AccountLine {
                list: None,
                facts: fact_rows(),
                provider_name: None,
                manage_usage: None,
                number: 7,
                place: 3,
                uses: Some(List::from_boxed(Box::new([a::Use::Party(23), a::Use::Project(29)]))),
                plan: true,
                provider: Some(3),
                display: d::Text { bytes: Box::from(b"Personal".as_slice()), cut: true },
                holder: a::Holder::Party(23),
                sources: source_lines(),
                cut: true,
            },
            d::AccountLine {
                list: None,
                facts: List::with_capacity(0),
                provider_name: None,
                manage_usage: None,
                number: 9,
                place: 4,
                uses: None,
                plan: false,
                provider: None,
                display: d::Text { bytes: Box::from([]), cut: false },
                holder: a::Holder::Deployment,
                sources: List::with_capacity(0),
                cut: false,
            },
        ])),
        signing: List::from_boxed(Box::new([d::SignInLine { source: 19, provider: 3, holder: a::Holder::Party(23) }])),
        last_end: match end {
            Some(end) => Some(d::LastEnd { source: 11, end }),
            None => None,
        },
        usable: true,
        settled: false,
        cut: true,
    }
}
fn ends() -> Box<[a::End]> {
    Box::new([
        a::End::Made { account: 7, declined: false },
        a::End::Renewed { account: 7, declined: true },
        a::End::Refused { refusal: a::Refusal::NotLimited },
        a::End::Refused { refusal: a::Refusal::Uses },
        a::End::Refused { refusal: a::Refusal::NotKept { why: a::KeyFailure::NotStored } },
        a::End::Refused {
            refusal: a::Refusal::NotKept {
                why: a::KeyFailure::Full(a::TableFull {
                    table: a::FullTable::KeySources,
                    figure: jig_client_test_records::KEY_TABLE_ROOM,
                }),
            },
        },
        a::End::Refused { refusal: a::Refusal::Limit { bound: a::Bound::HolderAccounts } },
        a::End::Refused { refusal: a::Refusal::Held { provider: 3 } },
        a::End::Refused { refusal: a::Refusal::Provider { provider: 3 } },
        a::End::Refused { refusal: a::Refusal::Subject },
        a::End::Refused { refusal: a::Refusal::Unknown },
        a::End::Refused { refusal: a::Refusal::Numbers },
        a::End::Refused { refusal: a::Refusal::Kind { kind: a::Kind::Program } },
        a::End::Refused { refusal: a::Refusal::Closing },
        a::End::Refused { refusal: a::Refusal::NotStarted },
        a::End::Refused { refusal: a::Refusal::NotSignedIn },
        a::End::Refused { refusal: a::Refusal::NotOurs },
        a::End::Refused { refusal: a::Refusal::Cancelled },
        a::End::Refused { refusal: a::Refusal::Moving },
        a::End::Failed { failure: a::Failure::Later { after: Some(Duration::from_nanos(103)) } },
        a::End::Failed { failure: a::Failure::Later { after: None } },
        a::End::Failed { failure: a::Failure::SignInAgain },
        a::End::Failed { failure: a::Failure::MissingScope { scope: 31 } },
        a::End::Failed { failure: a::Failure::Misconfigured },
        a::End::Failed { failure: a::Failure::Unloaded { at: a::Place::File, why: a::Unread::Stalled } },
        a::End::Failed { failure: a::Failure::Cancelled },
    ])
}
#[test]
fn an_accounts_watch_binds_its_party_at_core_admission() {
    let Some(jig_domain_core_vocabulary::engine::party::In::Watch { watcher, sign_in, subject, window }) =
        watches::watch(skein_lib::Token::new(17), 23, w::Subject::Accounts, 2)
    else {
        panic!("accounts watch event");
    };
    assert_eq!(watcher, skein_lib::Token::new(17));
    assert_eq!(sign_in, 23);
    assert_eq!(subject, d::Watched::Accounts);
    assert_eq!(window, d::Window { rows: 2, after: None });
}
#[test]
fn accounts_deliver_whole_with_every_terminal_outcome() {
    let limits = jig_client_test_records::limits();
    for (end, expected) in ends().into_iter().zip(jig_client_test_records::account_end_records()) {
        let source = d::Document::Accounts(Box::new(document(Some(end))));
        assert_eq!(
            watches::delivery(&source, 2, &[], &List::with_capacity(0), &limits),
            Ok(w::DeliveryValue::Accounts(jig_client_test_records::accounts_record(Some(expected))))
        );
    }
    assert_eq!(accounts::document(&document(None), &limits), Ok(jig_client_test_records::accounts_record(None)));
}
#[test]
fn each_accounts_piece_ceiling_is_refused_at_its_own_path() {
    let source = document(None);
    let limits = jig_client_test_records::limits();
    let rows = [
        (w::Limits { accounts_accounts: 0, ..limits }, w::paths::ACCOUNTS_ACCOUNTS),
        (w::Limits { accounts_signing: 0, ..limits }, w::paths::ACCOUNTS_SIGNING),
        (w::Limits { account_line_sources: 0, ..limits }, w::paths::ACCOUNT_LINE_SOURCES),
        (w::Limits { account_line_uses_some: 0, ..limits }, w::paths::ACCOUNT_LINE_USES),
    ];
    for (limits, path) in rows {
        assert_eq!(accounts::document(&source, &limits), Err(w::Problem { path, reason: skein_codec::Reason::Bound }));
    }
}
#[test]
fn deployment_accounts_keep_identity_uses_and_ordered_sources() {
    let mut source = fixtures::deployment_document();
    let account = source.accounts.get_mut(0).expect("fixture account");
    account.place = 3;
    account.uses = Some(List::from_boxed(Box::new([a::Use::Party(23), a::Use::Project(29)])));
    account.plan = true;
    account.display = d::Text { bytes: Box::from(b"Personal".as_slice()), cut: true };
    account.holder = a::Holder::Party(23);
    account.sources = source_lines();
    let limits = jig_client_test_records::limits();
    let encoded = crate::translate::deployment::account(account, &limits).unwrap();
    let line = jig_client_test_records::account_line_record();
    assert_eq!(encoded.place, line.place);
    assert_eq!((&encoded.uses), (&line.uses));
    assert!(encoded.plan);
    assert_eq!((&encoded.provider), (&line.provider));
    assert_eq!((&encoded.display), (&line.display));
    assert_eq!((&encoded.holder), (&line.holder));
    assert_eq!(encoded.sources.as_ref(), line.sources.as_ref());
    let bound = w::Limits { account_sources: 0, ..limits };
    assert_eq!(
        crate::translate::deployment::account(account, &bound),
        Err(w::Problem { path: w::paths::ACCOUNT_SOURCES, reason: skein_codec::Reason::Bound })
    );
}

fn deployment_terms() -> d::Account {
    let mut source = fixtures::deployment_document();
    let account = source.accounts.get_mut(0).unwrap();
    account.provider_name = Some(d::Text { bytes: Box::from(b"Arbitrary provider".as_slice()), cut: true });
    account.manage_usage = Some(Box::from(b"https://usage.example/".as_slice()));
    account.clone()
}
#[test]
fn deployment_terms_reach_the_wire() {
    let limits = jig_client_test_records::limits();
    for history in list_histories() {
        let mut value = deployment_terms();
        value.list = history;
        let encoded = crate::translate::deployment::account(&value, &limits).unwrap();
        assert_list(encoded.list.as_ref(), history);
        assert_eq!((&encoded.facts), &jig_client_test_records::account_fact_records());
        assert_eq!(encoded.provider_name.as_ref().unwrap().bytes.as_ref(), b"Arbitrary provider");
        assert!(encoded.provider_name.as_ref().unwrap().cut);
        assert_eq!(encoded.manage_usage.as_deref(), Some(b"https://usage.example/".as_slice()));
    }
}
#[test]
fn account_line_terms_reach_the_wire() {
    for history in list_histories() {
        let limits = jig_client_test_records::limits();
        let account = deployment_terms();
        let mut account_line = document(None).accounts.get(0).unwrap().clone();
        account_line.provider_name = account.provider_name;
        account_line.manage_usage = account.manage_usage;
        account_line.list = history;
        account_line.facts = account.facts;
        let line = accounts::line(&account_line, &limits).unwrap();
        assert_list(line.list.as_ref(), history);
        assert_eq!((&line.facts), &jig_client_test_records::account_fact_records());
        assert_eq!(line.provider_name.as_ref().unwrap().bytes.as_ref(), b"Arbitrary provider");
        assert!(line.provider_name.as_ref().unwrap().cut);
        assert_eq!(line.manage_usage.as_deref(), Some(b"https://usage.example/".as_slice()));
    }
}

#[test]
fn account_capacity_actions_reach_the_wire() {
    let source = fixtures::deployment_document();
    for (action, expected) in [
        (A::AccountSignIn, w::PersonCapacityAction::AccountSignIn),
        (A::AccountSignOut, w::PersonCapacityAction::AccountSignOut),
        (A::AccountChange, w::PersonCapacityAction::AccountChange),
    ] {
        let mut refusal = *source.person_room_refusals.get(0).unwrap();
        refusal.action = action;
        assert_eq!((&crate::translate::deployment::person_refusal(&refusal).action), &expected);
    }
}

fn list_histories() -> [Option<d::AccountList>; 3] {
    [
        None,
        Some(d::AccountList { read: None, tried: None, failure: None, left_out: 0 }),
        Some(d::AccountList {
            read: Some(Wall::from_nanos(13)),
            tried: Some(Wall::from_nanos(17)),
            failure: Some(a::ReadFailure::Refused { status: 429 }),
            left_out: u32::MAX,
        }),
    ]
}
fn assert_list(wire: Option<&w::AccountList>, expected: Option<d::AccountList>) {
    match (wire, expected) {
        (None, None) => {}
        (Some(wire), Some(expected)) => {
            for (got, at) in [((&wire.read), expected.read), ((&wire.tried), expected.tried)] {
                if let Some(at) = at {
                    assert_eq!(*got, Some(at.as_nanos()));
                } else {
                    assert_eq!(*got, None);
                }
            }
            assert_eq!(wire.left_out, expected.left_out);
            if expected.failure.is_some() {
                let Some(w::AccountListFailure::Refused(failure)) = &wire.failure else { panic!("refused read") };
                assert_eq!(failure.status, 429);
            } else {
                assert!(wire.failure.is_none());
            }
        }
        other => panic!("changed list history: {other:?}"),
    }
}

pub(super) fn fact_rows() -> List<d::AccountFactLine> {
    let mut facts = List::with_capacity(a::FACTS);
    for rate in [None, Some(0), Some(600), Some(u32::MAX)] {
        for value in [
            a::FactValue::Text(Box::from(b"you@example.com".as_slice())),
            a::FactValue::Count(123),
            a::FactValue::Instant(Wall::from_nanos(127)),
            a::FactValue::Span(Duration::from_nanos(131)),
            a::FactValue::Share(10_000),
            a::FactValue::Window(a::FactWindow {
                length: Some(Duration::from_nanos(137)),
                used: Some(10_000),
                resets: Some(Wall::from_nanos(139)),
                state: 2,
            }),
        ] {
            facts
                .push(d::AccountFactLine {
                    rate,
                    fact: a::AccountFact {
                        kind: 1,
                        label: Box::from(b"label".as_slice()),
                        value,
                        seen: Wall::from_nanos(149),
                        source: Some(11),
                        origin: 6,
                    },
                })
                .unwrap();
        }
    }
    facts
}

#[test]
fn accounts_documents_preserve_lending_facts() {
    let mut doc = document(None);
    doc.lendable = true;
    doc.lending = Some(a::TerminalLogin { number: 1, provider: 2, name: b"work".as_slice().into(), cancelled: true });
    doc.lent_end =
        Some(a::LentEnd { number: 9, end: a::LoginEnd::Refused { refusal: a::Refusal::ProgramNameReserved } });
    let wire = accounts::document(&doc, &fixtures::wire()).expect("lending document");
    assert!(wire.lendable);
    let login = wire.lending.as_ref().expect("lending login");
    assert_eq!(login.number, 1);
    assert_eq!(login.provider, 2);
    assert_eq!(login.name.as_ref(), b"work");
    assert!(login.cancelled);
    let ended = wire.lent_end.as_ref().expect("last end");
    assert_eq!(ended.number, 9);
    let w::LoginEnd::Refused(why) = &ended.end else { unreachable!("refused end") };
    assert_eq!((&why.refusal), &w::AccountRefusal::ProgramNameReserved);
    let terminal = accounts::terminal(doc.lending.as_ref());
    assert_eq!((&terminal.login), (&wire.lending));
}
#[test]
fn terminal_watches_are_served() {
    let subject = w::Subject::Terminal(w::SubjectTerminal { terminal: 23 });
    let Some(jig_domain_core_vocabulary::engine::party::In::Watch {
        subject: d::Watched::Terminal { terminal: 23 },
        ..
    }) = watches::watch(skein_lib::Token::new(17), 23, subject, 2)
    else {
        unreachable!("terminal watch translated")
    };
}
