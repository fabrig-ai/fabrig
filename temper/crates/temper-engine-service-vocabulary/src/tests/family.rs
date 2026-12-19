use super::fixtures;
use crate::family;
use jig_domain_core::people;
use jig_protocol_engine_clients as kit;
use skein_lib::{List, Reader, ReplyTo, Token};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain as root;
use temper_engine_domain::ways;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as change;
const REPLY: ReplyTo = ReplyTo::new(Token::new(19));
const REQUEST_KEY: [u8; 16] = [5; 16];
const WATCHER: Token = Token::new(7);
fn forge_request(record: &w::Requesting) -> root::Event {
    forge_request_bytes(wire::requesting(record)).unwrap()
}

fn forge_request_bytes(record: Box<[u8]>) -> Result<root::Event, Box<kit::Event>> {
    forge_exchange(exchange(wire::FORGE, wire::CLIENT_VERSION, record))
}

fn forge_exchange(input: kit::ToApplication) -> Result<root::Event, Box<kit::Event>> {
    family::to_root(
        &jig_protocol_config::Directories::working(),
        input,
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
}

fn start_request(deadline: w::WorkDeadline, from: Option<w::WorkFrom>) -> w::Requesting {
    w::Requesting {
        request: w::Request::StartWork(w::StartWork {
            project: 7,
            way: Some(b"ship".as_slice().into()),
            words: b"Fix the docs".as_slice().into(),
            repository: Some(w::DraftRepository { owner: b"org".as_slice().into(), name: b"repo".as_slice().into() }),
            into: Some(11),
            from,
            budget: Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: Some(250) })),
            deadline: Some(deadline),
            priority: Some(4),
            llm: Some(w::WorkLlm {
                model: Some(b"model".as_slice().into()),
                effort: None,
                speed: None,
                account: Some(23),
            }),
            ci: Some(false),
            up_to_date: Some(true),
            approvals: Some(List::from_boxed(Box::new([w::WorkApproval {
                role: 0,
                people: 1,
                freshness: w::WorkFreshness::Exact,
            }]))),
            after: List::from_boxed(Box::new([9, 7, 9])),
        }),
    }
}

#[test]
fn start_work_wire_preserves_source_account_and_other_inputs() {
    let at = skein_lib::Wall::from_nanos(1_793_797_200_000_000_000);
    let branch = b"topic".as_slice();
    for (deadline, expected, source) in [
        (w::WorkDeadline::At(w::WorkDeadlineAt { at: at.as_nanos() }), ways::WorkDeadline::At(at), None),
        (w::WorkDeadline::None, ways::WorkDeadline::None, Some((branch, None))),
        (w::WorkDeadline::None, ways::WorkDeadline::None, Some((branch, Some([b'a'; 40].as_slice())))),
        (w::WorkDeadline::None, ways::WorkDeadline::None, Some((branch, Some([b'b'; 64].as_slice())))),
    ] {
        let from = match source {
            Some((branch, at)) => Some(w::WorkFrom {
                branch: branch.into(),
                at: match at {
                    Some(at) => Some(at.into()),
                    None => None,
                },
            }),
            None => None,
        };
        let event = forge_request(&start_request(deadline, from));
        let root::Event::Party(root::PartyInput::Application {
            request: root::Application::StartWork(start),
            reply_to,
            sign_in,
            key,
            digest,
            ..
        }) = event
        else {
            panic!("work start")
        };
        assert_eq!((reply_to, sign_in, key, digest), (REPLY, 3, REQUEST_KEY, [7; 32]));
        assert_eq!(start.project, 7);
        assert_eq!(start.way.as_deref(), Some(b"ship".as_slice()));
        assert_eq!(start.words.as_ref(), b"Fix the docs");
        let repo = start.repository.as_ref().unwrap();
        assert_eq!((repo.owner.as_ref(), repo.name.as_ref()), (b"org".as_slice(), b"repo".as_slice()));
        assert_eq!(start.into, Some(11));
        let received = match &start.from {
            Some(from) => Some((from.branch.as_ref(), from.at.as_deref())),
            None => None,
        };
        assert_eq!(received, source);
        assert_eq!(start.after.as_ref(), &[9, 7, 9]);
        assert_eq!(
            start.values,
            ways::WorkValues {
                budget: Some(jig_domain_core::tasks::TemplateBudget::AsAllowed { cap: Some(250) }),
                deadline: Some(expected),
                priority: Some(4),
                llm: None,
                ci: Some(false),
                up_to_date: Some(true),
                approvals: Some(Box::new([root::WorkApproval {
                    role: 0,
                    people: 1,
                    freshness: root::WorkFreshness::Exact
                }])),
            }
        );
        let llm = start.llm.unwrap();
        assert_eq!((llm.model.as_deref(), llm.account), (Some(b"model".as_slice()), Some(23)));
    }
}

#[test]
fn a_malformed_work_source_never_becomes_an_application_request() {
    const SHA1_HEX: usize = 40;
    let topic = b"topic".as_slice();
    for (branch, at, truncate) in [
        (topic, [b'a'; SHA1_HEX].as_slice(), true),
        (b"".as_slice(), [b'a'; SHA1_HEX].as_slice(), false),
        (topic, [b'a'; SHA1_HEX - 1].as_slice(), false),
        (topic, [b'A'; SHA1_HEX].as_slice(), false),
        (topic, [b'z'; SHA1_HEX].as_slice(), false),
    ] {
        let from = w::WorkFrom { branch: branch.into(), at: Some(at.into()) };
        let record = wire::requesting(&start_request(w::WorkDeadline::None, Some(from)));
        let bytes = if truncate {
            let (_, rest) = record.split_last().expect("the request has bytes");
            rest.into()
        } else {
            record
        };
        let refusal = forge_request_bytes(bytes).expect_err("a malformed source is not a request");
        let kit::Event::Application(kit::FromApplication::Undecodable { to }) = *refusal else {
            panic!("expected a wire refusal: {refusal:?}")
        };
        assert_eq!(to, REPLY);
    }
}

#[test]
fn chat_start_wire_reaches_the_chat_application_with_its_values() {
    let event = forge_request(&w::Requesting {
        request: w::Request::StartChat(w::StartChat {
            project: 7,
            words: b"Read the docs".as_slice().into(),
            budget: Some(w::WorkBudget::Amount(w::WorkBudgetAmount { amount: 400 })),
            deadline: Some(w::WorkDeadline::None),
            llm: Some(w::WorkLlm {
                model: None,
                effort: Some(b"high".as_slice().into()),
                speed: None,
                account: Some(27),
            }),
            after: List::from_boxed(Box::new([9])),
        }),
    });
    let root::Event::Party(root::PartyInput::Application { request: root::Application::StartChat(chat), .. }) = event
    else {
        panic!("chat start");
    };
    assert_eq!(chat.project, 7);
    assert_eq!(chat.words.as_ref(), b"Read the docs");
    assert_eq!(chat.budget, Some(jig_domain_core::tasks::TemplateBudget::Amount(400)));
    assert_eq!(chat.deadline, Some(ways::WorkDeadline::None));
    let llm = chat.llm.unwrap();
    assert_eq!((llm.effort.as_deref(), llm.account), (Some(b"high".as_slice()), Some(27)));
    assert_eq!(chat.after.as_ref(), &[9]);
}

#[test]
fn a_tour_start_carries_the_key_and_has_two_terminal_family_outcomes() {
    use forge::playground_story::TourStart;
    const PROJECT: u32 = 17;
    let name: Box<[u8]> = Box::new([b'p'; 64]);
    let event = forge_request(&w::Requesting {
        request: w::Request::StartTour(w::StartTour { project: PROJECT, name: name.clone() }),
    });
    let root::Event::Party(root::PartyInput::Application {
        reply_to,
        sign_in,
        key,
        digest,
        request: root::Application::StartTour { project, name: decoded },
        ..
    }) = event
    else {
        panic!("the keyed tour request")
    };
    assert_eq!((reply_to, sign_in, key, digest), (REPLY, 3, REQUEST_KEY, [7; 32]));
    assert_eq!((project, decoded), (PROJECT, name));
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    for (outcome, expected) in
        [(TourStart::Started, w::Outcome::TourStarted), (TourStart::Refused, w::Outcome::TourRefused)]
    {
        let answer = family::answer(Some(root::ApplicationAnswer::StartTour(outcome)), &w::CEILINGS, &jig).unwrap();
        assert_eq!(w::Answer::decode(&w::CEILINGS, &mut Reader::new(&answer)).unwrap().outcome, expected);
    }
}

#[test]
fn ways_wire_reports_the_start_executor_and_its_inputs() {
    let value = root::WorkWays {
        state: root::WorkWaysState::Stock,
        refused: None,
        offered: Box::new([root::OfferedWorkWay {
            name: b"fix".as_slice().into(),
            start: Some(b"change".as_slice().into()),
            inputs: Box::new([
                b"repository".as_slice().into(),
                b"priority".as_slice().into(),
                b"from".as_slice().into(),
            ]),
            takes: Box::new([forge::CopyExitTake::Words, forge::CopyExitTake::Diff]),
            headline: b"Fix".as_slice().into(),
            line: None,
            default: true,
            ignored: Box::new([]),
        }]),
        ignored: Box::new([]),
    };
    let bytes = family::forge_read(root::ForgeReadAnswer::Ways(Box::new(value)), b"", &w::CEILINGS).unwrap();
    let ways = w::Ways::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
    let offered = ways.offered.get(0).unwrap();
    assert_eq!(offered.start.as_deref(), Some(b"change".as_slice()));
    assert_eq!(
        offered.inputs.as_slice(),
        [Box::from(b"repository".as_slice()), Box::from(b"priority".as_slice()), Box::from(b"from".as_slice())]
    );
    assert_eq!(offered.takes.as_slice(), [w::ExitTake::Words, w::ExitTake::Diff]);
}

#[test]
fn ways_wire_carries_each_ways_ignored_lines_and_fits_the_enclosing_read() {
    // The longest line a way file keeps, at 160 bytes.
    let long = skein_lib::bytes::concat(&[&[b'x'; 157], "…".as_bytes()]);
    let dropped = Box::<[u8]>::from(b"build: model no-such: the deployment holds no such model".as_slice());
    let gates = Box::<[u8]>::from(b"review: model extra: charter reviewer's settings offer no such model".as_slice());
    let way = |name: &[u8], ignored: Box<[Box<[u8]>]>| root::OfferedWorkWay {
        name: name.into(),
        start: Some(b"agent".as_slice().into()),
        inputs: Box::new([]),
        takes: Box::new([]),
        headline: b"Go".as_slice().into(),
        line: Some(long.clone()),
        default: false,
        ignored,
    };
    let value = root::WorkWays {
        state: root::WorkWaysState::Stock,
        refused: None,
        offered: Box::new([way(b"give", Box::new([dropped.clone()])), way(b"clean", Box::new([]))]),
        ignored: Box::new([gates.clone()]),
    };
    let bytes = family::forge_read(root::ForgeReadAnswer::Ways(Box::new(value)), b"", &w::CEILINGS).unwrap();
    let ways = w::Ways::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
    let (give, clean) = (ways.offered.get(0).unwrap(), ways.offered.get(1).unwrap());
    assert_eq!(ways.ignored.as_slice(), [gates]);
    assert_eq!(give.ignored.as_slice(), [dropped]);
    assert_eq!(clean.ignored.as_slice().len(), 0);
    assert_eq!(give.line.as_deref(), Some(long.as_ref()));
    assert!(
        w::Ways::encoded_bound(&w::CEILINGS).unwrap()
            <= u64::from(jig_client_protocol_wire::v44::CEILINGS.owned_record),
        "even 64 offers with all ignored lines must fit the enclosing read"
    );
}

#[test]
fn retired_opening_never_reaches_application_dispatch() {
    let old = b"\x00\x2f\x18\x00\x00\x00\x01\0\x00\x00\x00\x06docs/x\0\0\x00\x00\x00\x03Fix\0\x01";
    let refusal = forge_request_bytes(old.as_slice().into()).expect_err("no application for the retired request");
    let kit::Event::Application(kit::FromApplication::Undecodable { to }) = *refusal else {
        panic!("expected a wire refusal: {refusal:?}");
    };
    assert_eq!(to, REPLY);
}

#[test]
fn opening_answers_remain_readable_for_saved_and_historical_outcomes() {
    assert_eq!(
        encoded(Some(forge::ApplicationOutcome::Opened { task: 81 })),
        w::Outcome::Opened(w::Opened { task: 81 })
    );
    let w::Outcome::OpenRefused(answer) =
        encoded(Some(forge::ApplicationOutcome::OpenRefused(forge::OpenRefusal::UnderPrefix {
            owner: b"org".as_slice().into(),
            name: b"repo".as_slice().into(),
            prefix: b"temper/".as_slice().into(),
        })))
    else {
        panic!("open refusal")
    };
    let w::OpenRefusal::UnderPrefix(why) = &answer.reason else { panic!("under prefix") };
    assert_eq!(
        (why.owner.as_ref(), why.name.as_ref(), why.prefix.as_ref()),
        (b"org".as_slice(), b"repo".as_slice(), b"temper/".as_slice())
    );
}

#[test]
fn opening_a_copy_ref_names_the_branch_on_the_client_wire() {
    let branch = b"temper/7/o7";
    let outcome =
        forge::ApplicationOutcome::OpenRefused(forge::OpenRefusal::CopyRef { branch: branch.as_slice().into() });
    let w::Outcome::OpenRefused(answer) = encoded(Some(outcome)) else { panic!("open refusal") };
    assert_eq!(answer.reason, w::OpenRefusal::CopyRef(w::CopyRef { branch: branch.as_slice().into() }));
}

#[test]
fn follow_acts_preserve_the_keyed_envelope_commits_reasons_and_answer() {
    use forge::follows::FollowAct as A;
    let after = [0xab; 32];
    let next = [0xcd; 32];
    let mut afters = List::with_capacity(2);
    afters.push(after).unwrap();
    afters.push(next).unwrap();
    for (act, expected) in [
        (w::FollowAct::Start(w::FollowAt { after }), A::Start { after }),
        (
            w::FollowAct::Hold(w::FollowReasonAct { after, reason: b"waits".as_slice().into() }),
            A::Hold { after, reason: b"waits".as_slice().into() },
        ),
        (
            w::FollowAct::Skip(w::FollowReasonAct { after, reason: b"build only".as_slice().into() }),
            A::Skip { after, reason: b"build only".as_slice().into() },
        ),
        (w::FollowAct::Merge(w::FollowMergeAct { afters }), A::Merge { afters: Box::new([after, next]) }),
    ] {
        let request = w::FollowActRequest { project: 2, follow: 1, act };
        let record = w::Requesting { request: w::Request::FollowAct(request) };
        let event = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&record)),
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap();
        let root::Event::Party(root::PartyInput::Application {
            reply_to, sign_in, key, digest, request, carried, ..
        }) = event
        else {
            panic!("follow act")
        };
        assert_eq!((reply_to, sign_in, key, digest, carried), (REPLY, 3, REQUEST_KEY, [7; 32], None));
        assert_eq!(request, root::Application::Follow { project: 2, follow: 1, act: expected });
    }
    for refusal in [None, Some(b"ab: this entry was skipped".as_slice().into())] {
        let jig = jig_protocol_config_fixtures::small().clients.wire;
        let bytes = family::answer(Some(root::ApplicationAnswer::Follow(refusal.clone())), &w::CEILINGS, &jig).unwrap();
        let answer = w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        let w::Outcome::Follow(answer) = answer.outcome else { panic!("follow outcome") };
        assert_eq!(answer.refusal, refusal);
    }
}
fn configured(git: &[u8]) -> Box<[crate::settings::Forge]> {
    let mut forges = fixtures::forges();
    forges.get_mut(0).unwrap().git = git.into();
    forges
}
fn adopt() -> w::Adopt {
    let mut checks = List::with_capacity(2);
    checks.push(2).unwrap();
    checks.push(3).unwrap();
    w::Adopt {
        project: 7,
        home: true,
        forge: 1,
        owner: b"acme".as_slice().into(),
        name: b"shop".as_slice().into(),
        prefix: b"repo".as_slice().into(),
        role: w::Role::Adopted,
        landing: b"main".as_slice().into(),
        ci: true,
        checks,
    }
}
fn exchange(family: u16, version: u32, record: Box<[u8]>) -> kit::ToApplication {
    kit::ToApplication::Request {
        reply_to: REPLY,
        sign_in: 3,
        key: REQUEST_KEY,
        family,
        version,
        record,
        digest: [7; 32],
        carried: None,
        scope: people::ApplicationScope::Project(7),
    }
}
#[test]
fn forge_list_encodes_the_repository_resource_host() {
    let (limits, _, _) = fixtures::store_limits();
    let configured = forge::Configured {
        number: 3,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Managed,
        git: b"https://git.example:3000/git".as_slice().into(),
        web: Some(b"https://web.example/shop".as_slice().into()),
        owned: None,
        admin_connect: false,
        bot: Box::new([]),
        read_only: false,
        asked: false,
    };
    let domain = forge::Domain::new(
        &limits.forge,
        4,
        temper_engine_domain_forge::Config { push: None, namespace: b"test".as_slice().into(), writers: Box::new([]) },
        &[],
        &[configured],
        false,
    )
    .unwrap();
    let bytes = family::forges(domain.forges(), false, 0, &w::CEILINGS).unwrap();
    let rows = wire::decode_forges(&bytes, &w::CEILINGS).expect("forge rows");
    assert_eq!(rows.forges.get(0).unwrap().host.as_ref(), b"git.example:3000", "resource host missing from wire");
    assert_eq!(rows.forges.get(0).unwrap().host.as_ref(), family::host(b"https://git.example:3000/git").as_ref());
}

#[test]
fn adoptions_reach_the_root_with_the_forges_host_and_their_own_request_kind() {
    let forges = configured(b"https://forge.example:3000/git");
    let table = fixtures::forge_table(&forges);
    let first = w::AdoptFirst {
        project: 7,
        forge: 1,
        owner: b"acme".as_slice().into(),
        name: b"shop".as_slice().into(),
        source: w::FirstSource::Made,
    };
    for (record, expected) in [
        (
            requesting(),
            forge::Ask::Adopt(forge::Adoption {
                project: 7,
                home: true,
                forge: 1,
                host: b"forge.example:3000".as_slice().into(),
                owner: b"acme".as_slice().into(),
                name: b"shop".as_slice().into(),
                prefix: b"repo".as_slice().into(),
                role: forge::Role::Adopted,
                landing: b"main".as_slice().into(),
                ci: true,
                checks: Box::new([2, 3]),
            }),
        ),
        (
            w::Requesting { request: w::Request::AdoptFirst(first) },
            forge::Ask::AdoptFirst(forge::AdoptFirst {
                project: 7,
                forge: 1,
                host: b"forge.example:3000".as_slice().into(),
                owner: b"acme".as_slice().into(),
                name: b"shop".as_slice().into(),
                source: forge::FirstSource::Made,
            }),
        ),
    ] {
        let event = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&record)),
            &table,
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap();
        let root::Event::Party(root::PartyInput::Application {
            reply_to, sign_in, key, digest, request, scope, ..
        }) = event
        else {
            panic!("application request")
        };
        assert_eq!((reply_to, sign_in, key, digest), (REPLY, 3, [5; 16], [7; 32]));
        assert_eq!(scope, people::ApplicationScope::Project(7));
        assert_eq!(request, root::Application::Forge(expected));
    }
}
#[test]
fn an_adopt_naming_no_configured_forge_reaches_the_root_with_no_host() {
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&requesting())),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Application { request, .. }) = event else { panic!("adoption") };
    let root::Application::Forge(forge::Ask::Adopt(request)) = request else { panic!("adoption") };
    assert!(request.host.is_empty());
    assert_eq!(request.forge, 1);
}
#[test]
fn an_adopt_of_another_version_is_answered_undecodable() {
    for (row, family, version, record, expected) in [
        ("family", 2, wire::CLIENT_VERSION, wire::requesting(&requesting()), REPLY),
        ("version", 1, wire::CLIENT_VERSION + 1, wire::requesting(&requesting()), REPLY),
        ("malformed", 1, wire::CLIENT_VERSION, Box::new([]), REPLY),
        ("trailing", 1, wire::CLIENT_VERSION, trailing_adopt(), REPLY),
    ] {
        let Err(answer) = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange(family, version, record),
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        ) else {
            panic!("{row}: undecodable")
        };
        let kit::Event::Application(kit::FromApplication::Undecodable { to }) = *answer else {
            panic!("{row}: undecodable reply")
        };
        assert_eq!(to, expected, "{row}");
    }
}
fn trailing_adopt() -> Box<[u8]> {
    let record = wire::requesting(&requesting());
    let mut bytes = skein_lib::Writer::new(record.len().checked_add(1).unwrap());
    bytes.put(&record).unwrap();
    bytes.put(&[0]).unwrap();
    bytes.finish()
}
#[test]
fn an_unconfigured_or_unknown_family_read_has_no_record() {
    for (row, family, version, record, scope, expected) in [
        (
            "forge",
            wire::FORGE,
            wire::CLIENT_VERSION,
            Box::<[u8]>::default(),
            people::ApplicationScope::Project(7),
            (REPLY, wire::FORGE, None),
        ),
        ("other", 2, 3, Box::new([]), people::ApplicationScope::Project(7), (REPLY, 2, None)),
        (
            "demo, unconfigured",
            wire::FORGE,
            wire::CLIENT_VERSION,
            wire::reading(&w::Reading { read: w::Read::Playground }),
            people::ApplicationScope::Deployment,
            (REPLY, wire::FORGE, None),
        ),
    ] {
        let input = kit::ToApplication::Read {
            reply: REPLY,
            sign_in: 3,
            family,
            version,
            record,
            scope,
            window: jig_domain_core::documents::Window { rows: 2, after: None },
        };
        let Err(answer) = family::to_root(
            &jig_protocol_config::Directories::working(),
            input,
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        ) else {
            panic!("{row}: unknown read")
        };
        let kit::Event::Application(kit::FromApplication::Read { reply, family, record }) = *answer else {
            panic!("{row}: read")
        };
        assert_eq!((reply, family, record), expected, "{row}");
    }
}
fn read_input(scope: people::ApplicationScope) -> kit::ToApplication {
    kit::ToApplication::Read {
        reply: REPLY,
        sign_in: 3,
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        record: wire::reading(&w::Reading { read: w::Read::Playground }),
        scope,
        window: jig_domain_core::documents::Window { rows: 2, after: None },
    }
}
#[test]
fn a_forge_family_watch_is_refused_unknown() {
    for (row, family, version, expected) in [
        ("forge", wire::FORGE, wire::CLIENT_VERSION, (Token::new(7), jig_domain_core::WatchRefusal::Unknown)),
        ("other", 2, 3, (Token::new(7), jig_domain_core::WatchRefusal::Unknown)),
    ] {
        let input = kit::ToApplication::Watch {
            watcher: WATCHER,
            sign_in: 3,
            family,
            version,
            record: Box::new([]),
            scope: people::ApplicationScope::Project(7),
            window: jig_domain_core::documents::Window { rows: 2, after: None },
        };
        let Err(answer) = family::to_root(
            &jig_protocol_config::Directories::working(),
            input,
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        ) else {
            panic!("{row}: refused watch")
        };
        let kit::Event::WatchRefused { watcher, why } = *answer else { panic!("{row}: refusal") };
        assert_eq!((watcher, why), expected, "{row}");
    }
}
#[test]
fn a_git_base_with_a_port_keeps_it_in_the_host() {
    for (git, expected) in [
        (b"https://forge.example/git".as_slice(), b"forge.example".as_slice()),
        (b"http://127.0.0.1:3000/".as_slice(), b"127.0.0.1:3000".as_slice()),
        (b"https://[::1]:3000/git".as_slice(), b"[::1]:3000".as_slice()),
        (b"https://forge.example".as_slice(), b"forge.example".as_slice()),
        (b"https://user@forge.example:3000/git".as_slice(), b"forge.example:3000".as_slice()),
    ] {
        assert_eq!(family::host(git).as_ref(), expected, "{git:?}");
    }
}
fn encoded(outcome: Option<forge::ApplicationOutcome>) -> w::Outcome {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    let outcome = match outcome {
        Some(outcome) => Some(temper_engine_domain::ApplicationAnswer::Adopt(outcome)),
        None => None,
    };
    let bytes = family::answer(outcome, &w::CEILINGS, &jig).unwrap();
    let mut reader = Reader::new(&bytes);
    let answer = w::Answer::decode(&w::CEILINGS, &mut reader).unwrap();
    assert!(reader.is_empty());
    answer.outcome
}
#[test]
fn each_outcome_is_encoded_as_the_forge_familys_answer() {
    for (row, input, expected) in [
        ("no forge", forge::AdoptionRefusal::NoSuchForge, w::ForgeReason::NoSuchForge),
        ("missing", forge::AdoptionRefusal::NotFound, w::ForgeReason::NotFound),
        ("access", forge::AdoptionRefusal::NoAccess, w::ForgeReason::NoAccess),
        ("refused", forge::AdoptionRefusal::Refused, w::ForgeReason::Refused),
        ("in flight", forge::AdoptionRefusal::InFlight, w::ForgeReason::InFlight),
        ("too large", forge::AdoptionRefusal::TooLarge, w::ForgeReason::TooLarge),
        ("unreachable", forge::AdoptionRefusal::Unreachable, w::ForgeReason::Unreachable),
        ("invalid", forge::AdoptionRefusal::InvalidAnswer, w::ForgeReason::InvalidAnswer),
        ("another project", forge::AdoptionRefusal::AnotherProject, w::ForgeReason::AnotherProject),
        ("home held", forge::AdoptionRefusal::HomeHeld, w::ForgeReason::HomeHeld),
        ("prefix occupied", forge::AdoptionRefusal::PrefixOccupied, w::ForgeReason::PrefixOccupied),
    ] {
        let w::Outcome::ForgeRefused(answer) = encoded(Some(forge::ApplicationOutcome::ForgeRefused(input))) else {
            panic!("{row}: forge refusal")
        };
        assert_eq!(answer.reason, expected, "{row}");
    }
}
#[test]
fn an_outcome_past_its_retention_is_encoded_unknown() {
    assert_eq!(encoded(None), w::Outcome::Unknown);
}
#[test]
fn a_core_refusal_uses_jigs_refusal_record() {
    use jig_client_protocol_wire as j;
    const RECIPE_WORDS: &[u8] = b"Work goal, creator recipe (none), requested recipe goal: invalid parameters";
    let limits = fixtures::engine().jig.limits.clients.wire;
    for (row, input, expected) in [
        ("unknown", people::Refusal::Unknown, j::Refusal::Unknown),
        (
            "recipe",
            people::Refusal::Recipe { words: RECIPE_WORDS.into() },
            j::Refusal::Recipe(j::RefusalRecipe { words: RECIPE_WORDS.into() }),
        ),
        ("name taken", people::Refusal::NameTaken, j::Refusal::NameTaken),
        ("not offered", people::Refusal::NotOffered, j::Refusal::NotOffered),
        ("taken", people::Refusal::Taken { by: 7 }, j::Refusal::Taken(j::RefusalTaken { by: 7 })),
        (
            "authority",
            people::Refusal::Authority { lacking: people::Lack::Writer, proposable: Some(people::Accepter::Role(1)) },
            j::Refusal::Authority(j::RefusalAuthority { lacking: j::Lacking::Writer, proposable: Some(true) }),
        ),
    ] {
        let w::Outcome::CoreRefused(record) = encoded(Some(forge::ApplicationOutcome::CoreRefused(input))) else {
            panic!("{row}: core refusal")
        };
        let mut reader = Reader::new(&record.refusal);
        assert_eq!(j::Refusal::decode(&limits, &mut reader).unwrap(), expected, "{row}");
        assert!(reader.is_empty(), "{row}");
    }
}
fn adopted(protection: forge::Protection) -> forge::ApplicationOutcome {
    forge::ApplicationOutcome::Adopted(forge::AdoptedRepository {
        landing: b"staging".as_slice().into(),
        repository: skein_forge::api::Repository { forge: 1, repository: 42 },
        owner: b"acme".as_slice().into(),
        name: b"shop".as_slice().into(),
        role: forge::Role::Fork,
        home: true,
        kinds: forge::Kinds {
            read: true,
            push: false,
            open: true,
            land: false,
            review: true,
            status: false,
            comment: true,
            issue: false,
            branch: true,
        },
        protection,
    })
}
#[test]
fn an_adopted_repository_keeps_its_facts_in_the_answer() {
    let w::Outcome::Adopted(record) = encoded(Some(adopted(forge::Protection::Absent))) else { panic!("adopted") };
    let a = record;
    assert_eq!((a.forge, a.repository, a.home, a.role), (1, 42, true, w::Role::Fork));
    assert_eq!((a.owner.as_ref(), a.name.as_ref()), (b"acme".as_slice(), b"shop".as_slice()));
    assert_eq!(a.landing.as_ref(), b"staging");
    let k = a.kinds;
    assert_eq!(
        [k.read, k.push, k.open, k.land, k.review, k.status, k.comment, k.issue, k.branch],
        [true, false, true, false, true, false, true, false, true]
    );
    assert_eq!(a.protection, w::Protection::Absent);
}
#[test]
fn an_adopted_landing_past_the_client_bound_is_empty_not_cut() {
    for length in [1024, 1025] {
        let forge::ApplicationOutcome::Adopted(mut outcome) = adopted(forge::Protection::Absent) else {
            panic!("adopted")
        };
        outcome.landing = [b'a'; 1025].get(..length).expect("test length").into();
        let w::Outcome::Adopted(record) = encoded(Some(forge::ApplicationOutcome::Adopted(outcome))) else {
            panic!("adopted answer")
        };
        let expected = if length == 1024 { [b'a'; 1024].as_slice() } else { &[] };
        assert_eq!(record.landing.as_ref(), expected, "landing length {length}");
    }
}
#[test]
fn an_adopted_repository_keeps_its_protection_rule() {
    let outcome = adopted(forge::Protection::Rule(skein_forge::api::Protection {
        queue: false,
        signatures: false,
        linear: false,
        code_owners: false,
        bypass: skein_forge::api::Bypass::Never,

        branch: b"main".as_slice().into(),
        contexts: Box::new([b"ci/build".as_slice().into()]),
        approvals: 2,
        dismiss_stale: true,
    }));
    let w::Outcome::Adopted(record) = encoded(Some(outcome)) else { panic!("adopted") };
    let w::Protection::Rule(rule) = record.protection else { panic!("rule") };

    assert_eq!(rule.branch.as_ref(), b"main");
    assert_eq!(rule.contexts.as_slice(), &[b"ci/build".as_slice().into()]);
    assert_eq!((rule.approvals, rule.dismiss_stale), (2, true));
}

#[test]
fn a_request_under_an_owner_without_records_is_answered_undecodable() {
    for owner in [wire::Owner::Pages, wire::Owner::Runner] {
        let number = wire::number(owner);
        let Err(answer) = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange(number, wire::CLIENT_VERSION, wire::requesting(&requesting())),
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        ) else {
            panic!("owner is not served: {owner:?}")
        };
        let kit::Event::Application(kit::FromApplication::Undecodable { to }) = *answer else {
            panic!("undecodable answer: {owner:?}")
        };
        assert_eq!(to, REPLY, "{owner:?}");
    }
}

const NOT_OFFERED_RECORD: &[u8] = &[10];
const NO_ESCALATION_RECORD: &[u8] = &[12];
const PROPOSABLE_WRITER_RECORD: &[u8] = &[5, 12, 1, 1];
const MALFORMED_POSITION: u32 = 3;
const MALFORMED_RECORD: &[u8] = &[0, 0, 0, 0, 3, 3];
fn refusal_bytes(refusal: people::Refusal) -> Box<[u8]> {
    let w::Outcome::CoreRefused(record) = encoded(Some(forge::ApplicationOutcome::CoreRefused(refusal))) else {
        panic!("core refusal")
    };
    record.refusal
}
#[test]
fn a_core_refusal_is_carried_as_jigs_refusal_record() {
    assert_eq!(refusal_bytes(people::Refusal::NotOffered).as_ref(), NOT_OFFERED_RECORD);
}
#[test]
fn a_refusal_naming_no_one_to_escalate_to_is_carried_with_its_facts() {
    assert_eq!(refusal_bytes(people::Refusal::NoEscalationHolder).as_ref(), NO_ESCALATION_RECORD);
}
#[test]
fn an_authority_refusal_keeps_whom_a_proposal_could_go_to() {
    let refusal =
        people::Refusal::Authority { lacking: people::Lack::Writer, proposable: Some(people::Accepter::Role(1)) };
    assert_eq!(refusal_bytes(refusal).as_ref(), PROPOSABLE_WRITER_RECORD);
}
#[test]
fn a_malformed_refusal_encodes_its_fields() {
    let refusal = people::Refusal::NotWellFormed { at: MALFORMED_POSITION, why: people::Malformed::Cycle };
    assert_eq!(refusal_bytes(refusal).as_ref(), MALFORMED_RECORD);
}
#[test]
fn a_family_request_keeps_its_supplied_admission_scope() {
    let mut input = exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&requesting()));
    let kit::ToApplication::Request { scope, .. } = &mut input else { panic!("request") };
    *scope = people::ApplicationScope::Deployment;
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        input,
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Application { scope, .. }) = event else { panic!("application") };
    assert_eq!(scope, people::ApplicationScope::Deployment);
}

