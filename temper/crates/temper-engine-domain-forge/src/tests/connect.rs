//! Public forge admission, without protocol or credential bytes.
#![expect(clippy::disallowed_methods, reason = "ordinary test assertions inspect captured requests")]
#![expect(clippy::match_like_matches_macro, reason = "explicit test patterns; matches is banned by the subset")]
use super::*;
use core::num::NonZeroU64;
use jig_domain_core_vocabulary::Carried;
use jig_domain_people::Role as PartyRole;

const VALUE: Carried = Carried { number: 1_u64 << 63_u32, digest: [17; 32] };
fn github(kind: Kind, mode: Mode) -> Domain {
    Domain::new(
        &LIMITS,
        4,
        Config { push: None, namespace: Box::from(b"test".as_slice()), writers: Box::new([]) },
        &[],
        &[Configured {
            owned: None,
            admin_connect: false,
            bot: Box::new([]),
            git: Box::new([]),
            web: None,
            read_only: false,
            number: 1,
            kind,
            mode,
            asked: false,
        }],
        false,
    )
    .unwrap()
}
fn connect(forge: u16) -> Ask {
    Ask::Connect {
        forge: Making::Kept(forge),
        how: How::GitHubApp { app: NonZeroU64::new(7).unwrap(), read_only: false },
    }
}
fn application(
    d: &mut Domain,
    number: u64,
    ask: Ask,
    role: Option<PartyRole>,
    carried: Option<Carried>,
) -> Box<[Request]> {
    outputs(
        d,
        Event::Application {
            request: Token::new(number),
            token: Token::new(number),
            retention: Duration::from_secs(60),
            ask,
            role,
            carried,
        },
    )
}
fn refused(d: &mut Domain, ask: Ask, role: Option<PartyRole>, carried: Option<Carried>, why: ForgeRefusal) {
    let accept = if let Ask::Accept { .. } = ask { true } else { false };
    let install = if let Ask::Install { .. } = ask { true } else { false };
    let reading = if let Ask::Reachable { .. } = ask { true } else { false };
    let out = application(d, 1, ask, role, carried);
    let expected = if reading {
        Answered::Reachable(ReachableAnswer::Refused(why))
    } else if accept {
        Answered::Accept(AcceptAnswer::Refused(why))
    } else if install {
        Answered::Install(InstallAnswer::Refused(why))
    } else {
        Answered::Connect(ConnectAnswer::Refused(why))
    };
    assert_eq!(d.application_answer(Token::new(1)), Some(expected));
    assert_eq!(
        out.iter()
            .filter(|r| if let Request::CarriedUnused { number } = r { *number == VALUE.number } else { false })
            .count(),
        usize::from(carried.is_some())
    );
    assert!(!out.iter().any(|r| {
        if let Request::Reachable { .. }
        | Request::Replace { .. }
        | Request::Connect { .. }
        | Request::Manifest { .. }
        | Request::LinkStart { .. }
        | Request::LinkFinish { .. }
        | Request::Install { .. }
        | Request::Accept { .. } = r
        {
            true
        } else {
            false
        }
    }));
}
#[test]
fn connect_requires_the_deployment_owner_and_a_configured_real_github_and_key() {
    for role in
        [None, Some(PartyRole::Member), Some(PartyRole::Maintainer), Some(PartyRole::Observer), Some(PartyRole::Owner)]
    {
        let mut d = github(Kind::GitHub, Mode::Connected);
        if role == Some(PartyRole::Owner) {
            assert!(
                application(&mut d, 1, connect(1), role, Some(VALUE))
                    .iter()
                    .any(|r| if let Request::Connect { .. } = r { true } else { false })
            );
        } else {
            refused(&mut d, connect(1), role, Some(VALUE), ForgeRefusal::Role);
        }
    }
    refused(
        &mut github(Kind::GitHub, Mode::Connected),
        connect(2),
        Some(PartyRole::Owner),
        Some(VALUE),
        ForgeRefusal::NoSuchForge,
    );
    for (kind, mode) in [(Kind::Forgejo, Mode::Connected), (Kind::GitHub, Mode::Fake)] {
        refused(&mut github(kind, mode), connect(1), Some(PartyRole::Owner), Some(VALUE), ForgeRefusal::NotTaken);
    }
    refused(&mut github(Kind::GitHub, Mode::Connected), connect(1), Some(PartyRole::Owner), None, ForgeRefusal::NoKey);
    for state in [Connection::Connecting, Connection::Connected { id: 9, login: Box::from(b"app[bot]".as_slice()) }] {
        let mut d = github(Kind::GitHub, Mode::Connected);
        outputs(&mut d, Event::Connection { forge: 1, state });
        refused(&mut d, connect(1), Some(PartyRole::Owner), Some(VALUE), ForgeRefusal::Connected);
    }
}
#[test]
fn admitted_connect_marks_connecting_answers_then_erases_once_at_its_end() {
    for success in [false, true] {
        let mut d = github(Kind::GitHub, Mode::Connected);
        let out = application(&mut d, 1, connect(1), Some(PartyRole::Owner), Some(VALUE));
        assert_eq!(d.connection(1), Connection::Connecting);
        assert!(out.iter().any(|r| {
            if let Request::Connect { forge: 1, request, how: How::GitHubApp { app, .. }, carried } = r {
                *request == Token::new(1) && app.get() == 7 && *carried == VALUE
            } else {
                false
            }
        }));
        assert_eq!(d.application_answer(Token::new(1)), None);
        outputs(&mut d, Event::ConnectAnswered { forge: 1, request: Token::new(1), answer: ConnectAnswer::Connecting });
        assert_eq!(d.application_answer(Token::new(1)), Some(Answered::Connect(ConnectAnswer::Connecting)));
        let out = application(&mut d, 2, connect(1), Some(PartyRole::Owner), Some(VALUE));
        assert_eq!(
            d.application_answer(Token::new(2)),
            Some(Answered::Connect(ConnectAnswer::Refused(ForgeRefusal::Busy)))
        );
        assert_eq!(out.iter().filter(|r| if let Request::CarriedUnused { .. } = r { true } else { false }).count(), 1);
        let out = outputs(
            &mut d,
            Event::ConnectEnded { stop: None, why: None, forge: 1, request: Token::new(1), connected: success },
        );
        assert_eq!(
            out.iter()
                .filter(|r| if let Request::EraseCarried { number } = r { *number == VALUE.number } else { false })
                .count(),
            1
        );
        assert!(
            outputs(
                &mut d,
                Event::ConnectEnded { stop: None, why: None, forge: 1, request: Token::new(1), connected: success }
            )
            .is_empty()
        );
        if !success {
            assert_eq!(d.connection(1), Connection::NotConnected);
        }
    }
}
#[test]
fn install_requires_connection_and_defers_its_answer_until_the_run_finishes() {
    let ask = Ask::Install { forge: 1, back: Some(Box::from(b"/forges".as_slice())) };
    refused(
        &mut github(Kind::GitHub, Mode::Connected),
        ask.clone(),
        Some(PartyRole::Owner),
        Some(VALUE),
        ForgeRefusal::NotConnected,
    );
    refused(&mut github(Kind::GitHub, Mode::Connected), ask.clone(), None, Some(VALUE), ForgeRefusal::Role);
    refused(
        &mut github(Kind::GitHub, Mode::Connected),
        Ask::Install { forge: 2, back: None },
        Some(PartyRole::Owner),
        Some(VALUE),
        ForgeRefusal::NoSuchForge,
    );
    refused(
        &mut github(Kind::Forgejo, Mode::Connected),
        ask.clone(),
        Some(PartyRole::Owner),
        Some(VALUE),
        ForgeRefusal::NotTaken,
    );
    for answer in [
        InstallAnswer::Connecting,
        InstallAnswer::Link(Box::from(b"http://fake/apps/app/installations/new".as_slice())),
    ] {
        let mut d = github(Kind::GitHub, Mode::Connected);
        outputs(
            &mut d,
            Event::Connection {
                forge: 1,
                state: Connection::Connected { id: 9, login: Box::from(b"app[bot]".as_slice()) },
            },
        );
        let out = application(&mut d, 1, ask.clone(), Some(PartyRole::Owner), Some(VALUE));
        assert!(out.iter().any(|r| if let Request::Install { forge: 1, back: Some(back), .. } = r {
            back.as_ref() == b"/forges"
        } else {
            false
        }));
        assert_eq!(out.iter().filter(|r| if let Request::CarriedUnused { .. } = r { true } else { false }).count(), 1);
        assert_eq!(d.application_answer(Token::new(1)), None);
        application(&mut d, 2, ask.clone(), Some(PartyRole::Owner), None);
        assert_eq!(
            d.application_answer(Token::new(2)),
            Some(Answered::Install(InstallAnswer::Refused(ForgeRefusal::Busy)))
        );
        outputs(
            &mut d,
            Event::InstallAnswered { stopped: None, forge: 1, request: Token::new(1), answer: answer.clone() },
        );
        assert_eq!(d.application_answer(Token::new(1)), Some(Answered::Install(answer)));
    }
}