#[test]
fn not_installed_projects_to_no_access_until_temper_07_adds_its_wire_reason() {
    let w::Outcome::ForgeRefused(answer) =
        encoded(Some(forge::ApplicationOutcome::ForgeRefused(forge::AdoptionRefusal::NotInstalled)))
    else {
        panic!("forge refusal")
    };
    assert_eq!(&answer.reason, &w::ForgeReason::NoAccess);
}

const CHANGE_TASK: u64 = 51;
fn watching(task: u64) -> Box<[u8]> {
    wire::watching(&w::Watching { watch: w::Watch::Change(w::ChangeSubject { task }) })
}
fn watch_exchange(family: u16, version: u32, record: Box<[u8]>) -> kit::ToApplication {
    kit::ToApplication::Watch {
        watcher: WATCHER,
        sign_in: 3,
        family,
        version,
        record,
        scope: people::ApplicationScope::Project(7),
        window: jig_domain_core::documents::Window { rows: 2, after: None },
    }
}
#[test]
fn a_change_watch_reaches_the_root_with_its_scope_subject_and_window() {
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        watch_exchange(wire::FORGE, wire::CLIENT_VERSION, watching(CHANGE_TASK)),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Watch { watcher, sign_in, subject, window }) = event else {
        panic!("root watch")
    };
    assert_eq!((watcher, sign_in), (WATCHER, 3));
    assert_eq!(
        subject,
        jig_domain_core::documents::Watched::Application {
            scope: people::ApplicationScope::Project(7),
            connector: wire::FORGE,
            subject: Token::new(CHANGE_TASK),
        }
    );
    assert_eq!(window, jig_domain_core::documents::Window { rows: 2, after: None });
}
#[test]
fn invalid_change_watches_are_refused_unknown_without_the_root() {
    let record = watching(CHANGE_TASK);
    let mut trailing = skein_lib::Writer::new(record.len().checked_add(1).unwrap());
    trailing.put(&record).unwrap();
    trailing.put(&[0]).unwrap();
    for (row, family, version, record) in [
        ("family", wire::number(wire::Owner::Pages), wire::CLIENT_VERSION, watching(CHANGE_TASK)),
        ("version", wire::FORGE, wire::CLIENT_VERSION + 1, watching(CHANGE_TASK)),
        ("previous version", wire::FORGE, 35, watching(CHANGE_TASK)),
        ("malformed", wire::FORGE, wire::CLIENT_VERSION, Box::new([])),
        ("trailing", wire::FORGE, wire::CLIENT_VERSION, trailing.finish()),
        ("zero task", wire::FORGE, wire::CLIENT_VERSION, watching(0)),
    ] {
        let Err(answer) = family::to_root(
            &jig_protocol_config::Directories::working(),
            watch_exchange(family, version, record),
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        ) else {
            panic!("{row}: refused watch")
        };
        let kit::Event::WatchRefused { watcher, why } = *answer else { panic!("{row}: unknown") };
        assert_eq!((watcher, why), (WATCHER, jig_domain_core::WatchRefusal::Unknown), "{row}");
    }
}
fn panel() -> forge::Panel {
    forge::Panel {
        direct: false,
        checks: None,
        compare: None,
        wait: None,
        landing_held: false,
        way: change::Way::Queue,
        in_landing: None,
        source: None,
        task: CHANGE_TASK,
        forge: 1,
        owner: b"acme".as_slice().into(),
        name: b"shop".as_slice().into(),
        branch: b"temper/51".as_slice().into(),
        landing: b"main".as_slice().into(),
        head: Some([4; 32]),
        pull: Some(123),
        step: forge::PanelStep::Queued { place: 3, ahead: Box::new([49, 47]) },
        hold: Some(change::Cause::Updates),
        runs: Some(81),
        ci_required: true,
        ci: change::Status::Pending,
        approvals: Box::new([]),
        signed: Box::new([]),
        unmapped_reviews: Box::new([]),
        gates: Box::new([
            forge::PanelGate {
                number: 1,
                kind: change::GateKind::Agent,
                blocking: true,
                verdict: change::Status::Passed,
            },
            forge::PanelGate {
                number: 2,
                kind: change::GateKind::Person,
                blocking: true,
                verdict: change::Status::Failed,
            },
            forge::PanelGate {
                number: 3,
                kind: change::GateKind::Check,
                blocking: false,
                verdict: change::Status::Pending,
            },
            forge::PanelGate {
                number: 4,
                kind: change::GateKind::Check,
                blocking: true,
                verdict: change::Status::Unknown,
            },
        ]),
        repairs: forge::PanelUsed { used: 1, limit: 3 },
        resolutions: forge::PanelUsed { used: 2, limit: 4 },
        updates: forge::PanelUsed { used: 3, limit: 5 },
        questions: forge::PanelQuestions {
            route: temper_engine_domain_forge_change::Route::None,
            taken: forge::PanelUsed { used: 0, limit: 4 },
            open: Box::new([]),
        },
    }
}
fn decoded_panel(value: forge::Panel, forges: &crate::forges::Forges) -> w::ChangePanel {
    let bytes = family::panel(value, forges, &w::CEILINGS).unwrap();
    wire::decode_change_panel(&bytes, &w::CEILINGS).expect("whole panel at CLIENT_VERSION")
}
#[test]
fn a_panel_encodes_its_outbox_wait_or_none() {
    for (wait, expected) in [(Some(forge::PanelWait::OutboxRoom), Some(w::ChangeWait::OutboxRoom)), (None, None)] {
        let mut value = panel();
        value.wait = wait;
        assert_eq!(decoded_panel(value, &fixtures::forge_table(&[])).wait, expected);
    }
}
fn queued(place: u32, tasks: &[u64]) -> w::Step {
    let mut ahead = List::with_capacity(wire::TASKS_AHEAD);
    for task in tasks {
        ahead.push(*task).unwrap();
    }
    w::Step::Queued(w::Queued { place, ahead })
}
#[test]
fn a_panel_encodes_and_decodes_back_whole() {
    let mut gates = List::with_capacity(wire::GATES);
    for (number, kind, blocks, verdict) in [
        (1, w::GateKind::Review, true, w::Verdict::Approved),
        (2, w::GateKind::Approval, true, w::Verdict::Changes),
        (3, w::GateKind::Check, false, w::Verdict::Pending),
        (4, w::GateKind::Check, true, w::Verdict::None),
    ] {
        gates.push(w::Gate { number, kind, blocks, verdict }).unwrap();
    }
    let expected = w::ChangePanel {
        direct: false,
        checks: None,
        compare: None,
        wait: None,
        source: None,
        way: w::Way::Queue,
        in_landing: None,
        task: CHANGE_TASK,
        forge: 1,
        owner: b"acme".as_slice().into(),
        name: b"shop".as_slice().into(),
        branch: b"temper/51".as_slice().into(),
        landing: b"main".as_slice().into(),
        head: Some([4; 32]),
        pull: Some(w::Pull { number: 123, address: Box::new([]) }),
        step: queued(3, &[49, 47]),
        hold: Some(w::Hold::Updates),
        runs: Some(81),
        ci_required: true,
        ci: w::Ci::Pending,
        gates,
        approvals: List::with_capacity(0),
        signed: List::with_capacity(0),
        unmapped_reviews: List::with_capacity(0),
        repairs: w::Used { used: 1, limit: 3 },
        resolutions: w::Used { used: 2, limit: 4 },
        updates: w::Used { used: 3, limit: 5 },
        questions: w::Questions {
            route: w::Route::None,
            taken: w::Used { used: 0, limit: 4 },
            open: List::with_capacity(0),
        },
    };
    assert_eq!(decoded_panel(panel(), &fixtures::forge_table(&[])), expected);
}
fn landing_repair_panel(reason: change::Repair, gate: u16) {
    let mut value = panel();
    value.way = change::Way::Turn;
    value.in_landing = Some(13);
    value.task = 4;
    value.runs = Some(15);
    value.step = forge::PanelStep::repairing(&reason);
    let decoded = decoded_panel(value, &fixtures::forge_table(&[]));
    assert_eq!(decoded.task, 4);
    assert_eq!(decoded.runs, Some(15));
    assert_eq!(decoded.in_landing, Some(13));
    assert_eq!(decoded.step, repairing(w::Reason::Landing(w::GateReason { gate: u64::from(gate) })));
}
#[test]
fn a_blamed_landing_repair_panel_keeps_its_gate_and_delegate() {
    landing_repair_panel(
        change::Repair::LandingAt {
            gate: 0,
            candidate: [7; 32],
            settled: None,
            below: Some(change::Below {
                by_test: false,
                top: false,
                green: [8; 32],
                changes: [Some(change::Landed { change: 3, pull: 5 }), None, None, None],
            }),
        },
        0,
    );
}
#[test]
fn a_candidate_landing_repair_panel_keeps_its_gate_and_delegate() {
    landing_repair_panel(change::Repair::Landing { gate: u16::MAX }, u16::MAX);
}
fn repairing(reason: w::Reason) -> w::Step {
    w::Step::Repairing(w::Repairing { reason })
}
#[test]
fn every_panel_step_keeps_its_payload_on_the_wire() {
    for (input, expected) in [
        (forge::PanelStep::Ended, w::Step::Ended),
        (forge::PanelStep::Ready { landing: Some(61) }, w::Step::Ready(w::InLanding { landing: Some(61) })),
        (forge::PanelStep::Ready { landing: None }, w::Step::Ready(w::InLanding { landing: None })),
        (forge::PanelStep::Preparing { landing: Some(61) }, w::Step::Preparing(w::InLanding { landing: Some(61) })),
        (forge::PanelStep::Producing, w::Step::Producing),
        (forge::PanelStep::Opening, w::Step::Opening),
        (forge::PanelStep::Recreating, w::Step::Recreating),
        (forge::PanelStep::Reopening, w::Step::Reopening),
        (forge::PanelStep::Checking, w::Step::Checking),
        (forge::PanelStep::Gating, w::Step::Gating),
        (forge::PanelStep::Queued { place: 3, ahead: Box::new([49, 47]) }, queued(3, &[49, 47])),
        (forge::PanelStep::First, w::Step::First),
        (forge::PanelStep::Updating, w::Step::Updating),
        (forge::PanelStep::Resolving, w::Step::Resolving),
        (forge::PanelStep::repairing(&change::Repair::Ci), repairing(w::Reason::Ci)),
        (forge::PanelStep::repairing(&change::Repair::Gate(9)), repairing(w::Reason::Gate(w::GateReason { gate: 9 }))),
        (forge::PanelStep::repairing(&change::Repair::Semantic), repairing(w::Reason::Semantic)),
        (forge::PanelStep::repairing(&change::Repair::Review { head: [7; 32] }), repairing(w::Reason::Review)),
        (forge::PanelStep::Landing, w::Step::Landing),
        (forge::PanelStep::Landed { merge: [8; 32] }, w::Step::Landed(w::Landed { merge: [8; 32] })),
    ] {
        let mut value = panel();
        for (way, expected_way) in [(change::Way::Queue, w::Way::Queue), (change::Way::Turn, w::Way::Turn)] {
            for landing in [None, Some(61)] {
                value.step = input.clone();
                value.way = way;
                value.in_landing = landing;
                let got = decoded_panel(value.clone(), &fixtures::forge_table(&[]));
                assert_eq!(got.step, expected);
                assert_eq!(got.way, expected_way);
                assert_eq!(got.in_landing, landing);
            }
        }
    }
}
#[test]
fn every_hold_and_ci_verdict_keeps_its_meaning_on_the_wire() {
    for (input, expected) in [
        (None, None),
        (Some(change::Cause::Stalled), Some(w::Hold::Stalled)),
        (Some(change::Cause::Repairs), Some(w::Hold::Repairs)),
        (Some(change::Cause::Questions), Some(w::Hold::Questions)),
        (Some(change::Cause::Resolutions), Some(w::Hold::Resolutions)),
        (Some(change::Cause::Updates), Some(w::Hold::Updates)),
        (Some(change::Cause::BranchMoved), Some(w::Hold::Moved)),
        (Some(change::Cause::BranchMissing), Some(w::Hold::Missing)),
        (Some(change::Cause::PullClosed), Some(w::Hold::Closed)),
        (Some(change::Cause::Retargeted), Some(w::Hold::Retargeted)),
        (Some(change::Cause::Failed), Some(w::Hold::Failed)),
        (Some(change::Cause::Runner), Some(w::Hold::Runner)),
        (Some(change::Cause::RedStands), Some(w::Hold::RedStands)),
        (Some(change::Cause::CloseRefused), Some(w::Hold::CloseRefused)),
        (Some(change::Cause::Copy { holder: 9 }), Some(w::Hold::Copy)),
        (Some(change::Cause::GoalBase), Some(w::Hold::GoalBase)),
        (Some(change::Cause::Rejected), Some(w::Hold::Rejected)),
    ] {
        let mut value = panel();
        value.hold = input;
        assert_eq!(decoded_panel(value, &fixtures::forge_table(&[])).hold, expected);
    }
    for (input, expected) in [
        (change::Status::Unknown, w::Ci::Unknown),
        (change::Status::Pending, w::Ci::Pending),
        (change::Status::Passed, w::Ci::Passed),
        (change::Status::Failed, w::Ci::Failed),
    ] {
        let value = panel();
        for required in [false, true] {
            let mut value = value.clone();
            value.ci = input;
            value.ci_required = required;
            let decoded = decoded_panel(value, &fixtures::forge_table(&[]));
            assert_eq!(decoded.ci, expected);
            assert_eq!(decoded.ci_required, required);
        }
    }
}
#[test]
fn a_direct_panels_comparison_uses_its_forge_address() {
    use crate::settings::Kind;
    const GIT: &[u8] = b"https://forge.example/git/";
    const WEB: &[u8] = b"https://github.example/";
    const BASE: [u8; 32] = [0x12; 32];
    const HEAD: [u8; 32] = [0xab; 32];
    const COMMITS: &[u8] = b"1212121212121212121212121212121212121212121212121212121212121212...abababababababababababababababababababababababababababababababab";
    let long = [b'a'; 2048];
    for (row, kind, mode, web, prefix) in [
        ("GitHub", Kind::GitHub, forge::Mode::Connected, Some(WEB), b"https://github.example".as_slice()),
        ("GitHub default", Kind::GitHub, forge::Mode::Connected, None, b"https://github.com".as_slice()),
        ("Forgejo", Kind::Forgejo, forge::Mode::Owned, None, b"https://forge.example/git".as_slice()),
        ("fake", Kind::Forgejo, forge::Mode::Fake, None, b"".as_slice()),
        ("too long", Kind::GitHub, forge::Mode::Connected, Some(long.as_slice()), b"".as_slice()),
    ] {
        let mut forges = fixtures::forges();
        let place = forges.get_mut(0).unwrap();
        place.kind = kind;
        place.mode = mode;
        place.git = GIT.into();
        place.web = match web {
            Some(web) => Some(web.into()),
            None => None,
        };
        let mut value = panel();
        value.pull = None;
        value.direct = true;
        value.head = Some(HEAD);
        value.checks = Some(forge::HeadChecks { head: HEAD, finish: forge::FinishCheck::Passed, base: Some(BASE) });
        value.compare =
            Some(forge::PanelCompare { base: BASE, files: Box::new([b"src/main.rs".as_slice().into()]), changed: 3 });
        let got = decoded_panel(value, &fixtures::forge_table(&forges));
        assert!(got.direct, "{row}");
        assert_eq!(got.pull, None, "{row}");
        assert_eq!(got.checks, Some(w::HeadChecks { head: HEAD, finish: w::FinishCheck::Passed, base: Some(BASE) }));
        let compare = got.compare.unwrap();
        let expected = if prefix.is_empty() {
            Box::new([])
        } else {
            skein_lib::bytes::concat(&[prefix, b"/acme/shop/compare/", COMMITS])
        };
        assert_eq!(compare.address, expected, "{row}");
        assert_eq!(compare.base, BASE, "{row}");
        assert_eq!(compare.changed, 3, "{row}");
        assert_eq!(compare.files.as_slice(), [Box::from(b"src/main.rs".as_slice())], "{row}");
    }
}

#[test]
fn a_panels_pull_address_uses_its_configured_forge_kind_and_base() {
    use crate::settings::Kind;
    for (row, kind, git, web, number, expected) in [
        (
            "github",
            Kind::GitHub,
            b"https://git.example".as_slice(),
            Some(b"https://github.example".as_slice()),
            1,
            b"https://github.example/acme/shop/pull/123".as_slice(),
        ),
        (
            "github trailing slash",
            Kind::GitHub,
            b"https://git.example".as_slice(),
            Some(b"https://github.example/".as_slice()),
            1,
            b"https://github.example/acme/shop/pull/123".as_slice(),
        ),
        (
            "forgejo",
            Kind::Forgejo,
            b"https://forge.example/base".as_slice(),
            None,
            1,
            b"https://forge.example/base/acme/shop/pulls/123".as_slice(),
        ),
        (
            "forgejo trailing slash",
            Kind::Forgejo,
            b"https://forge.example/base/".as_slice(),
            None,
            1,
            b"https://forge.example/base/acme/shop/pulls/123".as_slice(),
        ),
        ("no web", Kind::GitHub, b"".as_slice(), None, 1, b"".as_slice()),
        ("no git", Kind::Forgejo, b"".as_slice(), None, 1, b"".as_slice()),
        ("another forge", Kind::Forgejo, b"https://other.example".as_slice(), None, 2, b"".as_slice()),
    ] {
        let mut forges = fixtures::forges();
        let forge = forges.get_mut(0).unwrap();
        forge.kind = kind;
        forge.number = number;
        forge.git = git.into();
        forge.web = match web {
            Some(web) => Some(web.into()),
            None => None,
        };
        let got = decoded_panel(panel(), &fixtures::forge_table(&forges)).pull.unwrap();
        assert_eq!(got.number, 123, "{row}");
        assert_eq!(got.address.as_ref(), expected, "{row}");
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "the test spells out the expected address")]
fn a_panels_pull_address_past_its_bound_is_left_out_and_the_panel_still_delivered() {
    use crate::settings::Kind;
    let web = b"https://forge.example".as_slice();
    let owner = core::iter::repeat_n(b'o', 1024).collect::<Box<[u8]>>();
    for (kind, route) in [(Kind::GitHub, b"/pull/".as_slice()), (Kind::Forgejo, b"/pulls/".as_slice())] {
        // The longest name whose address, BASE/OWNER/NAME + route + "123", fills
        // ADDRESS_BYTES exactly; one byte more passes the bound.
        let fits = usize::try_from(wire::ADDRESS_BYTES).unwrap() - (web.len() + 1 + owner.len() + 1 + route.len() + 3);
        for (row, length, shown) in [("at the bound", fits, true), ("past the bound", fits + 1, false)] {
            let name = core::iter::repeat_n(b'n', length).collect::<Box<[u8]>>();
            let mut forges = fixtures::forges();
            let forge = forges.get_mut(0).unwrap();
            forge.kind = kind;
            forge.git = web.into();
            forge.web = match kind {
                Kind::GitHub => Some(web.into()),
                Kind::Forgejo => None,
            };
            let mut value = panel();
            value.owner = owner.clone();
            value.name = name.clone();
            let decoded = decoded_panel(value, &fixtures::forge_table(&forges));
            assert_eq!(decoded.owner.as_ref(), &*owner, "{row}");
            assert_eq!(decoded.name.as_ref(), &*name, "{row}");
            let pull = decoded.pull.unwrap();
            assert_eq!(pull.number, 123, "{row}");
            if shown {
                assert_eq!(pull.address.as_ref(), [web, b"/", &owner, b"/", &name, route, b"123"].concat(), "{row}");
            } else {
                assert_eq!(pull.address.as_ref(), b"", "{row}");
            }
        }
    }
}
#[test]
fn a_panel_before_the_first_head_has_no_pull_or_running_delegate() {
    let mut value = panel();
    value.head = None;
    value.pull = None;
    value.runs = None;
    value.hold = None;
    value.step = forge::PanelStep::Producing;
    value.ci = change::Status::Unknown;
    value.gates = Box::new([]);
    let got = decoded_panel(value, &fixtures::forge_table(&fixtures::forges()));
    assert_eq!((got.head, got.pull, got.runs, got.hold), (None, None, None, None));
    assert_eq!(got.step, w::Step::Producing);
    assert_eq!(got.ci, w::Ci::Unknown);
    assert!(got.gates.is_empty());
}

fn requesting() -> w::Requesting {
    w::Requesting { request: w::Request::Adopt(adopt()) }
}

#[test]
fn setup_requests_preserve_the_keyed_envelope_and_forge() {
    let request = w::Requesting {
        request: w::Request::SetUp(w::SetUp {
            forge: w::Making::Kept(w::Kept { forge: 3 }),
            first: w::SetUpFirst::Empty(w::FirstEmpty {
                playground: false,
                sample: false,
                org: b"work".as_slice().into(),
                repository: b"hello".as_slice().into(),
            }),
        }),
    };
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&request)),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Application { reply_to, sign_in, key, digest, request, .. }) = event
    else {
        panic!("setup application")
    };
    assert_eq!(
        (reply_to, sign_in, key, digest, request),
        (
            REPLY,
            3,
            [5; 16],
            [7; 32],
            root::Application::Forge(forge::Ask::SetUp {
                forge: forge::Making::Kept(3),
                first: forge::SetUpFirst::Empty {
                    playground: false,
                    sample: false,
                    org: b"work".as_slice().into(),
                    repository: b"hello".as_slice().into()
                }
            })
        )
    );
}

#[test]
fn forges_watches_name_the_deployment_subject() {
    let watching = w::Watching { watch: w::Watch::Forges };
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        watch_exchange(wire::FORGE, wire::CLIENT_VERSION, wire::watching(&watching)),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Watch { watcher, subject, .. }) = event else { panic!("forges watch") };
    assert_eq!(
        (watcher, subject),
        (
            WATCHER,
            jig_domain_core::documents::Watched::Application {
                scope: people::ApplicationScope::Deployment,
                connector: wire::FORGE,
                subject: Token::new(0),
            }
        )
    );
}

#[test]
fn bases_watches_name_the_deployment_subject() {
    let watching = w::Watching { watch: w::Watch::Bases };
    let event = forge_exchange(watch_exchange(wire::FORGE, wire::CLIENT_VERSION, wire::watching(&watching))).unwrap();
    let root::Event::Party(root::PartyInput::Watch { watcher, sign_in, subject, window }) = event else {
        panic!("bases watch")
    };
    assert_eq!((watcher, sign_in), (WATCHER, 3));
    assert_eq!(
        subject,
        jig_domain_core::documents::Watched::Application {
            scope: people::ApplicationScope::Deployment,
            connector: wire::FORGE,
            subject: Token::new(root::BASES_SUBJECT),
        }
    );
    assert_eq!(window, jig_domain_core::documents::Window { rows: 2, after: None });
}

#[test]
fn bases_deliveries_encode_an_empty_forge_document() {
    let request = root::PartyRequest::Deliver(root::Delivery::Bases { watcher: WATCHER, rows: Box::default() });
    let Some(kit::Event::Application(kit::FromApplication::Delivery { watcher, family, record })) =
        crate::clients::translation::to_component(request)
    else {
        panic!("bases delivery")
    };
    assert_eq!((watcher, family), (WATCHER, wire::FORGE));
    let document = wire::decode_bases(&record, &w::CEILINGS).unwrap();
    assert_eq!(document, w::Bases { bases: List::with_capacity(0), cut: false });
}

fn base_row(worker: u32) -> root::BaseRow {
    root::BaseRow {
        worker,
        repository: b"org/repo".as_slice().into(),
        head: Some([u8::try_from(worker % 256).expect("a byte"); 32]),
        failure: if worker % 2 == 0 {
            Some(forge::WarmFailure {
                head: [9; 32],
                at: skein_lib::Time::from_nanos(4_000),
                words: b"exited 3".as_slice().into(),
            })
        } else {
            None
        },
    }
}

#[test]
fn bases_encode_each_row_with_its_failure() {
    let rows = [base_row(1), base_row(2)];
    let record = family::bases(&rows, &w::CEILINGS).expect("encoded bases");
    let document = wire::decode_bases(&record, &w::CEILINGS).unwrap();
    assert!(!document.cut);
    let [first, second] = document.bases.as_slice() else { panic!("two rows") };
    assert_eq!(
        (first.worker, first.repository.as_ref(), first.head, first.failure.as_ref()),
        (1, b"org/repo".as_slice(), Some([1; 32]), None)
    );
    assert_eq!(second.head, Some([2; 32]));
    let failure = second.failure.as_ref().expect("worker 2's failure");
    assert_eq!((failure.head, failure.at, failure.words.as_ref()), ([9; 32], 4_000, b"exited 3".as_slice()));
}

#[test]
fn bases_past_the_ceiling_serve_the_first_rows_and_say_so() {
    let room = w::CEILINGS.bases_bases;
    let mut rows = List::with_capacity(room + 1);
    for worker in 1..=room + 1 {
        rows.push(base_row(worker)).expect("room for every row");
    }
    let rows = rows.into_boxed();
    let record = family::bases(&rows, &w::CEILINGS).expect("encoded bases");
    let document = wire::decode_bases(&record, &w::CEILINGS).unwrap();
    assert_eq!(room, 1_024);
    assert_eq!(document.bases.len(), 1_024);
    let Some(last) = document.bases.as_slice().last() else { panic!("the last served row") };
    assert_eq!(last.worker, room);
    assert!(document.cut);
    let record = family::bases(&rows[..1_024], &w::CEILINGS).expect("encoded bases");
    assert!(!wire::decode_bases(&record, &w::CEILINGS).unwrap().cut, "the ceiling's own rows are not cut");
}

#[test]
fn setup_outcomes_use_the_family_answer_including_unknown() {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    for (outcome, expected) in [
        (None, w::Outcome::Unknown),
        (Some(forge::SetUpAnswer::SettingUp), w::Outcome::SettingUp),
        (
            Some(forge::SetUpAnswer::Refused(forge::SetUpRefusal::NotOffered)),
            w::Outcome::SetUpRefused(w::SetUpRefused { why: w::SetUpRefusal::NotOffered }),
        ),
        (
            Some(forge::SetUpAnswer::Refused(forge::SetUpRefusal::NotUnderTheBox)),
            w::Outcome::SetUpRefused(w::SetUpRefused { why: w::SetUpRefusal::NotUnderTheBox }),
        ),
        (
            Some(forge::SetUpAnswer::Refused(forge::SetUpRefusal::Busy)),
            w::Outcome::SetUpRefused(w::SetUpRefused { why: w::SetUpRefusal::Busy }),
        ),
    ] {
        let outcome = match outcome {
            Some(outcome) => Some(temper_engine_domain::ApplicationAnswer::SetUp(outcome)),
            None => None,
        };
        let bytes = family::answer(outcome, &w::CEILINGS, &jig).unwrap();
        assert_eq!(w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome, expected);
    }
}
fn forge_row(
    number: u16,
    kind: forge::Kind,
    mode: forge::Mode,
    connection: forge::Connection,
    offer: forge::Offer,
) -> forge::Row {
    forge::Row {
        catching_up: None,
        starts_with: forge::StartsWith::Repository,
        makings: Box::new([]),
        host: b"git.example:3000".as_slice().into(),
        number,
        kind,
        mode,
        connection,
        failed: None,
        fetched: None,
        offer,
        first: None,
        installation_revision: 0,
        installations: Box::new([]),
        ended: None,
        app: None,
        web: None,
        repositories: Box::new([]),
        owned: None,
        admin: false,
        read_only: false,
        ended_stop: None,
    }
}
fn configured_forge_rows() -> forge::Forges {
    forge::Forges {
        full: Box::new([]),
        rows: Box::new([
            forge::Row {
                catching_up: None,
                starts_with: forge::StartsWith::Repository,
                makings: Box::new([]),
                host: b"git.example:3000".as_slice().into(),
                number: 1,
                kind: forge::Kind::Forgejo,
                mode: forge::Mode::Owned,
                connection: forge::Connection::SettingUp { step: Some(forge::SetUpStep::Prepare) },
                failed: None,
                fetched: None,
                offer: forge::Offer::Offered,
                first: None,
                installation_revision: 0,
                installations: Box::new([]),
                ended: None,
                app: None,
                web: None,
                repositories: Box::new([]),
                owned: Some(forge::Owned {
                    forgejo: b"17.0.0".as_slice().into(),
                    runner: Some(b"13.2.0".as_slice().into()),
                    password: b"/fake/forge/person_password".as_slice().into(),
                }),
                admin: false,
                read_only: false,
                ended_stop: None,
            },
            forge_row(
                2,
                forge::Kind::GitHub,
                forge::Mode::Connected,
                forge::Connection::NotConnected,
                forge::Offer::NotOffered,
            ),
            forge_row(
                3,
                forge::Kind::Forgejo,
                forge::Mode::Managed,
                forge::Connection::NotSetUp,
                forge::Offer::NotUnderTheBox,
            ),
            forge_row(
                4,
                forge::Kind::Forgejo,
                forge::Mode::Fake,
                forge::Connection::Connecting,
                forge::Offer::NotOffered,
            ),
        ]),
    }
}
#[test]
fn a_row_s_fetched_reaches_the_wire() {
    const OWNED: u16 = 1;
    for (binary, expected_binary, total) in [
        (forge::SetUpBinary::Forgejo, w::SetUpBinary::Forgejo, Some(100)),
        (forge::SetUpBinary::Runner, w::SetUpBinary::Runner, None),
        (forge::SetUpBinary::Forgejo, w::SetUpBinary::Forgejo, None),
        (forge::SetUpBinary::Runner, w::SetUpBinary::Runner, Some(100)),
    ] {
        let mut row = forge_row(
            OWNED,
            forge::Kind::Forgejo,
            forge::Mode::Owned,
            forge::Connection::SettingUp { step: Some(forge::SetUpStep::Fetch) },
            forge::Offer::Offered,
        );
        row.fetched = Some(forge::SetUpFetched { binary, done: 10, total });
        let bytes = family::forges(forge::Forges { full: Box::new([]), rows: Box::new([row]) }, false, 0, &w::CEILINGS)
            .unwrap();
        let rows = wire::decode_forges(&bytes, &w::CEILINGS).unwrap();
        let w::Connection::SettingUp(setup) = &rows.forges.get(0).unwrap().connection else { panic!("setting up") };
        assert_eq!(&setup.step, &Some(w::SetUpStep::Fetch));
        assert_eq!(&setup.fetched, &Some(w::SetUpFetched { binary: expected_binary, done: 10, total }));
    }
}

#[test]
fn forges_encode_the_domains_rows_without_settings() {
    let value = configured_forge_rows();
    for (failed, expected) in [
        (None, None),
        (Some(forge::FailedStep::Fetch), Some(w::FailedStep::Fetch)),
        (Some(forge::FailedStep::Prepare), Some(w::FailedStep::Prepare)),
        (Some(forge::FailedStep::Run), Some(w::FailedStep::Run)),
        (Some(forge::FailedStep::Connect), Some(w::FailedStep::Connect)),
    ] {
        let mut failure = value.clone();
        failure.rows[0].connection = forge::Connection::SetUpFailed { why: b"stopped".as_slice().into() };
        failure.rows[0].failed = failed;
        let bytes = family::forges(failure, false, 0, &w::CEILINGS).unwrap();
        let rows = wire::decode_forges(&bytes, &w::CEILINGS).unwrap().forges;
        let w::Connection::SetUpFailed(failure) = &rows.get(0).unwrap().connection else { panic!("setup failure") };
        assert_eq!(&failure.at, &expected);
        assert_eq!(failure.why.as_ref(), b"stopped");
    }
    let bytes = family::forges(value, false, 0, &w::CEILINGS).unwrap();
    let rows = temper_client_protocol_wire::decode_forges(&bytes, &w::CEILINGS).unwrap().forges;
    let expected = [
        (
            1,
            w::Kind::Forgejo,
            w::Mode::Owned,
            w::Connection::SettingUp(w::SettingUp { step: Some(w::SetUpStep::Prepare), fetched: None }),
            w::Offer::Offered,
        ),
        (2, w::Kind::Github, w::Mode::Connected, w::Connection::NotConnected, w::Offer::NotOffered),
        (3, w::Kind::Forgejo, w::Mode::Managed, w::Connection::NotSetUp, w::Offer::NotUnderTheBox),
        (4, w::Kind::Forgejo, w::Mode::Fake, w::Connection::Connecting, w::Offer::NotOffered),
    ];
    assert_eq!(rows.len(), u32::try_from(expected.len()).unwrap());
    for (row, (number, kind, mode, connection, offer)) in rows.into_iter().zip(expected) {
        assert_eq!(row, &expected_forge_row(number, kind, mode, connection, offer));
    }
}

fn expected_forge_row(
    number: u16,
    kind: w::Kind,
    mode: w::Mode,
    connection: w::Connection,
    offer: w::Offer,
) -> w::ForgeRow {
    w::ForgeRow {
        installation_revision: 0,
        catching_up: None,
        starts_with: w::StartsWith::Repository,
        makings: List::with_capacity(0),
        host: b"git.example:3000".as_slice().into(),
        number,
        kind,
        mode,
        connection,
        offer,
        first: None,
        installations: List::with_capacity(0),
        ended: None,
        app: None,
        web: None,
        repositories: List::with_capacity(0),
        owned: if number == 1 {
            Some(w::OwnedForge {
                forgejo: b"17.0.0".as_slice().into(),
                runner: Some(b"13.2.0".as_slice().into()),
                password: b"/fake/forge/person_password".as_slice().into(),
            })
        } else {
            None
        },
        admin: false,
        read_only: false,
        ended_stop: None,
    }
}

#[test]
fn an_exceeded_hold_refusal_keeps_each_bound_and_its_configured_value() {
    use jig_client_protocol_wire as j;
    for (bound, expected) in [
        (people::Bound::Reasoning, j::Bound::Reasoning),
        (people::Bound::Metadata, j::Bound::Metadata),
        (people::Bound::Items, j::Bound::Items),
        (people::Bound::Answer, j::Bound::Answer),
        (people::Bound::Tools, j::Bound::Tools),
        (people::Bound::HistoryItems, j::Bound::HistoryItems),
        (people::Bound::History, j::Bound::History),
        (people::Bound::Window, j::Bound::Window),
        (people::Bound::Output, j::Bound::Output),
    ] {
        let bytes = refusal_bytes(people::Refusal::Moved {
            now: people::Moved::Hold {
                revision: 7,
                reason: people::HoldReason::Exceeded(people::Exceeded { bound, value: u64::MAX }),
            },
        });
        let mut reader = Reader::new(&bytes);
        let j::Refusal::Moved(moved) = j::Refusal::decode(&j::CEILINGS, &mut reader).expect("jig refusal") else {
            panic!("moved")
        };
        let j::Moved::Hold(hold) = &moved.what else { panic!("hold") };
        let Some(j::CurrentHold::Reason(reason)) = &hold.reason else { panic!("hold reason") };
        let j::HoldCategory::Exceeded(exceeded) = &reason.value else { panic!("exceeded") };
        assert_eq!((&exceeded.bound), &expected);
        assert_eq!(exceeded.value, u64::MAX);
        assert_eq!(moved.now.value, 7);
        assert!(reader.is_empty());
    }
}

#[test]
fn setup_and_first_repository_states_translate_without_losing_fields() {
    let record = w::Requesting {
        request: w::Request::SetUp(w::SetUp {
            forge: w::Making::Kept(w::Kept { forge: 3 }),
            first: w::SetUpFirst::Empty(w::FirstEmpty {
                playground: false,
                sample: true,
                org: b"team".as_slice().into(),
                repository: b"widget".as_slice().into(),
            }),
        }),
    };
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&record)),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Application { request, .. }) = event else { panic!("application") };
    assert_eq!(
        request,
        root::Application::Forge(forge::Ask::SetUp {
            forge: forge::Making::Kept(3),
            first: forge::SetUpFirst::Empty {
                playground: false,
                sample: true,
                org: b"team".as_slice().into(),
                repository: b"widget".as_slice().into()
            }
        })
    );
    for state in [
        forge::FirstState::Making,
        forge::FirstState::Made { id: 42 },
        forge::FirstState::Failed { step: forge::CreateStep::Admin },
        forge::FirstState::Failed { step: forge::CreateStep::Org },
        forge::FirstState::Failed { step: forge::CreateStep::Repository },
        forge::FirstState::Failed { step: forge::CreateStep::File },
    ] {
        let first = forge::First {
            playground: false,
            sample: true,
            org: b"team".as_slice().into(),
            repository: b"widget".as_slice().into(),
            state,
            label: Box::from(b"temper-host".as_slice()),
        };
        let mut row = forge_row(
            3,
            forge::Kind::Forgejo,
            forge::Mode::Owned,
            forge::Connection::Connecting,
            forge::Offer::NotOffered,
        );
        row.first = Some(first);
        let value = forge::Forges { full: Box::new([]), rows: Box::new([row]) };
        let bytes = family::forges(value, false, 0, &w::CEILINGS).unwrap();
        let rows = wire::decode_forges(&bytes, &w::CEILINGS).unwrap().forges;
        let first = rows.get(0).unwrap().first.as_ref().unwrap();
        assert_eq!((first.org.as_ref(), first.repository.as_ref()), (b"team".as_slice(), b"widget".as_slice()));
        assert!(first.sample);
        match (state, &first.state) {
            (forge::FirstState::Making, w::FirstState::Making) => {}
            (forge::FirstState::Made { id }, w::FirstState::Made(value)) => assert_eq!(id, value.id),
            (forge::FirstState::Failed { step }, w::FirstState::Failed(value)) => assert_eq!(
                &value.step,
                &match step {
                    forge::CreateStep::Admin => w::CreateStep::Admin,
                    forge::CreateStep::Org => w::CreateStep::Org,
                    forge::CreateStep::Repository => w::CreateStep::Repository,
                    forge::CreateStep::File => w::CreateStep::File,
                }
            ),
            _ => panic!("first state changed"),
        }
    }
}
#[test]
fn invalid_setup_refusals_translate_to_the_wire() {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    let bytes = family::answer(
        Some(temper_engine_domain::ApplicationAnswer::SetUp(forge::SetUpAnswer::Refused(forge::SetUpRefusal::Invalid))),
        &w::CEILINGS,
        &jig,
    )
    .unwrap();
    let w::Outcome::SetUpRefused(value) = w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome
    else {
        panic!("refusal")
    };
    assert_eq!(&value.why, &w::SetUpRefusal::Invalid);
}

#[test]
fn playground_start_outcomes_encode_every_failure_and_unknown() {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    let group = w::GroupFailed { why: b"prepare 1 exited 1".as_slice().into() };
    for (answer, expected) in [
        (None, w::Outcome::Unknown),
        (Some(forge::StartAnswer::Running), w::Outcome::Running),
        (
            Some(forge::StartAnswer::NotOffered),
            w::Outcome::StartRefused(w::StartRefused { why: w::StartRefusal::NotOffered }),
        ),
        (
            Some(forge::StartAnswer::Failed(forge::StartFailure::Account)),
            w::Outcome::StartFailed(w::StartFailed { why: w::StartFailure::Account }),
        ),
        (
            Some(forge::StartAnswer::Failed(forge::StartFailure::Adoption)),
            w::Outcome::StartFailed(w::StartFailed { why: w::StartFailure::Adoption }),
        ),
        (
            Some(forge::StartAnswer::Failed(forge::StartFailure::NotConnected)),
            w::Outcome::StartFailed(w::StartFailed { why: w::StartFailure::NotConnected }),
        ),
        (
            Some(forge::StartAnswer::Failed(forge::StartFailure::Group {
                why: b"prepare 1 exited 1".as_slice().into(),
            })),
            w::Outcome::StartFailed(w::StartFailed { why: w::StartFailure::Group(group) }),
        ),
    ] {
        let (first, playground) = match answer {
            Some(answer) => (
                Some(root::ApplicationAnswer::StartPlayground(answer.clone())),
                Some(root::ApplicationAnswer::StartPlayground(answer)),
            ),
            None => (None, None),
        };
        for answer in [first, playground] {
            let bytes = family::answer(answer, &w::CEILINGS, &jig).unwrap();
            assert_eq!(w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome, expected);
        }
    }
}

#[test]
fn install_and_manifest_paths_are_bounded_visible_paths_on_this_listener() {
    let mut at_bound = [b'a'; 512];
    at_bound[0] = b'/';
    let mut past_bound = [b'a'; 513];
    past_bound[0] = b'/';
    for (name, path, accepted) in [
        ("bound", at_bound.as_slice(), true),
        ("past bound", past_bound.as_slice(), false),
        ("empty", b"".as_slice(), false),
        ("root", b"/", true),
        ("authority", b"//x", false),
        ("backslash", b"/\\x", false),
        ("space", b"/a b", false),
        ("scheme", b"http://x", false),
        ("control", b"/a\n", false),
        ("non ASCII", b"/\x80", false),
        ("delete", b"/\x7f", false),
        ("connect", b"/accounts/connect?provider=1&way=sign-in&source=7", true),
        ("welcome", b"/welcome?at=ready", true),
        ("path colon", b"/a:b?c=d#e", true),
        ("path scheme", b"/https://x", true),
        ("forges", b"/forges?x=1&y=2", true),
    ] {
        assert_eq!(family::return_path(path), accepted, "{name}");
        // Oversized values cannot pass the wire's own bound; all other rows also cross decode.
        if path.len() <= 512 {
            for request in [
                w::Request::Install(w::Install { forge: 1, back: Some(path.into()) }),
                w::Request::Connect(w::Connect {
                    forge: w::Making::Kept(w::Kept { forge: 1 }),
                    how: w::How::GithubManifest(w::GitHubManifest { back: Some(path.into()) }),
                }),
            ] {
                let request = w::Requesting { request };
                let result = family::to_root(
                    &jig_protocol_config::Directories::working(),
                    exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&request)),
                    &fixtures::forge_table(&[]),
                    None,
                    &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
                    None,
                    &w::CEILINGS,
                );
                if accepted {
                    let root::Event::Party(root::PartyInput::Application { request, .. }) = result.unwrap() else {
                        panic!("{name}: application")
                    };
                    let actual = match request {
                        root::Application::Checkpoint
                        | root::Application::StartWork(_)
                        | root::Application::StartChat(_)
                        | root::Application::StartTour { .. }
                        | root::Application::MoveWork { .. }
                        | root::Application::WriteWays(_)
                        | root::Application::Attend(_)
                        | root::Application::AcceptOffer(_)
                        | root::Application::Tier(_)
                        | root::Application::Follow { .. }
                        | root::Application::Try { .. }
                        | root::Application::Dismiss { .. }
                        | root::Application::Looked { .. }
                        | root::Application::SetDial { .. }
                        | root::Application::AddDevice(_)
                        | root::Application::LinkAccount(_)
                        | root::Application::RemoveDevice { .. }
                        | root::Application::Overturn { .. }
                        | root::Application::FileFinding(_)
                        | root::Application::HandFinding(_)
                        | root::Application::AnswerFinding(_)
                        | root::Application::TriageFinding(_) => {
                            panic!("manifest or install")
                        }
                        root::Application::Forge(ask) => {
                            let (forge::Ask::Install { forge, back: Some(back) }
                            | forge::Ask::Connect {
                                forge: forge::Making::Kept(forge),
                                how: forge::How::GitHubManifest { back: Some(back) },
                            }) = ask
                            else {
                                panic!("{name}: install")
                            };
                            assert_eq!(forge, 1, "{name}");
                            back
                        }
                    };
                    assert_eq!(actual.as_ref(), path, "{name}");
                } else {
                    let kit::Event::Application(kit::FromApplication::Undecodable { to }) = *result.unwrap_err() else {
                        panic!("{name}: undecodable")
                    };
                    assert_eq!(to, REPLY, "{name}");
                }
            }
        }
    }
}

#[test]
fn install_without_a_back_is_admitted() {
    let request = w::Requesting { request: w::Request::Install(w::Install { forge: 1, back: None }) };
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&request)),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Application {
        request: root::Application::Forge(forge::Ask::Install { forge: 1, back: None }),
        ..
    }) = event
    else {
        panic!("install without back")
    };
}

#[test]
fn installations_and_the_last_connect_end_encode_unchanged() {
    let bytes = family::forges(
        forge::Forges {
            full: Box::new([]),
            rows: Box::new([forge::Row {
                catching_up: None,
                starts_with: forge::StartsWith::Repository,
                makings: Box::new([]),
                host: b"git.example:3000".as_slice().into(),
                number: 1,
                kind: forge::Kind::GitHub,
                mode: forge::Mode::Connected,
                connection: forge::Connection::NotConnected,
                failed: None,
                fetched: None,
                offer: forge::Offer::NotOffered,
                first: None,
                installation_revision: 0,
                installations: Box::new([
                    (
                        11,
                        forge::Installation {
                            account: Some((111, Box::from(b"acme".as_slice()))),
                            suspended: true,
                            stray: false,
                        },
                    ),
                    (22, forge::Installation { account: None, suspended: false, stray: true }),
                ]),
                ended: Some(Box::from(b"the pasted value changed".as_slice())),
                app: None,
                web: None,
                repositories: Box::new([]),
                owned: None,
                admin: true,
                read_only: false,
                ended_stop: Some(forge::AdminStop::Refused { status: 403, stage: forge::SetupStage::Token }),
            }]),
        },
        false,
        0,
        &w::CEILINGS,
    )
    .unwrap();
    let rows = wire::decode_forges(&bytes, &w::CEILINGS).unwrap().forges;
    let row = rows.get(0).unwrap();
    assert!(row.admin);
    assert_eq!(
        &row.ended_stop,
        &Some(w::AdminStop::Refused(w::AdminRefused { status: 403, stage: w::SetupStage::Token }))
    );
    let installation = row.installations.get(0).unwrap();
    assert_eq!((installation.id, installation.suspended, installation.stray), (11, true, false));
    let account = installation.account.as_ref().unwrap();
    assert_eq!((account.id, account.login.as_ref()), (111, b"acme".as_slice()));
    let installation = row.installations.get(1).unwrap();
    assert_eq!(
        (installation.id, &installation.account, installation.suspended, installation.stray),
        (22, &None, false, true)
    );
    assert_eq!(row.ended.as_ref().unwrap().why.as_ref(), b"the pasted value changed");
}

#[test]
fn embedded_client_refusals_keep_their_bytes_at_current_client_version() {
    // Embedded jig refusal tags keep their bytes at this forge family version.
    let mut after = skein_lib::Writer::new(1);
    jig_client_protocol_wire::Refusal::Unknown.write(&jig_client_protocol_wire::CEILINGS, &mut after).unwrap();
    assert_eq!(after.finish().as_ref(), &[9]);
}

#[test]
fn owned_details_fit_their_bounds_and_an_overlong_field_drops_only_the_details() {
    for (forgejo, runner, password, kept) in [
        (64, Some(64), 512, true),
        (64, None, 512, true),
        (65, Some(64), 512, false),
        (64, Some(65), 512, false),
        (64, Some(64), 513, false),
    ] {
        let value = forge::Forges {
            full: Box::new([]),
            rows: Box::new([forge::Row {
                catching_up: None,
                starts_with: forge::StartsWith::Repository,
                makings: Box::new([]),
                host: b"git.example:3000".as_slice().into(),
                number: 1,
                kind: forge::Kind::Forgejo,
                mode: forge::Mode::Owned,
                connection: forge::Connection::Connecting,
                failed: None,
                fetched: None,
                offer: forge::Offer::NotOffered,
                first: None,
                installation_revision: 0,
                installations: Box::new([]),
                ended: None,
                app: None,
                web: None,
                repositories: Box::new([]),
                owned: Some(forge::Owned {
                    forgejo: Box::from(&[b'v'; 65][..forgejo]),
                    runner: match runner {
                        Some(len) => Some(Box::from(&[b'r'; 65][..len])),
                        None => None,
                    },
                    password: Box::from(&[b'/'; 513][..password]),
                }),
                admin: false,
                read_only: false,
                ended_stop: None,
            }]),
        };
        let bytes = family::forges(value, false, 0, &w::CEILINGS).expect("the row is still available");
        let rows = temper_client_protocol_wire::decode_forges(&bytes, &w::CEILINGS).unwrap();
        assert_eq!(rows.forges.len(), 1);
        let owned = &rows.forges.as_slice()[0].owned;
        assert_eq!(owned.is_some(), kept);
        if let Some(owned) = owned {
            assert_eq!(owned.forgejo.len(), forgejo);
            assert_eq!(
                match &owned.runner {
                    Some(runner) => Some(runner.len()),
                    None => None,
                },
                runner
            );
            assert_eq!(owned.password.len(), password);
        }
    }
}

#[test]
fn accept_decodes_only_a_nonzero_installation_and_keeps_its_id() {
    for installation in [0, 22, u64::MAX] {
        let request = w::Requesting { request: w::Request::Accept(w::Accept { forge: 1, installation }) };
        let result = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&request)),
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        );
        if installation == 0 {
            assert!(result.is_err());
        } else {
            let root::Event::Party(root::PartyInput::Application {
                request: root::Application::Forge(forge::Ask::Accept { forge: 1, installation: id }),
                ..
            }) = result.unwrap()
            else {
                panic!("accept")
            };
            assert_eq!(id.get(), installation);
        }
    }
}
#[test]
fn accept_answers_use_the_appended_success_and_existing_refusals() {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    for (answer, expected) in [
        (
            forge::AcceptAnswer::Accepted { installation: 22 },
            w::Outcome::Accepted(w::AcceptedInstallation { installation: 22 }),
        ),
        (
            forge::AcceptAnswer::Refused(forge::ForgeRefusal::Role),
            w::Outcome::ConnectRefused(w::ConnectRefused { why: w::ForgeRefusal::Role }),
        ),
        (
            forge::AcceptAnswer::ForgeRefused(forge::AdoptionRefusal::NotFound),
            w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::NotFound }),
        ),
    ] {
        let bytes = family::answer(Some(root::ApplicationAnswer::Accept(answer)), &w::CEILINGS, &jig).unwrap();
        assert_eq!(w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome, expected);
    }
}

#[test]
fn a_fake_forges_panel_has_no_address_and_real_forgejos_keep_theirs() {
    for mode in [forge::Mode::Fake, forge::Mode::Owned, forge::Mode::Connected] {
        let mut forges = configured(b"http://forge.example");
        forges[0].mode = mode;
        let got = decoded_panel(panel(), &fixtures::forge_table(&forges)).pull.unwrap();
        assert_eq!(
            got.address.as_ref(),
            if mode == forge::Mode::Fake {
                b"".as_slice()
            } else {
                b"http://forge.example/acme/shop/pulls/123".as_slice()
            }
        );
    }
}

fn landing_view() -> forge::LandingView {
    forge::LandingView {
        read_hold: None,
        waits: Some(forge::LandingWait {
            on: forge::LandingWaitFor::Run,
            change: Some(51),
            gate: Some(b"tests".as_slice().into()),
            run: Some(412),
            landing: None,
            since: Some(skein_lib::Wall::from_nanos(30)),
            bound: Some(jig_domain_core::Bound::At {
                at: skein_lib::Wall::from_nanos(50),
                then: jig_domain_core::AtBound::Hold,
            }),
        }),
        probe: None,
        train: Some(forge::LandingTrain {
            repository: skein_forge::api::Repository { forge: 1, repository: 9 },
            owner: b"acme".as_slice().into(),
            name: b"shop".as_slice().into(),
            branch: b"main".as_slice().into(),
        }),
        round: forge::LandingRound {
            pull: Some(7),
            combined: Some(forge::LandingCombine::Squash),
            ..forge::LandingRound::new(b"temper/61/2".as_slice().into())
        },
        step: forge::LandingStep::Judging,
        task: 61,
        project: 7,
        phase: forge::LandingPhase::Proving,
        preparation: 2,
        stale_proofs: 3,
        turn: Some(62),
        members: Box::new([forge::LandingMember {
            settled: None,
            head: Some([1; 32]),
            left: Some(forge::LandingLeave::Refused { gate: 4 }),
            judgement: Some(forge::PrefixJudgement {
                prefix: [3; 32],
                verdict: change::Status::Failed,
                gates: Box::new([forge::PanelGate {
                    number: 4,
                    kind: change::GateKind::Agent,
                    blocking: true,
                    verdict: change::Status::Failed,
                }]),
            }),
            change: CHANGE_TASK,
            forge: 1,
            owner: Box::from(b"acme".as_slice()),
            name: Box::from(b"shop".as_slice()),
            branch: Box::from(b"temper/51".as_slice()),
            landing: Box::from(b"main".as_slice()),
            pull: Some(123),
            base: Some([2; 32]),
            candidate: Some([3; 32]),
            landed: None,

            gates: Box::new([forge::LandingGate {
                name: Box::from(b"gate".as_slice()),
                blocking: true,
                key: Some([4; 32]),
                faults: 1,
                proof: forge::GateProof::Passed(forge::ReceiptRun {
                    id: 7,
                    number: 3,
                    url: Box::from(b"https://forge.example/run/7".as_slice()),
                }),
            }]),
        }]),
    }
}
#[test]
fn a_landing_family_document_keeps_its_members_settlement() {
    let mut value = landing_view();
    value.members[0].left = None;
    value.members[0].settled = Some(forge::preparation::Settlement {
        earlier: true,
        count: 3,
        files: Box::new([Box::from(b"one".as_slice()), Box::from(b"two".as_slice())]),
        cut: true,
    });
    let bytes = family::document(forge::Document::Landing(value), &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
    let got = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
    let settled = got.members.get(0).unwrap().settled.as_ref().unwrap();
    assert_eq!((settled.count, settled.cut), (3, true));
    assert_eq!(settled.files.as_slice(), [Box::from(b"one".as_slice()), Box::from(b"two".as_slice())]);
}

#[test]
fn a_first_round_search_uses_its_members_base_at_boundary_zero() {
    let mut value = landing_view();
    value.step = forge::LandingStep::Probing;
    value.round.upstream = None;
    value.round.search = Some(forge::LandingSearch { tests: forge::LandingSearchTests::Whole, green: 0, red: 1 });
    value.members[0].base = Some([0x22; 32]);
    value.members[0].candidate = Some([0x33; 32]);
    value.members[0].left = None;
    let bytes = family::document(forge::Document::Landing(value), &fixtures::forge_table(&[]), &w::CEILINGS)
        .expect("the original round's search has a base");
    let got = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
    let search = got.round.as_ref().unwrap().search.as_ref().unwrap();
    assert_eq!((search.green.member, &search.green.prefix), (0, &[0x22; 32]));
    assert_eq!((search.red.member, &search.red.prefix), (1, &[0x33; 32]));
}

#[test]
fn a_later_search_keeps_its_base_after_a_prior_turn_and_a_cut() {
    for cleared in [false, true] {
        let mut value = landing_view();
        value.step = forge::LandingStep::Probing;
        value.round.upstream = None;
        value.round.search = Some(forge::LandingSearch { tests: forge::LandingSearchTests::Whole, green: 0, red: 2 });
        let mut red = value.members[0].clone();
        red.change = 52;
        red.base = if cleared { None } else { Some([0x22; 32]) };
        red.candidate = if cleared { None } else { Some([0x33; 32]) };
        red.left = if cleared {
            Some(forge::LandingLeave::Blamed { gate: 0, run: 7, red: [0x33; 32], green: [0x22; 32] })
        } else {
            None
        };
        let mut above = red.clone();
        above.change = 53;
        above.base = Some([0x22; 32]);
        above.candidate = Some([0x44; 32]);
        above.left = None;
        value.members[0].landed = Some([0x11; 32]);
        value.members[0].left = None;
        value.members = Box::new([value.members[0].clone(), red, above]);
        let bytes = family::document(forge::Document::Landing(value), &fixtures::forge_table(&[]), &w::CEILINGS)
            .expect("later search maps");
        let got = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
        let search = got.round.as_ref().unwrap().search.as_ref().unwrap();
        assert_eq!(&search.green.prefix, &[0x22; 32]);
        assert_eq!(&search.red.prefix, &[0x33; 32]);
    }
}

#[test]
fn client_history_projects_a_temper_dir_departure_as_repair() {
    use forge::history::{Departure, Line, What};
    let value = crate::generated::client_wire::history_what_to_record(&What::Departed {
        line: Line::Landing,
        cause: Departure::Landing(forge::LandingLeave::TemperDir { red: [7; 32], green: [2; 32] }),
    })
    .unwrap();
    let w::HistoryWhat::Departed(value) = value else { panic!("history departure") };
    assert_eq!(value.line, w::HistoryLine::Landing);
    assert_eq!(value.cause, w::HistoryDeparture::Repair);
}

#[test]
fn a_searching_landing_encodes_numbered_bounds_probe_and_blame() {
    let mut value = landing_view();
    value.step = forge::LandingStep::Probing;
    value.probe = Some([0x11; 32]);
    value.round.upstream = Some([0x22; 32]);
    value.round.search = Some(forge::LandingSearch { tests: forge::LandingSearchTests::Whole, green: 0, red: 2 });
    let mut red = value.members[0].clone();
    red.change = 52;
    red.candidate = Some([0x33; 32]);
    red.left = None;
    value.members[0].candidate = Some([0x11; 32]);
    value.members[0].left = None;
    value.members = Box::new([value.members[0].clone(), red]);
    let bytes =
        family::document(forge::Document::Landing(value.clone()), &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
    let got = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
    let round = got.round.as_ref().unwrap();
    assert_eq!(&round.step, &w::LandingStep::Probing);
    let search = round.search.as_ref().expect("search in the client panel");
    assert_eq!((search.green.member, &search.green.prefix), (0, &[0x22; 32]));
    assert_eq!((search.red.member, &search.red.prefix), (2, &[0x33; 32]));
    assert_eq!(&search.probe, &Some([0x11; 32]));
    value.step = forge::LandingStep::Proving;
    value.probe = None;
    value.round.search = Some(forge::LandingSearch { tests: forge::LandingSearchTests::Whole, green: 1, red: 2 });
    value.members[1].candidate = None;
    value.members[1].left = Some(forge::LandingLeave::Blamed { gate: 2, run: 7, red: [0x33; 32], green: [0x11; 32] });
    let bytes = family::document(forge::Document::Landing(value), &fixtures::forge_table(&[]), &w::CEILINGS)
        .expect("cut search still maps");
    let got = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
    let search = got.round.as_ref().unwrap().search.as_ref().unwrap();
    assert_eq!((search.green.member, &search.green.prefix), (1, &[0x11; 32]));
    assert_eq!(&search.red.prefix, &[0x33; 32]);
    assert_eq!(&search.probe, &None);
    let Some(w::LandingLeave::Blamed(blamed)) = &got.members.get(1).unwrap().left else { panic!("blamed member") };
    assert_eq!((blamed.gate, blamed.run, &blamed.red, &blamed.green), (2, 7, &[0x33; 32], &[0x11; 32]));
}

#[test]
fn a_search_by_test_encodes_selections_passes_and_the_probe_kind() {
    let mut value = landing_view();
    value.step = forge::LandingStep::ProbingByTest;
    value.probe = Some([0x11; 32]);
    value.round.upstream = Some([0x22; 32]);
    value.members[0].candidate = Some([0x11; 32]);
    value.members[0].left = None;
    let selected = forge::LandingSearchTests::ByTest {
        gates: Box::new([
            forge::SearchSelection {
                gate: 0,
                name: b"unit".as_slice().into(),
                count: 2,
                ids: Box::new([b"crate.a".as_slice().into(), b"crate.b".as_slice().into()]),
            },
            forge::SearchSelection {
                gate: 1,
                name: b"lint".as_slice().into(),
                count: 4,
                ids: Box::new([b"a".as_slice().into(), b"b".as_slice().into(), b"c".as_slice().into()]),
            },
        ]),
        passes: Box::new([
            forge::SearchPass { member: 1, prefix: [0x11; 32], gate: 0, name: b"unit".as_slice().into(), run: 7 },
            forge::SearchPass { member: 1, prefix: [0x11; 32], gate: 1, name: b"lint".as_slice().into(), run: 8 },
        ]),
    };
    value.round.search = Some(forge::LandingSearch { green: 0, red: 1, tests: selected });
    let bytes =
        family::document(forge::Document::Landing(value.clone()), &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
    let got = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
    let round = got.round.as_ref().unwrap();
    assert_eq!(&round.step, &w::LandingStep::ProbingByTest);
    let search = round.search.as_ref().unwrap();
    assert_eq!(&search.probe, &Some([0x11; 32]));
    let w::SearchTests::ByTest(tests) = &search.tests else { panic!("by test") };
    assert_eq!(tests.gates.len(), 2);
    let unit = tests.gates.get(0).unwrap();
    assert_eq!((unit.gate, unit.name.as_ref(), unit.count), (0, b"unit".as_slice(), 2));
    assert_eq!(unit.ids.as_slice(), &[Box::<[u8]>::from(b"crate.a".as_slice()), b"crate.b".as_slice().into()]);
    let lint = tests.gates.get(1).unwrap();
    assert_eq!((lint.gate, lint.name.as_ref(), lint.count), (1, b"lint".as_slice(), 4));
    assert_eq!(
        lint.ids.as_slice(),
        &[Box::<[u8]>::from(b"a".as_slice()), b"b".as_slice().into(), b"c".as_slice().into()]
    );
    let passes = &tests.passes;
    assert_eq!(passes.len(), 2);
    for (gate, name, run) in [(0, b"unit".as_slice(), 7), (1, b"lint".as_slice(), 8)] {
        let pass = passes.get(gate).unwrap();
        assert_eq!(
            (pass.member, &pass.prefix, pass.gate, pass.name.as_ref(), pass.run),
            (1, &[0x11; 32], u16::try_from(gate).unwrap(), name, run)
        );
    }
    for (tests, expected) in [
        (forge::LandingSearchTests::Whole, w::SearchTests::Whole),
        (forge::LandingSearchTests::WholeAgain, w::SearchTests::WholeAgain),
    ] {
        value.round.search.as_mut().unwrap().tests = tests;
        let bytes =
            family::document(forge::Document::Landing(value.clone()), &fixtures::forge_table(&[]), &w::CEILINGS)
                .unwrap();
        let got = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
        assert_eq!(&got.round.as_ref().unwrap().search.as_ref().unwrap().tests, &expected);
    }
}

#[test]
fn read_cleanup_and_stuck_carry_their_reason_as_read_holds() {
    // HeldRead.reason is bounded in the client schema.
    const BOUND: usize = 256;
    const PAST: usize = BOUND + 1;
    const READ: &[u8] = b"read: branch main: no answer";
    const CLEANUP: &[u8] = b"cleanup: close item: forge refused permission; resource org/repo #9";
    const STUCK: &[u8] = b"cannot move: landing 41 holds its train";
    const CASES: &[(forge::LandingHold, &[u8], &[u8])] = &[
        (forge::LandingHold::Read, READ, READ),
        (forge::LandingHold::Cleanup, CLEANUP, CLEANUP),
        (forge::LandingHold::Stuck(forge::LandingStuck::Train { landing: 41 }), STUCK, STUCK),
        (forge::LandingHold::Cleanup, &[b'x'; PAST], &[b'x'; BOUND]),
    ];
    for &(why, words, expected) in CASES {
        let mut view = landing_view();
        view.phase = forge::LandingPhase::Held { was: Box::new(view.phase), why };
        view.read_hold = Some(Box::from(words));
        let bytes =
            family::document(forge::Document::Landing(view), &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
        let got = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
        assert_eq!(
            (got.phase, got.hold),
            (w::LandingPhase::Held, Some(w::LandingHold::Read(w::HeldRead { reason: Box::from(expected) }))),
        );
    }
}

#[test]
fn a_landing_view_encodes_to_its_panel() {
    let mut forges = fixtures::forges();
    forges[0].kind = crate::settings::Kind::Forgejo;
    forges[0].git = Box::from(b"https://git.example".as_slice());
    forges[0].web = Some(Box::from(b"https://forge.example".as_slice()));
    let bytes =
        family::document(forge::Document::Landing(landing_view()), &fixtures::forge_table(&forges), &w::CEILINGS)
            .unwrap();
    let got = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
    let wait = got.waits.as_ref().unwrap();
    assert_eq!(
        (&wait.on, &wait.change, wait.gate.as_deref(), &wait.run, &wait.landing),
        (&w::LandingWaitFor::Run, &Some(51), Some(b"tests".as_slice()), &Some(412), &None)
    );
    assert_eq!(wait.since, Some(30));
    assert_eq!(wait.bound, Some(w::LandingWaitBound::At(w::LandingWaitAt { at: 50, then: w::LandingWaitThen::Hold })));
    assert_eq!(
        (got.task, got.project, &got.phase, got.preparation, got.stale_proofs, &got.turn),
        (61, 7, &w::LandingPhase::Proving, 2, 3, &Some(62))
    );
    let train = got.train.as_ref().unwrap();
    assert_eq!(
        (train.forge, train.repository, train.owner.as_ref(), train.name.as_ref(), train.branch.as_ref()),
        (1, 9, b"acme".as_slice(), b"shop".as_slice(), b"main".as_slice())
    );
    let round = got.round.as_ref().unwrap();
    assert_eq!(
        (round.number, round.branch.as_ref(), &round.combined, &round.step),
        (2, b"temper/61/2".as_slice(), &Some(w::Combined::Squash), &w::LandingStep::Judging)
    );
    assert_eq!(round.pull.as_ref().unwrap().number, 7);
    assert_eq!(round.pull.as_ref().unwrap().address.as_ref(), b"https://git.example/acme/shop/pulls/7");
    let member = got.members.get(0).unwrap();
    assert_eq!(
        (member.change, member.forge, &member.base, &member.candidate, &member.landed),
        (51, 1, &Some([2; 32]), &Some([3; 32]), &None)
    );
    assert_eq!(&member.head, &Some([1; 32]));
    let w::LandingLeave::Refused(refused) = member.left.as_ref().unwrap() else { panic!("refused judgement") };
    assert_eq!(refused.gate, 4);
    let judgement = member.judgement.as_ref().unwrap();
    assert_eq!((&judgement.prefix, &judgement.verdict), (&[3; 32], &w::Ci::Failed));
    assert_eq!(judgement.gates.get(0).unwrap().number, 4);
    assert_eq!(member.owner.as_ref(), b"acme");
    assert_eq!(member.name.as_ref(), b"shop");
    assert_eq!(member.branch.as_ref(), b"temper/51");
    assert_eq!(member.landing.as_ref(), b"main");
    assert_eq!(member.pull.as_ref().unwrap().address.as_ref(), b"https://git.example/acme/shop/pulls/123");
    let gate = member.gates.get(0).unwrap();
    assert_eq!(&gate.key, &Some([4; 32]));
    assert!(gate.blocking);
    assert_eq!(gate.faults, 1);
    let w::Proof::Passed(run) = &gate.proof else { panic!("receipt") };
    assert_eq!((run.run, run.number, run.address.as_ref()), (7, 3, b"https://forge.example/run/7".as_slice()));
}
#[test]
fn a_landings_view_encodes_to_its_list() {
    let value = forge::LandingsView {
        now: skein_lib::Wall::from_nanos(100),
        turn_since: Some(skein_lib::Wall::from_nanos(40)),
        project: 7,
        turn: Some(61),
        landings: Box::new([forge::LandingLine {
            waits: landing_view().waits,
            step: Some(forge::LandingStep::Turn),
            last_event: Some(skein_lib::Wall::from_nanos(80)),
            train: None,
            task: 61,
            phase: forge::LandingPhase::Turn { at: skein_lib::Wall::EPOCH },
            changes: Box::new([51]),
            repositories: Box::new([Box::from(b"acme/shop".as_slice())]),
            landed: Box::new([[3; 32]]),
        }]),
        refused: Box::new([]),
        refused_more: 0,
    };
    let bytes = family::document(forge::Document::Landings(value), &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
    let got = wire::decode_landings_panel(&bytes, &w::CEILINGS).unwrap();
    assert_eq!((got.project, &got.turn), (7, &Some(61)));
    assert_eq!((got.now, &got.turn_since), (100, &Some(40)));
    assert_eq!(got.landings.len(), 1);
    let row = got.landings.get(0).unwrap();
    assert_eq!((row.task, &row.phase), (61, &w::LandingPhase::Turn));
    assert_eq!(row.waits.as_ref().unwrap().since, Some(30));
    assert_eq!(
        row.waits.as_ref().unwrap().bound,
        Some(w::LandingWaitBound::At(w::LandingWaitAt { at: 50, then: w::LandingWaitThen::Hold }))
    );
    assert_eq!((&row.step, &row.last_event), (&Some(w::LandingStep::Turn), &Some(80)));
    assert_eq!(row.changes.as_slice(), &[51]);
    assert_eq!(row.repositories.as_slice(), &[Box::<[u8]>::from(b"acme/shop".as_slice())]);
    assert_eq!(row.landed.as_slice(), &[[3; 32]]);
}
#[test]
fn the_landings_subject_names_no_task() {
    for project in [0, 7, u32::MAX] {
        for ended in [false, true] {
            let record =
                wire::watching(&w::Watching { watch: w::Watch::Landings(w::LandingsSubject { project, ended }) });
            let got = family::to_root(
                &jig_protocol_config::Directories::working(),
                watch_exchange(wire::FORGE, wire::CLIENT_VERSION, record),
                &fixtures::forge_table(&[]),
                None,
                &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
                None,
                &w::CEILINGS,
            )
            .unwrap();
            let root::Event::Party(root::PartyInput::Watch {
                subject: jig_domain_core::documents::Watched::Application { subject, .. },
                ..
            }) = got
            else {
                panic!("application watch")
            };
            assert_eq!(subject.raw(), (1_u64 << 62_u32) | (u64::from(ended) << 32_u32) | u64::from(project));
            assert!(subject.raw() >= (1_u64 << 62_u32));
        }
    }
    let record = wire::watching(&w::Watching { watch: w::Watch::Landing(w::LandingSubject { task: 61 }) });
    let got = family::to_root(
        &jig_protocol_config::Directories::working(),
        watch_exchange(wire::FORGE, wire::CLIENT_VERSION, record),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Watch { subject, .. }) = got else { panic!("landing watch") };
    assert_eq!(
        subject,
        jig_domain_core::documents::Watched::Application {
            scope: people::ApplicationScope::Project(7),
            connector: wire::FORGE,
            subject: Token::new(61)
        }
    );
    let record = wire::watching(&w::Watching { watch: w::Watch::Landing(w::LandingSubject { task: 0 }) });
    let Err(refused) = family::to_root(
        &jig_protocol_config::Directories::working(),
        watch_exchange(wire::FORGE, wire::CLIENT_VERSION, record),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    ) else {
        panic!("zero landing task is refused")
    };
    let kit::Event::WatchRefused { watcher, why } = *refused else { panic!("unknown watch") };
    assert_eq!((watcher, why), (WATCHER, jig_domain_core::WatchRefusal::Unknown));
}

#[test]
fn forge_removal_and_playground_requests_keep_their_envelopes() {
    for (request, expected) in [
        (
            w::Request::Dismiss(w::Dismiss { what: w::PersonFact::ToBegin(w::ToBegin { project: 2 }) }),
            root::Application::Dismiss { what: forge::PersonFact::ToBegin { project: 2 } },
        ),
        (
            w::Request::Dismiss(w::Dismiss {
                what: w::PersonFact::KeepAsking(w::KeepAsking {
                    project: 2,
                    subject: temper_protocol_reaches::subject_record(temper_protocol_reaches::Subject::Kind(
                        temper_protocol_reaches::Kind::Tests,
                    )),
                    at: 17,
                }),
            }),
            root::Application::Dismiss {
                what: forge::PersonFact::KeepAsking {
                    project: 2,
                    subject: temper_protocol_reaches::Subject::Kind(temper_protocol_reaches::Kind::Tests),
                    at: 17,
                },
            },
        ),
        (
            w::Request::Dismiss(w::Dismiss { what: w::PersonFact::Ways(w::WaysKept { project: 2 }) }),
            root::Application::Dismiss { what: forge::PersonFact::Ways { project: 2 } },
        ),
        (
            w::Request::RemoveForge(w::RemoveForge { forge: 9 }),
            root::Application::Forge(forge::Ask::RemoveForge { forge: 9 }),
        ),
        (w::Request::StartPlayground, root::Application::Forge(forge::Ask::StartPlayground)),
        (w::Request::EndPlayground, root::Application::Forge(forge::Ask::EndPlayground)),
    ] {
        let record = w::Requesting { request };
        let event = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&record)),
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap();
        let root::Event::Party(root::PartyInput::Application {
            reply_to, sign_in, key, digest, scope, request, ..
        }) = event
        else {
            panic!("application request")
        };
        assert_eq!(
            (reply_to, sign_in, key, digest, scope),
            (REPLY, 3, REQUEST_KEY, [7; 32], people::ApplicationScope::Project(7))
        );
        assert_eq!(request, expected);
    }
}
#[test]
fn new_forge_places_reach_both_setup_and_connect_whole() {
    let managed = w::ForgeAsk::Managed(w::ManagedForge {
        git_program: Some(b"bin/git".as_slice().into()),
        host: b"forge.example".as_slice().into(),
        port: 8443,
        tls: Some(b"forge.example".as_slice().into()),
        git: b"https://forge.example/git".as_slice().into(),
        web: Some(b"https://forge.example".as_slice().into()),
    });
    let place = forge::Place {
        api: forge::Address {
            host: b"forge.example".as_slice().into(),
            port: 8443,
            tls: Some(b"forge.example".as_slice().into()),
        },
        git: b"https://forge.example/git".as_slice().into(),
        web: Some(b"https://forge.example".as_slice().into()),
    };
    for (asked, expected) in [
        (w::ForgeAsk::Github, forge::ForgeAsk::GitHub),
        (w::ForgeAsk::Owned, forge::ForgeAsk::Owned),
        (
            {
                let w::ForgeAsk::Managed(value) = managed.clone() else { unreachable!() };
                w::ForgeAsk::Connected(value)
            },
            forge::ForgeAsk::Connected { place: place.clone(), git_program: Some(b"/data/bin/git".as_slice().into()) },
        ),
        (managed, forge::ForgeAsk::Managed { place, git_program: Some(b"/data/bin/git".as_slice().into()) }),
    ] {
        let making = w::Making::New(w::NewForge { forge: asked });
        for (request, expected) in [
            (
                w::Request::SetUp(w::SetUp {
                    forge: making.clone(),
                    first: w::SetUpFirst::Empty(w::FirstEmpty {
                        org: b"work".as_slice().into(),
                        repository: b"hello".as_slice().into(),
                        playground: false,
                        sample: false,
                    }),
                }),
                forge::Ask::SetUp {
                    forge: forge::Making::New(expected.clone()),
                    first: forge::SetUpFirst::Empty {
                        org: b"work".as_slice().into(),
                        repository: b"hello".as_slice().into(),
                        playground: false,
                        sample: false,
                    },
                },
            ),
            (
                w::Request::Connect(w::Connect {
                    forge: making,
                    how: w::How::ForgejoAdmin(w::ForgejoAdmin { first: None }),
                }),
                forge::Ask::Connect {
                    forge: forge::Making::New(expected),
                    how: forge::How::ForgejoAdmin { first: None },
                },
            ),
        ] {
            let record = w::Requesting { request };
            let event = family::to_root(
                &jig_protocol_config::Directories::given(b"/config", b"/data", b"/cache").unwrap(),
                exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&record)),
                &fixtures::forge_table(&[]),
                None,
                &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
                None,
                &w::CEILINGS,
            )
            .unwrap();
            let root::Event::Party(root::PartyInput::Application { request, .. }) = event else {
                panic!("application request")
            };
            assert_eq!(request, root::Application::Forge(expected));
        }
    }
}
#[test]
fn removal_and_playground_answers_use_their_own_outcomes() {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    for (answer, expected) in [
        (root::ApplicationAnswer::Try(root::TryAnswer::Tried), w::Outcome::Tried),
        (root::ApplicationAnswer::Try(root::TryAnswer::NotTheirs), w::Outcome::NotTheirs),
        (root::ApplicationAnswer::Dismiss(forge::DismissAnswer::Dismissed), w::Outcome::Dismissed),
        (
            root::ApplicationAnswer::Dismiss(forge::DismissAnswer::TooLarge),
            w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::TooLarge }),
        ),
        (root::ApplicationAnswer::RemoveForge(forge::RemoveAnswer::Removed), w::Outcome::Removed),
        (
            root::ApplicationAnswer::RemoveForge(forge::RemoveAnswer::Refused(forge::ForgeRefusal::Role)),
            w::Outcome::RemoveRefused(w::RemoveRefused { why: w::ForgeRefusal::Role }),
        ),
        (root::ApplicationAnswer::StartPlayground(forge::StartAnswer::Running), w::Outcome::Running),
        (root::ApplicationAnswer::EndPlayground(forge::EndAnswer::Reset), w::Outcome::Reset),
        (
            root::ApplicationAnswer::EndPlayground(forge::EndAnswer::NotOffered),
            w::Outcome::EndRefused(w::EndRefused { why: w::EndRefusal::NotOffered }),
        ),
    ] {
        let bytes = family::answer(Some(answer), &w::CEILINGS, &jig).unwrap();
        assert_eq!(w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome, expected);
    }
}