#[test]
fn a_busy_service_refusal_names_the_carried_value_unused_once() {
    let mut d = github(Kind::GitHub, Mode::Connected);
    application(&mut d, 1, connect(1), Some(PartyRole::Owner), Some(VALUE));
    let out = outputs(
        &mut d,
        Event::ConnectAnswered { forge: 1, request: Token::new(1), answer: ConnectAnswer::Refused(ForgeRefusal::Busy) },
    );
    assert_eq!(out.iter().filter(|r| if let Request::CarriedUnused { .. } = r { true } else { false }).count(), 1);
    assert!(!out.iter().any(|r| if let Request::EraseCarried { .. } = r { true } else { false }));
    assert_eq!(d.connection(1), Connection::NotConnected);
}

const STOP_REASON: &[u8] = b"the pasted value changed";
fn stopped_connect() -> Domain {
    let mut d = github(Kind::GitHub, Mode::Connected);
    application(&mut d, 1, connect(1), Some(PartyRole::Owner), Some(VALUE));
    outputs(
        &mut d,
        Event::ConnectEnded {
            stop: None,
            forge: 1,
            request: Token::new(1),
            connected: false,
            why: Some(Box::from(STOP_REASON)),
        },
    );
    d
}
#[test]
fn stopped_connect_marks_its_end_until_the_next_admitted_run() {
    let mut d = stopped_connect();
    assert_eq!(d.forges().rows[0].ended.as_deref(), Some(STOP_REASON));
    let out = application(&mut d, 2, connect(1), Some(PartyRole::Owner), Some(VALUE));
    assert_eq!(d.forges().rows[0].ended, None);
    assert!(out.contains(&Request::MarkedForges));
}
#[test]
fn refusals_neither_set_nor_clear_the_last_connect_end() {
    let mut d = stopped_connect();
    refused(&mut d, connect(1), None, Some(VALUE), ForgeRefusal::Role);
    assert_eq!(d.forges().rows[0].ended.as_deref(), Some(STOP_REASON));
    let mut d = github(Kind::GitHub, Mode::Connected);
    refused(&mut d, connect(1), None, Some(VALUE), ForgeRefusal::Role);
    assert_eq!(d.forges().rows[0].ended, None);
}
#[test]
fn connected_and_the_next_install_clear_a_stopped_install_end() {
    for next_install in [false, true] {
        let mut d = github(Kind::GitHub, Mode::Connected);
        let state = Connection::Connected { id: 9, login: Box::from(b"app[bot]".as_slice()) };
        outputs(&mut d, Event::Connection { forge: 1, state: state.clone() });
        application(&mut d, 1, Ask::Install { forge: 1, back: None }, Some(PartyRole::Owner), None);
        let out = outputs(
            &mut d,
            Event::InstallAnswered {
                forge: 1,
                request: Token::new(1),
                answer: InstallAnswer::Connecting,
                stopped: Some(Box::from(STOP_REASON)),
            },
        );
        assert_eq!(d.forges().rows[0].ended.as_deref(), Some(STOP_REASON));
        assert!(out.contains(&Request::MarkedForges));
        let out = if next_install {
            application(&mut d, 2, Ask::Install { forge: 1, back: None }, Some(PartyRole::Owner), None)
        } else {
            outputs(&mut d, Event::Connection { forge: 1, state })
        };
        assert_eq!(d.forges().rows[0].ended, None);
        assert!(out.contains(&Request::MarkedForges));
    }
}
#[test]
fn connect_end_reasons_are_bounded_without_splitting_utf8() {
    // A two-byte character straddles the 256-byte boundary.
    let mut reason = skein_lib::Writer::new(CONNECT_WHY_BYTES + 1);
    reason.put(&[b'x'; CONNECT_WHY_BYTES - 1]).unwrap();
    reason.put("é".as_bytes()).unwrap();
    let mut d = github(Kind::GitHub, Mode::Connected);
    application(&mut d, 1, connect(1), Some(PartyRole::Owner), Some(VALUE));
    let out = outputs(
        &mut d,
        Event::ConnectEnded {
            stop: None,
            forge: 1,
            request: Token::new(1),
            connected: false,
            why: Some(reason.finish()),
        },
    );
    assert_eq!(d.forges().rows[0].ended.as_deref(), Some([b'x'; CONNECT_WHY_BYTES - 1].as_slice()));
    assert!(out.contains(&Request::MarkedForges));
}
#[test]
fn way_end_is_bounded_marked_and_cleared_by_the_next_connect() {
    let mut d = github(Kind::GitHub, Mode::Connected);
    let out = outputs(&mut d, Event::WayEnded { forge: 1, why: Box::from(STOP_REASON) });
    assert_eq!(d.forges().rows[0].ended.as_deref(), Some(STOP_REASON));
    assert_eq!(out.as_ref(), [Request::MarkedForges]);
    let mut reason = skein_lib::Writer::new(CONNECT_WHY_BYTES + 1);
    reason.put(&[b'x'; CONNECT_WHY_BYTES - 1]).unwrap();
    reason.put("é".as_bytes()).unwrap();
    let out = outputs(&mut d, Event::WayEnded { forge: 1, why: reason.finish() });
    assert_eq!(d.forges().rows[0].ended.as_deref(), Some([b'x'; CONNECT_WHY_BYTES - 1].as_slice()));
    assert_eq!(d.forges().rows[0].ended_stop, None);
    assert_eq!(out.as_ref(), [Request::MarkedForges]);
    assert!(outputs(&mut d, Event::WayEnded { forge: 2, why: Box::from(STOP_REASON) }).is_empty());
    let out = application(&mut d, 1, connect(1), Some(PartyRole::Owner), Some(VALUE));
    assert_eq!(d.forges().rows[0].ended, None);
    assert!(out.contains(&Request::MarkedForges));
}
#[test]
fn a_running_connect_or_install_keeps_its_end_when_a_way_ends() {
    for install in [false, true] {
        let mut d = github(Kind::GitHub, Mode::Connected);
        let (ask, carried) = if install {
            outputs(
                &mut d,
                Event::Connection {
                    forge: 1,
                    state: Connection::Connected { id: 9, login: Box::from(b"app[bot]".as_slice()) },
                },
            );
            (Ask::Install { forge: 1, back: None }, None)
        } else {
            (connect(1), Some(VALUE))
        };
        application(&mut d, 1, ask, Some(PartyRole::Owner), carried);
        assert_eq!(d.application_answer(Token::new(1)), None);
        let out = outputs(&mut d, Event::WayEnded { forge: 1, why: Box::from(STOP_REASON) });
        assert_eq!(d.forges().rows[0].ended, None);
        assert!(out.is_empty());
    }
}
#[test]
fn installation_updates_mark_rows_in_id_order_and_deletion_drops_one() {
    let mut limits = LIMITS;
    limits.client.repositories = 3; // The three configured forge fixtures below.
    limits.output = 128; // Includes the client's larger repository burst.
    let mut d = Domain::new(
        &limits,
        4,
        Config { push: None, namespace: Box::from(b"test".as_slice()), writers: Box::new([]) },
        &[],
        &[
            Configured {
                admin_connect: false,
                bot: Box::new([]),
                owned: None,
                git: Box::new([]),
                web: None,
                read_only: false,
                number: 1,
                kind: Kind::GitHub,
                mode: Mode::Connected,
                asked: false,
            },
            Configured {
                admin_connect: false,
                bot: Box::new([]),
                owned: None,
                git: Box::new([]),
                web: None,
                read_only: false,
                number: 2,
                kind: Kind::GitHub,
                mode: Mode::Connected,
                asked: false,
            },
            Configured {
                admin_connect: false,
                bot: Box::new([]),
                owned: None,
                git: Box::new([]),
                web: None,
                read_only: false,
                number: 3,
                kind: Kind::Forgejo,
                mode: Mode::Connected,
                asked: false,
            },
        ],
        false,
    )
    .unwrap();
    d.connection_limits(3, 4);
    let info = Installation { account: None, suspended: false, stray: false };
    for (forge, installation) in [(1, 22), (2, 33), (1, 11), (3, 44)] {
        let out = outputs(&mut d, Event::Installation { forge, installation, state: Some(info.clone()) });
        assert_eq!(out.as_ref(), [Request::MarkedForges]);
    }
    let rows = d.forges().rows;
    assert_eq!(rows[0].installations.as_ref(), [(11, info.clone()), (22, info.clone())]);
    assert_eq!(rows[1].installations.as_ref(), [(33, info.clone())]);
    assert!(rows[2].installations.is_empty());
    let out = outputs(&mut d, Event::Installation { forge: 1, installation: 11, state: None });
    assert_eq!(out.as_ref(), [Request::MarkedForges]);
    assert_eq!(d.forges().rows[0].installations.as_ref(), [(22, info)]);
}