#[test]
fn end_playground_answers_reset() {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    let bytes =
        family::answer(Some(root::ApplicationAnswer::EndPlayground(forge::EndAnswer::Reset)), &w::CEILINGS, &jig)
            .unwrap();
    assert_eq!(w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome, w::Outcome::Reset);
}

#[test]
fn after_landing_steps_translate_all_tier_lines_and_uncleared() {
    let lines: Box<[Box<[u8]>]> = Box::new([Box::from(b"fast run 2".as_slice()), Box::new([b'x'; 256])]);
    for input in [
        forge::PanelStep::Verifying { merge: [8; 32], tiers: lines.clone() },
        forge::PanelStep::Red { merge: [8; 32], tiers: lines.clone() },
        forge::PanelStep::Cleared { merge: [8; 32], tiers: lines.clone(), uncleared: false },
        forge::PanelStep::Cleared { merge: [8; 32], tiers: lines.clone(), uncleared: true },
    ] {
        let mut value = panel();
        value.step = input.clone();
        let got = decoded_panel(value, &fixtures::forge_table(&[]));
        match (input, &got.step) {
            (forge::PanelStep::Verifying { merge, tiers }, w::Step::Verifying(value)) => {
                assert_eq!(value.merge, merge);
                assert_eq!(value.tiers.as_slice(), tiers.as_ref());
            }
            (forge::PanelStep::Red { merge, tiers }, w::Step::Red(value)) => {
                assert_eq!(value.merge, merge);
                assert_eq!(value.tiers.as_slice(), tiers.as_ref());
            }
            (forge::PanelStep::Cleared { merge, tiers, uncleared }, w::Step::Cleared(value)) => {
                assert_eq!(value.merge, merge);
                assert_eq!(value.tiers.as_slice(), tiers.as_ref());
                assert_eq!(value.uncleared, uncleared);
            }
            _ => panic!("step preserved"),
        }
    }
}

#[test]
fn tokens_connect_and_replace_keep_their_carried_values_and_envelopes() {
    for (request, expected) in [
        (
            w::Request::Connect(w::Connect {
                forge: w::Making::Kept(w::Kept { forge: 9 }),
                how: w::How::ForgejoTokens(w::ForgejoTokens {}),
            }),
            forge::Ask::Connect { forge: forge::Making::Kept(9), how: forge::How::ForgejoTokens },
        ),
        (w::Request::Replace(w::Replace { forge: 9 }), forge::Ask::Replace { forge: 9 }),
    ] {
        let record = w::Requesting { request };
        let carried = Some(jig_domain_core::Carried { number: 27, digest: [8; 32] });
        let event = family::to_root(
            &jig_protocol_config::Directories::working(),
            kit::ToApplication::Request {
                reply_to: REPLY,
                sign_in: 3,
                key: REQUEST_KEY,
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                record: wire::requesting(&record),
                digest: [7; 32],
                carried,
                scope: people::ApplicationScope::Deployment,
            },
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap();
        let root::Event::Party(root::PartyInput::Application {
            reply_to,
            sign_in,
            key,
            digest,
            scope,
            carried: got,
            request,
        }) = event
        else {
            panic!("application request")
        };
        assert_eq!(
            (reply_to, sign_in, key, digest, scope, got),
            (REPLY, 3, REQUEST_KEY, [7; 32], people::ApplicationScope::Deployment, carried)
        );
        assert_eq!(request, root::Application::Forge(expected));
    }
}

#[test]
fn connect_and_replace_answers_share_the_connect_outcomes() {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    for (answer, expected) in [
        (Some(root::ApplicationAnswer::Connect(forge::ConnectAnswer::Connecting)), w::Outcome::Connecting),
        (
            Some(root::ApplicationAnswer::Connect(forge::ConnectAnswer::Refused(forge::ForgeRefusal::NotTaken))),
            w::Outcome::ConnectRefused(w::ConnectRefused { why: w::ForgeRefusal::NotTaken }),
        ),
        (None, w::Outcome::Unknown),
    ] {
        let bytes = family::answer(answer, &w::CEILINGS, &jig).unwrap();
        assert_eq!(w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome, expected);
    }
}

#[test]
fn forge_settings_reads_reach_the_root_with_their_authorization_envelope() {
    for (read, query, expected_scope) in [
        (
            w::Read::Setting(w::SettingRead { kind: 2, scope: 7, number: 3 }),
            root::ForgeRead::Setting { kind: 2, scope: 7, number: 3 },
            people::ApplicationScope::Deployment,
        ),
        (
            w::Read::ProposalItems(w::ProposalItemsRead { key: u64::MAX }),
            root::ForgeRead::ProposalItems { key: u64::MAX },
            people::ApplicationScope::Deployment,
        ),
        (
            w::Read::View(w::ViewRead { project: 7, address: b"proposal t12/3".as_slice().into() }),
            root::ForgeRead::View { project: 7, address: b"proposal t12/3".as_slice().into() },
            people::ApplicationScope::Project(7),
        ),
    ] {
        let record = wire::reading(&w::Reading { read });
        let exchange = kit::ToApplication::Read {
            reply: REPLY,
            sign_in: 3,
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            record,
            scope: expected_scope,
            window: jig_domain_core::documents::Window { rows: 1, after: None },
        };
        let root::Event::Party(root::PartyInput::ForgeRead { reply, sign_in, scope, query: actual }) = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange,
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap() else {
            panic!("typed forge read")
        };
        assert_eq!((reply, sign_in, scope, actual), (REPLY, 3, expected_scope, query));
    }
}
#[test]
fn the_setting_wire_carries_file_combine_beside_an_empty_value() {
    const HOME: &[u8] = b"org/repo";
    const COMMIT: [u8; 32] = [0xab; 32];
    const COMMIT_HEX: &[u8] = b"abababababababababababababababababababababababababababababababab";
    const REVISION: u64 = 3;
    let record = family::forge_read(
        root::ForgeReadAnswer::Setting {
            inactive: Box::default(),
            files: Box::default(),
            value: None,
            revision: None,
            areas_from: None,
            combine_from: Some(Box::new(ways::HeldCombine {
                home: HOME.into(),
                revision: forge::ChecksRevision { number: REVISION, commit: COMMIT },
                main: forge::LandingCombine::Squash,
                other: forge::LandingCombine::Merge,
            })),
            stock: None,
        },
        &[],
        &w::CEILINGS,
    )
    .expect("setting answer");
    let answer = wire::decode_setting_answer(&record, &w::CEILINGS).expect("setting answer decodes");
    assert_eq!(answer.value, None);
    assert_eq!(answer.areas_from, None);
    assert_eq!(
        answer.combine_from,
        Some(w::HeldCombine {
            home: HOME.into(),
            revision: w::FileRevision { number: REVISION, commit: COMMIT_HEX.into() },
            main: w::SettingsCombine::Squash,
            other: w::SettingsCombine::Merge,
        })
    );
}

#[test]
fn the_setting_wire_carries_the_home_areas_in_file_order() {
    const HOME: &[u8] = b"acme/shop";
    const COMMIT: [u8; 32] = [0xcd; 32];
    const REVISION: u64 = 4;
    let names = [b"store".as_slice().into(), b"ci".as_slice().into()];
    let record = family::forge_read(
        root::ForgeReadAnswer::Setting {
            inactive: Box::default(),
            files: Box::default(),
            value: None,
            revision: None,
            areas_from: Some(Box::new(root::HeldAreas {
                home: HOME.into(),
                revision: forge::ChecksRevision { number: REVISION, commit: COMMIT },
                names: Box::new(names.clone()),
            })),
            combine_from: None,
            stock: None,
        },
        &[],
        &w::CEILINGS,
    )
    .expect("setting answer");
    let answer = wire::decode_setting_answer(&record, &w::CEILINGS).expect("setting answer decodes");
    assert_eq!(answer.value, None);
    assert_eq!(
        answer.areas_from,
        Some(w::HeldAreas {
            home: HOME.into(),
            revision: w::FileRevision { number: REVISION, commit: forge::commit_text(&COMMIT) },
            names: List::from_boxed(Box::new(names)),
        })
    );
}

#[test]
fn run_confinement_marks_inactive_projects_outside_the_value() {
    let record = family::forge_read(
        root::ForgeReadAnswer::Setting {
            areas_from: None,
            combine_from: None,
            stock: None,
            inactive: Box::new([3]),
            files: Box::default(),
            value: Some(Box::new(forge::settings::SizedValue {
                size: 12,
                value: forge::settings::Value::RunConfinement([1, 3].into()),
            })),
            revision: Some(4),
        },
        &[],
        &w::CEILINGS,
    )
    .unwrap();
    let answer = wire::decode_setting_answer(&record, &w::CEILINGS).unwrap();
    assert_eq!(answer.revision, Some(4));
    assert_eq!(answer.inactive.as_slice(), &[3]);
    let bytes = answer.value.unwrap();
    let mut reader = Reader::new(&bytes);
    let value = w::RunConfinement::decode(&w::CEILINGS, &mut reader).unwrap();
    assert_eq!(value.projects.as_slice(), &[1, 3]);
    assert!(reader.is_empty());
}

#[test]
fn forge_settings_answers_use_the_kinds_codec_and_preserve_proposal_edits() {
    use forge::settings::{Edit, SettingKey, SettingSlot, SizedValue, Value};
    let value = SizedValue { size: 4, value: Value::Charter(6) };
    let record = family::forge_read(
        root::ForgeReadAnswer::Setting {
            areas_from: None,
            combine_from: None,
            stock: None,
            inactive: Box::default(),
            files: Box::default(),
            value: Some(Box::new(value.clone())),
            revision: Some(4),
        },
        &[],
        &w::CEILINGS,
    )
    .unwrap();
    assert_eq!(
        wire::decode_setting_answer(&record, &w::CEILINGS).unwrap().value.as_deref(),
        Some(temper_engine_smith::kinds::encode(&value.value).as_ref())
    );
    assert_eq!(&wire::decode_setting_answer(&record, &w::CEILINGS).unwrap().revision, &Some(4));
    for revision in [Some(5), None] {
        let empty = family::forge_read(
            root::ForgeReadAnswer::Setting {
                areas_from: None,
                combine_from: None,
                stock: None,
                inactive: Box::default(),
                files: Box::default(),
                value: None,
                revision,
            },
            &[],
            &w::CEILINGS,
        )
        .unwrap();
        let answer = wire::decode_setting_answer(&empty, &w::CEILINGS).unwrap();
        assert!(answer.value.is_none());
        assert_eq!(&answer.revision, &revision);
    }
    let items = Box::new([
        (SettingKey { kind: 3, scope: 0, number: 1, slot: SettingSlot::Proposal(7) }, Edit::Set(value.clone())),
        (SettingKey { kind: 2, scope: 9, number: 2, slot: SettingSlot::Proposal(7) }, Edit::Remove),
        (SettingKey { kind: 1, scope: 0, number: 3, slot: SettingSlot::Proposal(7) }, Edit::Reset),
    ]);
    let record =
        family::forge_read(root::ForgeReadAnswer::ProposalItems { items, owned_approval: true }, &[], &w::CEILINGS)
            .unwrap();
    let decoded = wire::decode_proposal_items_answer(&record, &w::CEILINGS).unwrap();
    assert_eq!(decoded.items.len(), 3);
    assert!(decoded.owned_approval);
    for (item, (kind, scope, number)) in decoded.items.iter().zip([(3, 0, 1), (2, 9, 2), (1, 0, 3)]) {
        assert_eq!((item.kind, item.scope, item.number), (kind, scope, number));
    }
    let w::SettingEdit::Set(set) = &decoded.items.as_slice()[0].edit else { panic!("set value") };
    assert_eq!(set.value.as_ref(), temper_engine_smith::kinds::encode(&value.value).as_ref());
    assert_eq!(decoded.items.as_slice()[1].edit, w::SettingEdit::Removed);
    assert_eq!(decoded.items.as_slice()[2].edit, w::SettingEdit::Reset);
}

#[test]
fn a_panels_questions_map_field_for_field() {
    for (route, expected_route) in [(change::Route::None, w::Route::None), (change::Route::Up, w::Route::Up)] {
        let mut value = panel();
        let mut open = List::with_capacity(5);
        let mut expected = List::with_capacity(5);
        for (index, (stands, wire, blocked)) in [
            (forge::PanelStands::Taken, w::Stands::Taken, None),
            (forge::PanelStands::Asked, w::Stands::Asked, None),
            (forge::PanelStands::Held { blocked: None }, w::Stands::Held, None),
            (
                forge::PanelStands::Held {
                    blocked: Some(change::Blocked { dependency: Some(84), since: skein_lib::Wall::from_nanos(567) }),
                },
                w::Stands::Held,
                Some(w::QuestionBlocker { dependency: Some(84), since: 567 }),
            ),
            (
                forge::PanelStands::Held {
                    blocked: Some(change::Blocked { dependency: None, since: skein_lib::Wall::from_nanos(568) }),
                },
                w::Stands::Held,
                Some(w::QuestionBlocker { dependency: None, since: 568 }),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let asker = 71_u64.checked_add(u64::try_from(index).unwrap()).unwrap();
            let number = 1_u64.checked_add(u64::try_from(index).unwrap()).unwrap();
            let line = b"Which branch?".as_slice();
            open.push(forge::PanelQuestion { asker, number, line: Box::from(line), stands }).unwrap();
            expected.push(w::Question { asker, number, line: Box::from(line), stands: wire, blocked }).unwrap();
        }
        value.questions =
            forge::PanelQuestions { route, taken: forge::PanelUsed { used: 2, limit: 4 }, open: open.into_boxed() };
        let got = decoded_panel(value, &fixtures::forge_table(&[]));
        assert_eq!(
            &got.questions,
            &w::Questions { route: expected_route, taken: w::Used { used: 2, limit: 4 }, open: expected }
        );
    }
}

fn make_request(from: w::MakeFrom, into: bool) -> w::Requesting {
    w::Requesting {
        request: w::Request::MakeRepository(w::MakeRepository {
            forge: 1,
            org: b"work".as_slice().into(),
            name: b"copied".as_slice().into(),
            from,
            into: if into { Some(w::MakeInto { project: 7, home: true }) } else { None },
        }),
    }
}
#[test]
fn make_repository_reaches_the_root_with_its_host_and_kept_source() {
    let forges = configured(b"https://forge.invalid:3000/git");
    for (from, expected, into) in [
        (w::MakeFrom::Empty, forge::MakeFrom::Empty, false),
        (
            w::MakeFrom::Copy(w::MakeCopy { address: b"source.invalid/upstream/starter.git".as_slice().into() }),
            forge::MakeFrom::Copy { address: b"https://source.invalid/upstream/starter".as_slice().into() },
            true,
        ),
    ] {
        let event = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&make_request(from, into))),
            &fixtures::forge_table(&forges),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap();
        let root::Event::Party(root::PartyInput::Application {
            reply_to, sign_in, key, digest, scope, request, ..
        }) = event
        else {
            panic!("application request")
        };
        assert_eq!(
            (reply_to, sign_in, key, digest, scope),
            (REPLY, 3, REQUEST_KEY, [7; 32], people::ApplicationScope::Project(7))
        );
        assert_eq!(
            request,
            root::Application::Forge(forge::Ask::MakeRepository {
                forge: 1,
                org: b"work".as_slice().into(),
                name: b"copied".as_slice().into(),
                from: expected,
                into: if into {
                    Some(forge::MakeInto { project: 7, home: true, host: b"forge.invalid:3000".as_slice().into() })
                } else {
                    None
                },
            })
        );
    }
}
#[test]
fn make_repository_without_a_configured_forge_has_no_host() {
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&make_request(w::MakeFrom::Empty, true))),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Application {
        request: root::Application::Forge(forge::Ask::MakeRepository { into: Some(into), .. }),
        ..
    }) = event
    else {
        panic!("making request")
    };
    assert!(into.host.is_empty());
}
#[test]
fn make_repository_refuses_a_source_the_parser_rejects() {
    for address in [b"ssh://source.invalid/upstream/starter".as_slice(), b"source.invalid/too/many/segments"] {
        let request = make_request(w::MakeFrom::Copy(w::MakeCopy { address: address.into() }), false);
        let answer = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&request)),
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap_err();
        let kit::Event::Application(kit::FromApplication::Undecodable { to }) = *answer else {
            panic!("bad source is undecodable")
        };
        assert_eq!(to, REPLY);
    }
}
#[test]
fn make_repository_answers_encode_every_outcome() {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    for (answer, expected) in [
        (forge::MakeAnswer::Kept, w::Outcome::MakeKept),
        (forge::MakeAnswer::Refused(forge::MakeRefusal::NoSuchForge), make_refused(w::MakeRefusal::NoSuchForge)),
        (forge::MakeAnswer::Refused(forge::MakeRefusal::NotOffered), make_refused(w::MakeRefusal::NotOffered)),
        (forge::MakeAnswer::Refused(forge::MakeRefusal::NotOwner), make_refused(w::MakeRefusal::NotOwner)),
        (forge::MakeAnswer::Refused(forge::MakeRefusal::Invalid), make_refused(w::MakeRefusal::Invalid)),
        (forge::MakeAnswer::Refused(forge::MakeRefusal::HomeHeld), make_refused(w::MakeRefusal::HomeHeld)),
        (forge::MakeAnswer::Refused(forge::MakeRefusal::Full), make_refused(w::MakeRefusal::Full)),
    ] {
        let bytes = family::answer(Some(root::ApplicationAnswer::Make(answer)), &w::CEILINGS, &jig).unwrap();
        assert_eq!(w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome, expected);
    }
}
fn make_refused(why: w::MakeRefusal) -> w::Outcome {
    w::Outcome::MakeRefused(w::MakeRefused { why })
}
#[test]
fn forge_rows_encode_the_makings_and_all_their_states() {
    // Four live states and five steps with six failure reasons.
    const STATES: u32 = 34;
    let made = w::MakingMade { id: 23, branch: b"trunk".as_slice().into() };
    let mut states = List::with_capacity(STATES);
    for state in [
        (forge::MakingState::Waiting, w::MakingState::Waiting),
        (forge::MakingState::Making, w::MakingState::Making),
        (forge::MakingState::Made { id: 23, branch: b"trunk".as_slice().into() }, w::MakingState::Made(made.clone())),
        (forge::MakingState::Adopting { id: 23, branch: b"trunk".as_slice().into() }, w::MakingState::Adopting(made)),
    ] {
        states.push(state).unwrap();
    }
    for (step, expected_step) in [
        (forge::MakeStep::Admin, w::MakeStep::Admin),
        (forge::MakeStep::Org, w::MakeStep::Org),
        (forge::MakeStep::Repository, w::MakeStep::Repository),
        (forge::MakeStep::File, w::MakeStep::File),
        (forge::MakeStep::Adoption, w::MakeStep::Adoption),
    ] {
        for (reason, expected_reason) in [
            (forge::MakeFailure::Taken, w::MakeFailure::Taken),
            (forge::MakeFailure::Empty, w::MakeFailure::Empty),
            (forge::MakeFailure::TimedOut, w::MakeFailure::TimedOut),
            (forge::MakeFailure::Refused { status: 422 }, w::MakeFailure::Refused(w::Refused { status: 422 })),
            (forge::MakeFailure::NotAllowed, w::MakeFailure::NotAllowed),
            (forge::MakeFailure::Other, w::MakeFailure::Other),
        ] {
            states
                .push((
                    forge::MakingState::Failed(forge::MakingFailed {
                        step,
                        reason,
                        words: b"stopped".as_slice().into(),
                    }),
                    w::MakingState::Failed(w::MakingFailed {
                        step: expected_step.clone(),
                        reason: expected_reason,
                        words: b"stopped".as_slice().into(),
                    }),
                ))
                .unwrap();
        }
    }
    for (state, expected) in states.into_boxed() {
        let mut row = forge_row(
            1,
            forge::Kind::Forgejo,
            forge::Mode::Owned,
            forge::Connection::Connecting,
            forge::Offer::NotOffered,
        );
        row.makings = Box::new([forge::RepositoryMaking {
            key: forge::MakingKey { forge: 1, org: b"work".as_slice().into(), name: b"copied".as_slice().into() },
            from: forge::MakeFrom::Copy { address: b"https://source.invalid/upstream/starter".as_slice().into() },
            into: Some(forge::MakeInto { project: 7, home: true, host: b"forge.invalid".as_slice().into() }),
            asked: skein_lib::Wall::EPOCH,
            copying: true,
            state,
        }]);
        let bytes = family::forges(forge::Forges { full: Box::new([]), rows: Box::new([row]) }, false, 0, &w::CEILINGS)
            .unwrap();
        let forges = wire::decode_forges(&bytes, &w::CEILINGS).unwrap();
        let making = forges.forges.get(0).unwrap().makings.get(0).unwrap();
        assert_eq!((making.org.as_ref(), making.name.as_ref()), (b"work".as_slice(), b"copied".as_slice()));
        assert_eq!(
            &making.from,
            &w::MakeFrom::Copy(w::MakeCopy { address: b"https://source.invalid/upstream/starter".as_slice().into() })
        );
        let into = making.into.as_ref().unwrap();
        assert_eq!((into.project, into.home), (7, true));
        assert_eq!(&making.state, &expected);
    }
}

#[test]
fn dismissed_and_trials_watches_name_the_partys_own_subjects() {
    for (watch, expected) in [
        (w::Watch::Dismissed, forge::DISMISSED_SUBJECT),
        (w::Watch::Trials, root::TRIALS_SUBJECT),
        (w::Watch::Approvals, root::APPROVALS_SUBJECT),
    ] {
        let watching = w::Watching { watch };
        let event = family::to_root(
            &jig_protocol_config::Directories::working(),
            watch_exchange(wire::FORGE, wire::CLIENT_VERSION, wire::watching(&watching)),
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap();
        let root::Event::Party(root::PartyInput::Watch { watcher, subject, .. }) = event else {
            panic!("dismissed watch")
        };
        assert_eq!(
            (watcher, subject),
            (
                WATCHER,
                jig_domain_core::documents::Watched::Application {
                    scope: people::ApplicationScope::Own,
                    connector: wire::FORGE,
                    subject: Token::new(expected),
                }
            )
        );
    }
}

#[test]
fn dismissals_encode_the_partys_rows() {
    for projects in [[].as_slice(), [3, 7].as_slice()] {
        let mut rows = List::with_capacity(2);
        for project in projects {
            rows.push(forge::PersonFact::ToBegin { project: *project }).unwrap();
        }
        let rows = rows.into_boxed();
        let bytes =
            family::document(forge::Document::Dismissals(rows), &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
        let got = wire::decode_dismissals(&bytes, &w::CEILINGS).unwrap();
        let mut expected = List::with_capacity(wire::DISMISSED);
        for project in projects {
            expected.push(w::PersonFact::ToBegin(w::ToBegin { project: *project })).unwrap();
        }
        assert_eq!(got, w::Dismissals { dismissed: expected });
    }
    for subject in [
        temper_protocol_reaches::Subject::Kind(temper_protocol_reaches::Kind::Tests),
        temper_protocol_reaches::Subject::Set(6),
    ] {
        let what = forge::PersonFact::KeepAsking { project: 2, subject, at: u64::MAX };
        let bytes =
            family::document(forge::Document::Dismissals(Box::new([what])), &fixtures::forge_table(&[]), &w::CEILINGS)
                .unwrap();
        let got = wire::decode_dismissals(&bytes, &w::CEILINGS).unwrap();
        assert_eq!(got.dismissed.len(), 1);
        assert_eq!(
            got.dismissed.iter().next(),
            Some(&w::PersonFact::KeepAsking(w::KeepAsking {
                project: 2,
                subject: temper_protocol_reaches::subject_record(subject),
                at: u64::MAX,
            }))
        );
    }
}

#[test]
fn setup_copy_addresses_are_canonicalised_before_admission() {
    let mut addresses = List::with_capacity(1);
    addresses.push(Box::from(b"source.example/owner/repo.git".as_slice())).unwrap();
    let first = w::SetUpFirst::Copies(w::CopyAddresses { addresses });
    let request =
        w::Requesting { request: w::Request::SetUp(w::SetUp { forge: w::Making::Kept(w::Kept { forge: 3 }), first }) };
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&request)),
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Application {
        request: root::Application::Forge(forge::Ask::SetUp { first, .. }),
        ..
    }) = event
    else {
        panic!("setup admission")
    };
    assert_eq!(
        first,
        forge::SetUpFirst::Copies { addresses: Box::new([Box::from(b"https://source.example/owner/repo".as_slice())]) }
    );
}

#[test]
fn catching_up_translates_all_counts_and_its_end_on_both_documents() {
    let progress = forge::CatchingUp {
        fresh: 3,
        gathers: 4,
        ci: 5,
        goal_files: 6,
        lost_writers: 7,
        goal_branches: 8,
        uncertain: 2,
    };
    let expected =
        w::CatchingUp { fresh: 3, gathers: 4, ci: 5, goal_files: 6, lost_writers: 7, goal_branches: 8, uncertain: 2 };
    for (catching_up, expected) in [(Some(progress), Some(expected)), (None, None)] {
        let mut row = forge_row(
            1,
            forge::Kind::Forgejo,
            forge::Mode::Connected,
            forge::Connection::NotConnected,
            forge::Offer::NotOffered,
        );
        row.catching_up = catching_up;
        let bytes = family::forges(forge::Forges { rows: Box::new([row]), full: Box::new([]) }, false, 0, &w::CEILINGS)
            .unwrap();
        let decoded = wire::decode_forges(&bytes, &w::CEILINGS).unwrap();
        assert_eq!(decoded.forges.get(0).unwrap().catching_up, expected);
        let view = forge::ChangesView {
            catching_up,
            project: 1,
            landing: b"main".as_slice().into(),
            queues: Box::new([]),
            more: 0,
            landed: Box::new([]),
            landed_more: 0,
            landed_default: Box::new([]),
            landed_default_more: 0,
            landed_signoffs: None,
            attending: Box::new([]),
            attending_more: 0,
        };
        let bytes =
            family::document(forge::Document::Changes(view), &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
        assert_eq!(wire::decode_changes_panel(&bytes, &w::CEILINGS).unwrap().catching_up, expected);
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one whole document pins queue, flight and history fields")]
fn changes_document_encodes_and_decodes() {
    const BATCH_MEMBERS: u16 = 3;
    const STEP_SINCE: u64 = 654;
    const WAITING_BEFORE_CUT: u32 = 40; // More than the 32 rows ChangesQueue can carry.
    let from = Some(forge::ChangeFrom { task: 23, title: b"Origin".as_slice().into() });
    let expected = Some(w::ChangeFrom { task: 23, title: b"Origin".as_slice().into() });
    let mut value = forge::ChangesView {
        catching_up: None,
        landed_default: Box::new([forge::ChangesLanded {
            work: None,
            goal: None,
            chat: None,
            milestone: None,
            signed: Box::new([]),
            task: 49,
            title: Box::from(b"Default landing".as_slice()),
            at: skein_lib::Wall::from_nanos(900),
            commit: [0xcd; 32],
            default_branch: true,
        }]),
        landed_default_more: 2,
        landed_signoffs: None,
        project: 7,
        landing: Box::from(b"main".as_slice()),
        more: 3,
        landed_more: 4,
        queues: Box::new([forge::ChangesQueue {
            batch: Box::new([forge::ChangesQueued {
                goal: None,
                chat: None,
                milestone: None,
                task: 53,
                title: b"Also in flight".as_slice().into(),
                ready_since: skein_lib::Wall::from_nanos(234),
                checks_since: None,
            }]),
            waiting: WAITING_BEFORE_CUT,
            home: true,
            way: change::Way::Turn,
            in_flight: Some(forge::TrainLanding {
                members: BATCH_MEMBERS,
                since: skein_lib::Wall::from_nanos(STEP_SINCE),
                goal: None,
                chat: None,
                milestone: None,
                task: 61,
                member: 51,
                round: 2,
                step: forge::LandingStep::Probing,
                probe: Some([0x33; 32]),
                title: b"In flight".as_slice().into(),
                ready_since: skein_lib::Wall::from_nanos(123),
            }),
            repository: Box::from(b"acme/shop".as_slice()),
            branch: Box::from(b"main".as_slice()),
            red: true,
            changes: Box::new([
                forge::ChangesQueued {
                    goal: None,
                    chat: None,
                    milestone: None,
                    task: 51,
                    title: Box::from(b"First".as_slice()),
                    ready_since: skein_lib::Wall::from_nanos(123),
                    checks_since: Some(skein_lib::Wall::from_nanos(456)),
                },
                forge::ChangesQueued {
                    goal: None,
                    chat: None,
                    milestone: None,
                    task: 52,
                    title: Box::from(b"Next".as_slice()),
                    ready_since: skein_lib::Wall::from_nanos(789),
                    checks_since: None,
                },
            ]),
        }]),
        landed: Box::new([forge::ChangesLanded {
            work: None,
            goal: None,
            chat: None,
            milestone: None,
            signed: Box::new([]),
            commit: [0xab; 32],
            default_branch: true,
            task: 50,
            title: Box::from(b"Landed".as_slice()),
            at: skein_lib::Wall::from_nanos(987),
        }]),
        attending: Box::new([]),
        attending_more: 0,
    };
    for queue in &mut value.queues {
        for row in queue.changes.iter_mut().chain(&mut queue.batch) {
            row.goal = from.clone();
            row.chat = from.clone();
            row.milestone = from.clone();
        }
        if let Some(row) = &mut queue.in_flight {
            row.goal = from.clone();
            row.chat = from.clone();
            row.milestone = from.clone();
        }
    }
    for rows in [&mut value.landed, &mut value.landed_default] {
        for row in rows.iter_mut() {
            row.goal = from.clone();
            row.chat = from.clone();
            row.milestone = from.clone();
        }
    }
    let bytes =
        family::document(forge::Document::Changes(value.clone()), &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
    let got = wire::decode_changes_panel(&bytes, &w::CEILINGS).unwrap();
    assert_eq!((got.project, got.landing.as_ref(), got.more, got.landed_more), (7, b"main".as_slice(), 3, 4));
    assert_eq!(got.queues.len(), 1);
    let queue = got.queues.get(0).unwrap();
    assert_eq!(
        (queue.repository.as_ref(), queue.branch.as_ref(), queue.red),
        (b"acme/shop".as_slice(), b"main".as_slice(), true)
    );
    let flight = queue.in_flight.as_ref().expect("train's landing");
    assert_eq!(
        (flight.members, flight.since, queue.waiting, queue.home),
        (BATCH_MEMBERS, STEP_SINCE, WAITING_BEFORE_CUT, true)
    );
    assert_eq!(
        (flight.task, flight.member, flight.round, &flight.step, &flight.probe),
        (61, 51, 2, &w::LandingStep::Probing, &Some([0x33; 32]))
    );
    assert_eq!((&flight.goal, &flight.chat, &flight.milestone), (&expected, &expected, &expected));
    assert_eq!(queue.changes.len(), 2);
    assert_eq!(queue.batch.len(), 1);
    let source = &value.queues[0];
    let wire_rows = queue.changes.iter().chain(&queue.batch);
    let source_rows = source.changes.iter().chain(&source.batch);
    for (wire, domain) in wire_rows.zip(source_rows) {
        assert_eq!((&wire.goal, &wire.chat, &wire.milestone), (&expected, &expected, &expected));
        assert_eq!(
            (wire.task, wire.title.as_ref(), wire.ready_since, wire.checks_since),
            (
                domain.task,
                domain.title.as_ref(),
                domain.ready_since.as_nanos(),
                match domain.checks_since {
                    Some(at) => Some(at.as_nanos()),
                    None => None,
                }
            )
        );
    }
    assert_eq!(got.landed.len(), 1);
    let landed = got.landed.get(0).unwrap();
    assert_eq!((landed.task, landed.title.as_ref(), landed.at), (50, b"Landed".as_slice(), 987));
    assert_eq!(landed.commit, [0xab; 32]);
    assert!(landed.default_branch);
    assert_eq!((&landed.goal, &landed.chat, &landed.milestone), (&expected, &expected, &expected));
    assert_eq!(got.landed_default_more, 2);
    assert_eq!(got.landed_default.len(), 1);
    let default = got.landed_default.get(0).unwrap();
    assert_eq!((default.task, default.title.as_ref(), default.at), (49, b"Default landing".as_slice(), 900));
    assert_eq!(default.commit, [0xcd; 32]);
    assert!(default.default_branch);
    assert_eq!((&default.goal, &default.chat, &default.milestone), (&expected, &expected, &expected));
}
#[expect(clippy::too_many_lines, reason = "one row table pairs engine and wire stops, including their annotations")]
fn ways_path() -> (ways::Path, w::BranchPath) {
    let facts = Box::new([
        ways::Fact { label: b"Model".as_slice().into(), value: b"a model".as_slice().into() },
        ways::Fact { label: b"Can".as_slice().into(), value: b"read the code".as_slice().into() },
        ways::Fact { label: b"Asked to".as_slice().into(), value: b"Make the change.".as_slice().into() },
        ways::Fact { label: b"Charter".as_slice().into(), value: b"charter 3".as_slice().into() },
    ]);
    let card = ways::Card {
        who: b"an agent".as_slice().into(),
        name: b"the coder".as_slice().into(),
        facts,
        line: Some(b"Make the change.".as_slice().into()),
    };
    let mut wire_facts = List::with_capacity(4);
    for fact in &card.facts {
        wire_facts.push(w::Fact { label: fact.label.clone(), value: fact.value.clone() }).unwrap();
    }
    let wire_card =
        w::Card { who: card.who.clone(), name: card.name.clone(), facts: wire_facts, line: card.line.clone() };
    let mut stops = List::uncapped();
    let mut wire_stops = List::with_capacity(7);
    for (actor, step, words, opens, wire_actor, wire_step, wire_opens, needed, over) in [
        (
            ways::Actor::Person,
            ways::Step::Ask,
            b"you ask".as_slice(),
            ways::Opens::Nothing,
            w::Actor::Person,
            w::PathStep::Ask,
            w::Opens::Nothing,
            false,
            b"".as_slice(),
        ),
        (
            ways::Actor::Agent,
            ways::Step::Produce,
            b"produce".as_slice(),
            ways::Opens::Charter(3),
            w::Actor::Agent,
            w::PathStep::Produce,
            w::Opens::Charter(w::OpensCharter { charter: 3 }),
            false,
            b"".as_slice(),
        ),
        (
            ways::Actor::Code,
            ways::Step::Merge,
            b"merge".as_slice(),
            ways::Opens::Queue,
            w::Actor::Code,
            w::PathStep::Merge,
            w::Opens::Queue,
            false,
            b"into goal".as_slice(),
        ),
        (
            ways::Actor::Code,
            ways::Step::Conflict,
            b"conflict".as_slice(),
            ways::Opens::Queue,
            w::Actor::Code,
            w::PathStep::Conflict,
            w::Opens::Queue,
            true,
            b"".as_slice(),
        ),
        (
            ways::Actor::Agent,
            ways::Step::Repair,
            b"repair".as_slice(),
            ways::Opens::Nothing,
            w::Actor::Agent,
            w::PathStep::Repair,
            w::Opens::Nothing,
            true,
            b"tests, review".as_slice(),
        ),
        (
            ways::Actor::Code,
            ways::Step::CatchUp,
            b"catch up".as_slice(),
            ways::Opens::Nothing,
            w::Actor::Code,
            w::PathStep::CatchUp,
            w::Opens::Nothing,
            true,
            b"".as_slice(),
        ),
        (
            ways::Actor::Bar,
            ways::Step::Branch,
            b"main".as_slice(),
            ways::Opens::Nothing,
            w::Actor::Bar,
            w::PathStep::Branch,
            w::Opens::Nothing,
            false,
            b"".as_slice(),
        ),
    ] {
        stops
            .push(ways::Stop { needed, over: over.into(), actor, step, words: words.into(), opens, card: card.clone() })
            .unwrap();
        wire_stops
            .push(w::Stop {
                needed,
                over: over.into(),
                actor: wire_actor,
                step: wire_step,
                words: words.into(),
                opens: wire_opens,
                card: wire_card.clone(),
            })
            .unwrap();
    }
    let repository = Some(Box::from(b"acme/shop".as_slice()));
    let branch: Box<[u8]> = Box::from(b"main".as_slice());
    (
        ways::Path {
            repository: repository.clone(),
            branch: branch.clone(),
            stops: stops.into_boxed(),
            gathered: None,
        },
        w::BranchPath { repository, branch, stops: wire_stops, gathered: None },
    )
}

fn ways_document(path: &ways::Path) -> ways::WaysDocument {
    ways::WaysDocument {
        rules: ways::PathRules::empty(),
        project: 7,
        own: path.clone(),
        may_change: true,
        files: Box::default(),
        offered: Box::default(),
        gallery: Box::default(),
        writing: None,
        own_ways: false,
        written_default: None,
        classes: None,
        stock: None,
    }
}

#[test]
fn stock_notices_and_start_refusals_keep_their_faults_on_the_wire() {
    const PROJECT: u32 = 7;
    const SINCE: u64 = 10_000_000_123;
    const COMMIT: [u8; 32] = [0xab; 32];
    const HEX: &[u8] = b"abababababababababababababababababababababababababababababababab";
    const METHOD_FAULT: &[u8] = b".temper/ways.toml:1: unknown way";
    const CI_FAULT: &[u8] = b".temper/ci.toml:5: gates: passes forge.gates";
    let notice = forge::DotTemperRefusal { commit: Some(COMMIT), observed: 0, words: METHOD_FAULT.into() };
    let (path, _) = ways_path();
    let mut panel = ways_document(&path);
    panel.stock = Some(notice.clone());
    panel.files = Box::new([ways::RepositoryFile {
        forge: 1,
        repository: 2,
        name: b"org/repo".as_slice().into(),
        stored: ways::FileState::Held(forge::ChecksRevision { number: 2, commit: COMMIT }),
        taken: None,
        refused: None,
        not_taken: Some(forge::DotTemperRefusal { commit: Some(COMMIT), observed: 2, words: CI_FAULT.into() }),
    }]);
    let setting = root::ForgeReadAnswer::Setting {
        value: None,
        revision: None,
        files: panel.files.clone(),
        areas_from: None,
        combine_from: None,
        stock: Some(Box::new(notice)),
        inactive: Box::default(),
    };
    let bytes = family::ways_panel(panel, &w::CEILINGS).expect("encode ways panel");
    let panel = wire::decode_ways_panel(&bytes, &w::CEILINGS).expect("decode ways panel");
    let bytes = family::forge_read(setting, &[], &w::CEILINGS).expect("encode setting answer");
    let setting = wire::decode_setting_answer(&bytes, &w::CEILINGS).expect("decode setting answer");
    assert_eq!(panel.stock, Some(w::FileRefusal { commit: Some(HEX.into()), words: METHOD_FAULT.into() }));
    assert_eq!(panel.stock, setting.stock);
    assert_eq!(panel.files, setting.files);
    let [file] = panel.files.as_slice() else { panic!("one repository file") };
    assert_eq!(file.not_taken, Some(w::FileRefusal { commit: Some(HEX.into()), words: CI_FAULT.into() }));

    let document = root::Approvals {
        rows: Box::default(),
        more: 0,
        follows: Box::default(),
        stock: Box::new([root::StockNeed {
            project: PROJECT,
            commit: COMMIT,
            words: METHOD_FAULT.into(),
            since: skein_lib::Wall::from_nanos(SINCE),
        }]),
        role_files: Box::default(),
    };
    let bytes = family::approvals(document, &fixtures::forge_table(&[]), &w::CEILINGS).expect("encode approvals");
    let approvals = wire::decode_approvals(&bytes, &w::CEILINGS).expect("decode approvals");
    assert_eq!(
        approvals.stock.as_slice(),
        &[w::StockNeed { project: PROJECT, commit: HEX.into(), words: METHOD_FAULT.into(), since: SINCE }]
    );
}

#[test]
#[expect(clippy::disallowed_methods, reason = "find the changed fixture stop in the domain and wire paths")]
fn a_recipe_stop_encodes_without_a_client_capability() {
    let (mut path, _) = ways_path();
    let producer = path.stops.iter_mut().find(|stop| stop.step == ways::Step::Produce).expect("producer stop");
    producer.opens = ways::Opens::Recipe(b"change".as_slice().into());
    let record = family::ways_panel(ways_document(&path), &w::CEILINGS).unwrap();
    let panel = wire::decode_ways_panel(&record, &w::CEILINGS).unwrap();
    let producer = panel.own.stops.iter().find(|stop| stop.step == w::PathStep::Produce).expect("producer stop");
    assert_eq!(producer.opens, w::Opens::Nothing);
}

#[test]
fn way_view_answers_preserve_each_field_on_the_wire() {
    const NAME: &[u8] = b"change";
    const LINE: &[u8] = b"Describe a change.";
    let (path, expected) = ways_path();
    for current in [false, true] {
        let view = ways::View::Way(ways::WayView { name: NAME.into(), line: LINE.into(), path: path.clone(), current });
        let record = family::forge_read(root::ForgeReadAnswer::View(Box::new(view)), &[], &w::CEILINGS)
            .expect("encode the way view");
        assert_eq!(
            wire::decode_view_answer(&record, &w::CEILINGS).expect("decode the way view").view,
            w::View::Way(w::WayView { name: NAME.into(), line: LINE.into(), path: expected.clone(), current })
        );
    }
}

#[test]
fn ways_and_view_answers_preserve_paths_and_cards() {
    let (path, expected) = ways_path();
    let document = ways_document(&path);
    let record = family::ways_panel(document.clone(), &w::CEILINGS).unwrap();
    let panel = wire::decode_ways_panel(&record, &w::CEILINGS).unwrap();
    assert_eq!((panel.project, panel.may_change), (7, true));
    assert_eq!(&panel.own, &expected);
    let mut after = path.clone();
    after.repository = None;
    after.branch = b"next".as_slice().into();
    let mut expected_after = expected.clone();
    expected_after.repository = None;
    expected_after.branch = b"next".as_slice().into();
    let expected_after = expected_after;
    let card = path.stops[1].card.clone();
    let expected_card = expected.stops.get(1).unwrap().card.clone();
    let mut roles = List::uncapped();
    let mut expected_roles = List::with_capacity(3);
    for (number, name, who) in [
        (1, b"Chat".as_slice(), b"For each chat: talks with you and asks for the changes".as_slice()),
        (12, b"Drafter", b"When you start a draft: writes a draft with you, one question at a time, and starts nothing"),
        (9, b"Status agent", b"When you look at Home after landings or findings: writes the few lines at the top of Home, from what landed and what waits"),
    ] {
        let mut role = card.clone();
        role.name = name.into();
        role.who = who.into();
        roles.push((number, role)).unwrap();
        let mut parts = expected_card.clone();
        parts.name = name.into();
        parts.who = who.into();
        expected_roles.push(w::CharterView {
            charter: number, card: parts,
        }).unwrap();
    }
    for (view, expected_view) in [
        (
            ways::View::Proposal { before: path.clone(), after },
            w::View::Proposal(w::ProposalView { before: expected.clone(), after: expected_after }),
        ),
        (ways::View::Path(path.clone()), w::View::Path(expected.clone())),
        (
            ways::View::Charter { charter: 3, card: card.clone() },
            w::View::Charter(w::CharterView { charter: 3, card: expected_card.clone() }),
        ),
        (ways::View::Roles(roles.into_boxed()), w::View::Roles(w::RolesView { roles: expected_roles })),
        (
            ways::View::NotDrawn(b"No such charter".as_slice().into()),
            w::View::NotDrawn(w::NotDrawn { words: b"No such charter".as_slice().into() }),
        ),
    ] {
        let record = family::forge_read(root::ForgeReadAnswer::View(Box::new(view)), &[], &w::CEILINGS).unwrap();
        assert_eq!(&wire::decode_view_answer(&record, &w::CEILINGS).unwrap().view, &expected_view);
    }
}

#[test]
fn ways_and_views_refuse_over_bound_values_without_cutting_them() {
    let (path, _) = ways_path();
    for limits in [
        &w::Limits { branch_path_repository_some: 8, ..w::CEILINGS },
        &w::Limits { branch_path_branch: 3, ..w::CEILINGS },
        &w::Limits { branch_path_stops: 3, ..w::CEILINGS },
        &w::Limits { stop_words: 6, ..w::CEILINGS },
        &w::Limits { card_who: 7, ..w::CEILINGS },
        &w::Limits { card_name: 8, ..w::CEILINGS },
        &w::Limits { card_facts: 3, ..w::CEILINGS },
        &w::Limits { fact_label: 7, ..w::CEILINGS },
        &w::Limits { fact_value: 15, ..w::CEILINGS },
        &w::Limits { card_line_some: 15, ..w::CEILINGS },
    ] {
        assert!(family::ways_panel(ways_document(&path), limits).is_none(), "panel: {limits:?}");
        assert!(
            family::forge_read(
                root::ForgeReadAnswer::View(Box::new(ways::View::Proposal {
                    before: path.clone(),
                    after: path.clone(),
                })),
                &[],
                limits
            )
            .is_none(),
            "view: {limits:?}"
        );
    }
}

#[test]
fn view_reads_refuse_scopes_other_than_the_named_project() {
    for scope in
        [people::ApplicationScope::Deployment, people::ApplicationScope::Own, people::ApplicationScope::Project(8)]
    {
        let read = w::Read::View(w::ViewRead { project: 7, address: b"proposal t12/3".as_slice().into() });
        let exchange = kit::ToApplication::Read {
            reply: REPLY,
            sign_in: 3,
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            record: wire::reading(&w::Reading { read }),
            scope,
            window: jig_domain_core::documents::Window { rows: 1, after: None },
        };
        let refusal = family::to_root(
            &jig_protocol_config::Directories::working(),
            exchange,
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap_err();
        let kit::Event::Application(kit::FromApplication::Read { reply, family, record }) = *refusal else {
            panic!("read refusal")
        };
        assert_eq!((reply, family, record), (REPLY, wire::FORGE, None));
    }
}

#[test]
fn the_changes_watch_names_its_project_subject() {
    for project in [0, 7, u32::MAX] {
        for (watch, expected_subject, expected_scope) in [
            (
                w::Watch::Changes(w::ChangesSubject { project }),
                forge::changes_subject(project),
                people::ApplicationScope::Project(7),
            ),
            (
                w::Watch::Ways(w::WaysSubject { project }),
                ways::subject(project),
                people::ApplicationScope::Project(project),
            ),
        ] {
            let record = wire::watching(&w::Watching { watch });
            let got = family::to_root(
                &jig_protocol_config::Directories::working(),
                watch_exchange(wire::FORGE, wire::CLIENT_VERSION, record),
                &fixtures::forge_table(&[]),
                None,
                &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
                None,
                &w::CEILINGS,
            )
            .unwrap();
            let root::Event::Party(root::PartyInput::Watch {
                subject: jig_domain_core::documents::Watched::Application { scope, subject, connector },
                ..
            }) = got
            else {
                panic!("application watch")
            };
            assert_eq!(subject.raw(), expected_subject);
            assert_eq!(connector, wire::FORGE);
            assert_eq!(scope, expected_scope);
        }
    }
}
#[test]
#[expect(clippy::too_many_lines, reason = "the family test covers Looked and its status document in both directions")]
fn looked_and_status_translate_both_ways() {
    const PROJECT: u32 = 7;
    let watching = w::Watching { watch: w::Watch::Status(w::StatusSubject { project: PROJECT }) };
    let forges = fixtures::forge_table(&[]);
    for (wire_act, act) in [
        (w::LookAct::Look, forge::LookAct::Look),
        (w::LookAct::Read, forge::LookAct::Read),
        (w::LookAct::Refresh, forge::LookAct::Refresh),
    ] {
        let requesting = w::Requesting { request: w::Request::Looked(w::Looked { project: PROJECT, act: wire_act }) };
        let mut carried_request = exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&requesting));
        let carried = jig_domain_core::Carried { number: 2, digest: [9; 32] };
        if let kit::ToApplication::Request { carried: value, .. } = &mut carried_request {
            *value = Some(carried);
        }
        let event = family::to_root(
            &jig_protocol_config::Directories::working(),
            carried_request,
            &forges,
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        )
        .unwrap();
        let root::Event::Party(root::PartyInput::Application {
            scope,
            reply_to,
            sign_in,
            key,
            digest,
            carried: got,
            request,
        }) = event
        else {
            panic!("looked application")
        };
        assert_eq!(scope, people::ApplicationScope::Project(PROJECT));
        assert_eq!(reply_to, REPLY);
        assert_eq!(sign_in, 3);
        assert_eq!(key, REQUEST_KEY);
        assert_eq!(digest, [7; 32]);
        assert_eq!(got, Some(carried));
        assert_eq!(request, root::Application::Looked { project: PROJECT, act });
    }
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        watch_exchange(wire::FORGE, wire::CLIENT_VERSION, wire::watching(&watching)),
        &forges,
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::Watch { watcher, sign_in, subject, window }) = event else {
        panic!("status watch")
    };
    assert_eq!(watcher, WATCHER);
    assert_eq!(sign_in, 3);
    assert_eq!(
        subject,
        jig_domain_core::documents::Watched::Application {
            scope: people::ApplicationScope::Project(PROJECT),
            connector: wire::FORGE,
            subject: Token::new(forge::status_subject(PROJECT)),
        }
    );
    assert_eq!(window, jig_domain_core::documents::Window { rows: 2, after: None });
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    for (answer, expected) in [
        (Some(root::ApplicationAnswer::Looked(forge::LookedAnswer::Looked)), w::Outcome::Looked),
        (
            Some(root::ApplicationAnswer::Looked(forge::LookedAnswer::TooLarge)),
            w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::TooLarge }),
        ),
        (None, w::Outcome::Unknown),
    ] {
        let bytes = family::answer(answer, &w::CEILINGS, &jig).unwrap();
        assert_eq!(w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome, expected);
    }
    for (last_landed, brief, previous, unpaid, writing_since, brief_deferred) in [
        (None, None, None, true, None, true),
        (
            Some(skein_lib::Wall::from_nanos(123)),
            Some(forge::Brief {
                points: Box::new([
                    b"Sign-in landed.".as_slice().into(),
                    b"Settings are under way.".as_slice().into(),
                    b"Tests failing.".as_slice().into(),
                    b"More follows.".as_slice().into(),
                ]),
                tones: Box::new([forge::PointTone::Landed, forge::PointTone::Moving, forge::PointTone::Trouble]),
                purposes: Box::new([forge::Purpose {
                    name: b"Settings".as_slice().into(),
                    pieces: Box::new([12, 57]),
                }]),
                at: skein_lib::Wall::from_nanos(234),
                landed: 5,
                findings: Some([7; 32]),
                main: 3,
            }),
            Some(skein_lib::Wall::from_nanos(345)),
            false,
            Some(789),
            false,
        ),
    ] {
        let last_main = last_landed.is_some().then_some(111);
        let read = last_landed.is_some().then_some(456);
        let (recent_main, walls): (&[u64], Box<[skein_lib::Wall]>) = if read.is_some() {
            (&[97, 111], Box::new([skein_lib::Wall::from_nanos(97), skein_lib::Wall::from_nanos(111)]))
        } else {
            (&[], Box::default())
        };
        let value = forge::StatusView {
            project: PROJECT,
            landed: 6,
            last_landed,
            brief: brief.clone(),
            unpaid,
            main: 4,
            last_main: optional_wall(last_main),
            seen_main: 1,
            read: optional_wall(read),
            read_main: if read.is_some() { 2 } else { 0 },
            writing: writing_since.is_some(),
            recent_main: walls,
            writing_since: optional_wall(writing_since),
            brief_deferred,
            status_agent: !brief_deferred,
            previous,
            seen: 2,
            queued: 3,
            red: true,
            branch: b"main".as_slice().into(),
        };
        let bytes = family::document(forge::Document::Status(value), &forges, &w::CEILINGS).unwrap();
        let record = jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes };
        let got = temper_client_domain_forge::forge::status::document(
            &record,
            temper_client_domain_forge::forge::Limits { field_bytes: 256, checks: 8 },
        )
        .unwrap();
        assert_eq!(got.unpaid, unpaid);
        assert_eq!(got.brief_deferred, brief_deferred);
        assert_eq!(got.status_agent, !brief_deferred);
        assert_eq!((got.main, got.last_main, got.seen_main), (4, last_main, 1));
        assert_eq!((got.read, got.read_main), (read, if read.is_some() { 2 } else { 0 }));
        assert_eq!((got.writing, got.writing_since), (writing_since.is_some(), writing_since));
        assert_eq!(got.recent_main.as_slice(), recent_main);
        assert_eq!(
            (got.project, got.landed, got.seen, got.queued, got.red, got.branch.as_ref()),
            (PROJECT, 6, 2, 3, true, b"main".as_slice())
        );
        assert_eq!(
            got.last_landed,
            match last_landed {
                Some(at) => Some(at.as_nanos()),
                None => None,
            }
        );
        assert_eq!(
            got.previous,
            match previous {
                Some(at) => Some(at.as_nanos()),
                None => None,
            }
        );
        assert_eq!(
            got.brief,
            match brief {
                Some(brief) => Some(w::StatusBrief {
                    points: List::from_boxed(brief.points),
                    purposes: List::from_boxed(Box::new([w::StatusPurpose {
                        name: b"Settings".as_slice().into(),
                        pieces: List::from_boxed(Box::new([12, 57])),
                    }])),
                    at: brief.at.as_nanos(),
                    landed: brief.landed,
                    main: brief.main,
                    tones: List::from_boxed(Box::new([
                        w::PointTone::Landed,
                        w::PointTone::Moving,
                        w::PointTone::Trouble,
                        w::PointTone::None,
                    ])),
                }),
                None => None,
            }
        );
    }
}
fn worst_changes_queues(limits: &crate::limits::Limits, from: &forge::ChangeFrom) -> Box<[forge::ChangesQueue]> {
    const REPOSITORY_BYTES: usize = 2048; // ChangesQueue.repository, the wire ceiling.
    const FIRST_BATCH_TASK: u64 = 2_000; // Above the task numbers used for the other rows.
    let from = Some(from.clone());
    let queue_count = limits.forge.changes.min(w::CEILINGS.changes_panel_queues);
    let mut queues = List::with_capacity(queue_count);
    // Each retained queue can hold a waiting change and a landing with a full batch.
    let batch_rows = w::CEILINGS.changes_queue_batch;
    let mut next_batch_task = FIRST_BATCH_TASK;
    for task in 0..queue_count {
        let waiter = forge::ChangesQueued {
            goal: from.clone(),
            chat: from.clone(),
            milestone: from.clone(),
            task: u64::from(task),
            title: Box::from([b't'; forge::LOGGED_TITLE_BYTES]),
            ready_since: skein_lib::Wall::EPOCH,
            checks_since: None,
        };
        let mut batch = List::with_capacity(batch_rows);
        for _ in 0..batch_rows {
            batch.push(forge::ChangesQueued { task: next_batch_task, ..waiter.clone() }).unwrap();
            next_batch_task = next_batch_task.checked_add(1).unwrap();
        }
        queues
            .push(forge::ChangesQueue {
                batch: batch.into_boxed(),
                waiting: 1,
                home: false,
                way: change::Way::Turn,
                in_flight: Some(forge::TrainLanding {
                    goal: from.clone(),
                    chat: from.clone(),
                    milestone: from.clone(),
                    task: u64::from(task) + 64,
                    member: u64::from(task) + 32,
                    round: 1,
                    step: forge::LandingStep::Probing,
                    probe: Some([0x33; 32]),
                    title: Box::from([b't'; forge::LOGGED_TITLE_BYTES]),
                    ready_since: skein_lib::Wall::EPOCH,
                    members: u16::try_from(limits.forge.landing_members.max(batch_rows + 1)).unwrap(),
                    since: skein_lib::Wall::from_nanos(u64::MAX),
                }),
                repository: Box::from([b'r'; REPOSITORY_BYTES]),
                branch: repeated(b'b', limits.forge.name_bytes),
                red: true,
                changes: Box::new([waiter]),
            })
            .unwrap();
    }
    queues.into_boxed()
}