fn manifest_ask(forge: u16) -> Ask {
    Ask::Connect {
        forge: Making::Kept(forge),
        how: How::GitHubManifest { back: Some(Box::from(b"/forges".as_slice())) },
    }
}
#[test]
fn manifests_need_no_key_erase_carried_and_release_after_the_link() {
    for carried in [None, Some(VALUE)] {
        let mut d = github(Kind::GitHub, Mode::Connected);
        let out = application(&mut d, 1, manifest_ask(1), Some(PartyRole::Owner), carried);
        assert!(out.contains(&Request::Manifest {
            forge: 1,
            request: Token::new(1),
            back: Some(Box::from(b"/forges".as_slice()))
        }));
        assert_eq!(out.contains(&Request::CarriedUnused { number: VALUE.number }), carried.is_some());
        assert_eq!(d.connection(1), Connection::NotConnected);
        let answer = ConnectAnswer::Link(Box::from(b"http://temper.test/forges/1/github/manifest?state=s".as_slice()));
        outputs(&mut d, Event::ConnectAnswered { forge: 1, request: Token::new(1), answer: answer.clone() });
        assert_eq!(d.application_answer(Token::new(1)), Some(Answered::Connect(answer)));
        assert!(
            application(&mut d, 2, manifest_ask(1), Some(PartyRole::Owner), None)
                .iter()
                .any(|r| if let Request::Manifest { .. } = r { true } else { false })
        );
    }
}
#[test]
fn manifest_refusals_follow_admission_order_and_erase_carried() {
    for (role, forge, kind, mode, held, connection, why) in [
        (None, 2, Kind::Forgejo, Mode::Fake, false, Connection::NotConnected, ForgeRefusal::Role),
        (
            Some(PartyRole::Owner),
            2,
            Kind::Forgejo,
            Mode::Fake,
            false,
            Connection::NotConnected,
            ForgeRefusal::NoSuchForge,
        ),
        (
            Some(PartyRole::Owner),
            1,
            Kind::Forgejo,
            Mode::Connected,
            false,
            Connection::Connected { id: 9, login: Box::from(b"app[bot]".as_slice()) },
            ForgeRefusal::NotTaken,
        ),
        (Some(PartyRole::Owner), 1, Kind::GitHub, Mode::Fake, false, Connection::NotConnected, ForgeRefusal::NotTaken),
        (
            Some(PartyRole::Owner),
            1,
            Kind::GitHub,
            Mode::Connected,
            true,
            Connection::Connected { id: 9, login: Box::from(b"app[bot]".as_slice()) },
            ForgeRefusal::Busy,
        ),
        (
            Some(PartyRole::Owner),
            1,
            Kind::GitHub,
            Mode::Connected,
            false,
            Connection::Connecting,
            ForgeRefusal::Connected,
        ),
        (
            Some(PartyRole::Owner),
            1,
            Kind::GitHub,
            Mode::Connected,
            false,
            Connection::Connected { id: 9, login: Box::from(b"app[bot]".as_slice()) },
            ForgeRefusal::Connected,
        ),
    ] {
        for carried in [None, Some(VALUE)] {
            let mut d = github(kind, mode);
            if held {
                application(&mut d, 2, manifest_ask(1), Some(PartyRole::Owner), None);
            }
            outputs(&mut d, Event::Connection { forge: 1, state: connection.clone() });
            refused(&mut d, manifest_ask(forge), role, carried, why);
        }
    }
}
#[test]
fn app_way_is_volatile_and_only_shown_for_connected_github() {
    let connected = Connection::Connected { id: 9, login: Box::from(b"app[bot]".as_slice()) };
    let mut d = github(Kind::GitHub, Mode::Connected);
    outputs(&mut d, Event::Connection { forge: 1, state: connected.clone() });
    assert_eq!(d.forges().rows[0].app, None);
    let mut pasted = github(Kind::GitHub, Mode::Connected);
    application(&mut pasted, 1, connect(1), Some(PartyRole::Owner), Some(VALUE));
    outputs(
        &mut pasted,
        Event::ConnectEnded { stop: None, forge: 1, request: Token::new(1), connected: true, why: None },
    );
    outputs(&mut pasted, Event::Connection { forge: 1, state: connected.clone() });
    assert_eq!(pasted.forges().rows[0].app, Some(AppWay::Pasted));
    let mut made = github(Kind::GitHub, Mode::Connected);
    outputs(&mut made, Event::AppRecorded { forge: 1, app: AppWay::Manifest });
    outputs(&mut made, Event::Connection { forge: 1, state: connected });
    assert_eq!(made.forges().rows[0].app, Some(AppWay::Manifest));
    outputs(&mut made, Event::Connection { forge: 1, state: Connection::NotConnected });
    assert_eq!(made.forges().rows[0].app, None);
}

fn reachable(installation: Option<u64>) -> Ask {
    Ask::Reachable { forge: 1, installation, page: 1 }
}
fn reachable_domain(kind: Kind, mode: Mode) -> Domain {
    let mut d = github(kind, mode);
    outputs(
        &mut d,
        Event::Connection { forge: 1, state: Connection::Connected { id: 9, login: b"bot".as_slice().into() } },
    );
    outputs(
        &mut d,
        Event::Installation {
            forge: 1,
            installation: 11,
            state: Some(Installation {
                account: Some((10, b"acme".as_slice().into())),
                suspended: false,
                stray: false,
            }),
        },
    );
    d
}
#[test]
fn reachable_requires_the_deployment_owner_a_real_configured_connected_forge_and_accepted_installation() {
    for role in [None, Some(PartyRole::Member), Some(PartyRole::Maintainer), Some(PartyRole::Observer)] {
        refused(&mut reachable_domain(Kind::GitHub, Mode::Connected), reachable(None), role, None, ForgeRefusal::Role);
    }
    refused(
        &mut reachable_domain(Kind::GitHub, Mode::Connected),
        Ask::Reachable { forge: 2, installation: None, page: 1 },
        Some(PartyRole::Owner),
        None,
        ForgeRefusal::NoSuchForge,
    );
    for kind in [Kind::GitHub, Kind::Forgejo] {
        refused(
            &mut reachable_domain(kind, Mode::Fake),
            reachable(None),
            Some(PartyRole::Owner),
            None,
            ForgeRefusal::NotTaken,
        );
        refused(
            &mut github(kind, Mode::Connected),
            reachable(None),
            Some(PartyRole::Owner),
            None,
            ForgeRefusal::NotConnected,
        );
    }
    for (installation, state) in [(Some(12), None), (Some(11), Some((true, false))), (None, Some((false, true)))] {
        let mut d = reachable_domain(Kind::GitHub, Mode::Connected);
        if let Some((suspended, stray)) = state {
            outputs(
                &mut d,
                Event::Installation {
                    forge: 1,
                    installation: 11,
                    state: Some(Installation { account: None, suspended, stray }),
                },
            );
        }
        refused(&mut d, reachable(installation), Some(PartyRole::Owner), None, ForgeRefusal::NotTaken);
    }
    let mut d = reachable_domain(Kind::GitHub, Mode::Connected);
    outputs(&mut d, Event::Installation { forge: 1, installation: 11, state: None });
    refused(&mut d, reachable(None), Some(PartyRole::Owner), None, ForgeRefusal::NotTaken);
    refused(
        &mut reachable_domain(Kind::Forgejo, Mode::Connected),
        reachable(Some(11)),
        Some(PartyRole::Owner),
        None,
        ForgeRefusal::NotTaken,
    );
    for kind in [Kind::Forgejo, Kind::GitHub] {
        let mut d = reachable_domain(kind, Mode::Connected);
        assert!(application(&mut d, 1, reachable(None), Some(PartyRole::Owner), None).iter().any(|r| {
            if let Request::Reachable { installation, page: 1, .. } = r {
                *installation == if kind == Kind::GitHub { Some(11) } else { None }
            } else {
                false
            }
        }));
    }
}
#[test]
fn reachable_runs_beside_a_writer_refuses_a_second_and_keeps_its_page_only_in_memory() {
    let mut d = reachable_domain(Kind::GitHub, Mode::Connected);
    assert!(
        application(&mut d, 1, Ask::Install { forge: 1, back: None }, Some(PartyRole::Owner), None)
            .iter()
            .any(|r| if let Request::Install { .. } = r { true } else { false })
    );
    assert!(
        application(&mut d, 2, reachable(None), Some(PartyRole::Owner), None)
            .iter()
            .any(|r| if let Request::Reachable { .. } = r { true } else { false })
    );
    application(&mut d, 3, reachable(None), Some(PartyRole::Owner), None);
    assert_eq!(
        d.application_answer(Token::new(3)),
        Some(Answered::Reachable(ReachableAnswer::Refused(ForgeRefusal::Busy)))
    );
    let page = ReachableAnswer::Page(Page {
        rows: Box::new([Reached {
            id: 42,
            owner_id: 10,
            owner: b"acme".as_slice().into(),
            name: b"app".as_slice().into(),
            private: true,
        }]),
        more: true,
    });
    let out = outputs(&mut d, Event::ReachableAnswered { forge: 1, request: Token::new(2), answer: page.clone() });
    assert_eq!(d.application_answer(Token::new(2)), Some(Answered::Reachable(page.clone())));
    assert_eq!(d.application_answer(Token::new(2)), Some(Answered::Reachable(page)));
    assert!(out.iter().all(|r| if let Request::Save { .. } = r { false } else { true }));
    assert_eq!(reachable_domain(Kind::GitHub, Mode::Connected).application_answer(Token::new(2)), None);
    assert!(
        application(&mut d, 4, reachable(None), Some(PartyRole::Owner), None)
            .iter()
            .any(|r| if let Request::Reachable { .. } = r { true } else { false })
    );
}
#[test]
fn a_welcome_row_is_given_only_if_the_installations_were_not_told_again_while_it_was_read() {
    for changed in [false, true] {
        let mut d = reachable_domain(Kind::GitHub, Mode::Connected);
        let ask = Ask::WelcomeRepository { forge: 1, installation: 11 };
        assert!(application(&mut d, 1, ask, Some(PartyRole::Owner), None).iter().any(|r| {
            if let Request::WelcomeRepository { installation: 11, account: 10, .. } = r { true } else { false }
        }));
        if changed {
            let state = Installation { account: Some((10, b"acme".as_slice().into())), suspended: false, stray: false };
            outputs(&mut d, Event::Installation { forge: 1, installation: 11, state: Some(state) });
        }
        let row = Reached {
            id: 42,
            owner_id: 10,
            owner: b"acme".as_slice().into(),
            name: b"widget".as_slice().into(),
            private: true,
        };
        let answer = ReachableAnswer::WelcomeRepository { forge: 1, installation: 11, row: Some(row.clone()) };
        outputs(&mut d, Event::ReachableAnswered { forge: 1, request: Token::new(1), answer });
        let row = if changed { None } else { Some(row) };
        let expected = ReachableAnswer::WelcomeRepository { forge: 1, installation: 11, row };
        assert_eq!(d.application_answer(Token::new(1)), Some(Answered::Reachable(expected)), "changed: {changed}");
    }
}
#[test]
fn a_suspended_installation_shows_suspended_on_its_forges_row_and_is_not_read() {
    let mut d = reachable_domain(Kind::GitHub, Mode::Connected);
    assert!(
        application(&mut d, 2, reachable(Some(11)), Some(PartyRole::Owner), None)
            .iter()
            .any(|r| matches!(r, Request::Reachable { installation: Some(11), .. }))
    );
    let page = ReachableAnswer::Page(Page { rows: Box::new([]), more: false });
    outputs(&mut d, Event::ReachableAnswered { forge: 1, request: Token::new(2), answer: page });
    let suspended = Installation { account: Some((10, b"acme".as_slice().into())), suspended: true, stray: false };
    outputs(&mut d, Event::Installation { forge: 1, installation: 11, state: Some(suspended.clone()) });
    assert_eq!(d.forges().rows[0].installations.as_ref(), [(11, suspended)]);
    refused(&mut d, reachable(Some(11)), Some(PartyRole::Owner), None, ForgeRefusal::NotTaken);
}
#[test]
fn a_welcome_is_asked_only_for_the_forges_one_accepted_installation() {
    let installation =
        |account: &[u8], suspended| Installation { account: Some((10, account.into())), suspended, stray: false };
    let welcome = |d: &mut Domain, request: u64, forge: u16, installation: u64| {
        let ask = Ask::WelcomeRepository { forge, installation };
        let out = application(d, request, ask, Some(PartyRole::Owner), None);
        let asked = out
            .iter()
            .any(|r| matches!(r, Request::WelcomeRepository { installation: asked, .. } if *asked == installation));
        let answer = d.application_answer(Token::new(request));
        (asked, answer)
    };
    let not_taken = Some(Answered::Reachable(ReachableAnswer::Refused(ForgeRefusal::NotTaken)));
    let mut d = reachable_domain(Kind::GitHub, Mode::Connected);
    assert_eq!(welcome(&mut d, 1, 1, 11), (true, None), "the one accepted installation is read");
    outputs(
        &mut d,
        Event::ReachableAnswered {
            forge: 1,
            request: Token::new(1),
            answer: ReachableAnswer::WelcomeRepository { forge: 1, installation: 11, row: None },
        },
    );
    assert_eq!(welcome(&mut d, 2, 1, 111), (false, not_taken.clone()), "an installation the forge does not know");
    let no_such = Some(Answered::Reachable(ReachableAnswer::Refused(ForgeRefusal::NoSuchForge)));
    assert_eq!(welcome(&mut d, 3, 99, 11), (false, no_such), "a forge that is not there");
    outputs(&mut d, Event::Installation { forge: 1, installation: 11, state: Some(installation(b"acme", true)) });
    assert_eq!(welcome(&mut d, 4, 1, 11), (false, not_taken.clone()), "a suspended installation");
    outputs(&mut d, Event::Installation { forge: 1, installation: 11, state: Some(installation(b"acme", false)) });
    assert_eq!(welcome(&mut d, 5, 1, 11), (true, None), "no longer suspended");
    outputs(
        &mut d,
        Event::ReachableAnswered {
            forge: 1,
            request: Token::new(5),
            answer: ReachableAnswer::WelcomeRepository { forge: 1, installation: 11, row: None },
        },
    );
    outputs(&mut d, Event::Installation { forge: 1, installation: 12, state: Some(installation(b"other", false)) });
    assert_eq!(welcome(&mut d, 6, 1, 11), (false, not_taken), "a second installation makes the welcome ambiguous");
}
#[test]
fn read_only_app_refuses_a_manifest_but_accepts_a_paste() {
    let mut d = github(Kind::GitHub, Mode::Connected);
    d.configured.get_mut(&1).unwrap().read_only = true;
    refused(
        &mut d,
        Ask::Connect { forge: Making::Kept(1), how: How::GitHubManifest { back: None } },
        Some(PartyRole::Owner),
        None,
        ForgeRefusal::NotTaken,
    );
    assert!(
        application(&mut d, 2, connect(1), Some(PartyRole::Owner), Some(VALUE))
            .iter()
            .any(|r| if let Request::Connect { .. } = r { true } else { false })
    );
}