fn worst_changes_document(limits: &crate::limits::Limits) -> forge::Document {
    let from = forge::ChangeFrom { task: 1, title: Box::from([b'f'; forge::LOGGED_TITLE_BYTES]) };
    let queues = worst_changes_queues(limits, &from);
    let from = Some(from);
    let work = Some(forge::WorkLanding {
        piece: forge::ChangeFrom { task: 2, title: Box::from([b'p'; 256]) },
        inside: Some(forge::ChangeFrom { task: 3, title: Box::from([b'i'; 256]) }),
    });
    let mut signed = List::with_capacity(u32::try_from(forge::SIGN_OFFS).unwrap());
    for _ in 0..forge::SIGN_OFFS {
        signed
            .push(forge::ChangesSigned {
                person: 1,
                head: [2; 32],
                at: skein_lib::Wall::EPOCH,
                name: Some(Box::from([b'n'; 256])),
            })
            .unwrap();
    }
    let mut landed = List::with_capacity(limits.forge.changes_landed);
    for task in 0..limits.forge.changes_landed {
        landed
            .push(forge::ChangesLanded {
                work: work.clone(),
                goal: from.clone(),
                chat: from.clone(),
                milestone: from.clone(),
                signed: signed.clone().into_boxed(),
                commit: [0xab; 32],
                default_branch: true,
                task: u64::from(task),
                title: Box::from([b't'; forge::LOGGED_TITLE_BYTES]),
                at: skein_lib::Wall::EPOCH,
            })
            .unwrap();
    }
    let mut landed_default = List::with_capacity(limits.forge.changes_landed_default);
    for task in 0..limits.forge.changes_landed_default {
        let mut row = landed.get(0).expect("stock has all-branch rows").clone();
        row.task = 1_000 + u64::from(task);
        landed_default.push(row).unwrap();
    }
    let mut signoffs = List::with_capacity(limits.forge.changes_landed);
    for row in &landed {
        signoffs
            .push(forge::ChangesSignOff { task: row.task, at: row.at, signed: Box::new([1; forge::SIGN_OFFS]) })
            .unwrap();
    }
    forge::Document::Changes(forge::ChangesView {
        catching_up: None,
        landed_default: landed_default.into_boxed(),
        landed_default_more: 0,
        landed_signoffs: Some(forge::ChangesSignOffHistory { rows: signoffs.into_boxed(), more: 0 }),
        project: 1,
        landing: repeated(b'b', limits.forge.name_bytes),
        queues,
        more: 0,
        landed: landed.into_boxed(),
        landed_more: 0,
        attending: Box::new([]),
        attending_more: 0,
    })
}

#[test]
fn the_worst_small_changes_document_fits_its_decision() {
    // The base includes every queue's inline batch slice, not its owned rows.
    const BASE_BYTES: usize = 204_952;
    let limits = crate::limits::stock();
    let document = worst_changes_document(&limits);
    let bytes = document.owned_bytes();
    // This charges both the shared Document enum's inline storage and the owned rows.
    let bytes_per_landed = size_of::<forge::ChangesLanded>()
        + 6 * forge::LOGGED_TITLE_BYTES
        + forge::SIGN_OFFS * (size_of::<forge::ChangesSigned>() + 256);
    let bytes_per_signoff = size_of::<forge::ChangesSignOff>() + forge::SIGN_OFFS * size_of::<u64>();
    // A row owns its title and the goal, chat and milestone titles.
    let bytes_per_batch_row = size_of::<forge::ChangesQueued>() + 4 * forge::LOGGED_TITLE_BYTES;
    let queue_count = limits.forge.changes.min(w::CEILINGS.changes_panel_queues);
    let batch_rows = usize::try_from(queue_count * w::CEILINGS.changes_queue_batch).unwrap();
    assert_eq!(
        bytes,
        BASE_BYTES
            + batch_rows * bytes_per_batch_row
            + 2 * usize::try_from(limits.forge.changes_landed).unwrap()
                * (size_of::<Option<forge::WorkLanding>>() + 2 * forge::LOGGED_TITLE_BYTES)
            + usize::try_from(limits.forge.changes_landed_default - limits.forge.changes_landed).unwrap()
                * bytes_per_landed
            + usize::try_from(limits.forge.changes_landed).unwrap() * bytes_per_signoff
    );
    assert!(
        bytes <= usize::try_from(limits.root.journal.result_bytes.max(limits.root.journal.transcript_bytes)).unwrap(),
        "changes document owns {bytes} bytes; allowance {}",
        limits.root.journal.result_bytes.max(limits.root.journal.transcript_bytes)
    );
    let jig = jig_protocol_config::stock();
    let panel_bound = w::ChangesPanel::encoded_bound(&w::CEILINGS).unwrap();
    assert!(
        panel_bound <= u64::from(jig.clients.wire.owned_record),
        "ChangesPanel bound {panel_bound} bytes; allowance {}",
        jig.clients.wire.owned_record
    );
    let bytes = family::document(document, &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
    assert!(u64::try_from(bytes.len()).unwrap() <= panel_bound);
    let record = jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes };
    let got = temper_client_domain_forge::forge::changes::panel(
        &record,
        temper_client_domain_forge::forge::Limits { field_bytes: 256, checks: 8 },
    )
    .unwrap();
    assert_eq!(got.queues.len(), queue_count);
    for queue in &got.queues {
        assert_eq!(queue.batch.len(), w::CEILINGS.changes_queue_batch);
        assert!(u32::from(queue.in_flight.as_ref().unwrap().members) > queue.batch.len());
    }
    assert_eq!(got.landed.len(), limits.forge.changes_landed);
    assert_eq!(got.landed_default.len(), limits.forge.changes_landed_default);
    assert_eq!(got.landed_default.last().unwrap().task, 999 + u64::from(limits.forge.changes_landed_default));
    for row in got.landed.iter().chain(&got.landed_default) {
        let work = row.work.as_ref().expect("piece on both histories");
        assert_eq!(work.piece.title.as_ref(), &[b'p'; 256]);
        assert_eq!(work.inside.as_ref().unwrap().title.as_ref(), &[b'i'; 256]);
    }
    let history = got.landed_signoffs.unwrap();
    assert_eq!(history.rows.len(), limits.forge.changes_landed);
    assert_eq!(history.rows.last().unwrap().signed.as_slice(), &[1; forge::SIGN_OFFS]);
}

#[test]
fn the_worst_ways_batch_answer_fits_its_decision() {
    let limits = crate::limits::stock();
    let delivery_bytes = limits.root.journal.result_bytes.max(limits.root.journal.transcript_bytes);
    let worst = w::WaysBatchAnswer::encoded_bound(&w::CEILINGS).unwrap();
    assert!(
        worst <= u64::from(delivery_bytes),
        "WaysBatchAnswer: {worst} encoded bytes; decision allowance: {delivery_bytes}"
    );
}

#[test]
fn the_worst_small_ways_document_fits_its_decision() {
    // A stock headline's bound.
    let limits = crate::limits::stock();
    let worst_view = w::ViewAnswer::encoded_bound(&w::CEILINGS).unwrap();
    let delivery_bytes = limits.root.journal.result_bytes.max(limits.root.journal.transcript_bytes);
    assert!(
        worst_view <= u64::from(delivery_bytes),
        "ViewAnswer: {worst_view} encoded bytes; decision allowance: {delivery_bytes}"
    );
    // The project's path isn't nested and has no gathering band.
    let card = worst_ways_card();
    let mut stops = List::uncapped();
    for _ in 0..ways::STOPS {
        stops
            .push(ways::Stop {
                needed: true,
                over: b"tests, review".as_slice().into(),
                actor: ways::Actor::Agent,
                step: ways::Step::ProduceMany,
                words: "produce ×n".as_bytes().into(),
                opens: ways::Opens::Charter(u32::MAX),
                card: card.clone(),
            })
            .unwrap();
    }
    let owner = repeated(b'o', limits.forge.name_bytes);
    let name = repeated(b'n', limits.forge.name_bytes);
    let path = ways::Path {
        repository: Some(skein_lib::bytes::concat(&[&owner, b"/", &name])),
        branch: repeated(b'b', limits.forge.name_bytes),
        stops: stops.into_boxed(),
        gathered: None,
    };
    let project = 7;
    let nested = worst_nested_ways_path(&path);
    let offered = worst_offered_ways(&nested);
    let gallery = worst_gallery_rows(&nested);
    let document = ways::WaysDocument {
        rules: worst_ways_rules(),
        project,
        own: path,
        may_change: true,
        files: worst_ways_files(),
        offered,
        gallery,
        writing: Some(ways::WaysWriting { task: u64::MAX, title: repeated(b't', w::CEILINGS.ways_writing_title) }),
        own_ways: true,
        written_default: Some(ways::WrittenDefault { key: Some(repeated(b'k', w::CEILINGS.written_default_key_some)) }),
        classes: Some(temper_protocol_reaches::largest()),
        stock: None,
    };
    let bytes = family::ways_panel(document.clone(), &w::CEILINGS).unwrap();
    let panel = wire::decode_ways_panel(&bytes, &w::CEILINGS).unwrap();
    assert_eq!(
        temper_protocol_reaches::classes_from(panel.classes.as_ref().unwrap()),
        *document.classes.as_ref().unwrap()
    );
    assert_eq!(panel.files.len(), w::CEILINGS.ways_panel_files);
    assert_eq!(panel.offered.len(), w::CEILINGS.ways_panel_offered);
    assert_worst_gallery(&panel);
    let writing = panel.writing.as_ref().expect("written change included");
    let expected = document.writing.as_ref().unwrap();
    assert_eq!((writing.task, &writing.title), (expected.task, &expected.title));
    assert!(panel.own_ways);
    assert_eq!(panel.rules.rows.len(), w::CEILINGS.path_rules_rows);
    assert_eq!(panel.rules.note.len(), usize::try_from(w::CEILINGS.path_rules_note).unwrap());
    assert_eq!(wire::decode_ways_panel(&bytes, &w::CEILINGS), Some(panel));
    let mut journal = root::Journal::uncapped(1, 0);
    let mut decision = root::Decision::decide(&mut journal, &limits.root.journal);
    decision
        .deliver(&limits.root.journal, root::Delivery::Ways { watcher: WATCHER, document: Box::new(document) })
        .unwrap();
    assert!(
        bytes.len() <= usize::try_from(delivery_bytes).unwrap(),
        "WaysPanel: {} encoded bytes; decision allowance: {delivery_bytes}",
        bytes.len()
    );
}

fn worst_ways_rules() -> ways::PathRules {
    let row = ways::PathRule {
        paths: repeated(b'p', w::CEILINGS.path_rule_paths),
        review: repeated(b'r', w::CEILINGS.path_rule_review),
        sign_off: repeated(b's', w::CEILINGS.path_rule_sign_off),
        lands: repeated(b'l', w::CEILINGS.path_rule_lands),
    };
    let mut rows = List::with_capacity(w::CEILINGS.path_rules_rows);
    for _ in 0..w::CEILINGS.path_rules_rows {
        rows.push(row.clone()).unwrap();
    }
    ways::PathRules { rows: rows.into_boxed(), note: repeated(b'n', w::CEILINGS.path_rules_note) }
}

fn assert_worst_gallery(panel: &w::WaysPanel) {
    assert_eq!(panel.gallery.as_slice().len(), temper_protocol_ways::gallery().len());
    for (row, entry) in panel.gallery.as_slice().iter().zip(temper_protocol_ways::gallery()) {
        if entry.kind == ways::GalleryKind::Way && entry.needs.is_none() {
            assert_eq!(row.path.as_ref().unwrap().stops.len(), w::CEILINGS.branch_path_stops);
        } else {
            assert!(row.path.is_none());
        }
    }
}

fn worst_nested_ways_path(own: &ways::Path) -> ways::Path {
    let mut stops = List::with_capacity(w::CEILINGS.branch_path_stops);
    for _ in 0..w::CEILINGS.branch_path_stops {
        stops.push(own.stops.first().unwrap().clone()).unwrap();
    }
    ways::Path {
        stops: stops.into_boxed(),
        gathered: Some(ways::Gathered { first: 2, end: 24, recipe: repeated(b'r', w::CEILINGS.gathered_recipe) }),
        ..own.clone()
    }
}

fn worst_offered_ways(path: &ways::Path) -> Box<[ways::WayRow]> {
    use forge::CopyExitTake::{Branch, Diff, Documents, Words};

    // A watch draws only good rows; exercise the row's full wire bounds here.
    let mut faults = List::with_capacity(w::CEILINGS.way_row_faults);
    for _ in 0..w::CEILINGS.way_row_faults {
        faults.push(repeated(b'f', w::CEILINGS.way_row_faults_item)).unwrap();
    }
    let row = ways::WayRow {
        name: repeated(b'n', w::CEILINGS.way_row_name),
        headline: repeated(b'h', w::CEILINGS.way_row_headline),
        line: Some(repeated(b'l', w::CEILINGS.way_row_line_some)),
        exit: Some(forge::CopyExitKind::Delegate),
        takes: Box::new([Diff, Branch, Words, Documents]),
        path: Some(path.clone()),
        faults: faults.into_boxed(),
    };
    let mut rows = List::with_capacity(w::CEILINGS.ways_panel_offered);
    for _ in 0..w::CEILINGS.ways_panel_offered {
        rows.push(row.clone()).unwrap();
    }
    rows.into_boxed()
}

fn worst_gallery_rows(nested: &ways::Path) -> Box<[ways::GalleryRow]> {
    let path = ways::Path {
        repository: Some(repeated(b'r', w::CEILINGS.branch_path_repository_some)),
        branch: repeated(b'b', w::CEILINGS.branch_path_branch),
        ..nested.clone()
    };
    let mut files = List::with_capacity(w::CEILINGS.gallery_row_files);
    for _ in 0..w::CEILINGS.gallery_row_files {
        files.push(repeated(b'f', w::CEILINGS.gallery_row_files_item)).unwrap();
    }
    let files = files.into_boxed();
    let mut rows = List::with_capacity(w::CEILINGS.ways_panel_gallery);
    // Use the compiled gallery's row and path counts, with every field at its byte and list bounds.
    for entry in temper_protocol_ways::gallery() {
        let held = entry.needs.is_some();
        rows.push(ways::GalleryRow {
            name: repeated(b'n', w::CEILINGS.gallery_row_name),
            kind: entry.kind,
            line: repeated(b'l', w::CEILINGS.gallery_row_line),
            needs: Some(repeated(b'n', w::CEILINGS.gallery_row_needs_some)),
            files: files.clone(),
            path: if entry.kind == ways::GalleryKind::Way && !held { Some(path.clone()) } else { None },
        })
        .unwrap();
    }
    rows.into_boxed()
}

fn worst_ways_files() -> Box<[ways::RepositoryFile]> {
    let mut files = List::with_capacity(w::CEILINGS.ways_panel_files);
    for repository in 1..=w::CEILINGS.ways_panel_files {
        let revision = forge::ChecksRevision { number: 1, commit: [1; 32] };
        files
            .push(ways::RepositoryFile {
                forge: 1,
                repository,
                name: repeated(b'n', w::CEILINGS.repository_file_name),
                stored: ways::FileState::Held(revision),
                taken: Some(revision),
                refused: Some(forge::DotTemperRefusal {
                    commit: Some([2; 32]),
                    observed: 2,
                    words: repeated(b'w', w::CEILINGS.file_refusal_words),
                }),
                not_taken: None,
            })
            .unwrap();
    }
    files.into_boxed()
}

fn worst_ways_card() -> ways::Card {
    let value_bytes = u32::try_from(ways::VALUE).unwrap();
    // Approval and tier stops are smaller: words and name at most 64 bytes,
    // with one fact of VALUE bytes for a tier, or two short approval facts.
    ways::Card {
        who: "an agent · repairs what a check or a review found, then goes back through them".as_bytes().into(),
        name: b"the coding agent".as_slice().into(),
        line: Some(repeated(b'l', w::CEILINGS.card_line_some)),
        facts: Box::new([
            ways::Fact { label: b"Model".as_slice().into(), value: repeated(b'm', value_bytes) },
            ways::Fact { label: b"Can".as_slice().into(), value: ways::can(true, true, true, true, false) },
            ways::Fact {
                label: b"Asked to".as_slice().into(),
                value: repeated(b'a', u32::try_from(ways::ASKED).unwrap()),
            },
        ]),
    }
}

fn repeated(byte: u8, count: u32) -> Box<[u8]> {
    let mut bytes = List::with_capacity(count);
    for _ in 0..count {
        bytes.push(byte).unwrap();
    }
    bytes.into_boxed()
}

#[test]
fn a_whole_party_document_fits_the_wire() {
    let mut rows = List::with_capacity(wire::DISMISSED);
    for goal in 0..u64::from(wire::DISMISSED) {
        rows.push(forge::PersonFact::GoalFrom { project: 1, chat: 7, goal, at: 0 }).unwrap();
    }
    let bytes =
        family::document(forge::Document::Dismissals(rows.into_boxed()), &fixtures::forge_table(&[]), &w::CEILINGS)
            .unwrap();
    let document = wire::decode_dismissals(&bytes, &w::CEILINGS).unwrap();
    assert_eq!(document.dismissed.len(), wire::DISMISSED);
    for (goal, fact) in document.dismissed.iter().enumerate() {
        let w::PersonFact::GoalFrom(value) = fact else { panic!("goal fact") };
        assert_eq!((value.project, value.chat, value.goal), (1, 7, u64::try_from(goal).unwrap()));
    }
}
fn away_family(exchange: kit::ToApplication) -> root::Event {
    family::to_root(
        &jig_protocol_config::Directories::working(),
        exchange,
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap()
}
fn dial_request(request: w::Request) -> root::Application {
    let requesting = w::Requesting { request };
    let root::Event::Party(root::PartyInput::Application { scope, reply_to, sign_in, key, digest, carried, request }) =
        away_family(exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&requesting)))
    else {
        panic!("a typed application")
    };
    assert_eq!(scope, people::ApplicationScope::Project(7));
    assert_eq!(reply_to, REPLY);
    assert_eq!(sign_in, 3);
    assert_eq!(key, REQUEST_KEY);
    assert_eq!(digest, [7; 32]);
    assert_eq!(carried, None);
    request
}
fn optional_wall(nanos: Option<u64>) -> Option<skein_lib::Wall> {
    match nanos {
        Some(nanos) => Some(skein_lib::Wall::from_nanos(nanos)),
        None => None,
    }
}
fn dial_answer(answer: Option<root::ApplicationAnswer>) -> w::Outcome {
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    let bytes = family::answer(answer, &w::CEILINGS, &jig).unwrap();
    w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().outcome
}
#[test]
fn set_dial_reads_as_the_forges_event() {
    const PROJECT: u32 = 9; // Deliberately differs from the envelope's project 7.
    for (wire, position) in [
        (w::ReachDial::HandsOn, forge::DialPosition::HandsOn),
        (w::ReachDial::AsSet, forge::DialPosition::AsSet),
        (w::ReachDial::HandsOff, forge::DialPosition::HandsOff),
    ] {
        assert_eq!(
            dial_request(w::Request::SetDial(w::SetDial { project: PROJECT, position: wire })),
            root::Application::SetDial { project: PROJECT, position }
        );
    }
    for (answer, expected) in [
        (Some(root::ApplicationAnswer::SetDial(forge::SetDialAnswer::Dial)), w::Outcome::Dial),
        (
            Some(root::ApplicationAnswer::SetDial(forge::SetDialAnswer::TooLarge)),
            w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::TooLarge }),
        ),
        (None, w::Outcome::Unknown),
    ] {
        assert_eq!(dial_answer(answer), expected);
    }
}
#[test]
fn overturn_reads_as_the_forges_event() {
    const PROJECT: u32 = 9;
    const NUMBER: u32 = 12;
    assert_eq!(
        dial_request(w::Request::Overturn(w::Overturn { project: PROJECT, number: NUMBER })),
        root::Application::Overturn { project: PROJECT, number: NUMBER }
    );
    for (answer, expected) in [
        (Some(root::ApplicationAnswer::Overturn(forge::OverturnAnswer::Overturned)), w::Outcome::Overturned),
        (
            Some(root::ApplicationAnswer::Overturn(forge::OverturnAnswer::Already)),
            w::Outcome::OverturnRefused(w::OverturnRefused { reason: w::OverturnRefusal::Already }),
        ),
        (
            Some(root::ApplicationAnswer::Overturn(forge::OverturnAnswer::Unknown)),
            w::Outcome::OverturnRefused(w::OverturnRefused { reason: w::OverturnRefusal::Unknown }),
        ),
        (None, w::Outcome::Unknown),
    ] {
        assert_eq!(dial_answer(answer), expected);
    }
}
#[test]
fn dial_and_decided_subjects_are_scoped() {
    const PROJECT: u32 = 9;
    for (watch, scope, subject) in [
        (w::Watch::Dial, people::ApplicationScope::Own, forge::DIAL_SUBJECT),
        (
            w::Watch::Decided(w::DecidedSubject { project: PROJECT }),
            people::ApplicationScope::Project(PROJECT),
            forge::decided_subject(PROJECT),
        ),
    ] {
        let watching = w::Watching { watch };
        let root::Event::Party(root::PartyInput::Watch { watcher, sign_in, subject: got, window }) =
            away_family(watch_exchange(wire::FORGE, wire::CLIENT_VERSION, wire::watching(&watching)))
        else {
            panic!("an application watch")
        };
        assert_eq!(watcher, WATCHER);
        assert_eq!(sign_in, 3);
        assert_eq!(
            got,
            jig_domain_core::documents::Watched::Application {
                scope,
                connector: wire::FORGE,
                subject: Token::new(subject),
            }
        );
        assert_eq!(window, jig_domain_core::documents::Window { rows: 2, after: None });
    }
}
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table checks the dial and both decision lists through the family encoder"
)]
fn their_documents_encode() {
    const PROJECT: u32 = 9;
    const PARTY: u64 = 3;
    const REPAIR_GOAL: u64 = 47;
    for (wire, position) in [
        (w::ReachDial::HandsOn, forge::DialPosition::HandsOn),
        (w::ReachDial::AsSet, forge::DialPosition::AsSet),
        (w::ReachDial::HandsOff, forge::DialPosition::HandsOff),
    ] {
        let row = forge::Dial { party: PARTY, project: PROJECT, position };
        let bytes = family::document(
            forge::Document::Dials(forge::DialsView { rows: Box::new([row]) }),
            &fixtures::forge_table(&[]),
            &w::CEILINGS,
        )
        .unwrap();
        let got = wire::decode_dials(&bytes, &w::CEILINGS).unwrap();
        assert_eq!(got.rows.as_slice(), &[w::DialRow { project: PROJECT, position: wire }]);
    }
    for (overturned, goal) in [(false, None), (true, Some(REPAIR_GOAL))] {
        let linked =
            overturned.then_some(forge::DecisionAnswer { asker: 61, question: 78, head: Some(Box::from([b'3'; 64])) });
        let goal_title: Option<Box<[u8]>> =
            if goal.is_some() { Some(b"Repair the parser test".as_slice().into()) } else { None };
        let words = b"wording inside a spec";
        let row = forge::DecisionView {
            goal_title: goal_title.clone(),
            goal,
            number: 12,
            task: 51,
            at: skein_lib::Wall::from_nanos(44),
            question: b"Which?".as_slice().into(),
            took: b"First".as_slice().into(),
            why: b"Fits".as_slice().into(),
            overturned,
            reach: temper_protocol_reaches::Reach {
                kind: temper_protocol_reaches::Kind::Wording,
                class: temper_protocol_reaches::Class::Decide,
                reason: temper_protocol_reaches::Reason::Kind,
                under: 2,
                sets: 0,
                matched: 0,
                dial: temper_protocol_reaches::Dial::AsSet,
                words: skein_lib::Name::from_checked(words),
            },
            facts: Some(forge::DecidedTask {
                title: b"Change title".as_slice().into(),
                milestone: Some(forge::ChangeFrom { task: 50, title: b"Milestone title".as_slice().into() }),
                ended: Some(forge::DecidedEnd { at: skein_lib::Wall::from_nanos(46), done: true }),
            }),
            answered: linked.clone(),
        };
        let bytes = family::document(
            forge::Document::Decisions(forge::DecisionsView {
                project: PROJECT,
                rows: Box::new([row]),
                asked: Box::new([forge::AskedView {
                    number: 13,
                    task: 52,
                    at: skein_lib::Wall::from_nanos(45),
                    reach: temper_protocol_reaches::Reach {
                        kind: temper_protocol_reaches::Kind::Wording,
                        class: temper_protocol_reaches::Class::Decide,
                        reason: temper_protocol_reaches::Reason::Kind,
                        under: 0,
                        sets: 0,
                        matched: 0,
                        dial: temper_protocol_reaches::Dial::AsSet,
                        words: None,
                    },
                    answered: linked.clone(),
                }]),
                cut: overturned,
            }),
            &fixtures::forge_table(&[]),
            &w::CEILINGS,
        )
        .unwrap();
        let got = wire::decode_decisions(&bytes, &w::CEILINGS).unwrap();
        assert_eq!(got.project, PROJECT);
        assert_eq!(got.cut, overturned);
        let answered = match linked {
            Some(linked) => Some(w::Answered { asker: linked.asker, question: linked.question, head: linked.head }),
            None => None,
        };
        assert_eq!(got.asked.len(), 1);
        assert_eq!(got.asked.as_slice()[0].answered, answered);
        assert_eq!(
            (got.asked.as_slice()[0].number, got.asked.as_slice()[0].task, got.asked.as_slice()[0].at),
            (13, 52, 45)
        );
        assert_eq!(
            &got.asked.as_slice()[0].reach,
            &temper_protocol_reaches::reach_record(&temper_protocol_reaches::Reach {
                kind: temper_protocol_reaches::Kind::Wording,
                class: temper_protocol_reaches::Class::Decide,
                reason: temper_protocol_reaches::Reason::Kind,
                under: 0,
                sets: 0,
                matched: 0,
                dial: temper_protocol_reaches::Dial::AsSet,
                words: None,
            })
        );
        assert_eq!(
            got.rows.as_slice(),
            &[w::Decision {
                goal_title,
                goal,
                number: 12,
                task: 51,
                at: 44,
                question: b"Which?".as_slice().into(),
                took: b"First".as_slice().into(),
                why: b"Fits".as_slice().into(),
                overturned,
                reach: w::Reach {
                    kind: w::ReachKind::Wording,
                    class: w::ReachClass::Decide,
                    reason: w::ReachReason::Kind,
                    under: 2,
                    sets: 0,
                    matched: 0,
                    dial: w::ReachDial::AsSet,
                    words: words.as_slice().into(),
                },
                facts: Some(w::DecidedTask {
                    title: b"Change title".as_slice().into(),
                    milestone: Some(w::ChangeFrom { task: 50, title: b"Milestone title".as_slice().into() }),
                    ended: Some(w::DecidedEnd { at: 46, done: true }),
                }),
                answered,
            }]
        );
    }
    let forges = fixtures::forge_table(&[]);
    let bytes =
        family::document(forge::Document::Dials(forge::DialsView { rows: Box::new([]) }), &forges, &w::CEILINGS)
            .unwrap();
    assert!(wire::decode_dials(&bytes, &w::CEILINGS).unwrap().rows.is_empty());
    let bytes = family::document(
        forge::Document::Decisions(forge::DecisionsView {
            project: PROJECT,
            rows: Box::new([]),
            asked: Box::new([]),
            cut: false,
        }),
        &forges,
        &w::CEILINGS,
    )
    .unwrap();
    let got = wire::decode_decisions(&bytes, &w::CEILINGS).unwrap();
    assert_eq!(got.project, PROJECT);
    assert!(got.rows.is_empty());
}
#[test]
fn the_program_environment_read_goes_to_the_party() {
    let mut input = read_input(people::ApplicationScope::Deployment);
    if let kit::ToApplication::Read { record, sign_in, .. } = &mut input {
        *record = wire::reading(&w::Reading { read: w::Read::ProgramEnvironment });
        *sign_in = 3;
    }
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        input,
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .unwrap();
    let root::Event::Party(root::PartyInput::ForgeRead { reply, sign_in, scope, query }) = event else {
        panic!("party gates the environment")
    };
    assert_eq!(
        (reply, sign_in, scope, query),
        (REPLY, 3, people::ApplicationScope::Deployment, root::ForgeRead::ProgramEnvironment)
    );
}
#[test]
fn forge_read_encodes_the_environment() {
    let words = b"TEMPER_CONFIG='/config' TEMPER_DATA='/data' TEMPER_CACHE='/cache'";
    let bytes = family::forge_read(root::ForgeReadAnswer::ProgramEnvironment, words, &w::CEILINGS).unwrap();
    assert_eq!(wire::decode_program_environment_answer(&bytes, &w::CEILINGS).unwrap().environment.as_ref(), words);
}

#[test]
fn trying_an_account_preserves_its_fields_and_uses_own_scope() {
    for again in [false, true] {
        let record = w::Requesting { request: w::Request::TryAccount(w::TryAccount { account: u32::MAX, again }) };
        let event = away_family(exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&record)));
        let root::Event::Party(root::PartyInput::Application {
            reply_to,
            sign_in,
            key,
            digest,
            scope,
            carried,
            request,
        }) = event
        else {
            panic!("trial application")
        };
        assert_eq!(
            (reply_to, sign_in, key, digest, scope, carried),
            (REPLY, 3, REQUEST_KEY, [7; 32], people::ApplicationScope::Own, None)
        );
        assert_eq!(request, root::Application::Try { account: u32::MAX, again });
    }
}

#[test]
fn a_trial_wait_is_carried_as_jigs_current_task_run_wait_record() {
    use jig_domain_core::documents::{TaskRunWait, TaskSourceState, TaskWaitWhy};
    let rows = Box::new([root::TrialRow {
        account: 12,
        task: Some(31),
        took: None,
        step: temper_engine_domain_trials::Step::Starts,
        state: temper_engine_domain_trials::State::Running,
        run_wait: Some(TaskRunWait::Account {
            account: Some(12),
            source: Some(14),
            why: TaskWaitWhy::Source(TaskSourceState::Asking),
        }),
    }]);
    let bytes = family::trials(rows, &w::CEILINGS).unwrap();
    let document = w::Trials::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
    let bytes = document.rows.get(0).unwrap().run_wait.as_ref().unwrap();
    let mut reader = Reader::new(bytes);
    let wait = jig_client_protocol_wire::TaskRunWait::decode(&jig_client_protocol_wire::CEILINGS, &mut reader).unwrap();
    assert!(reader.is_empty());
    let jig_client_protocol_wire::TaskRunWait::Account(wait) = wait else { panic!("account wait") };
    assert_eq!((wait.account, wait.source), (Some(12), Some(14)));
    let jig_client_protocol_wire::TaskWaitWhy::Source(source) = &wait.why else { panic!("source wait") };
    assert_eq!((&source.state), &jig_client_protocol_wire::TaskSourceState::Asking);
}