fn admin_ask(forge: u16, first: Option<FirstAsk>) -> Ask {
    Ask::Connect { forge: Making::Kept(forge), how: How::ForgejoAdmin { first } }
}
fn admin_domain() -> Domain {
    let mut d = github(Kind::Forgejo, Mode::Managed);
    d.configured.get_mut(&1).unwrap().admin_connect = true;
    d.configured.get_mut(&1).unwrap().bot = b"temper-bot".as_slice().into();
    d
}
fn first_ask() -> FirstAsk {
    FirstAsk {
        org: b"work".as_slice().into(),
        repository: b"hello".as_slice().into(),
        label: b"docker".as_slice().into(),
    }
}
#[test]
fn admin_connect_requires_the_owner_before_checking_the_forge_or_connection() {
    for role in [None, Some(PartyRole::Member), Some(PartyRole::Maintainer), Some(PartyRole::Observer)] {
        for carried in [None, Some(VALUE)] {
            let mut d = github(Kind::Forgejo, Mode::Owned);
            outputs(
                &mut d,
                Event::Connection { forge: 1, state: Connection::Connected { id: 9, login: b"bot".as_slice().into() } },
            );
            refused(&mut d, admin_ask(1, None), role, carried, ForgeRefusal::Role);
        }
    }
}
#[test]
fn admin_connect_requires_the_string_managed_forgejo_form_before_checking_state() {
    for (forge, kind, mode, admin_connect) in [
        (2, Kind::Forgejo, Mode::Managed, true),
        (1, Kind::Forgejo, Mode::Owned, false),
        (1, Kind::Forgejo, Mode::Fake, false),
        (1, Kind::Forgejo, Mode::Connected, false),
        (1, Kind::Forgejo, Mode::Managed, false),
        (1, Kind::GitHub, Mode::Managed, true),
    ] {
        for carried in [None, Some(VALUE)] {
            let mut d = github(kind, mode);
            d.configured.get_mut(&1).unwrap().admin_connect = admin_connect;
            outputs(&mut d, Event::Connection { forge: 1, state: Connection::Connecting });
            refused(&mut d, admin_ask(forge, None), Some(PartyRole::Owner), carried, ForgeRefusal::NotTaken);
        }
    }
}
#[test]
fn admin_connect_refuses_connected_connecting_and_setting_up_before_busy_or_no_key() {
    for state in [
        Connection::Connected { id: 9, login: b"bot".as_slice().into() },
        Connection::Connecting,
        Connection::SettingUp { step: Some(SetUpStep::Prepare) },
    ] {
        for carried in [None, Some(VALUE)] {
            let mut d = admin_domain();
            application(&mut d, 2, admin_ask(1, None), Some(PartyRole::Owner), Some(VALUE));
            outputs(&mut d, Event::Connection { forge: 1, state: state.clone() });
            refused(&mut d, admin_ask(1, None), Some(PartyRole::Owner), carried, ForgeRefusal::Connected);
        }
    }
}
#[test]
fn admin_connect_refuses_a_run_on_the_forge_before_no_key() {
    for carried in [None, Some(VALUE)] {
        let mut d = admin_domain();
        application(&mut d, 2, admin_ask(1, None), Some(PartyRole::Owner), Some(VALUE));
        outputs(&mut d, Event::Connection { forge: 1, state: Connection::NotConnected });
        refused(&mut d, admin_ask(1, None), Some(PartyRole::Owner), carried, ForgeRefusal::Busy);
    }
}
#[test]
fn admin_connect_requires_a_carried_token() {
    for first in [None, Some(FirstAsk { org: b"temper-bot".as_slice().into(), ..first_ask() })] {
        refused(&mut admin_domain(), admin_ask(1, first), Some(PartyRole::Owner), None, ForgeRefusal::NoKey);
    }
}
#[test]
fn admin_connect_refuses_a_first_organization_named_as_the_bot() {
    let mut d = admin_domain();
    let before = d.forges();
    let first = FirstAsk { org: b"temper-bot".as_slice().into(), ..first_ask() };
    refused(&mut d, admin_ask(1, Some(first)), Some(PartyRole::Owner), Some(VALUE), ForgeRefusal::FirstIsBot);
    assert_eq!(d.forges(), before);
    assert!(d.first.is_empty());
}
#[test]
fn admin_connect_compares_the_bot_s_login_case_folded() {
    let first = FirstAsk { org: b"Temper-Bot".as_slice().into(), ..first_ask() };
    refused(
        &mut admin_domain(),
        admin_ask(1, Some(first)),
        Some(PartyRole::Owner),
        Some(VALUE),
        ForgeRefusal::FirstIsBot,
    );
}
#[test]
fn admin_connect_admits_another_organization_and_no_first() {
    for first in [Some(first_ask()), None] {
        let mut d = admin_domain();
        let out = application(&mut d, 1, admin_ask(1, first.clone()), Some(PartyRole::Owner), Some(VALUE));
        assert!(out.contains(&Request::Connect {
            forge: 1,
            request: Token::new(1),
            how: How::ForgejoAdmin { first },
            carried: VALUE,
        }));
    }
}
#[test]
fn admitted_admin_connect_marks_connecting_and_keeps_the_first_repository_intent() {
    for first in [None, Some(first_ask())] {
        let mut d = admin_domain();
        let out = application(&mut d, 1, admin_ask(1, first.clone()), Some(PartyRole::Owner), Some(VALUE));
        assert!(d.forges().rows[0].admin);
        assert_eq!(d.connection(1), Connection::Connecting);
        assert!(out.contains(&Request::Connect {
            forge: 1,
            request: Token::new(1),
            how: How::ForgejoAdmin { first: first.clone() },
            carried: VALUE
        }));
        assert_eq!(
            d.forges().rows[0].first,
            first.map(|first| First {
                playground: false,
                sample: false,
                org: first.org,
                repository: first.repository,
                state: FirstState::Making,
                label: first.label,
            })
        );
        assert!(!out.contains(&Request::CarriedUnused { number: VALUE.number }));
    }
}
#[test]
fn admin_connect_ends_erase_once_and_restore_the_previous_connection_on_failure() {
    for success in [false, true] {
        for previous in [Connection::NotConnected, Connection::Stopped { reason: b"stopped earlier".as_slice().into() }]
        {
            let mut d = admin_domain();
            outputs(&mut d, Event::Connection { forge: 1, state: previous.clone() });
            application(&mut d, 1, admin_ask(1, Some(first_ask())), Some(PartyRole::Owner), Some(VALUE));
            outputs(
                &mut d,
                Event::ConnectAnswered { forge: 1, request: Token::new(1), answer: ConnectAnswer::Connecting },
            );
            let state = Connection::Connected { id: 9, login: b"bot".as_slice().into() };
            let why = if success {
                outputs(&mut d, Event::FirstMade { forge: 1, id: 42 });
                outputs(&mut d, Event::Connection { forge: 1, state: state.clone() });
                None
            } else {
                outputs(&mut d, Event::FirstFailed { forge: 1, step: CreateStep::File });
                Some(Box::from(b"making work/hello: File (Refused)".as_slice()))
            };
            let event = Event::ConnectEnded {
                stop: None,
                forge: 1,
                request: Token::new(1),
                connected: success,
                why: why.clone(),
            };
            let out = outputs(
                &mut d,
                Event::ConnectEnded {
                    stop: None,
                    forge: 1,
                    request: Token::new(1),
                    connected: success,
                    why: why.clone(),
                },
            );
            assert_eq!(out.iter().filter(|r| **r == Request::EraseCarried { number: VALUE.number }).count(), 1);
            assert!(outputs(&mut d, event).is_empty());
            assert_eq!(d.connection(1), if success { state } else { previous });
            assert_eq!(
                d.forges().rows[0].first.as_ref().unwrap().state,
                if success { FirstState::Made { id: 42 } } else { FirstState::Failed { step: CreateStep::File } }
            );
            assert_eq!(d.forges().rows[0].ended, why);
            assert_eq!(d.forges().rows[0].app, None);
        }
    }
}
#[test]
fn a_failed_admin_connect_restores_the_failed_setup_with_its_step() {
    let mut d = admin_domain();
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::SettingUp { step: Some(SetUpStep::Run) } });
    let failed = Connection::SetUpFailed { why: b"the box closed the pipe".as_slice().into() };
    outputs(&mut d, Event::Connection { forge: 1, state: failed.clone() });
    assert_eq!(d.forges().rows[0].failed, Some(FailedStep::Run));
    application(&mut d, 1, admin_ask(1, Some(first_ask())), Some(PartyRole::Owner), Some(VALUE));
    assert_eq!(d.connection(1), Connection::Connecting);
    assert_eq!(d.forges().rows[0].failed, None);
    outputs(&mut d, Event::ConnectEnded { forge: 1, request: Token::new(1), connected: false, why: None, stop: None });
    assert_eq!(d.connection(1), failed);
    assert_eq!(d.forges().rows[0].failed, Some(FailedStep::Run));
}
#[test]
fn the_next_admitted_admin_connect_replaces_the_intent_and_clears_the_previous_end() {
    for first in [None, Some(FirstAsk { repository: b"next".as_slice().into(), ..first_ask() })] {
        let mut d = admin_domain();
        application(&mut d, 1, admin_ask(1, Some(first_ask())), Some(PartyRole::Owner), Some(VALUE));
        outputs(
            &mut d,
            Event::ConnectEnded {
                stop: Some(AdminStop::Refused { status: 403, stage: SetupStage::Bot }),
                forge: 1,
                request: Token::new(1),
                connected: false,
                why: Some(Box::from(STOP_REASON)),
            },
        );
        refused(&mut d, admin_ask(1, None), None, Some(VALUE), ForgeRefusal::Role);
        assert_eq!(d.forges().rows[0].first.as_ref().unwrap().repository.as_ref(), b"hello");
        assert_eq!(d.forges().rows[0].ended.as_deref(), Some(STOP_REASON));
        assert_eq!(d.forges().rows[0].ended_stop, Some(AdminStop::Refused { status: 403, stage: SetupStage::Bot }));
        application(&mut d, 2, admin_ask(1, first.clone()), Some(PartyRole::Owner), Some(VALUE));
        assert_eq!(d.forges().rows[0].first.as_ref().map(|f| &f.repository), first.as_ref().map(|f| &f.repository));
        assert_eq!(d.forges().rows[0].ended, None);
        assert_eq!(d.forges().rows[0].ended_stop, None);
    }
}
#[test]
fn a_service_refusal_restores_the_admin_connects_previous_connection_and_releases_the_carry() {
    let mut d = admin_domain();
    let previous = Connection::Stopped { reason: Box::from(STOP_REASON) };
    outputs(&mut d, Event::Connection { forge: 1, state: previous.clone() });
    application(&mut d, 1, admin_ask(1, None), Some(PartyRole::Owner), Some(VALUE));
    let out = outputs(
        &mut d,
        Event::ConnectAnswered {
            forge: 1,
            request: Token::new(1),
            answer: ConnectAnswer::Refused(ForgeRefusal::NotTaken),
        },
    );
    assert!(out.contains(&Request::CarriedUnused { number: VALUE.number }));
    assert_eq!(d.connection(1), previous);
    assert!(
        outputs(
            &mut d,
            Event::ConnectEnded { stop: None, forge: 1, request: Token::new(1), connected: false, why: None }
        )
        .is_empty()
    );
}

#[test]
fn configured_admin_form_reaches_the_row() {
    let mut d = admin_domain();
    for admin in [false, true] {
        d.configured.get_mut(&1).unwrap().admin_connect = admin;
        assert_eq!(d.forges().rows[0].admin, admin);
    }
}
#[test]
fn typed_admin_stops_survive_a_cut_diagnostic_and_clear_on_connection() {
    for stop in [
        AdminStop::NotAdmin,
        AdminStop::Unmarked,
        AdminStop::Other,
        AdminStop::Refused { status: 401, stage: SetupStage::Admin },
        AdminStop::Refused { status: 403, stage: SetupStage::Repository },
    ] {
        let mut d = admin_domain();
        application(&mut d, 1, admin_ask(1, None), Some(PartyRole::Owner), Some(VALUE));
        let event = || Event::ConnectEnded {
            forge: 1,
            request: Token::new(1),
            connected: false,
            why: Some(Box::new([b'x'; CONNECT_WHY_BYTES + 1])),
            stop: Some(stop),
        };
        outputs(&mut d, event());
        assert!(outputs(&mut d, event()).is_empty());
        assert_eq!(d.forges().rows[0].ended.as_ref().unwrap().len(), CONNECT_WHY_BYTES);
        assert_eq!(d.forges().rows[0].ended_stop, Some(stop));
        outputs(
            &mut d,
            Event::Connection { forge: 1, state: Connection::Connected { id: 9, login: b"bot".as_slice().into() } },
        );
        assert_eq!(d.forges().rows[0].ended, None);
        assert_eq!(d.forges().rows[0].ended_stop, None);
    }
}