#[test]
fn trials_encode_the_whole_document_in_its_order_and_with_its_bounds() {
    use root::TrialRow as Row;
    use skein_lib::Reader;
    use temper_engine_domain_trials::{Class, State, Step, Why};
    let states = [
        State::Running,
        State::Answered { seconds: 3 },
        State::Failed { why: Why::Refused },
        State::Failed { why: Why::Waited },
        State::Limited { reset: None },
        State::Limited { reset: Some(skein_lib::Wall::from_nanos(u64::MAX)) },
        State::Failed { why: Why::Ended { class: Class::Transient } },
        State::Failed { why: Why::Ended { class: Class::Infrastructure } },
        State::Failed { why: Why::Ended { class: Class::Permanent } },
        State::Failed { why: Why::Ended { class: Class::Run } },
        State::Failed { why: Why::Ended { class: Class::Agent } },
        State::Failed { why: Why::Ended { class: Class::Lost } },
        State::Failed { why: Why::Ended { class: Class::Invalid } },
        State::Failed { why: Why::Ended { class: Class::Refused } },
    ];
    let expected = [
        w::TrialState::Running,
        w::TrialState::Answered(w::TrialAnswered { seconds: 3 }),
        w::TrialState::Failed(w::TrialFailed { why: w::TrialWhy::Refused }),
        w::TrialState::Failed(w::TrialFailed { why: w::TrialWhy::Waited }),
        w::TrialState::Limited(w::TrialLimited { reset: None }),
        w::TrialState::Limited(w::TrialLimited { reset: Some(u64::MAX) }),
    ];
    for (index, state) in states.into_iter().enumerate() {
        let rows = Box::new([
            Row { account: 12, run_wait: None, task: Some(31), took: Some(14), step: Step::Answers, state },
            Row { account: 11, run_wait: None, task: None, took: None, step: Step::Starts, state: State::Running },
        ]);
        let bytes = family::trials(rows, &w::CEILINGS).expect("whole trial document");
        let mut reader = Reader::new(&bytes);
        let document = w::Trials::decode(&w::CEILINGS, &mut reader).unwrap();
        assert!(reader.is_empty());
        let rows = document.rows.into_boxed();
        assert_eq!(rows.len(), 2);
        assert_eq!(&rows[0].run_wait, &None);
        assert_eq!(&rows[1].run_wait, &None);
        assert_eq!(rows[0].account, 12);
        assert_eq!(rows[0].task, Some(31));
        assert_eq!(rows[0].took, Some(14));
        assert_eq!(rows[0].step, w::TrialStep::Answers);
        assert_eq!(rows[1].account, 11);
        assert_eq!(rows[1].task, None);
        assert_eq!(rows[1].took, None);
        assert_eq!(rows[1].step, w::TrialStep::Starts);
        if index < expected.len() {
            assert_eq!(&rows[0].state, &expected[index]);
        } else {
            let w::TrialState::Failed(failed) = &rows[0].state else { panic!("failed row") };
            let w::TrialWhy::Ended(ended) = &failed.why else { panic!("run ending") };
            let classes = [
                w::TrialClass::Transient,
                w::TrialClass::Infrastructure,
                w::TrialClass::Permanent,
                w::TrialClass::Run,
                w::TrialClass::Agent,
                w::TrialClass::Lost,
                w::TrialClass::Invalid,
                w::TrialClass::Refused,
            ];
            assert_eq!(ended.class, classes[index - expected.len()]);
        }
        let bounds = w::Limits { trials_rows: 0, ..w::CEILINGS };
        assert!(
            family::trials(
                Box::new([Row { account: 1, run_wait: None, task: None, took: None, step: Step::Starts, state }]),
                &bounds
            )
            .is_none()
        );
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "the same document pins row fields, optional sizes and delivery bounds")]
fn approvals_encode_each_row_with_its_kind_and_files_address() {
    const SIGN_OFF_AT: skein_lib::Wall = skein_lib::Wall::from_nanos(86_400_000_000_009);
    let forgejo = fixtures::forges().first().unwrap().clone();
    let mut github = forgejo.clone();
    github.number = 2;
    github.kind = crate::settings::Kind::GitHub;
    github.git = b"https://api.github.example".as_slice().into();
    github.web = Some(b"https://github.example".as_slice().into());
    let mut fake = forgejo.clone();
    fake.number = 3;
    fake.mode = forge::Mode::Fake;
    let forges = fixtures::forge_table(&[forgejo, github, fake]);
    let cases = [
        (
            1,
            root::YourReview::Counts,
            w::Kind::Forgejo,
            w::ApprovalYours::Counts,
            b"https://forge.example/org/repo/pulls/5/files".as_slice(),
        ),
        (
            2,
            root::YourReview::NoAccount,
            w::Kind::Github,
            w::ApprovalYours::NoAccount,
            b"https://github.example/org/repo/pull/5/files".as_slice(),
        ),
        (3, root::YourReview::TooFew, w::Kind::Forgejo, w::ApprovalYours::TooFew, b"".as_slice()),
        (4, root::YourReview::OtherRole, w::Kind::Forgejo, w::ApprovalYours::OtherRole, b"".as_slice()),
    ];
    let mut rows = List::with_capacity(4);
    for &(forge, yours, ..) in &cases {
        rows.push(root::ApprovalRow {
            task: u64::from(forge),
            project: 7,
            goal: Some(8),
            forge,
            owner: b"org".as_slice().into(),
            name: b"repo".as_slice().into(),
            pull: 5,
            title: b"Change".as_slice().into(),
            since: skein_lib::Wall::from_nanos(9),
            scope: 7,
            rule: 10,
            role: 1,
            required: 2,
            counted: 1,
            sets: Box::new([root::ApprovalSet { number: 1, name: b"vsr's protocol core".as_slice().into() }]),
            whole: false,
            yours,
            signed: Box::new([root::ApprovalPerson { person: 2, name: b"Sam".as_slice().into() }]),
            can_sign: Box::new([root::ApprovalPerson { person: 1, name: b"Ann".as_slice().into() }]),
            can_sign_more: 3,
            size: match forge {
                1 => Some(root::ApprovalSize { files: 4, additions: 142, deletions: 18, cut: false }),
                2 => Some(root::ApprovalSize { files: u32::MAX, additions: 142, deletions: 18, cut: true }),
                _ => None,
            },
            bound: if forge == 1 { Some(SIGN_OFF_AT) } else { None },
        })
        .unwrap();
    }
    let rows = rows.into_boxed();
    let document =
        root::Approvals { rows, more: 6, follows: Box::new([]), stock: Box::new([]), role_files: Box::new([]) };
    let bytes = family::approvals(document.clone(), &forges, &w::CEILINGS).unwrap();
    let decoded = wire::decode_approvals(&bytes, &w::CEILINGS).unwrap();
    assert_eq!(decoded.more, 6);
    assert_eq!(decoded.rows.len(), 4);
    for ((actual, row), (_, _, kind, yours, address)) in decoded.rows.iter().zip(document.rows.iter()).zip(&cases) {
        assert_eq!(actual.task, row.task);
        assert_eq!(actual.project, row.project);
        assert_eq!(actual.goal, row.goal);
        assert_eq!(actual.forge, row.forge);
        assert_eq!(&actual.kind, kind);
        assert_eq!(actual.owner.as_ref(), row.owner.as_ref());
        assert_eq!(actual.name.as_ref(), row.name.as_ref());
        assert_eq!(actual.pull, row.pull);
        assert_eq!(actual.address.as_ref(), *address);
        assert_eq!(actual.title.as_ref(), row.title.as_ref());
        assert_eq!(actual.since, row.since.as_nanos());
        assert_eq!((actual.scope, actual.rule, actual.role), (row.scope, row.rule, row.role));
        assert_eq!((actual.required, actual.counted), (row.required, row.counted));
        assert_eq!(actual.sets.len(), 1);
        assert_eq!(actual.sets.as_slice()[0].number, row.sets[0].number);
        assert_eq!(actual.sets.as_slice()[0].name.as_ref(), row.sets[0].name.as_ref());
        assert_eq!(actual.whole, row.whole);
        assert_eq!(&actual.yours, yours);
        assert_eq!(actual.signed.as_slice()[0].person, 2);
        assert_eq!(actual.signed.as_slice()[0].name.as_ref(), b"Sam");
        assert_eq!(actual.can_sign.as_slice()[0].person, 1);
        assert_eq!(actual.can_sign.as_slice()[0].name.as_ref(), b"Ann");
        assert_eq!(actual.can_sign_more, 3);
        let size = match &actual.size {
            Some(size) => Some(root::ApprovalSize {
                files: size.files,
                additions: size.additions,
                deletions: size.deletions,
                cut: size.cut,
            }),
            None => None,
        };
        assert_eq!(size, row.size);
        let bound = match actual.bound {
            Some(at) => Some(skein_lib::Wall::from_nanos(at)),
            None => None,
        };
        assert_eq!(bound, row.bound);
    }
    for limits in [w::Limits { approvals_rows: 3, ..w::CEILINGS }, w::Limits { approval_row_title: 0, ..w::CEILINGS }] {
        assert!(family::approvals(document.clone(), &forges, &limits).is_none());
    }
    let mut forges = forges;
    for (length, expected) in [(2048, 2048), (2049, 0)] {
        let length = length - b"/org/repo/pulls/5/files".len();
        let prefix = b"https://forge.example/";
        let mut base = skein_lib::Writer::new(length);
        base.put(prefix).unwrap();
        for _ in prefix.len()..length {
            base.put(b"x").unwrap();
        }
        forges.get_mut(1).unwrap().git = base.finish();
        let bytes = family::approvals(document.clone(), &forges, &w::CEILINGS).unwrap();
        let decoded = wire::decode_approvals(&bytes, &w::CEILINGS).unwrap();
        assert_eq!(decoded.rows.as_slice()[0].address.len(), expected);
    }
}

#[test]
fn findings_requests_keep_their_fields_and_admission_envelopes() {
    for (kind, expected_kind) in [
        (w::FindingKind::Qa, forge::FindingKind::Qa),
        (w::FindingKind::Flake, forge::FindingKind::Flake),
        (w::FindingKind::Red, forge::FindingKind::Red),
        (w::FindingKind::Review, forge::FindingKind::Review),
        (w::FindingKind::Feedback, forge::FindingKind::Feedback),
    ] {
        for (severity, expected_severity) in [
            (w::Severity::Low, forge::Severity::Low),
            (w::Severity::Medium, forge::Severity::Medium),
            (w::Severity::High, forge::Severity::High),
        ] {
            for area in [None, Some(b"tests".as_slice().into())] {
                assert_eq!(
                    dial_request(w::Request::FileFinding(w::FileFinding {
                        project: 3,
                        kind: kind.clone(),
                        severity: severity.clone(),
                        area: area.clone(),
                        title: b"Flaky boot".as_slice().into(),
                        body: b"boot timed out".as_slice().into(),
                        proof: Some(w::FindingProof::Person),
                        proof_why: Some(b"inspect it".as_slice().into()),
                    })),
                    root::Application::FileFinding(forge::FileFinding {
                        project: 3,
                        kind: expected_kind,
                        severity: expected_severity,
                        area,
                        title: b"Flaky boot".as_slice().into(),
                        body: b"boot timed out".as_slice().into(),
                        proof: Some(forge::FindingProof::Person),
                        proof_why: Some(b"inspect it".as_slice().into()),
                    })
                );
            }
        }
    }
    assert_eq!(
        dial_request(w::Request::HandFinding(w::HandFinding {
            project: 3,
            number: 27,
            area: b"tests".as_slice().into(),
            why: b"owns the boot".as_slice().into()
        })),
        root::Application::HandFinding(forge::HandFinding {
            project: 3,
            number: 27,
            area: b"tests".as_slice().into(),
            why: b"owns the boot".as_slice().into()
        })
    );
    for (act, expected) in [
        (w::Triage::Route(w::FindingRoute { task: u64::MAX }), forge::Triage::Route(u64::MAX)),
        (w::Triage::Backlog, forge::Triage::Backlog),
        (
            w::Triage::Proof(w::FindingProofAct {
                proof: w::FindingProof::Test,
                why: b"exercise it".as_slice().into(),
            }),
            forge::Triage::Proof(forge::ProofAct {
                proof: forge::FindingProof::Test,
                why: b"exercise it".as_slice().into(),
            }),
        ),
        (
            w::Triage::Drop(w::FindingDrop { reason: b"not reproducible".as_slice().into() }),
            forge::Triage::Drop(b"not reproducible".as_slice().into()),
        ),
    ] {
        assert_eq!(
            dial_request(w::Request::TriageFinding(w::TriageFinding { project: 3, number: 27, act })),
            root::Application::TriageFinding(forge::TriageFinding { project: 3, number: 27, act: expected })
        );
    }
}

#[test]
fn repair_and_blame_requests_keep_their_fields_and_pad_sha1_for_the_forge() {
    let more = List::from_boxed(Box::new([5, u32::MAX]));
    assert_eq!(
        dial_request(w::Request::TriageFinding(w::TriageFinding {
            project: 2,
            number: 3,
            act: w::Triage::Repair(w::FindingRepair {
                more,
                words: b"repair together".as_slice().into(),
                answered: Some(31),
                way: Some(b"goal".as_slice().into()),
            }),
        })),
        root::Application::TriageFinding(forge::TriageFinding {
            project: 2,
            number: 3,
            act: forge::Triage::Repair(forge::RepairAct {
                way: Some(b"goal".as_slice().into()),
                answered: Some(31),
                more: Box::new([5, u32::MAX]),
                words: b"repair together".as_slice().into()
            }),
        })
    );
    let mut sha1 = [0; 32];
    sha1.get_mut(..20).unwrap().fill(0x42);
    for (landing, expected) in
        [(None, None), (Some(repeated(0x42, 20)), Some(sha1)), (Some(repeated(0x43, 32)), Some([0x43; 32]))]
    {
        assert_eq!(
            dial_request(w::Request::TriageFinding(w::TriageFinding {
                project: 2,
                number: 3,
                act: w::Triage::Blame(w::FindingBlameAct { landing, why: b"this landing".as_slice().into() }),
            })),
            root::Application::TriageFinding(forge::TriageFinding {
                project: 2,
                number: 3,
                act: forge::Triage::Blame(forge::BlameAct {
                    landing: expected,
                    why: b"this landing".as_slice().into()
                }),
            })
        );
    }
}

#[test]
fn a_party_escalation_preserves_its_question_and_choices() {
    let question = b"Who should fix it?".as_slice();
    let context = b"It failed after landing.".as_slice();
    let choices: [Box<[u8]>; 2] = [b"Make a goal".as_slice().into(), b"Backlog".as_slice().into()];
    let noun = b"reds".as_slice();
    let phrase = b"in nightly".as_slice();
    for (because, expected) in
        [(w::EscalateBecause::Class, forge::Because::Class), (w::EscalateBecause::Decision, forge::Because::Decision)]
    {
        assert_eq!(
            dial_request(w::Request::TriageFinding(w::TriageFinding {
                project: 2,
                number: 4,
                act: w::Triage::Escalate(w::Escalate {
                    more: List::from_boxed(Box::new([5])),
                    question: question.into(),
                    context: context.into(),
                    choices: List::from_boxed(Box::new(choices.clone())),
                    noun: noun.into(),
                    phrase: phrase.into(),
                    repair: Some(0),
                    because,
                }),
            })),
            root::Application::TriageFinding(forge::TriageFinding {
                project: 2,
                number: 4,
                act: forge::Triage::Escalate(forge::EscalateAct {
                    more: Box::new([5]),
                    question: question.into(),
                    context: context.into(),
                    choices: Box::new(choices.clone()),
                    noun: noun.into(),
                    phrase: phrase.into(),
                    repair: Some(0),
                    because: expected,
                }),
            })
        );
    }
}

#[test]
fn triage_answers_name_the_escalation_not_a_goal() {
    assert_eq!(
        dial_answer(Some(root::ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Escalated(u64::MAX)))),
        w::Outcome::Triaged(w::Triaged { goal: None, escalation: Some(u64::MAX) }),
    );
}

#[test]
fn triage_answers_keep_the_repair_goal_and_long_refusal_words() {
    assert_eq!(
        dial_answer(Some(root::ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Repaired(u64::MAX)))),
        w::Outcome::Triaged(w::Triaged { goal: Some(u64::MAX), escalation: None })
    );
    assert_eq!(
        dial_answer(Some(root::ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Triaged))),
        w::Outcome::Triaged(w::Triaged { goal: None, escalation: None })
    );
    assert_eq!(
        dial_answer(Some(root::ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Refused(
            forge::FindingRefusal::Words(repeated(b'x', 1024))
        )))),
        w::Outcome::FindingRefused(w::FindingRefused {
            reason: w::FindingRefusal::Words(w::FindingWords { field: repeated(b'x', 1024) })
        })
    );
}

fn finding_holders() -> [(forge::Holder, w::Holder); 3] {
    [
        (forge::Holder::Task(u64::MAX), w::Holder::Task(w::HolderTask { number: u64::MAX })),
        (forge::Holder::Party(19), w::Holder::Party(w::HolderParty { number: 19 })),
        (forge::Holder::Role(5), w::Holder::Role(w::HolderRole { number: 5 })),
    ]
}
#[test]
fn findings_answers_preserve_each_refusal_and_its_owner() {
    for (answer, expected) in [
        (
            root::ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: 27 }),
            w::Outcome::Filed(w::Filed { number: 27 }),
        ),
        (root::ApplicationAnswer::HandFinding(forge::HandFindingAnswer::Handed), w::Outcome::Handed),
        (
            root::ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Triaged),
            w::Outcome::Triaged(w::Triaged { goal: None, escalation: None }),
        ),
    ] {
        assert_eq!(dial_answer(Some(answer)), expected);
    }
    let mut names = List::with_capacity(16);
    for _ in 0_u32..16 {
        names.push(repeated(b'a', 32)).unwrap();
    }
    let mut refusals = List::uncapped();
    for (reason, expected) in [
        (
            forge::FindingRefusal::NoArea(names.clone().into_boxed()),
            w::FindingRefusal::NoArea(w::FindingAreas { areas: names }),
        ),
        (forge::FindingRefusal::Full(128), w::FindingRefusal::Full(w::FindingsFull { count: 128 })),
        (forge::FindingRefusal::NoFinding, w::FindingRefusal::NoFinding),
        (forge::FindingRefusal::NoGoal, w::FindingRefusal::NoGoal),
        (forge::FindingRefusal::Ended, w::FindingRefusal::Ended),
        (
            forge::FindingRefusal::Words(b"title".as_slice().into()),
            w::FindingRefusal::Words(w::FindingWords { field: b"title".as_slice().into() }),
        ),
    ] {
        refusals.push((reason, expected)).unwrap();
    }
    for (holder, expected) in finding_holders() {
        refusals
            .push((
                forge::FindingRefusal::NotYours(holder),
                w::FindingRefusal::NotYours(w::FindingNotYours { holder: expected }),
            ))
            .unwrap();
    }
    for (reason, expected) in refusals.into_boxed() {
        for answer in [
            root::ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Refused(reason.clone())),
            root::ApplicationAnswer::HandFinding(forge::HandFindingAnswer::Refused(reason.clone())),
            root::ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Refused(reason)),
        ] {
            assert_eq!(
                dial_answer(Some(answer)),
                w::Outcome::FindingRefused(w::FindingRefused { reason: expected.clone() })
            );
        }
    }
    assert_eq!(dial_answer(None), w::Outcome::Unknown);
}

fn finding_row_pair() -> (forge::FindingRow, w::FindingRow) {
    let (holder, wire_holder) = finding_holders().into_iter().next().unwrap();
    (
        forge::FindingRow {
            number: 27,
            kind: forge::FindingKind::Red,
            severity: forge::Severity::Medium,
            area: Some(b"tests".as_slice().into()),
            state: forge::FindingState::Claimed,
            title: b"Flaky boot".as_slice().into(),
            holder,
            at: skein_lib::Wall::from_nanos(91),
            why: Some(b"owns boot".as_slice().into()),
            hander: Some(forge::Filer::Task(42)),
            goal: Some(820),
            reason: Some(b"duplicate".as_slice().into()),
            cleared: Some(forge::FindingClearing {
                tier: b"slow".as_slice().into(),
                run: 17,
                at: skein_lib::Wall::from_nanos(19),
            }),
            no_longer_run: None,
            delivery: None,
            tests: None,
            proof: forge::FindingProof::Runs,
            proof_why: None,
            claim: None,
            ask: None,
            proved: None,
        },
        w::FindingRow {
            goal: Some(820),
            reason: Some(b"duplicate".as_slice().into()),
            cleared: Some(w::FindingClearing { tier: b"slow".as_slice().into(), run: 17, at: 19 }),
            no_longer_run: None,
            delivery: None,
            tests: None,
            number: 27,
            kind: w::FindingKind::Red,
            severity: w::Severity::Medium,
            area: Some(b"tests".as_slice().into()),
            state: w::FindingState::Claimed,
            title: b"Flaky boot".as_slice().into(),
            holder: wire_holder,
            at: 91,
            why: Some(b"owns boot".as_slice().into()),
            hander: Some(w::Filer::Task(w::HolderTask { number: 42 })),
            proof: w::FindingProof::Runs,
            proof_why: None,
            claim: None,
            ask: None,
            proved: None,
        },
    )
}
fn retired_finding_row_pair() -> (forge::FindingRow, w::FindingRow) {
    let (mut row, mut expected) = finding_row_pair();
    row.number = 28;
    expected.number = 28;
    row.cleared = None;
    expected.cleared = None;
    row.no_longer_run = Some(b"nightly".as_slice().into());
    expected.no_longer_run = row.no_longer_run.clone();
    (row, expected)
}
#[test]
fn findings_watches_are_project_scoped_and_documents_keep_the_rows() {
    for (state, expected_state) in [
        (None, None),
        (Some(w::FindingState::New), Some(forge::FindingState::New)),
        (Some(w::FindingState::Routed), Some(forge::FindingState::Routed)),
        (Some(w::FindingState::Backlog), Some(forge::FindingState::Backlog)),
        (Some(w::FindingState::Dropped), Some(forge::FindingState::Dropped)),
        (Some(w::FindingState::Claimed), Some(forge::FindingState::Claimed)),
    ] {
        for mine in [false, true] {
            let watching = w::Watching {
                watch: w::Watch::Findings(w::FindingsSubject {
                    project: 3,
                    filter: w::FindingsFilter::Triage(w::FindingsTriage { state: state.clone(), mine }),
                }),
            };
            let root::Event::Party(root::PartyInput::Watch { watcher, sign_in, subject, window }) =
                away_family(watch_exchange(wire::FORGE, wire::CLIENT_VERSION, wire::watching(&watching)))
            else {
                panic!("findings watch")
            };
            assert_eq!(
                (watcher, sign_in, window),
                (WATCHER, 3, jig_domain_core::documents::Window { rows: 2, after: None })
            );
            assert_eq!(
                subject,
                jig_domain_core::documents::Watched::Application {
                    scope: people::ApplicationScope::Project(3),
                    connector: wire::FORGE,
                    subject: Token::new(
                        forge::findings_subject(3, forge::FindingsFilter::Triage { state: expected_state, mine })
                            .unwrap()
                    )
                }
            );
        }
    }
    for (filter, expected_key) in [
        (w::FindingsFilter::Goal(w::FindingsGoal { goal: 820 }), (1_u64 << 62_u32) | (1 << 41_u32) | 0x0334),
        (
            w::FindingsFilter::Milestone(w::FindingsMilestone { milestone: 812 }),
            (1_u64 << 62_u32) | (1 << 42_u32) | 0x032c,
        ),
        (w::FindingsFilter::Goal(w::FindingsGoal { goal: 1 << 41 }), u64::MAX),
        (w::FindingsFilter::Milestone(w::FindingsMilestone { milestone: u64::MAX }), u64::MAX),
    ] {
        let subject = w::FindingsSubject { project: 3, filter };
        let watching = w::Watching { watch: w::Watch::Findings(subject) };
        let root::Event::Party(root::PartyInput::Watch { subject, .. }) =
            away_family(watch_exchange(wire::FORGE, wire::CLIENT_VERSION, wire::watching(&watching)))
        else {
            panic!("findings watch")
        };
        assert_eq!(
            subject,
            jig_domain_core::documents::Watched::Application {
                scope: people::ApplicationScope::Project(3),
                connector: wire::FORGE,
                subject: Token::new(expected_key)
            }
        );
    }
    findings_document_keeps_rows_and_source();
}

fn findings_document_keeps_rows_and_source() {
    let (row, expected_row) = finding_row_pair();
    let (retired, expected_retired) = retired_finding_row_pair();
    let document = forge::Findings {
        reds_owed: 0,
        project: 3,
        rows: Box::new([retired, row]),
        areas: Box::new([forge::AreaRow {
            name: repeated(b'a', 32),
            words: repeated(b'w', 480),
            owner: Some(forge::settings::AreaOwner::Charter(6)),
            holder: None,
        }]),
        triager: Some(forge::settings::AreaOwner::Party(19)),
        holder: forge::Holder::Party(19),
        cut: true,
        areas_from: Some(forge::AreaRevision { number: 8, commit: [0xab; 32] }),
        roles_from: Some(Box::new(forge::findings::HeldRoles {
            revision: forge::AreaRevision { number: 9, commit: [0xab; 32] },
            roles: Box::new([forge::findings::RoleFrom {
                name: b"prover".as_slice().into(),
                task: 52,
                charter: b"checks".as_slice().into(),
                address: None,
            }]),
        })),
    };
    let bytes =
        family::document(forge::Document::Findings(document.clone()), &fixtures::forge_table(&[]), &w::CEILINGS)
            .unwrap();
    let got = wire::decode_findings(&bytes, &w::CEILINGS).unwrap();
    assert_eq!(got.project, 3);
    assert_eq!(got.rows.as_slice(), &[expected_retired, expected_row]);
    assert!(got.cut);
    assert_eq!(
        got.areas_from,
        Some(w::FileRevision {
            number: 8,
            commit: b"abababababababababababababababababababababababababababababababab".as_slice().into()
        })
    );
    let roles = got.roles_from.as_ref().unwrap();
    assert_eq!(roles.revision.number, 9);
    assert_eq!(roles.revision.commit.as_ref(), b"abababababababababababababababababababababababababababababababab");
    assert_eq!(
        roles.roles.as_slice(),
        &[w::RoleFrom {
            name: b"prover".as_slice().into(),
            task: 52,
            charter: b"checks".as_slice().into(),
            address: None,
        }]
    );
    assert_eq!(&got.holder, &w::Holder::Party(w::HolderParty { number: 19 }));
    assert_eq!(&got.triager, &Some(w::AreaOwner::Party(w::AreaParty { number: 19 })));
    let area = got.areas.iter().next().unwrap();
    assert_eq!(area.name.as_ref(), repeated(b'a', 32).as_ref());
    assert_eq!(area.words.as_ref(), repeated(b'w', 480).as_ref());
    assert_eq!(&area.owner, &Some(w::AreaOwner::Charter(w::AreaCharter { number: 6 })));
    assert_eq!(&area.holder, &None);
    assert!(
        family::document(
            forge::Document::Findings(document),
            &fixtures::forge_table(&[]),
            &w::Limits { findings_rows: 0, ..w::CEILINGS }
        )
        .is_none()
    );
}

#[path = "milestones.rs"]
mod milestones;

fn finding_blame_pair(
    strength: Option<forge::BlameStrength>,
) -> (Option<forge::FindingBlame>, Option<w::FindingBlame>) {
    let Some(strength) = strength else { return (None, None) };
    let expected_strength = match strength {
        forge::BlameStrength::Owned => w::BlameStrength::Owned,
        forge::BlameStrength::Suspected => w::BlameStrength::Suspected,
        forge::BlameStrength::Unblamed => w::BlameStrength::Unblamed,
        forge::BlameStrength::Moved => w::BlameStrength::Moved,
    };
    let mut landings = List::with_capacity(2);
    let mut expected_landings = List::with_capacity(2);
    for (commit, goal, milestone, person) in [([1; 32], 820, Some(812), Some(4)), ([2; 32], 821, None, None)] {
        landings
            .push(forge::BlamedLanding {
                members: Box::new([]),
                commit,
                goals: Box::new([forge::BlamedGoal { goal, milestone, person }]),
            })
            .unwrap();
        let mut goals = List::with_capacity(1);
        goals.push(w::BlamedGoal { goal, milestone, person }).unwrap();
        expected_landings.push(w::BlamedLanding { members: List::with_capacity(0), commit, goals }).unwrap();
    }
    (
        Some(forge::FindingBlame { strength, landings: landings.into_boxed(), moved: None }),
        Some(w::FindingBlame { strength: expected_strength, landings: expected_landings }),
    )
}

#[test]
fn finding_detail_projects_rate_and_trials_without_the_job() {
    const COMMIT: [u8; 32] = [3; 32];
    let (mut row, _) = finding_row_pair();
    row.kind = forge::FindingKind::Flake;
    let bytes = family::forge_read(
        root::ForgeReadAnswer::Finding(Some(Box::new(forge::FindingAnswer {
            row,
            body: Box::new([]),
            filer: forge::Filer::Party(19),
            blame: None,
            outlook: Box::new([]),
            rate: Some(forge::FlakeRate { failed: 1, opportunities: 2, frozen: true }),
            trials: Some(forge::FlakeTrials {
                claim: 1,
                pinned: Some(COMMIT),
                count: 31,
                passed: 2,
                cpu_ms: 125,
                job: Some(51),
                waited: true,
                log: Some(b"failed\xff".as_slice().into()),
            }),
        }))),
        b"",
        &w::CEILINGS,
    )
    .expect("finding detail encodes");
    let answer = wire::decode_finding_answer(&bytes, &w::CEILINGS).expect("finding detail decodes");
    let w::FindingResult::Finding(detail) = answer.result else { panic!("a finding detail") };
    assert_eq!(detail.rate, Some(w::FlakeRateRow { failed: 1, opportunities: 2, frozen: true }));
    assert_eq!(
        detail.trials,
        Some(w::FlakeTrialsRow {
            claim: 1,
            pinned: Some(COMMIT),
            count: 31,
            passed: 2,
            cpu_ms: 125,
            waited: true,
            log: Some(b"failed?".as_slice().into()),
        })
    );
}

#[test]
fn finding_reads_keep_their_scope_detail_and_absence() {
    let reading = w::Reading { read: w::Read::Finding(w::FindingRead { project: 7, number: 27 }) };
    let root::Event::Party(root::PartyInput::ForgeRead { reply, sign_in, scope, query }) =
        away_family(kit::ToApplication::Read {
            reply: REPLY,
            sign_in: 3,
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            record: wire::reading(&reading),
            window: jig_domain_core::documents::Window { rows: 1, after: None },
            scope: people::ApplicationScope::Project(7),
        })
    else {
        panic!("finding read")
    };
    assert_eq!(
        (reply, sign_in, scope, query),
        (REPLY, 3, people::ApplicationScope::Project(7), root::ForgeRead::Finding { project: 7, number: 27 })
    );
    for (filer, expected) in [
        (forge::Filer::Task(51), w::Filer::Task(w::HolderTask { number: 51 })),
        (forge::Filer::Party(19), w::Filer::Party(w::HolderParty { number: 19 })),
    ] {
        for strength in [
            None,
            Some(forge::BlameStrength::Owned),
            Some(forge::BlameStrength::Suspected),
            Some(forge::BlameStrength::Unblamed),
            Some(forge::BlameStrength::Moved),
        ] {
            let (row, expected_row) = finding_row_pair();
            let (blame, expected_blame) = finding_blame_pair(strength);
            let outlook: &[u8] = if strength.is_some() { b"Repair: you decide\nAttempts: 0 of 2" } else { b"" };
            let bytes = family::forge_read(
                root::ForgeReadAnswer::Finding(Some(Box::new(forge::FindingAnswer {
                    row,
                    body: repeated(b'b', 4096),
                    filer,
                    blame,
                    outlook: outlook.into(),
                    rate: None,
                    trials: None,
                }))),
                b"",
                &w::CEILINGS,
            )
            .unwrap();
            let answer = wire::decode_finding_answer(&bytes, &w::CEILINGS).unwrap();
            let w::FindingResult::Finding(detail) = &answer.result else { panic!("finding detail") };
            assert_eq!(detail.row.goal, Some(820));
            assert_eq!(
                answer.result,
                w::FindingResult::Finding(Box::new(w::FindingDetail {
                    row: expected_row,
                    body: repeated(b'b', 4096),
                    filer: expected.clone(),
                    blame: expected_blame,
                    outlook: outlook.into(),
                    rate: None,
                    trials: None,
                }))
            );
        }
    }
    let bytes = family::forge_read(root::ForgeReadAnswer::Finding(None), b"", &w::CEILINGS).unwrap();
    assert_eq!(wire::decode_finding_answer(&bytes, &w::CEILINGS).unwrap().result, w::FindingResult::NoFinding);
    let result = family::to_root(
        &jig_protocol_config::Directories::working(),
        kit::ToApplication::Read {
            reply: REPLY,
            sign_in: 3,
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            record: wire::reading(&reading),
            window: jig_domain_core::documents::Window { rows: 1, after: None },
            scope: people::ApplicationScope::Project(8),
        },
        &fixtures::forge_table(&[]),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    );
    let Err(reply) = result else { panic!("mismatched scope refused") };
    let kit::Event::Application(kit::FromApplication::Read { reply, family, record }) = *reply else {
        panic!("empty read answer")
    };
    assert_eq!((reply, family, record), (REPLY, wire::FORGE, None));
}

#[test]
fn landed_sign_offs_reach_the_clients_typed_changes_rows() {
    let signed = forge::ChangesSigned {
        person: 42,
        head: [3; 32],
        at: skein_lib::Wall::from_nanos(123_456_789),
        name: Some(b"Reviewer".as_slice().into()),
    };
    let row = forge::ChangesLanded {
        work: None,
        goal: None,
        chat: None,
        milestone: None,
        signed: Box::new([signed.clone()]),
        task: 51,
        title: b"Signed change".as_slice().into(),
        at: skein_lib::Wall::from_nanos(234_567_890),
        commit: [4; 32],
        default_branch: true,
    };
    let document = forge::Document::Changes(forge::ChangesView {
        catching_up: None,
        project: 7,
        landing: b"main".as_slice().into(),
        queues: Box::new([]),
        more: 0,
        landed: Box::new([row.clone()]),
        landed_more: 0,
        landed_default: Box::new([row]),
        landed_default_more: 0,
        landed_signoffs: None,
        attending: Box::new([]),
        attending_more: 0,
    });
    let bytes = family::document(document, &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
    let record = jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes };
    let got = temper_client_domain_forge::forge::changes::panel(
        &record,
        temper_client_domain_forge::forge::Limits { field_bytes: 256, checks: 8 },
    )
    .unwrap();
    for rows in [&got.landed, &got.landed_default] {
        let row = rows.get(0).unwrap();
        assert_eq!(row.signed.len(), 1);
        let sign = row.signed.get(0).unwrap();
        assert_eq!((sign.party, sign.head, sign.at), (signed.person, signed.head, signed.at.as_nanos()));
        assert_eq!(&sign.name, &signed.name);
    }
}

#[test]
fn ways_rows_and_note_cross_the_wire_only_within_their_bounds() {
    let (path, _) = ways_path();
    let mut document = ways_document(&path);
    document.rules = ways::PathRules {
        rows: Box::new([ways::PathRule {
            paths: b"protocol/**".as_slice().into(),
            review: b"an agent".as_slice().into(),
            sign_off: b"you".as_slice().into(),
            lands: b"once you sign off".as_slice().into(),
        }]),
        note: b"A sign-off is for one head.".as_slice().into(),
    };
    let bytes = family::ways_panel(document.clone(), &w::CEILINGS).unwrap();
    let panel = wire::decode_ways_panel(&bytes, &w::CEILINGS).unwrap();
    let rows = &panel.rules.rows;
    assert_eq!(rows.len(), 1);
    let row = rows.as_slice().first().unwrap();
    assert_eq!(
        (row.paths.as_ref(), row.review.as_ref(), row.sign_off.as_ref(), row.lands.as_ref()),
        (b"protocol/**".as_slice(), b"an agent".as_slice(), b"you".as_slice(), b"once you sign off".as_slice())
    );
    assert_eq!(panel.rules.note.as_ref(), document.rules.note.as_ref());
    for limits in [
        w::Limits { path_rules_rows: 0, ..w::CEILINGS },
        w::Limits { path_rule_paths: 10, ..w::CEILINGS },
        w::Limits { path_rule_review: 7, ..w::CEILINGS },
        w::Limits { path_rule_sign_off: 2, ..w::CEILINGS },
        w::Limits { path_rule_lands: 16, ..w::CEILINGS },
        w::Limits { path_rules_note: 25, ..w::CEILINGS },
    ] {
        assert!(family::ways_panel(document.clone(), &limits).is_none(), "{limits:?}");
    }
}