#[test]
fn accept_requires_the_owner_a_real_connected_github_and_a_free_writing_slot() {
    let ask = Ask::Accept { forge: 1, installation: NonZeroU64::new(22).unwrap() };
    for role in [None, Some(PartyRole::Member), Some(PartyRole::Maintainer), Some(PartyRole::Observer)] {
        refused(&mut github(Kind::GitHub, Mode::Connected), ask.clone(), role, Some(VALUE), ForgeRefusal::Role);
    }
    refused(
        &mut github(Kind::GitHub, Mode::Connected),
        Ask::Accept { forge: 2, installation: NonZeroU64::new(22).unwrap() },
        Some(PartyRole::Owner),
        None,
        ForgeRefusal::NoSuchForge,
    );
    refused(
        &mut github(Kind::Forgejo, Mode::Connected),
        ask.clone(),
        Some(PartyRole::Owner),
        None,
        ForgeRefusal::NotTaken,
    );
    refused(&mut github(Kind::GitHub, Mode::Fake), ask.clone(), Some(PartyRole::Owner), None, ForgeRefusal::NotTaken);
    refused(
        &mut github(Kind::GitHub, Mode::Connected),
        ask.clone(),
        Some(PartyRole::Owner),
        None,
        ForgeRefusal::NotConnected,
    );
    let mut d = github(Kind::GitHub, Mode::Connected);
    outputs(
        &mut d,
        Event::Connection { forge: 1, state: Connection::Connected { id: 9, login: b"app[bot]".as_slice().into() } },
    );
    let out = application(&mut d, 1, ask.clone(), Some(PartyRole::Owner), Some(VALUE));
    assert!(out.iter().any(|r| if let Request::Accept { forge: 1, installation, .. } = r {
        installation.get() == 22
    } else {
        false
    }));
    assert_eq!(d.application_answer(Token::new(1)), None);
    application(&mut d, 2, ask.clone(), Some(PartyRole::Owner), None);
    assert_eq!(d.application_answer(Token::new(2)), Some(Answered::Accept(AcceptAnswer::Refused(ForgeRefusal::Busy))));
    let event = Event::AcceptAnswered {
        forge: 1,
        request: Token::new(1),
        answer: AcceptAnswer::Accepted { installation: 22 },
        stopped: None,
    };
    outputs(
        &mut d,
        Event::AcceptAnswered {
            forge: 1,
            request: Token::new(1),
            answer: AcceptAnswer::Accepted { installation: 22 },
            stopped: None,
        },
    );
    assert_eq!(
        d.application_answer(Token::new(1)),
        Some(Answered::Accept(AcceptAnswer::Accepted { installation: 22 }))
    );
    assert!(outputs(&mut d, event).is_empty(), "one terminal answer");
    assert!(
        application(&mut d, 3, ask, Some(PartyRole::Owner), None).iter().any(|r| if let Request::Accept { .. } = r {
            true
        } else {
            false
        })
    );
}

#[test]
fn a_new_github_is_refused_without_the_machines_place() {
    refused(
        &mut github(Kind::GitHub, Mode::Connected),
        Ask::Connect {
            forge: Making::New(ForgeAsk::GitHub),
            how: How::GitHubApp { app: NonZeroU64::new(7).unwrap(), read_only: false },
        },
        Some(PartyRole::Owner),
        Some(VALUE),
        ForgeRefusal::NoSuchForge,
    );
}

fn hold_connect_tables(d: &mut Domain) {
    d.connect = crate::connect::State::new(1);
    let mut config = d.configured.get(&1).unwrap().clone();
    config.number = 2;
    d.configured.insert(2, config).unwrap();
    application(d, 2, tokens(Making::Kept(2)), Some(PartyRole::Owner), Some(VALUE));
}
fn tokens(forge: Making) -> Ask {
    Ask::Connect { forge, how: How::ForgejoTokens }
}
fn new_connected() -> ForgeAsk {
    ForgeAsk::Connected { place: records::record(1).place, git_program: None }
}
#[test]
fn new_tokens_connect_refuses_before_making_any_record() {
    for role in [None, Some(PartyRole::Member), Some(PartyRole::Maintainer), Some(PartyRole::Observer)] {
        let mut d = github(Kind::Forgejo, Mode::Connected);
        refused(&mut d, tokens(Making::New(new_connected())), role, None, ForgeRefusal::Role);
        assert!(d.records.is_empty());
    }
    for how in [
        How::ForgejoAdmin { first: None },
        How::GitHubApp { app: NonZeroU64::new(7).unwrap(), read_only: false },
        How::GitHubManifest { back: None },
    ] {
        let mut d = github(Kind::Forgejo, Mode::Connected);
        refused(
            &mut d,
            Ask::Connect { forge: Making::New(new_connected()), how },
            Some(PartyRole::Owner),
            Some(VALUE),
            ForgeRefusal::NotTaken,
        );
        assert!(d.records.is_empty());
    }
    for forge in
        [ForgeAsk::GitHub, ForgeAsk::Owned, ForgeAsk::Managed { place: records::record(1).place, git_program: None }]
    {
        let mut d = github(Kind::Forgejo, Mode::Connected);
        refused(&mut d, tokens(Making::New(forge)), Some(PartyRole::Owner), Some(VALUE), ForgeRefusal::NotTaken);
        assert!(d.records.is_empty());
    }
    for carried in [None, Some(VALUE)] {
        let mut d = github(Kind::Forgejo, Mode::Connected);
        hold_connect_tables(&mut d);
        refused(
            &mut d,
            tokens(Making::New(new_connected())),
            Some(PartyRole::Owner),
            carried,
            if carried.is_none() { ForgeRefusal::NoKey } else { ForgeRefusal::Busy },
        );
        assert!(d.records.is_empty());
    }
    let mut d = github(Kind::Forgejo, Mode::Connected);
    refused(&mut d, tokens(Making::New(new_connected())), Some(PartyRole::Owner), None, ForgeRefusal::NoKey);
    assert!(d.records.is_empty());
}
#[test]
fn kept_tokens_connect_admits_not_connected_and_stopped() {
    for previous in [Connection::NotConnected, Connection::Stopped { reason: Box::from(STOP_REASON) }] {
        let mut d = github(Kind::Forgejo, Mode::Connected);
        outputs(&mut d, Event::Connection { forge: 1, state: previous });
        let out = application(&mut d, 1, tokens(Making::Kept(1)), Some(PartyRole::Owner), Some(VALUE));
        assert_eq!(d.connection(1), Connection::Connecting);
        assert!(out.contains(&Request::Connect {
            forge: 1,
            request: Token::new(1),
            how: How::ForgejoTokens,
            carried: VALUE
        }));
    }
}
#[test]
fn kept_tokens_connect_checks_role_forge_state_room_then_key() {
    for role in [None, Some(PartyRole::Member), Some(PartyRole::Maintainer), Some(PartyRole::Observer)] {
        refused(&mut github(Kind::GitHub, Mode::Fake), tokens(Making::Kept(2)), role, Some(VALUE), ForgeRefusal::Role);
    }
    refused(
        &mut github(Kind::Forgejo, Mode::Connected),
        tokens(Making::Kept(2)),
        Some(PartyRole::Owner),
        Some(VALUE),
        ForgeRefusal::NoSuchForge,
    );
    for (kind, mode) in [
        (Kind::Forgejo, Mode::Managed),
        (Kind::Forgejo, Mode::Owned),
        (Kind::Forgejo, Mode::Fake),
        (Kind::GitHub, Mode::Connected),
    ] {
        refused(
            &mut github(kind, mode),
            tokens(Making::Kept(1)),
            Some(PartyRole::Owner),
            Some(VALUE),
            ForgeRefusal::NotTaken,
        );
    }
    for state in [
        Connection::Connected { id: 9, login: b"bot".as_slice().into() },
        Connection::Connecting,
        Connection::SettingUp { step: None },
    ] {
        let mut d = github(Kind::Forgejo, Mode::Connected);
        outputs(&mut d, Event::Connection { forge: 1, state });
        refused(&mut d, tokens(Making::Kept(1)), Some(PartyRole::Owner), None, ForgeRefusal::Connected);
    }
    let mut d = github(Kind::Forgejo, Mode::Connected);
    hold_connect_tables(&mut d);
    refused(&mut d, tokens(Making::Kept(1)), Some(PartyRole::Owner), Some(VALUE), ForgeRefusal::Busy);
    refused(
        &mut github(Kind::Forgejo, Mode::Connected),
        tokens(Making::Kept(1)),
        Some(PartyRole::Owner),
        None,
        ForgeRefusal::NoKey,
    );
}
#[test]
fn replace_admits_github_and_connected_forgejo_connected_or_stopped() {
    for kind in [Kind::GitHub, Kind::Forgejo] {
        for previous in [
            Connection::Connected { id: 9, login: b"bot".as_slice().into() },
            Connection::Stopped { reason: Box::from(STOP_REASON) },
        ] {
            let mut d = github(kind, Mode::Connected);
            outputs(&mut d, Event::Connection { forge: 1, state: previous });
            let out = application(&mut d, 1, Ask::Replace { forge: 1 }, Some(PartyRole::Owner), Some(VALUE));
            assert_eq!(d.connection(1), Connection::Connecting);
            assert!(out.contains(&Request::Replace { forge: 1, request: Token::new(1), carried: VALUE }));
            outputs(
                &mut d,
                Event::ConnectAnswered { forge: 1, request: Token::new(1), answer: ConnectAnswer::Connecting },
            );
            assert_eq!(d.application_answer(Token::new(1)), Some(Answered::Connect(ConnectAnswer::Connecting)));
        }
    }
}
#[test]
fn replace_checks_role_forge_room_connection_then_key() {
    for role in [None, Some(PartyRole::Member), Some(PartyRole::Maintainer), Some(PartyRole::Observer)] {
        refused(
            &mut github(Kind::Forgejo, Mode::Fake),
            Ask::Replace { forge: 2 },
            role,
            Some(VALUE),
            ForgeRefusal::Role,
        );
    }
    refused(
        &mut github(Kind::Forgejo, Mode::Connected),
        Ask::Replace { forge: 2 },
        Some(PartyRole::Owner),
        Some(VALUE),
        ForgeRefusal::NoSuchForge,
    );
    for (kind, mode) in [
        (Kind::Forgejo, Mode::Managed),
        (Kind::Forgejo, Mode::Owned),
        (Kind::Forgejo, Mode::Fake),
        (Kind::GitHub, Mode::Fake),
    ] {
        refused(
            &mut github(kind, mode),
            Ask::Replace { forge: 1 },
            Some(PartyRole::Owner),
            Some(VALUE),
            ForgeRefusal::NotTaken,
        );
    }
    for state in [
        Connection::NotConnected,
        Connection::NotSetUp,
        Connection::SettingUp { step: None },
        Connection::SetUpFailed { why: Box::from(STOP_REASON) },
        Connection::Connecting,
        Connection::Connected { id: 9, login: b"bot".as_slice().into() },
    ] {
        let why = if state == Connection::Connecting {
            ForgeRefusal::Busy
        } else if let Connection::Connected { .. } = state {
            ForgeRefusal::NoKey
        } else {
            ForgeRefusal::NotConnected
        };
        let mut d = github(Kind::Forgejo, Mode::Connected);
        outputs(&mut d, Event::Connection { forge: 1, state });
        refused(&mut d, Ask::Replace { forge: 1 }, Some(PartyRole::Owner), None, why);
    }
    let mut d = github(Kind::Forgejo, Mode::Connected);
    hold_connect_tables(&mut d);
    refused(&mut d, Ask::Replace { forge: 1 }, Some(PartyRole::Owner), Some(VALUE), ForgeRefusal::Busy);
    let mut d = github(Kind::GitHub, Mode::Connected);
    application(&mut d, 2, connect(1), Some(PartyRole::Owner), Some(VALUE));
    refused(&mut d, Ask::Replace { forge: 1 }, Some(PartyRole::Owner), Some(VALUE), ForgeRefusal::Busy);
}

#[test]
fn tokens_and_replace_ends_restore_previous_on_stop_and_erase_once() {
    for (kind, ask, previous) in [
        (Kind::Forgejo, tokens(Making::Kept(1)), Connection::NotConnected),
        (Kind::Forgejo, tokens(Making::Kept(1)), Connection::Stopped { reason: Box::from(STOP_REASON) }),
        (Kind::Forgejo, Ask::Replace { forge: 1 }, Connection::Connected { id: 9, login: b"bot".as_slice().into() }),
        (Kind::Forgejo, Ask::Replace { forge: 1 }, Connection::Stopped { reason: Box::from(STOP_REASON) }),
        (Kind::GitHub, Ask::Replace { forge: 1 }, Connection::Connected { id: 9, login: b"bot".as_slice().into() }),
        (Kind::GitHub, Ask::Replace { forge: 1 }, Connection::Stopped { reason: Box::from(STOP_REASON) }),
    ] {
        for success in [false, true] {
            let mut d = github(kind, Mode::Connected);
            outputs(&mut d, Event::Connection { forge: 1, state: previous.clone() });
            application(&mut d, 1, ask.clone(), Some(PartyRole::Owner), Some(VALUE));
            outputs(
                &mut d,
                Event::ConnectAnswered { forge: 1, request: Token::new(1), answer: ConnectAnswer::Connecting },
            );
            let state = Connection::Connected { id: 9, login: b"bot".as_slice().into() };
            if success {
                outputs(&mut d, Event::Connection { forge: 1, state: state.clone() });
            }
            let why = if success { None } else { Some(Box::from(b"check stopped".as_slice())) };
            let event = || Event::ConnectEnded {
                forge: 1,
                request: Token::new(1),
                connected: success,
                why: why.clone(),
                stop: Some(AdminStop::NotAdmin),
            };
            let out = outputs(&mut d, event());
            assert_eq!(out.iter().filter(|r| **r == Request::EraseCarried { number: VALUE.number }).count(), 1);
            assert!(outputs(&mut d, event()).is_empty());
            assert_eq!(d.connection(1), if success { state } else { previous.clone() });
            assert_eq!(d.forges().rows[0].ended, why);
            assert_eq!(d.forges().rows[0].ended_stop, None);
            assert_eq!(d.apps.get(&1), if success && kind == Kind::GitHub { Some(&AppWay::Pasted) } else { None });
        }
    }
}
#[test]
fn tokens_and_replace_service_refusals_restore_previous_and_release_once() {
    for ask in [tokens(Making::Kept(1)), Ask::Replace { forge: 1 }] {
        let mut d = github(Kind::Forgejo, Mode::Connected);
        let previous = Connection::Stopped { reason: Box::from(STOP_REASON) };
        outputs(&mut d, Event::Connection { forge: 1, state: previous.clone() });
        application(&mut d, 1, ask, Some(PartyRole::Owner), Some(VALUE));
        let event = || Event::ConnectAnswered {
            forge: 1,
            request: Token::new(1),
            answer: ConnectAnswer::Refused(ForgeRefusal::NotTaken),
        };
        let out = outputs(&mut d, event());
        assert_eq!(out.iter().filter(|r| **r == Request::CarriedUnused { number: VALUE.number }).count(), 1);
        assert_eq!(d.connection(1), previous);
        assert!(outputs(&mut d, event()).is_empty());
        assert!(
            outputs(
                &mut d,
                Event::ConnectEnded { forge: 1, request: Token::new(1), connected: false, why: None, stop: None }
            )
            .is_empty()
        );
    }
}
#[test]
fn tokens_and_replace_refuse_ended_forges() {
    for ask in [tokens(Making::Kept(1)), Ask::Replace { forge: 1 }] {
        let mut d = github(Kind::Forgejo, Mode::Connected);
        let mut record = records::record(1);
        record.mode = Mode::Connected;
        record.state = ForgeState::Ended { secrets_erased: false, box_removed: false };
        outputs(&mut d, Event::Restore { record: Stored::Forge(record) });
        refused(&mut d, ask, Some(PartyRole::Owner), Some(VALUE), ForgeRefusal::NoSuchForge);
    }
}
#[test]
fn bot_login_rewrites_and_saves_the_connected_record_once() {
    for login in [Box::<[u8]>::from(b"renamed".as_slice()), Box::from([b'x'; 255])] {
        let mut d = github(Kind::Forgejo, Mode::Connected);
        let mut record = records::record(1);
        record.mode = Mode::Connected;
        outputs(&mut d, Event::Restore { record: Stored::Forge(record.clone()) });
        record.bot.login = login.clone();
        assert_eq!(
            outputs(&mut d, Event::BotLogin { forge: 1, login: login.clone() }).as_ref(),
            &[
                Request::Save { record: Stored::Forge(record.clone()), release: None, read_afresh: None },
                Request::ForgeKept(record.clone()),
            ]
        );
        assert_eq!(d.record(1), Some(&record));
        assert_eq!(d.configured(1).unwrap().bot, login);
        assert!(outputs(&mut d, Event::BotLogin { forge: 1, login }).is_empty());
    }
}
#[test]
fn bot_login_ignores_other_forges_ended_records_and_invalid_lengths() {
    for (kind, mode, state, login) in [
        (Kind::Forgejo, Mode::Managed, ForgeState::Kept, Box::from(b"new".as_slice())),
        (Kind::Forgejo, Mode::Owned, ForgeState::Kept, Box::from(b"new".as_slice())),
        (Kind::Forgejo, Mode::Fake, ForgeState::Kept, Box::from(b"new".as_slice())),
        (Kind::GitHub, Mode::Connected, ForgeState::Kept, Box::from(b"new".as_slice())),
        (
            Kind::Forgejo,
            Mode::Connected,
            ForgeState::Ended { secrets_erased: false, box_removed: false },
            Box::from(b"new".as_slice()),
        ),
        (Kind::Forgejo, Mode::Connected, ForgeState::Kept, Box::from([])),
        (Kind::Forgejo, Mode::Connected, ForgeState::Kept, Box::from([b'x'; 256])),
    ] {
        let mut d = github(kind, mode);
        let record = ForgeRecord { kind, mode, state, ..records::record(1) };
        outputs(&mut d, Event::Restore { record: Stored::Forge(record.clone()) });
        assert!(outputs(&mut d, Event::BotLogin { forge: 1, login }).is_empty());
        assert_eq!(d.record(1), Some(&record));
    }
    let mut d = github(Kind::Forgejo, Mode::Connected);
    assert!(outputs(&mut d, Event::BotLogin { forge: 1, login: b"new".as_slice().into() }).is_empty());
    assert!(outputs(&mut d, Event::BotLogin { forge: 2, login: b"new".as_slice().into() }).is_empty());
}

const LINK_FORGE: u16 = 1;
const LINK_REQUEST: Token = Token::new(61);
const LINK_PERSON: u64 = 43;
const LINK_CLIENT: &[u8] = b"forgejo-client";
// A client ID has at most 255 bytes.
const CLIENT_AT_BOUND: [u8; 255] = [b'~'; 255];
const CLIENT_OVER_BOUND: [u8; 256] = [b'~'; 256];

fn links(record: Option<ForgeRecord>) -> Domain {
    let mut d = setup_domain(&[], false);
    if let Some(record) = record {
        outputs(&mut d, Event::Restore { record: Stored::Forge(record) });
    }
    d
}

fn link_client(d: &mut Domain, role: PartyRole, client: Option<&[u8]>) -> Box<[Request]> {
    application(
        d,
        LINK_REQUEST.raw(),
        Ask::LinkClient { forge: LINK_FORGE, client: client.map(Box::from) },
        Some(role),
        None,
    )
}