#[test]
fn a_single_landing_panel_has_no_train_or_round() {
    let mut view = landing_view();
    view.train = None;
    view.round.branch = Box::new([]);
    view.round.pull = None;
    view.round.combined = None;
    let bytes = family::document(forge::Document::Landing(view), &fixtures::forge_table(&[]), &w::CEILINGS)
        .expect("single landing panel");
    let panel = wire::decode_landing_panel(&bytes, &w::CEILINGS).expect("single landing panel");
    assert!(panel.round.is_none());
    assert!(panel.train.is_none());
    assert_eq!(panel.members.len(), 1);
}

#[test]
fn a_batch_panel_keeps_its_members_when_round_diagnostics_pass_the_wire_bound() {
    for extra in [0, 1] {
        let mut value = landing_view();
        let member = value.members[0].clone();
        value.members = Box::new([member.clone(), member]);
        value.members[1].change = 52;
        let bound = usize::try_from(w::CEILINGS.landing_round_failure).unwrap();
        value.round.failure = skein_lib::bytes::zeroed(bound + extra);
        value.round.failure.fill(b'x');
        let bytes = family::document(forge::Document::Landing(value), &fixtures::forge_table(&[]), &w::CEILINGS);
        assert!(bytes.is_some(), "diagnostic extra {extra} does not erase the landing");
        let bytes = bytes.unwrap();
        let panel = wire::decode_landing_panel(&bytes, &w::CEILINGS).unwrap();
        assert_eq!(panel.members.len(), 2);
        let failure = &panel.round.as_ref().unwrap().failure;
        assert_eq!(failure.len(), bound);
        assert_eq!(failure.ends_with(b"..."), extra == 1);
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one boundary story preserves queries, events and refusals")]
fn history_reads_and_replies_keep_the_project_query_events_and_refusals() {
    use forge::history as h;
    use skein_lib::Wall;
    let cursor = h::Cursor { upper: 40, after: 32 };
    let bytes: [u8; 17] = cursor.encode().as_ref().try_into().unwrap();
    for (of, expected) in [
        (w::HistoryOf::Project, h::Of::Project),
        (w::HistoryOf::Change(w::HistoryTask { task: 51 }), h::Of::Change(51)),
        (w::HistoryOf::Landing(w::HistoryTask { task: 61 }), h::Of::Landing(61)),
    ] {
        let reading = w::Reading {
            read: w::Read::History(w::HistoryRead {
                project: 7,
                of,
                since: Some(5),
                until: Some(9),
                after: Some(bytes),
            }),
        };
        let root::Event::Party(root::PartyInput::ForgeRead { reply, sign_in, scope, query }) =
            away_family(kit::ToApplication::Read {
                reply: REPLY,
                sign_in: 3,
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                record: wire::reading(&reading),
                window: jig_domain_core::documents::Window { rows: 0, after: None },
                scope: people::ApplicationScope::Project(7),
            })
        else {
            panic!("history read")
        };
        assert_eq!(
            (reply, sign_in, scope, query),
            (
                REPLY,
                3,
                people::ApplicationScope::Project(7),
                root::ForgeRead::History(h::Query {
                    project: 7,
                    of: expected,
                    since: Some(Wall::from_nanos(5)),
                    until: Some(Wall::from_nanos(9)),
                    after: Some(cursor)
                })
            )
        );
    }
    for (scope, after) in
        [(people::ApplicationScope::Project(8), bytes), (people::ApplicationScope::Project(7), [0; 17])]
    {
        let reading = w::Reading {
            read: w::Read::History(w::HistoryRead {
                project: 7,
                of: w::HistoryOf::Project,
                since: None,
                until: None,
                after: Some(after),
            }),
        };
        let result = family::to_root(
            &jig_protocol_config::Directories::working(),
            kit::ToApplication::Read {
                reply: REPLY,
                sign_in: 3,
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                record: wire::reading(&reading),
                window: jig_domain_core::documents::Window { rows: 0, after: None },
                scope,
            },
            &fixtures::forge_table(&[]),
            None,
            &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            None,
            &w::CEILINGS,
        );
        let Err(answer) = result else { panic!("wrong scope or cursor refused") };
        let kit::Event::Application(kit::FromApplication::Read { reply, family, record }) = *answer else {
            panic!("read refusal")
        };
        assert_eq!((reply, family, record), (REPLY, wire::FORGE, None));
    }
    let event = h::Event {
        project: 7,
        number: 33,
        at: Wall::from_nanos(6),
        source_at: Some(Wall::from_nanos(4)),
        change: 51,
        repository: skein_forge::api::Repository { forge: 2, repository: 3 },
        landing: Some(h::InLanding { task: 61, round: 2, unit: 1 }),
        head: Some([1; 32]),
        base: Some([2; 32]),
        operation: 99,
        attempt: 3,
        what: h::What::Formed { members: Box::new([h::Member { change: 51, unit: 1, head: [1; 32] }]), place: 1 },
        destination: None,
    };
    let encoded = family::forge_read(
        root::ForgeReadAnswer::History(h::Reply::Page {
            events: Box::new([event.clone()]),
            after: Some(cursor),
            upper: 40,
            whole_since: Some(Wall::from_nanos(3)),
        }),
        b"",
        &w::CEILINGS,
    )
    .unwrap();
    let answer = wire::decode_history_answer(&encoded, &w::CEILINGS).unwrap();
    let w::HistoryReply::Page(page) = &answer.result else { panic!("page") };
    assert_eq!((page.upper, &page.after, &page.whole_since), (40, &Some(bytes), &Some(3)));
    let mut outcomes = List::uncapped();
    for pair in [
        (h::JobOutcome::Done, w::HistoryJobOutcome::Done),
        (h::JobOutcome::Conflict, w::HistoryJobOutcome::Conflict),
        (h::JobOutcome::Timeout, w::HistoryJobOutcome::Timeout),
        (h::JobOutcome::Cancelled, w::HistoryJobOutcome::Cancelled),
        (h::JobOutcome::Lost, w::HistoryJobOutcome::Lost),
    ] {
        outcomes.push(pair).unwrap();
    }
    for (class, expected) in [
        (h::JobFailure::Unprepared, w::HistoryJobFailure::Unprepared),
        (h::JobFailure::Run, w::HistoryJobFailure::Run),
        (h::JobFailure::Result, w::HistoryJobFailure::Result),
        (h::JobFailure::Unstarted, w::HistoryJobFailure::Unstarted),
        (h::JobFailure::Undelivered, w::HistoryJobFailure::Undelivered),
        (h::JobFailure::Unknown, w::HistoryJobFailure::Unknown),
    ] {
        outcomes
            .push((
                h::JobOutcome::Failed { class },
                w::HistoryJobOutcome::Failed(w::HistoryJobFailed { class: expected }),
            ))
            .unwrap();
    }
    for (outcome, expected) in outcomes.into_boxed() {
        let bytes = family::forge_read(
            root::ForgeReadAnswer::History(h::Reply::Page {
                events: Box::new([h::Event {
                    what: h::What::JobEnded { job: h::Job::Merge, outcome },
                    ..event.clone()
                }]),
                after: None,
                upper: 40,
                whole_since: None,
            }),
            b"",
            &w::CEILINGS,
        )
        .unwrap();
        let reply = wire::decode_history_answer(&bytes, &w::CEILINGS).unwrap();
        let w::HistoryReply::Page(page) = &reply.result else { panic!("job history page") };
        let w::HistoryWhat::JobEnded(ended) = &page.events.get(0).unwrap().what else { panic!("job end") };
        assert_eq!(&ended.outcome, &expected);
    }
    let event = page.events.get(0).unwrap();
    assert_eq!(
        (event.project, event.number, event.change, event.at, event.source_at, event.operation, event.attempt),
        (7, 33, 51, 6, Some(4), 99, 3)
    );
    assert_eq!((event.repository.forge, event.repository.repository), (2, 3));
    assert_eq!((event.head, event.base), (Some([1; 32]), Some([2; 32])));
    let landing = event.landing.as_ref().unwrap();
    assert_eq!((landing.task, landing.round, landing.unit), (61, 2, 1));
    let w::HistoryWhat::Formed(formed) = &event.what else { panic!("formed fields") };
    assert_eq!((formed.place, formed.members.len()), (1, 1));
    let member = formed.members.get(0).unwrap();
    assert_eq!((member.change, member.unit, member.head), (51, 1, [1; 32]));
    for (reply, expected) in [
        (
            h::Reply::Gone { from: 32, first: Some(35) },
            w::HistoryReply::Gone(w::HistoryGone { from: 32, first: Some(35) }),
        ),
        (h::Reply::Gone { from: 40, first: None }, w::HistoryReply::Gone(w::HistoryGone { from: 40, first: None })),
        (h::Reply::Busy, w::HistoryReply::Busy),
    ] {
        let bytes = family::forge_read(root::ForgeReadAnswer::History(reply), b"", &w::CEILINGS).unwrap();
        assert_eq!(temper_client_domain_forge::forge::history::decode(&bytes), Some(expected));
    }
}

#[test]
fn history_replies_round_trip_settlements_and_conflict_left_reasons() {
    use forge::{history as h, preparation::HooksLeft};
    let event = h::Event {
        project: 7,
        number: 33,
        at: skein_lib::Wall::from_nanos(6),
        source_at: None,
        change: 52,
        repository: skein_forge::api::Repository { forge: 2, repository: 3 },
        landing: Some(h::InLanding { task: 61, round: 2, unit: 1 }),
        head: Some([1; 32]),
        base: Some([2; 32]),
        operation: 61,
        attempt: 2,
        what: h::What::Settled { with: h::With::Earlier, files: 3 },
        destination: None,
    };
    let mut events = List::uncapped();
    let mut expected = List::uncapped();
    events.push(event.clone()).unwrap();
    expected.push(w::HistoryWhat::Settled(w::HistorySettled { with: w::HistoryWith::Earlier, files: 3 })).unwrap();
    for (left, mapped) in [
        (None, None),
        (Some(HooksLeft::Left), Some(w::HistoryHooksLeft::Left)),
        (Some(HooksLeft::None), Some(w::HistoryHooksLeft::None)),
        (Some(HooksLeft::Failed), Some(w::HistoryHooksLeft::Failed)),
        (Some(HooksLeft::Time), Some(w::HistoryHooksLeft::Time)),
        (Some(HooksLeft::Deadline), Some(w::HistoryHooksLeft::Deadline)),
    ] {
        events
            .push(h::Event {
                number: event.number + u64::from(events.len()),
                what: h::What::Conflict { with: h::With::Branch, files: 0, left },
                ..event.clone()
            })
            .unwrap();
        expected
            .push(w::HistoryWhat::Conflict(w::HistoryConflict { with: w::HistoryWith::Branch, files: 0, left: mapped }))
            .unwrap();
    }
    let bytes = family::forge_read(
        root::ForgeReadAnswer::History(h::Reply::Page {
            events: events.into_boxed(),
            after: None,
            upper: 40,
            whole_since: None,
        }),
        b"",
        &w::CEILINGS,
    )
    .unwrap();
    let got = wire::decode_history_answer(&bytes, &w::CEILINGS).unwrap();
    let w::HistoryReply::Page(page) = got.result else { panic!("history page") };
    assert_eq!(page.events.len(), expected.len());
    for (got, expected) in page.events.iter().zip(&expected) {
        assert_eq!(&got.what, expected);
    }
}

#[test]
fn a_landing_repair_keeps_its_change_panel_readable() {
    for reason in [
        change::Repair::Landing { gate: 0 },
        change::Repair::LandingAt {
            gate: 0,
            candidate: [8; 32],
            settled: None,
            below: Some(change::Below { by_test: false, top: false, green: [7; 32], changes: [None; 4] }),
        },
    ] {
        let mut value = panel();
        value.step = forge::PanelStep::repairing(&reason);
        value.way = change::Way::Turn;
        value.in_landing = Some(61);
        value.runs = Some(88);
        let got = decoded_panel(value, &fixtures::forge_table(&[]));
        assert_eq!(got.step, repairing(w::Reason::Landing(w::GateReason { gate: 0 })));
        assert_eq!(got.in_landing, Some(61));
        assert_eq!(got.runs, Some(88));
    }
}

#[test]
fn tier_acts_translate_the_repository_reason_and_each_outcome() {
    for repository in
        [None, Some(w::DraftRepository { owner: b"acme".as_slice().into(), name: b"site".as_slice().into() })]
    {
        for (act, expected) in [
            (
                w::TierAct::Hold(w::TierHoldAct { reason: b"maintenance".as_slice().into() }),
                forge::TierAct::Hold { reason: b"maintenance".as_slice().into() },
            ),
            (w::TierAct::Release, forge::TierAct::Release),
        ] {
            let request = w::TierActRequest {
                project: 2,
                repository: repository.clone(),
                tier: b"browser".as_slice().into(),
                act,
            };
            let record = w::Requesting { request: w::Request::TierAct(request) };
            let event = family::to_root(
                &jig_protocol_config::Directories::working(),
                exchange(wire::FORGE, wire::CLIENT_VERSION, wire::requesting(&record)),
                &fixtures::forge_table(&[]),
                None,
                &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
                None,
                &w::CEILINGS,
            )
            .unwrap();
            let root::Event::Party(root::PartyInput::Application {
                reply_to,
                sign_in,
                key,
                digest,
                carried,
                request,
                ..
            }) = event
            else {
                panic!("tier request")
            };
            assert_eq!((reply_to, sign_in, key, digest, carried), (REPLY, 3, REQUEST_KEY, [7; 32], None));
            assert_eq!(
                request,
                root::Application::Tier(forge::TierActRequest {
                    project: 2,
                    repository: match repository.clone() {
                        Some(value) => {
                            let p = value;
                            Some(forge::DraftRepository { owner: p.owner, name: p.name })
                        }
                        None => None,
                    },
                    tier: b"browser".as_slice().into(),
                    act: expected
                })
            );
        }
    }
    for (value, expected) in [
        (Ok(()), None),
        (Err(forge::TierRefusal::NoRepository), Some(w::TierRefusal::NoRepository)),
        (Err(forge::TierRefusal::NoTier), Some(w::TierRefusal::NoTier)),
        (
            Err(forge::TierRefusal::Held { party: 19, reason: b"maintenance".as_slice().into() }),
            Some(w::TierRefusal::Held(w::TierHeldBy { party: 19, reason: b"maintenance".as_slice().into() })),
        ),
        (Err(forge::TierRefusal::NotHeld), Some(w::TierRefusal::NotHeld)),
        (Err(forge::TierRefusal::Words), Some(w::TierRefusal::Words)),
    ] {
        let jig = jig_protocol_config_fixtures::small().clients.wire;
        let bytes = family::answer(Some(root::ApplicationAnswer::Tier(value)), &w::CEILINGS, &jig).unwrap();
        let answer = w::Answer::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        let w::Outcome::Tier(answer) = answer.outcome else { panic!("tier outcome") };
        assert_eq!(answer.refusal, expected);
    }
}

#[test]
fn an_opened_panel_carries_its_source_and_taking_step() {
    for (step, expected) in [(forge::PanelStep::Taking, w::Step::Taking), (forge::PanelStep::Opening, w::Step::Opening)]
    {
        for kept in [None, Some([9; 32])] {
            for at in [None, Some([8; 32])] {
                let mut value = panel();
                value.step = step.clone();
                value.source = Some(forge::PanelSource { branch: b"docs/x".as_slice().into(), at, kept });
                let got = decoded_panel(value, &crate::forges::Forges::with_capacity(0));
                assert_eq!(&got.step, &expected);
                let source = got.source.as_ref().expect("opened source");
                assert_eq!(source.branch.as_ref(), b"docs/x");
                assert_eq!(source.at, at);
                assert_eq!(source.kept, kept);
            }
        }
    }
    assert_eq!(decoded_panel(panel(), &crate::forges::Forges::with_capacity(0)).source, None);
}

#[test]
fn full_tables_reach_the_client_wire_with_their_wall_and_words() {
    let words = b"2 of 2, held by entry 7 (task 1), entry 9 (task 2)".as_slice();
    let full = Box::new([
        forge::FullTable { table: forge::FullKind::Outbox, since: 17, words: words.into() },
        forge::FullTable {
            table: forge::FullKind::ReadAdmission,
            since: 19,
            words: b"2 of 2, held by pull 12 of work/hello, a write of work/hello".as_slice().into(),
        },
    ]);
    let bytes = family::forges(forge::Forges { rows: Box::new([]), full }, true, 0, &w::CEILINGS).unwrap();
    let document = wire::decode_forges(&bytes, &w::CEILINGS).unwrap();
    assert!(document.linked);
    assert_eq!(
        document.full.as_slice(),
        &[
            w::FullTable { table: w::FullKind::Outbox, since: 17, words: words.into() },
            w::FullTable {
                table: w::FullKind::ReadAdmission,
                since: 19,
                words: b"2 of 2, held by pull 12 of work/hello, a write of work/hello".as_slice().into()
            },
        ]
    );
}

#[test]
fn a_findings_document_translates_every_delivery_state() {
    use forge::findings::{DeferUntil, Delivery, HoldingState};
    use skein_lib::Wall;
    use w::{FindingDeferUntil as Until, FindingDelivery as WireDelivery, FindingHoldingState as WireState};

    let held = |state, raised| {
        Some(Delivery::Held(forge::HoldingView {
            task: 17817,
            generation: 2,
            since: Wall::from_nanos(10),
            state,
            raised,
        }))
    };
    let wire_held = |state, raised| {
        Some(WireDelivery::Held(w::FindingHeld { task: 17817, generation: 2, since: 10, state, raised }))
    };
    let deferred = |until, expected| {
        let words = b"grouping with 2/162".as_slice();
        (
            held(HoldingState::Deferred { until, words: words.into() }, false),
            wire_held(WireState::Deferred(w::FindingDeferred { until: expected, words: words.into() }), false),
        )
    };
    let pairs = [
        (None, None),
        (Some(Delivery::Unknown), Some(WireDelivery::Unknown)),
        (held(HoldingState::Delivered, true), wire_held(WireState::Delivered, true)),
        (held(HoldingState::Blocked, false), wire_held(WireState::Blocked, false)),
        (
            held(HoldingState::Heard { attempt: 3, at: Wall::from_nanos(20) }, false),
            wire_held(WireState::Heard(w::FindingHeard { attempt: 3, at: 20 }), false),
        ),
        deferred(DeferUntil::Answer { question: 41 }, Until::Answer(w::FindingAnswerCondition { question: 41 })),
        deferred(DeferUntil::Task { task: 57 }, Until::Task(w::FindingTaskCondition { task: 57 })),
        deferred(DeferUntil::At { at: Wall::from_nanos(30) }, Until::At(w::FindingTimeCondition { at: 30 })),
        (held(HoldingState::Settled, false), wire_held(WireState::Settled, false)),
    ];
    let mut rows = List::with_capacity(u32::try_from(pairs.len()).unwrap());
    let mut expected = List::with_capacity(u32::try_from(pairs.len()).unwrap());
    for (delivery, wire_delivery) in pairs {
        let (row, wire_row) = finding_row_pair();
        rows.push(forge::FindingRow { delivery, ..row }).unwrap();
        expected.push(w::FindingRow { delivery: wire_delivery, ..wire_row }).unwrap();
    }
    let value = forge::Findings {
        reds_owed: 0,
        project: 3,
        rows: rows.into_boxed(),
        areas: Box::new([]),
        triager: None,
        holder: forge::Holder::Party(19),
        cut: false,
        areas_from: None,
        roles_from: None,
    };
    let bytes = family::document(forge::Document::Findings(value), &fixtures::forge_table(&[]), &w::CEILINGS).unwrap();
    let doc = wire::decode_findings(&bytes, &w::CEILINGS).unwrap();
    assert_eq!(doc.rows.as_slice(), expected.as_slice());
}

#[test]
fn writing_ways_maps_the_batch_and_its_refusal() {
    let event = forge_request(&w::Requesting {
        request: w::Request::WriteWays(w::WriteWays {
            batch: w::WaysBatchRead {
                project: 19,
                offer: List::from_boxed(Box::new([b"quick".as_slice().into()])),
                default: Some(b"quick".as_slice().into()),
                files: List::from_boxed(Box::new([w::BatchFile {
                    path: b".temper/ways/quick.toml".as_slice().into(),
                    text: b"wrong".as_slice().into(),
                }])),
            },
        }),
    });
    let root::Event::Party(root::PartyInput::Application { request, reply_to, sign_in, key, digest, .. }) = event
    else {
        panic!("a writing application")
    };
    assert_eq!((reply_to, sign_in, key, digest), (REPLY, 3, REQUEST_KEY, [7; 32]));
    assert_eq!(
        request,
        root::Application::WriteWays(Box::new(root::WaysBatchRead {
            project: 19,
            offer: Box::new([b"quick".as_slice().into()]),
            default: Some(b"quick".as_slice().into()),
            files: Box::new([forge::DotTemperFile {
                path: b".temper/ways/quick.toml".as_slice().into(),
                bytes: b"wrong".as_slice().into()
            }]),
        }))
    );
    let faults: Box<[Box<[u8]>]> = Box::new([b".temper/ways/quick.toml: malformed".as_slice().into()]);
    let jig = jig_protocol_config_fixtures::small().clients.wire;
    let bytes = family::answer(
        Some(root::ApplicationAnswer::WaysRefused { faults: faults.clone(), past: 3 }),
        &w::CEILINGS,
        &jig,
    )
    .unwrap();
    let mut reader = Reader::new(&bytes);
    assert_eq!(
        w::Answer::decode(&w::CEILINGS, &mut reader).unwrap().outcome,
        w::Outcome::WaysRefused(w::WaysRefused { faults: List::from_boxed(faults), past: 3 })
    );
    assert!(reader.is_empty());
}

#[test]
fn copy_changes_read_and_answer_cross_the_engine_boundary() {
    let scope = people::ApplicationScope::Project(7);
    let task = 71;
    let path = b"src/old.rs";
    let input = kit::ToApplication::Read {
        reply: REPLY,
        sign_in: 3,
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        record: wire::reading(&w::Reading {
            read: w::Read::CopyChanges(w::CopyChangesRead {
                task,
                since: w::CopySince::Turn,
                path: Some(path.as_slice().into()),
                diff: true,
            }),
        }),
        scope,
        window: jig_domain_core::documents::Window { rows: 1, after: None },
    };
    let event = forge_exchange(input).unwrap();
    let root::Event::Party(root::PartyInput::ForgeRead { reply, sign_in, scope: seen, query }) = event else {
        panic!("copy changes read")
    };
    assert_eq!((reply, sign_in, seen), (REPLY, 3, scope));
    assert_eq!(
        query,
        root::ForgeRead::CopyChanges {
            task,
            query: root::CopyChangesQuery {
                since: root::CopySince::Turn,
                path: Some(path.as_slice().into()),
                diff: true,
            }
        }
    );

    let file = root::CopyChangedFile {
        path: b"src/new.rs".as_slice().into(),
        change: root::CopyFileChange::Renamed(root::CopyFileRename { from: path.as_slice().into() }),
        lines: root::CopyLines::Counted(root::CopyLineCounts { added: 0, removed: 0 }),
    };
    let changes = root::CopyChanges {
        from: [4; 32],
        to: [6; 32],
        files: Box::new([file]),
        cut: Some(b"z.rs".as_slice().into()),
        diff: Box::new([]),
        diff_cut: None,
    };
    let record =
        family::forge_read(root::ForgeReadAnswer::CopyChanges(Ok(Box::new(changes))), b"", &w::CEILINGS).unwrap();
    let mut reader = Reader::new(&record);
    assert_eq!(
        w::CopyChangesAnswer::decode(&w::CEILINGS, &mut reader).unwrap().result,
        w::CopyChangesShown::Changes(w::CopyChanges {
            from: [4; 32],
            to: [6; 32],
            files: List::from_boxed(Box::new([w::CopyChangedFile {
                path: b"src/new.rs".as_slice().into(),
                change: w::CopyFileChange::Renamed(w::CopyRenamed { from: path.as_slice().into() }),
                lines: w::CopyLines::Counted(w::CopyLineCounts { added: 0, removed: 0 }),
            }])),
            cut: Some(b"z.rs".as_slice().into()),
            diff: Box::new([]),
            diff_cut: None,
        })
    );
    assert!(reader.is_empty());
    let words: Box<[u8]> = b"forge timed out".as_slice().into();
    let record = family::forge_read(root::ForgeReadAnswer::CopyChanges(Err(words.clone())), b"", &w::CEILINGS).unwrap();
    assert_eq!(
        w::CopyChangesAnswer::decode(&w::CEILINGS, &mut Reader::new(&record)).unwrap().result,
        w::CopyChangesShown::Refused(w::CopyChangesRefusal { words })
    );
}

#[test]
fn chat_file_requests_and_refusal_cross_the_forge_wire() {
    const CHAT: u64 = 41;
    const FILE: u64 = 3;
    const NAME: &[u8] = b"shot.png";
    const SIZE: u32 = 70_000;
    const SHA256: [u8; 32] = [7; 32];
    const OFFSET: u32 = 65_536;
    const REFUSAL: &[u8] = b"task 41 holds no copy, so it takes no file";
    let client_limits = jig_protocol_config_fixtures::small().clients.wire;
    let bytes = skein_lib::bytes::zeroed(usize::try_from(SIZE - OFFSET).unwrap());
    for (wire_request, expected) in [
        (
            w::Request::SendFile(w::SendFile { task: CHAT, name: NAME.into(), size: SIZE, sha256: SHA256 }),
            forge::Ask::SendFile(forge::SendFile { task: CHAT, name: NAME.into(), size: SIZE, sha256: SHA256 }),
        ),
        (
            w::Request::FilePiece(w::FilePiece { task: CHAT, number: FILE, offset: OFFSET, bytes: bytes.clone() }),
            forge::Ask::FilePiece(forge::FilePiece { task: CHAT, number: FILE, offset: OFFSET, bytes }),
        ),
    ] {
        let event = forge_request(&w::Requesting { request: wire_request });
        let root::Event::Party(root::PartyInput::Application {
            reply_to,
            sign_in,
            key,
            digest,
            scope,
            carried: None,
            request: root::Application::Forge(ask),
        }) = event
        else {
            panic!("the keyed file request")
        };
        assert_eq!(
            (reply_to, sign_in, key, digest, scope),
            (REPLY, 3, REQUEST_KEY, [7; 32], people::ApplicationScope::Project(7))
        );
        assert_eq!(ask, expected);
        let answer = forge::FileAnswer::Refused(REFUSAL.into());
        let reply = family::answer(Some(root::ApplicationAnswer::File(answer)), &w::CEILINGS, &client_limits).unwrap();
        assert_eq!(
            w::Answer::decode(&w::CEILINGS, &mut Reader::new(&reply)).unwrap().outcome,
            w::Outcome::FileRefused(w::FileRefused { words: REFUSAL.into() })
        );
    }
}

#[test]
fn a_handed_file_read_crosses_the_boundary_in_scope() {
    const CHAT: u64 = 41;
    const FILE: u64 = 3;
    const FROM: u32 = 65_539;
    let scope = people::ApplicationScope::Project(7);
    let event = forge_exchange(kit::ToApplication::Read {
        reply: REPLY,
        sign_in: 3,
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        record: wire::reading(&w::Reading {
            read: w::Read::HandedFile(w::HandedFileRead { task: CHAT, number: FILE, from: FROM }),
        }),
        scope,
        window: jig_domain_core::documents::Window { rows: 1, after: None },
    })
    .unwrap();
    let root::Event::Party(root::PartyInput::ForgeRead { reply, sign_in, scope: seen, query }) = event else {
        panic!("handed file read")
    };
    assert_eq!(
        (reply, sign_in, seen, query),
        (REPLY, 3, scope, root::ForgeRead::HandedFile { task: CHAT, number: FILE, from: FROM })
    );
}

#[test]
fn handed_file_results_translate_to_the_client_wire() {
    const NAME: &[u8] = b"notes.md";
    const BYTES: &[u8] = b"notes\n";
    const SHA256: [u8; 32] = [7; 32];
    const FROM: u32 = 65_540;
    let size = FROM + u32::try_from(BYTES.len()).unwrap();
    for (value, result) in [
        (
            root::HandedFileResult::Piece(root::HandedFilePiece {
                name: NAME.into(),
                size,
                sha256: SHA256,
                from: FROM,
                bytes: BYTES.into(),
            }),
            w::HandedFileResult::Piece(w::HandedFilePiece {
                name: NAME.into(),
                size,
                sha256: SHA256,
                from: FROM,
                bytes: BYTES.into(),
            }),
        ),
        (root::HandedFileResult::Dropped, w::HandedFileResult::Dropped),
        (root::HandedFileResult::Unknown, w::HandedFileResult::Unknown),
    ] {
        let record = family::forge_read(root::ForgeReadAnswer::HandedFile(value), b"", &w::CEILINGS).unwrap();
        let mut reader = Reader::new(&record);
        assert_eq!(w::HandedFileAnswer::decode(&w::CEILINGS, &mut reader), Ok(w::HandedFileAnswer { result }));
        assert!(reader.is_empty());
    }
}

#[test]
fn piece_findings_require_the_exact_picked_project() {
    const PROJECT: u32 = 7;
    const TASK: u64 = 114;
    let record = w::Watching {
        watch: w::Watch::Findings(w::FindingsSubject {
            project: PROJECT,
            filter: w::FindingsFilter::Piece(w::FindingsPiece { task: TASK }),
        }),
    };
    let watch = wire::watching(&record);
    let window = jig_domain_core::documents::Window { rows: 0, after: None };
    for scope in [
        people::ApplicationScope::Own,
        people::ApplicationScope::Deployment,
        people::ApplicationScope::Project(PROJECT + 1),
        people::ApplicationScope::Project(PROJECT),
    ] {
        let watch = forge_exchange(kit::ToApplication::Watch {
            watcher: WATCHER,
            sign_in: 3,
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            record: watch.clone(),
            window,
            scope,
        });
        if scope == people::ApplicationScope::Project(PROJECT) {
            let Ok(root::Event::Party(root::PartyInput::Watch { subject, .. })) = watch else { panic!("scoped watch") };
            assert_eq!(
                subject,
                jig_domain_core::documents::Watched::Application {
                    scope,
                    connector: wire::FORGE,
                    subject: Token::new((1 << 62) | (1 << 43) | TASK),
                }
            );
        } else {
            let kit::Event::WatchRefused { .. } = *watch.expect_err("watch outside its project") else {
                panic!("scope refusal for watch")
            };
        }
    }
}

fn demo() -> crate::settings::Demo {
    crate::settings::Demo {
        provider: 3,
        key_file: b"demo/llm.key".as_slice().into(),
        story: forge::playground_story::Story::widget(),
        cues: Box::new([
            b"Add CSV export to widget".as_slice().into(),
            b"Fix widget's empty search state".as_slice().into(),
        ]),
    }
}

fn playground_read(row: Option<&forge::Playground>, demo: Option<&crate::settings::Demo>) -> Option<Box<[u8]>> {
    let Err(answer) = family::to_root(
        &jig_protocol_config::Directories::working(),
        read_input(people::ApplicationScope::Deployment),
        &fixtures::forge_table(&[]),
        demo,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        row,
        &w::CEILINGS,
    ) else {
        panic!("playground read")
    };
    let kit::Event::Application(kit::FromApplication::Read { reply, family, record }) = *answer else {
        panic!("playground answer")
    };
    assert_eq!((reply, family), (REPLY, wire::FORGE));
    record
}

#[test]
fn the_playground_read_answers_from_the_row_and_the_settings() {
    let mut demo = demo();
    demo.story.owner = b"studio".as_slice().into();
    demo.story.name = b"canvas".as_slice().into();
    for (state, project, expected) in [
        (forge::PlaygroundState::Starting, None, w::PlaygroundState::Starting),
        (forge::PlaygroundState::Laid, Some(13), w::PlaygroundState::Starting),
        (forge::PlaygroundState::Running, Some(13), w::PlaygroundState::Running),
        (forge::PlaygroundState::Resetting(forge::ResetStep::Project), Some(13), w::PlaygroundState::Resetting),
        (forge::PlaygroundState::Resetting(forge::ResetStep::Forge), Some(13), w::PlaygroundState::Resetting),
        (forge::PlaygroundState::Resetting(forge::ResetStep::Account), Some(13), w::PlaygroundState::Resetting),
    ] {
        let row = forge::Playground { forge: 9, project, account: Some(7), state };
        let record = playground_read(Some(&row), Some(&demo)).unwrap();
        let answer = wire::decode_playground_answer(&record, &w::CEILINGS).unwrap();
        assert_eq!((answer.forge, answer.project, answer.provider), (9, project, demo.provider));
        assert_eq!(&answer.state, &expected);
        assert_eq!(answer.owner.as_ref(), b"studio");
        assert_eq!(answer.name.as_ref(), b"canvas");
        assert_eq!(answer.cues.as_slice(), demo.cues.as_ref());
    }
}

#[test]
fn no_row_is_the_empty_answer() {
    assert!(playground_read(None, Some(&demo())).is_none());
    assert!(playground_read(None, None).is_none());
}

#[test]
fn playground_config_is_ready_whenever_demo_is_configured() {
    let demo = demo();
    let deadline = skein_lib::Duration::from_secs(10);
    for (demo, offered) in [(None, false), (Some(&demo), true)] {
        let config = crate::system::playground_config(demo, deadline);
        assert_eq!(config.is_some(), offered);
        if let Some(config) = config {
            assert_eq!(config.provider, demo.unwrap().provider);
            assert_eq!(config.deadline, deadline);
            assert_eq!(config.story, demo.unwrap().story);
        }
    }
}