fn link_account(d: &mut Domain, person: Option<u64>) -> Box<[Request]> {
    outputs(
        d,
        Event::LinkAccount {
            request: LINK_REQUEST,
            token: LINK_REQUEST,
            person,
            call: LinkAccount { forge: LINK_FORGE, code: None },
        },
    )
}

fn link_refused(d: &Domain, out: &[Request], answer: LinkAccountAnswer) {
    assert_eq!(out, &[Request::ApplicationDone { request: LINK_REQUEST, token: LINK_REQUEST }]);
    assert_eq!(d.application_answer(LINK_REQUEST), Some(Answered::LinkAccount(answer)));
}

#[test]
fn link_client_refuses_before_saving_or_asking_the_service() {
    let forge = records::record(LINK_FORGE);
    let not_offered = LinkAccountAnswer::Refused(LinkRefusal::NotOffered);
    let not_found = LinkAccountAnswer::ForgeRefused(ForgeRefusal::NoSuchForge);
    for (record, role, client, answer) in [
        (Some(forge.clone()), PartyRole::Member, LINK_CLIENT, LinkAccountAnswer::ForgeRefused(ForgeRefusal::Role)),
        (Some(ForgeRecord { kind: Kind::GitHub, ..forge.clone() }), PartyRole::Owner, LINK_CLIENT, not_offered.clone()),
        (Some(ForgeRecord { mode: Mode::Fake, ..forge.clone() }), PartyRole::Owner, LINK_CLIENT, not_offered),
        (None, PartyRole::Owner, LINK_CLIENT, not_found.clone()),
        (
            Some(ForgeRecord {
                state: ForgeState::Ended { secrets_erased: false, box_removed: false },
                ..forge.clone()
            }),
            PartyRole::Owner,
            LINK_CLIENT,
            not_found,
        ),
        (Some(forge.clone()), PartyRole::Owner, b"", LinkAccountAnswer::Refused(LinkRefusal::InvalidClient)),
        (
            Some(forge.clone()),
            PartyRole::Owner,
            b"contains space",
            LinkAccountAnswer::Refused(LinkRefusal::InvalidClient),
        ),
        (Some(forge.clone()), PartyRole::Owner, b"has\x7FDEL", LinkAccountAnswer::Refused(LinkRefusal::InvalidClient)),
        (Some(forge), PartyRole::Owner, &CLIENT_OVER_BOUND, LinkAccountAnswer::Refused(LinkRefusal::InvalidClient)),
    ] {
        let mut d = links(record);
        let out = link_client(&mut d, role, Some(client));
        link_refused(&d, &out, answer);
    }
}

#[test]
fn link_account_refuses_before_asking_the_service() {
    let forge = ForgeRecord { link_client: Some(LINK_CLIENT.into()), ..records::record(LINK_FORGE) };
    let not_offered = LinkAccountAnswer::Refused(LinkRefusal::NotOffered);
    for (record, person, answer) in [
        (forge.clone(), None, LinkAccountAnswer::Refused(LinkRefusal::NotAPerson)),
        (ForgeRecord { kind: Kind::GitHub, ..forge.clone() }, Some(LINK_PERSON), not_offered.clone()),
        (ForgeRecord { mode: Mode::Fake, ..forge.clone() }, Some(LINK_PERSON), not_offered),
        (
            ForgeRecord { link_client: None, ..forge },
            Some(LINK_PERSON),
            LinkAccountAnswer::Refused(LinkRefusal::NoClient),
        ),
    ] {
        let mut d = links(Some(record));
        let out = link_account(&mut d, person);
        link_refused(&d, &out, answer);
    }
}

fn finish_link(d: &mut Domain, request: u64, user: u64) -> Option<Answered> {
    let request = Token::new(request);
    outputs(
        d,
        Event::LinkAccount {
            request,
            token: request,
            person: Some(LINK_PERSON),
            call: LinkAccount { forge: LINK_FORGE, code: Some(b"code".as_slice().into()) },
        },
    );
    let answer = LinkEvidence::User { person: LINK_PERSON, user, login: b"login".as_slice().into() };
    outputs(d, Event::LinkFinished { forge: LINK_FORGE, request, answer });
    d.application_answer(request)
}

#[test]
fn a_writers_link_is_refused_and_leaves_the_persons_link_as_it_was() {
    const WRITER: u64 = 17;
    const USER: u64 = 7;
    let forge = ForgeRecord { link_client: Some(LINK_CLIENT.into()), ..records::record(LINK_FORGE) };
    let mut d = links(Some(forge));
    d.writers.insert(LINK_FORGE, WRITER).expect("retained writer");
    let linked = finish_link(&mut d, 62, USER);
    assert!(matches!(linked, Some(Answered::LinkAccount(LinkAccountAnswer::Linked { user: USER, .. }))), "{linked:?}");
    let refused = finish_link(&mut d, 63, WRITER);
    assert_eq!(refused, Some(Answered::LinkAccount(LinkAccountAnswer::Refused(LinkRefusal::Writer))));
    assert_eq!(d.linked_user(LINK_FORGE, LINK_PERSON), Some(USER), "the refused link left the person's link as it was");
    assert_eq!(d.linked_person(LINK_FORGE, WRITER), None, "no person holds the writer");
}

fn finishing(d: &mut Domain, code: &[u8]) -> Box<[Request]> {
    outputs(
        d,
        Event::LinkAccount {
            request: LINK_REQUEST,
            token: LINK_REQUEST,
            person: Some(LINK_PERSON),
            call: LinkAccount { forge: LINK_FORGE, code: Some(code.into()) },
        },
    )
}

fn finished(d: &mut Domain, evidence: LinkEvidence) -> Box<[Request]> {
    outputs(d, Event::LinkFinished { forge: LINK_FORGE, request: LINK_REQUEST, answer: evidence })
}

#[test]
fn a_finish_with_an_unknown_code_or_another_persons_is_refused_and_links_no_one() {
    const USER: u64 = 9;
    let forge = ForgeRecord { link_client: Some(LINK_CLIENT.into()), ..records::record(LINK_FORGE) };
    let unknown = LinkAccountAnswer::Refused(LinkRefusal::UnknownCode);
    let user = |person| LinkEvidence::User { person, user: USER, login: b"ada".as_slice().into() };
    // A code the service never gave or has spent, and one it gave to another person.
    for evidence in [LinkEvidence::Unknown, user(LINK_PERSON + 1)] {
        let mut d = links(Some(forge.clone()));
        let asked = finishing(&mut d, b"code");
        assert_eq!(
            asked.as_ref(),
            [Request::LinkFinish {
                forge: LINK_FORGE,
                person: LINK_PERSON,
                request: LINK_REQUEST,
                code: b"code".as_slice().into()
            }]
        );
        let out = finished(&mut d, evidence);
        link_refused(&d, &out, unknown.clone());
        assert_eq!(d.linked_user(LINK_FORGE, LINK_PERSON), None);
        assert_eq!(d.linked_person(LINK_FORGE, USER), None);
    }
    // The code given to this person links them.
    let mut d = links(Some(forge));
    finishing(&mut d, b"code");
    let out = finished(&mut d, user(LINK_PERSON));
    assert!(out.iter().any(|request| matches!(request, Request::Save { .. })), "a person's own code links: {out:?}");
    assert_eq!(d.linked_user(LINK_FORGE, LINK_PERSON), Some(USER));
}

fn kept_link_client(d: &mut Domain, client: Option<&[u8]>) -> ForgeRecord {
    let out = link_client(d, PartyRole::Owner, client);
    let [
        Request::Save { record: Stored::Forge(record), .. },
        Request::ApplicationDone { request: LINK_REQUEST, token: LINK_REQUEST },
    ] = out.as_ref()
    else {
        unreachable!("one forge save before the answer: {out:?}");
    };
    assert_eq!(d.application_answer(LINK_REQUEST), Some(Answered::LinkAccount(LinkAccountAnswer::ClientKept)));
    record.clone()
}

#[test]
fn link_client_is_saved_restored_and_cleared_by_the_owner() {
    let forge = records::record(LINK_FORGE);
    let mut d = links(Some(forge.clone()));
    let kept = kept_link_client(&mut d, Some(&CLIENT_AT_BOUND));
    let mut restarted = links(Some(kept));
    assert_eq!(
        link_account(&mut restarted, Some(LINK_PERSON)).as_ref(),
        &[Request::LinkStart {
            forge: LINK_FORGE,
            person: LINK_PERSON,
            request: LINK_REQUEST,
            client: CLIENT_AT_BOUND.as_slice().into(),
            place: forge.place.clone(),
        }]
    );
    let cleared = kept_link_client(&mut restarted, None);
    assert_eq!(cleared, forge);
}

#[test]
fn a_forge_names_a_person_of_its_own_only_when_owned_and_given_a_login() {
    for (mode, login, named) in [
        (Mode::Owned, "box-person", true),
        (Mode::Owned, "", false),
        (Mode::Connected, "box-person", false),
        (Mode::Managed, "box-person", false),
        (Mode::Fake, "box-person", false),
    ] {
        let mut d = github(Kind::Forgejo, mode);
        assert_eq!(d.owned_person(1), None, "{mode:?}: no one was set up");
        step(&mut d, &env(), Event::SetupPerson { forge: 1, login: login.as_bytes().into() }, &mut Queue::uncapped());
        assert_eq!(d.owned_person(1), named.then_some(login.as_bytes()), "{mode:?} {login:?}");
        assert_eq!(d.owned_person(2), None, "{mode:?}: no such forge");
    }
}
