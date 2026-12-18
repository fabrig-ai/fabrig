//! The host owns secret/clearing/target evidence; Chromium owns navigation and re-entry.
use super::*;
use jig_client::contract as c;
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use skein_lib::{Reader, Token};
use skein_ui::{EntryKind, Role};
#[path = "host_tests_approve.rs"]
mod approve;
#[path = "host_tests_authorize.rs"]
mod authorize;
#[path = "host_tests_closing.rs"]
mod closing;
#[path = "host_tests_hidden.rs"]
mod hidden;
#[path = "host_tests_reload.rs"]
mod reload;
#[path = "host_tests_replay.rs"]
mod replay;
#[path = "host_tests_tab.rs"]
mod tab;
#[path = "host_tests_tasks.rs"]
mod tasks;
#[path = "host_tests_viewport.rs"]
mod viewport;
#[path = "host_tests_welcome.rs"]
mod welcome;
const KEY: &[u8] = b"private-host-key";
const ADDRESS: &[u8] = b"http://127.0.0.1:9/authorize?state=test";
fn fixture() -> Host {
    fixture_forges(None)
}
fn fixture_forges(forges: Option<&temper_client_protocol_wire::v1::Forges>) -> Host {
    let mut host =
        Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, temper_client_view::sign_in::Ways::NONE);
    host.root = root::unlinked(&host.env.limits, 11);
    host.event(Event::Start { address: Address::Accounts, kept: List::with_capacity(0), with: None });
    host.client(jig_client::Event::StartUnlinked { kept: List::with_capacity(0) });
    host.client(jig_client::Event::SignIn { with: jig_client::With::Transport });
    host.client(jig_client::Event::Up { up: jig_client::Up::Served { served: true } });
    let me = Token::new(0);
    let link =
        jig_client_protocol_link::Limits::new(host.env.limits.client.domain, limits::EXCHANGES).expect("link bounds");
    let mut frame =
        jig_client_protocol_link::translate::documents::frame(jig_client_test_records::frame_record(), &link)
            .expect("frame");
    frame.providers = List::with_capacity(1);
    frame
        .providers
        .push(c::ProviderOffer {
            provider: 17,
            name: c::DocumentText::complete(
                c::Text::new(Box::from(b"openai".as_slice()), 32).expect("provider name fits"),
            ),
            key_bytes: 4096,
            sign_in: true,
            signed_in_plan: true,
            key: true,
            programs: List::with_capacity(0),
            programs_cut: false,
            none: false,
            manage_usage: None,
        })
        .expect("one offered provider");
    host.client(jig_client::Event::Up {
        up: jig_client::Up::Watched { watch: me, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(frame))) },
    });
    if let Some(forges) = forges {
        deliver_forges(&mut host, forges);
    }
    host.requests();
    host
}
fn deliver_forges(host: &mut Host, forges: &temper_client_protocol_wire::v1::Forges) {
    let watch = host
        .out
        .iter()
        .find_map(|request| match request {
            Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Open { watch, subject: jig_client::Watchable::Family { .. }, .. },
                    },
            } => Some(*watch),
            Request::Client { .. }
            | Request::Unlinked { .. }
            | Request::Show { .. }
            | Request::Leave { .. }
            | Request::SignOut
            | Request::Dropped { .. }
            | Request::Screen { .. }
            | Request::KeepLook { .. }
            | Request::Pick { .. }
            | Request::Save { .. }
            | Request::KeepSignIn { .. }
            | Request::Tab { .. }
            | Request::Copy { .. }
            | Request::Push(_)
            | Request::Fact { .. } => None,
        })
        .expect("forges watch");
    host.client(jig_client::Event::Up {
        up: jig_client::Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: temper_client_protocol_wire::FORGE,
                version: temper_client_protocol_wire::CLIENT_VERSION,
                bytes: temper_client_protocol_wire::forges(forges),
            },
            digest: [0; 32],
        },
    });
}
fn fixture_at(path: &[u8]) -> Host {
    let mut host = fixture();
    host.went(path);
    host.requests();
    host
}
fn build(host: &mut Host) -> Vec<Patch> {
    host.patches()
}
fn node(host: &Host, role: Role, name: &[u8]) -> NodeId {
    host.view
        .tree()
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
        .expect("account control")
        .id
}
fn batch_admitted(host: &mut Host, exchange: u32, body: &[u8]) {
    let batch = w::Batch::decode(&w::CEILINGS, &mut Reader::new(body)).expect("batch");
    host.heard(Heard::Begun { exchange, status: 200 });
    let mut complete = true;
    for (place, member) in batch.members.into_boxed().into_iter().enumerate() {
        let reply = match member {
            w::Member::Open(_) => {
                w::OpenAnswer::Admitted.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding")
            }
            w::Member::Close(_) => {
                w::CloseAnswer::Closed.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding")
            }
            w::Member::Read(_) => {
                complete = false;
                continue; // These fixtures leave lone reads unanswered too.
            }
        };
        host.heard(batch_part(exchange, place, reply));
    }
    if complete {
        host.heard(Heard::Done { exchange });
    }
}
fn batch_part(exchange: u32, place: usize, reply: Box<[u8]>) -> Heard {
    let part = w::BatchReply { member: u16::try_from(place).expect("member"), reply: Some(reply) };
    let bytes = part.encode(&w::CEILINGS).expect("bounded fixture encoding");
    let mut frame = Vec::new();
    wire_piece(&mut frame, &bytes);
    Heard::Part { exchange, bytes: frame.into_boxed_slice() }
}

#[test]
fn the_reload_press_asks_the_browser_to_reload_once() {
    let mut host = fixture();
    host.client(jig_client::Event::Up { up: jig_client::Up::Served { served: false } });
    build(&mut host);
    let reload = node(&host, Role::Button, b"Reload");
    let idle = host.report(Report::Start);
    assert!(!idle.reload);
    let duties = host.report(Report::Act { node: reload, act: Act::Press });
    assert!(duties.reload);
    assert!(duties.departs());
    assert!(duties.navigate.is_none());
    assert!(duties.replace.is_none());
    assert!(!host.report(Report::Start).reload);
}

fn input(host: &mut Host, name: &[u8], value: &[u8]) -> Vec<Patch> {
    let field = node(host, Role::TextField, name);
    host.act(field, Act::Input { value: Box::from(value) });
    build(host)
}
fn send(host: &mut Host, name: &[u8]) -> Token {
    let button = node(host, Role::Button, name);
    host.act(button, Act::Press);
    host.client(jig_client::Event::Stored);
    host.out
        .iter()
        .find_map(|request| match request {
            Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { attempt, .. } },
            } => Some(*attempt),
            Request::Client { .. }
            | Request::Unlinked { .. }
            | Request::Show { .. }
            | Request::Leave { .. }
            | Request::SignOut
            | Request::Dropped { .. }
            | Request::Screen { .. }
            | Request::KeepLook { .. }
            | Request::Pick { .. }
            | Request::Save { .. }
            | Request::KeepSignIn { .. }
            | Request::Tab { .. }
            | Request::Copy { .. }
            | Request::Push(_)
            | Request::Fact { .. } => None,
        })
        .expect("account request left the host")
}
#[test]
fn the_key_patch_declares_a_secret_entry() {
    let mut host = fixture();
    host.went(b"/accounts/connect");
    build(&mut host);
    let way = node(&host, Role::Link, b"Add key");
    host.act(way, Act::Press);
    host.requests();
    let patches = build(&mut host);
    let key = node(&host, Role::TextField, b"Key (pasted once)");
    let made =
        patches
            .iter()
            .find_map(|patch| {
                if let Patch::Insert { nodes, .. } = patch { nodes.iter().find(|made| made.id == key) } else { None }
            })
            .expect("inserted key field");
    assert_eq!(made.attribute.entry, Some(EntryKind::Secret));
    assert!(made.value.as_ref().expect("empty field").text.is_empty());
    let patches = input(&mut host, b"Key (pasted once)", KEY);
    assert!(!format!("{patches:?} {:?}", host.view).contains("private-host-key"));
}
#[test]
fn sending_a_key_emits_the_empty_value_patch() {
    let mut host = fixture();
    host.went(b"/accounts/connect");
    build(&mut host);
    let way = node(&host, Role::Link, b"Add key");
    host.act(way, Act::Press);
    host.requests();
    build(&mut host);
    input(&mut host, b"Key (pasted once)", KEY);
    let key = node(&host, Role::TextField, b"Key (pasted once)");
    send(&mut host, b"Add key");
    let patches = build(&mut host);
    assert!(
        patches
            .iter()
            .any(|patch| matches!(patch,Patch::Value {node,value:Some(value)} if *node==key && value.text.is_empty()))
    );
}
#[test]
fn a_key_never_reaches_the_small_store_output() {
    let mut host = fixture();
    host.went(b"/accounts/connect");
    build(&mut host);
    let way = node(&host, Role::Link, b"Add key");
    host.act(way, Act::Press);
    host.requests();
    build(&mut host);
    input(&mut host, b"Key (pasted once)", KEY);
    send(&mut host, b"Add key");
    let requests = host.requests();
    assert!(
        !requests.iter().any(|request| matches!(request, Asked::Save { .. })),
        "carried requests are not small-store writes"
    );
}
#[test]
fn the_external_href_is_the_supplied_sign_in_address() {
    let mut host = fixture();
    host.went(b"/accounts/connect");
    build(&mut host);
    let attempt = send(&mut host, b"Continue with ChatGPT");
    host.client(jig_client::Event::Up {
        up: jig_client::Up::Answer {
            attempt,
            envelope: skein_lib::RequestEnvelope::Final,
            answer: Some(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                c::DocumentOutcome::AccountSignInStarted { source: 43, address: Box::from(ADDRESS) },
            )))),
            why: None,
        },
    });
    build(&mut host);
    let link = host
        .view
        .tree()
        .nodes()
        .iter()
        .find(|node| node.external.as_deref() == Some(ADDRESS))
        .expect("sign-in address")
        .id;
    assert_eq!(host.href(link).as_deref(), Some(ADDRESS));
}
#[test]
fn the_brand_href_navigates_inside_the_app() {
    let mut host = fixture_at(b"/welcome");
    build(&mut host);
    let link = node(&host, Role::Link, b"temper");
    assert_eq!(host.href(link).as_deref(), Some(b"/home".as_slice()));
    host.went(b"/welcome?at=forge");
    build(&mut host);
    let link = node(&host, Role::Link, b"temper");
    host.act(link, Act::Press);
    host.requests();
    assert_eq!(host.show, Some((Box::from(b"/home".as_slice()), false)));
}

#[test]
fn a_filter_chosen_pushes_the_inbox_at_its_query() {
    let mut host = fixture_at(b"/needs");
    host.went(b"/needs?kind=question");
    build(&mut host);
    assert_eq!(
        host.address,
        Address::Inbox { filter: Filter { kind: Some(root::address::Kind::Question), ..Filter::ALL } }
    );
    assert!(
        host.view
            .tree()
            .nodes()
            .iter()
            .any(|node| node.role == Role::Main && node.styles.as_slice().contains(&temper_client_view::look::NEEDS))
    );
    assert!(
        !host
            .view
            .tree()
            .nodes()
            .iter()
            .any(|node| node.role == Role::Button && node.name.as_deref() == Some(b"All kinds"))
    );
}
#[test]
fn a_load_at_a_filtered_address_opens_the_inbox_filtered() {
    let mut host = fixture_at(b"/needs?kind=question");
    build(&mut host);
    assert_eq!(
        host.address,
        Address::Inbox { filter: Filter { kind: Some(root::address::Kind::Question), ..Filter::ALL } }
    );
    assert_eq!(host.show, None);
    assert!(
        host.view
            .tree()
            .nodes()
            .iter()
            .any(|node| node.role == Role::Main && node.styles.as_slice().contains(&temper_client_view::look::NEEDS))
    );
}
#[test]
fn a_stale_filter_link_opens_less_filtered_at_its_printed_address() {
    let mut host = fixture_at(b"/needs?kind=reply&project=3");
    build(&mut host);
    assert!(
        host.view
            .tree()
            .nodes()
            .iter()
            .any(|node| node.role == Role::Main && node.styles.as_slice().contains(&temper_client_view::look::NEEDS))
    );
    assert_eq!(host.address, Address::Inbox { filter: Filter { project: Some(3), ..Filter::ALL } });
    assert_eq!(host.show, Some((Box::from(b"/needs?project=3".as_slice()), true)));
}

#[test]
fn the_web_preset_sends_a_whole_suggested_request() {
    assert!(limits::client().client.domain.text >= temper_client_protocol_wire::CUE_BYTES);
}

// Wire fixtures keep the regression on Host's linked root and public transport surface.

fn owned(record: Box<[u8]>) -> jig_client_protocol_wire::Owned {
    use jig_client_protocol_wire as w;
    use jig_client_protocol_wire::VERSION;
    w::Owned { owner: w::Owner::Jig, version: VERSION, record }
}
fn streamed(host: &mut Host, event: &w::StreamEvent) {
    host.heard(Heard::Piece { bytes: stream_bytes(event) });
}
fn stream_bytes(event: &w::StreamEvent) -> Box<[u8]> {
    use skein_lib::base64::{self, Alphabet};
    let bytes = event.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding");
    let size = base64::encoded_len(Alphabet::Standard, u32::try_from(bytes.len()).expect("fixture fits"))
        .expect("base64 fits");
    let mut writer = skein_lib::Writer::new(usize::try_from(size).expect("fixture fits"));
    base64::encode(Alphabet::Standard, &bytes, &mut writer).expect("measured base64");
    let mut piece = b"data: ".to_vec();
    piece.extend_from_slice(&writer.finish());
    piece.extend_from_slice(b"\n\n");
    piece.into_boxed_slice()
}
#[test]
fn the_first_task_activity_answer_survives_transport_sign_in() {
    use jig_client_protocol_wire as w;
    use jig_client_protocol_wire::VERSION;
    use skein_lib::{Duration, Reader};
    use temper_client_protocol_wire as wire;
    // task_record's chip is task 7; the answer carries one committed run marker.
    const TASK_PATH: &[u8] = b"/tasks/7";
    const RUN: u64 = 44;
    const ONE_LINE: u32 = 1;
    let mut host =
        Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, temper_client_view::sign_in::Ways::NONE);
    host.start(TASK_PATH, Vec::new(), None);
    assert!(host.requests().iter().any(|request| matches!(request, Asked::OpenStream { .. })));
    host.heard(Heard::StreamOpened);
    let served = List::from_boxed(Box::new([
        w::Served { owner: w::Owner::Jig, first: VERSION, last: VERSION },
        w::Served {
            owner: w::Owner::Family(w::Family { number: wire::FORGE }),
            first: wire::CLIENT_VERSION,
            last: wire::CLIENT_VERSION,
        },
    ]));
    streamed(
        &mut host,
        &jig_client_test_records::opened_with_layouts(
            w::Hello { stream: [7; 16], served, heartbeat: Duration::from_secs(30) },
            jig_client_test_records::frame_record(),
            &[jig_client_test_records::family_layout(wire::FORGE, wire::CLIENT_LAYOUT)],
        ),
    );
    let mut activity = None;
    let mut watch = None;
    let me = 0;
    for request in host.requests() {
        let Asked::Exchange { id, call, .. } = request else { continue };
        if call.path.as_ref() != b"/jig/v1/batch" {
            continue;
        }
        let batch = w::Batch::decode(&w::CEILINGS, &mut Reader::new(&call.body)).expect("startup batch");
        for (place, member) in batch.members.into_boxed().into_iter().enumerate() {
            match member {
                w::Member::Read(read) if read.owner == w::Owner::Jig => {
                    let read = w::Read::decode(&w::CEILINGS, &mut Reader::new(&read.record)).expect("read");
                    if matches!(read, w::Read::Activity(_)) {
                        activity = Some((id, place));
                    }
                }
                w::Member::Open(open) if open.subject.owner == w::Owner::Jig => {
                    let subject =
                        w::Subject::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).expect("subject");
                    if matches!(subject, w::Subject::Task(_)) {
                        watch = Some(open.watch);
                    }
                }
                w::Member::Read(_) | w::Member::Open(_) | w::Member::Close(_) => {}
            }
        }
    }
    let (exchange, place) = activity.expect("first activity read left the host");
    let watch = watch.expect("task watch");
    let mut task = jig_client_test_records::task_record();
    task.chip = jig_client_test_records::owner_waiting_chip_record();
    let document = w::DeliveryValue::Task(Box::new(task));
    streamed(
        &mut host,
        &w::StreamEvent::Delivery(w::Delivery {
            watch,
            document: owned(document.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding")),
            digest: [0; 32],
        }),
    );
    let event =
        w::Activity::RunBegan(w::ActivityRunBegan { attempt: RUN, why: w::RunWhy::Made, resumed: true, fresh: None });
    let source = w::ActivityLine { task: 7, position: 1, at: 1, line: event };
    let line = w::DecodedActivityLine { source, decoded: None };
    let page = jig_client_test_records::activity_rows(&[line]);
    let value = w::ReadValue::Activity(page);
    let answer = w::ReadAnswer::Value(owned(
        value.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding"),
    ));
    host.heard(Heard::Begun { exchange, status: 200 });
    host.heard(batch_part(exchange, place, answer.encode(&w::CEILINGS).expect("bounded fixture encoding")));
    let document = w::DeliveryValue::Me(jig_client_test_records::frame_two_projects_record());
    streamed(
        &mut host,
        &w::StreamEvent::Delivery(w::Delivery {
            watch: me,
            document: owned(document.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding")),
            digest: [0; 32],
        }),
    );
    build(&mut host);
    let shown = host
        .view
        .tree()
        .nodes()
        .iter()
        .flat_map(|node| &node.text)
        .filter(|run| run.text.as_ref() == b"Run 44 began")
        .count();
    assert_eq!(shown, usize::try_from(ONE_LINE).expect("one line fits"), "first activity answer must reach the page");
}

#[test]
fn the_deadline_takes_the_earlier_domain_or_view_time_from_the_same_clocks() {
    let now = Time::from_nanos(100);
    let wall = Wall::from_nanos(1000);
    for (domain, next, expected) in [
        (Some(105), Some(1020), Some(105)),
        (Some(130), Some(1020), Some(120)),
        (None, Some(1020), Some(120)),
        (Some(130), None, Some(130)),
        (None, None, None),
        (None, Some(990), Some(100)),
    ] {
        assert_eq!(
            deadline(domain.map(Time::from_nanos), next.map(Wall::from_nanos), now, wall),
            expected.map(Time::from_nanos)
        );
    }
}

#[test]
fn the_patch_queue_is_reserved_once_at_start() {
    let mut host = fixture();
    assert_ne!(host.patches().len(), 0);
    assert!(host.patches.is_empty());
    assert_eq!(host.patches.room(), host.bounds.tree.patches);
    host.went(b"/chats");
    assert_ne!(host.patches().len(), 0);
    assert!(host.patches.is_empty());
    assert_eq!(host.patches.room(), host.bounds.tree.patches);
}

#[test]
fn a_flow_or_path_draws_on_temper_page_and_keeps_its_fallback() {
    use skein_ui_fixtures::{HOW_HELLO_WORKS, HOW_HELLO_WORKS_640_SVG};
    use temper_client_view::paths::{self, Mark, Stop};
    const FALLBACK: &str = "Design draft, you write it; then Goal, you start it; then Checked changes, CI and a review; then main, the merge queue.";
    let stops = [
        Stop { mark: Mark::Person, words: b"you ask", needed: false, over: b"" },
        Stop { mark: Mark::Agent, words: b"produce", needed: false, over: b"" },
        Stop { mark: Mark::Code, words: b"check", needed: false, over: b"" },
        Stop { mark: Mark::Agent, words: b"repair", needed: false, over: b"" },
        Stop { mark: Mark::Code, words: b"check", needed: false, over: b"" },
        Stop { mark: Mark::Person, words: b"you approve", needed: false, over: b"" },
        Stop { mark: Mark::Code, words: b"update", needed: false, over: b"" },
        Stop { mark: Mark::Agent, words: b"resolve", needed: false, over: b"" },
        Stop { mark: Mark::Code, words: b"merge", needed: false, over: b"" },
        Stop { mark: Mark::Bar, words: b"main", needed: false, over: b"" },
    ];
    let bounds = fixture().bounds.tree;
    for flow in [true, false] {
        let mut view = skein_ui::View::new(&bounds);
        let mut builder = view.builder();
        builder.open(Role::Page);
        builder.open(Role::Main);
        if flow {
            skein_ui::markdown::read(HOW_HELLO_WORKS, 1, &mut builder);
        } else {
            paths::path(&mut builder, b"The way a change goes", &stops).expect("bounded path");
        }
        builder.close();
        builder.close();
        let mut out = Queue::with_capacity(bounds.patches);
        view.finish(builder, 0, &mut out);
        let mut patches = Vec::new();
        while let Some(patch) = out.pop() {
            patches.push(patch);
        }
        let drawing = view.tree().nodes().iter().find(|node| node.role == Role::Drawing).expect("drawing").id;
        let mut page = page(&bounds, Primary::Control);
        let mut ops = Vec::new();
        page.apply(&patches, &mut ops);
        assert!(!page.html().contains("<svg"), "fallback before measurement");
        for width in [640, 240, 640] {
            page.resized(drawing, width, 0, &mut ops);
            let html = page.html();
            assert_eq!(html.contains("<svg"), !flow || width == 640, "flow {flow}, width {width}");
            assert_eq!(html.contains("data-drawn="), !flow || width == 640);
            if flow {
                if width == 640 {
                    assert!(
                        html.contains(HOW_HELLO_WORKS_640_SVG.strip_suffix('\n').expect("case's final newline")),
                        "{html}"
                    );
                }
                assert!(html.contains(FALLBACK), "flow fallback at width {width}: {html}");
            } else {
                let list =
                    html.split("<ul ").nth(1).expect("fallback list").split('>').next().expect("list attributes");
                assert!(list.contains("aria-label=\"The way a change goes\""), "{html}");
                for words in ["you ask, a person", "produce, an agent", "check, code", "main, a branch"] {
                    assert!(html.contains(words), "path fallback at width {width}: {html}");
                }
                if width == 640 {
                    for name in ["main", "rise-person", "rise-agent"] {
                        assert!(html.contains(&format!("class=\"temper-ways-{name}\"")), "{html}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_github_rows_external_web_link_has_its_address_and_noopener() {
    use temper_client_protocol_wire::v1 as w;
    for web in [None, Some(b"https://github.test/base/?a=1&b=2".as_slice())] {
        let mut forges = List::with_capacity(1);
        forges
            .push(w::ForgeRow {
                installation_revision: 0,
                catching_up: None,
                starts_with: w::StartsWith::Repository,
                makings: skein_lib::List::with_capacity(0),
                host: b"git.example:3000".as_slice().into(),
                web: web.map(Into::into),
                repositories: List::with_capacity(0),
                app: Some(w::AppWay::Pasted),
                number: 2,
                kind: w::Kind::Github,
                mode: w::Mode::Connected,
                connection: w::Connection::Connected(w::Connected { id: 9, login: b"my-app[bot]".as_slice().into() }),
                offer: w::Offer::NotOffered,
                first: None,
                installations: List::with_capacity(0),
                ended: None,
                owned: None,
                admin: false,
                read_only: false,
                ended_stop: None,
            })
            .expect("one forge");
        let mut host = fixture_forges(Some(&w::Forges {
            playground_revision: 0,
            forges,
            full: List::with_capacity(0),
            linked: false,
        }));
        host.went(b"/forges");
        let mut page = skein_ui_web::page::Page::new(
            skein_ui_web::Look {
                names: &[temper_client_view::look::NAMES],
                pictures: &[],
                components: &[],
                elements: temper_client_view::look::ELEMENTS,
                decorative_text: &[temper_client_view::look::PIECE_DOT],
                button_labels: temper_client_view::look::BUTTON_LABELS,
                wrapped_disclosure_names: &[],
                draw: |_, _, _, _, _| false,
            },
            &host.bounds.tree,
            b"temper",
            skein_ui_web::mapping::Primary::Control,
        );
        let mut ops = Vec::new();
        page.apply(&build(&mut host), &mut ops);
        for link in page.links().to_vec() {
            if let Some(address) = host.href(link) {
                page.set_href(link, &address, &mut ops);
            }
        }
        let html = page.html();
        let label = "Open on GitHub ↗";
        assert_eq!(html.contains(label), web.is_some());
        if web.is_some() {
            let at = html.find(label).expect("GitHub web link");
            let start = html[..at].rfind("<a ").expect("external anchor");
            let end = start + html[start..].find('>').expect("anchor attributes");
            let anchor = &html[start..end];
            assert!(anchor.contains("href=\"https://github.test/base/?a=1&amp;b=2\""), "{anchor}");
            let (_, attributes) = anchor.split_once("rel=\"").expect("external link rel");
            let (rel, _) = attributes.split_once('"').expect("closed rel attribute");
            assert!(rel.split_ascii_whitespace().any(|word| word == "noopener"), "{anchor}");
            assert!(anchor.contains("target=\"_blank\""), "{anchor}");
        }
    }
}

#[test]
fn a_handed_row_opens_a_native_tab_or_downloads_the_original_bytes() {
    use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up};
    use skein_ui_web::page::Event as Native;
    use temper_client_protocol_wire::{
        self as wire,
        v1::{self as file, Record as _},
    };
    use temper_client_view_kit::{chat, chat_helpers::handed as f};

    let mut host = fixture();
    host.report(Report::Start);
    host.went(b"/chats/9");
    let (task, copy, read) = f::opening(&host.out);
    let listed = f::file(f::FIRST, f::HTML, chat::ATTEMPT, f::BYTES);
    for up in [f::task(task), f::activity(read), f::copy(copy, core::slice::from_ref(&listed))] {
        host.client(jig_client::Event::Up { up });
    }
    let mut page = page(&host.bounds.tree, Primary::Control);
    let mut ops = Vec::new();
    host.draw(&mut page, &mut ops);
    let arrived = host.report(Report::Start);
    assert!(arrived.files.is_empty() && arrived.tab.is_empty() && !arrived.departs());
    assert!(host.root.pages().chat().unwrap().download_in_flight().is_none());

    let html = page.html();
    let label = html.find("Open preview").expect("preview link label");
    let start = html[..label].rfind("<a ").expect("native preview anchor");
    let anchor = html[start..].split_once('>').unwrap().0;
    let href = anchor.split_once("href=\"").unwrap().1.split_once('"').unwrap().0;
    let rel = anchor.split_once("rel=\"").unwrap().1.split_once('"').unwrap().0;
    assert_eq!(root::address::parse_handed_preview(href.as_bytes()), Some((chat::TASK, f::FIRST)));
    assert!(anchor.contains("target=\"_blank\""), "{anchor}");
    assert!(rel.split_ascii_whitespace().any(|word| word == "noopener"), "{anchor}");
    let preview = node(&host, Role::Link, b"Open preview");
    assert_eq!(page.act(Native::Click { node: preview, modifier: false }, &mut ops), None);
    assert!(host.tree().address(preview).is_none(), "no chat navigation binding");
    assert_eq!(host.root.pages().address(), &Address::Chat { task: chat::TASK });

    let download = node(&host, Role::Button, b"Download");
    let (node, act) = page.act(Native::Click { node: download, modifier: false }, &mut ops).expect("Download action");
    host.act(node, act);
    let mut found = None;
    for request in &host.out {
        if let Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { record, .. } } },
        } = request
            && let Some(file::Reading { read: file::Read::HandedFile(named) }) =
                wire::decode_reading(&record.bytes, &file::CEILINGS)
        {
            assert_eq!(named, file::HandedFileRead { task: chat::TASK, number: f::FIRST, from: 0 });
            assert!(found.replace(*read).is_none(), "one read for one Download");
        }
    }
    let answer = file::HandedFileAnswer {
        result: file::HandedFileResult::Piece(file::HandedFilePiece {
            name: listed.name,
            size: listed.size,
            sha256: listed.sha256,
            from: 0,
            bytes: f::BYTES.into(),
        }),
    };
    host.client(jig_client::Event::Up {
        up: Up::ReadDone {
            read: found.expect("the numbered read"),
            result: Readout::Family { family: wire::FORGE, record: Some(answer.encode(&file::CEILINGS).unwrap()) },
        },
    });
    let mut saved = Vec::new();
    let mut reports = Vec::new();
    let duties = host.report(Report::Start).carry_files(
        |_| panic!("a Download never picks files"),
        |name, bytes| saved.push((name.to_vec(), bytes.to_vec())),
        |report| reports.push(report),
    );
    assert_eq!(saved, [(f::HTML.to_vec(), f::BYTES.to_vec())]);
    assert!(matches!(reports.as_slice(), [files::FileReport::Saved { task: chat::TASK, number: f::FIRST }]));
    assert!(!duties.departs());
}

#[test]
fn the_ordinary_setting_keeps_the_whole_document_bound() {
    let client = limits::client_for(false);
    assert_eq!(client.window_bytes, None);
    assert_eq!(client.client.domain.document_bytes, u64::from(w::CEILINGS.owned_record));
    assert_eq!(client.client.domain.long_text, 131_072);
    assert_eq!(client.client.domain.turn_text, 131_072);
}

#[test]
fn the_small_window_setting_names_a_valid_narrower_window() {
    let client = limits::client_for(true);
    assert_eq!(client.window_bytes, Some(32_768));
    assert_eq!(client.client.domain.document_bytes, u64::from(w::CEILINGS.owned_record));
    assert_eq!(client.client.domain.long_text, 32_768);
    assert_eq!(client.client.domain.turn_text, 32_768);
    assert!(limits::valid(&client));
}

#[test]
fn the_client_holds_a_standard_inbox() {
    let inbox_bytes = jig_protocol_config::stock().core.documents.inbox_bytes;
    assert!(limits::client().client.domain.document_bytes >= inbox_bytes);
}

#[test]
fn validity_accepts_stock_limits_and_refuses_invalid_edges() {
    let mut client = limits::client();
    assert_eq!(client.client.domain.authority, w::CEILINGS.delegation_kinds);
    assert!(limits::valid(&client));
    client.forge.field_bytes = 6; // The client refuses a field too small for its form.
    assert!(!limits::valid(&client));
}

#[test]
fn a_stream_refused_full_reaches_the_client_link() {
    use jig_client_protocol_wire as w;
    for bound in [w::StreamBound::Component, w::StreamBound::Transport] {
        let mut host =
            Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, temper_client_view::sign_in::Ways::NONE);
        host.start(b"/", Vec::new(), None);
        host.requests();
        host.heard(Heard::StreamRefused { status: 409 });
        let record = w::StreamsFull { bound, size: 2 };
        let mut writer = skein_lib::Writer::new(
            usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                .expect("fixed refusal"),
        );
        record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("refusal bytes");
        host.heard(Heard::Piece { bytes: writer.finish() });
        host.heard(Heard::StreamEnded);
        assert_eq!(host.root.client().link().streams_full.as_ref().map(|full| full.size), Some(2));
        assert!(host.requests().iter().any(|request| matches!(request, Asked::CloseStream)));
    }
}

#[path = "host_tests_copy.rs"]
mod copy;

fn wall_at(utc_minutes: u64) -> Wall {
    Wall::from_nanos(utc_minutes * 60_000_000_000)
}

#[test]
fn automatic_night_uses_the_local_load_time_and_stays_for_the_open_page() {
    for (utc_minutes, offset, night) in [
        (6 * 60 + 59, 0, true),
        (7 * 60, 0, false),
        (18 * 60 + 59, 0, false),
        (19 * 60, 0, true),
        (60 + 15, 5 * 60 + 45, false), // 07:00 local, a fractional-hour zone
        (21 * 60, -3 * 60, false),     // 18:00 local, not 21:00 UTC
        (23 * 60, 8 * 60, false),      // 07:00 the next local day
        (0, -6 * 60, false),           // 18:00 the previous local day
    ] {
        let mut host =
            Host::new(crate::limits::client(), 11, Time::ZERO, wall_at(utc_minutes), offset, view::sign_in::Ways::NONE);
        host.start(b"/chats/new", Vec::new(), None);
        assert_eq!(host.night(), night, "UTC minute {utc_minutes}, offset {offset}");
        assert_eq!(host.report(Report::Start).keep_look, None);
        host.clocks(Time::ZERO, wall_at(utc_minutes + 12 * 60));
        assert_eq!(host.report(Report::Due).keep_look, None);
        assert_eq!(host.night(), night, "a later clock turn leaves the palette alone");
    }
}

#[test]
fn a_terminal_setting_does_not_save_the_automatic_palette() {
    use root::pages::terminal::{Act as TerminalAct, Font, Night};
    for (first_hour, next_hour, first_night) in [(23, 12, true), (12, 23, false)] {
        let start = |hour: u64, value: Box<[u8]>| {
            let mut host =
                Host::new(crate::limits::client(), 11, Time::ZERO, wall_at(hour * 60), 0, view::sign_in::Ways::NONE);
            host.start(b"/chats/new", vec![skein_ui_web::store::Record { key: records::LOOK_KEY.into(), value }], None);
            assert_eq!(host.report(Report::Start).keep_look, None);
            host
        };
        let act = |host: &mut Host, act| {
            host.event(Event::Act { action: root::Action::Pages(root::pages::Act::Terminal(act)) });
            host.report(Report::Due).keep_look.expect("save changed look")
        };
        let mut first = start(first_hour, Box::from(b"000".as_slice()));
        assert_eq!(first.root.pages().look().night, Night::Automatic(first_night));
        let font = act(&mut first, TerminalAct::Font);
        assert_eq!(font.as_ref(), b"001", "the font write leaves the palette unset");
        let next = start(next_hour, font);
        assert_eq!(next.root.pages().look().font, Font::Plex);
        assert_eq!(next.root.pages().look().night, Night::Automatic(!first_night));

        let chosen = act(&mut first, TerminalAct::Night);
        assert_eq!(chosen.as_ref(), if first_night { b"0010" } else { b"0011" });
        let mut reloaded = start(first_hour, chosen);
        assert_eq!(reloaded.root.pages().look().night, Night::Chosen(!first_night), "saved choice beats the clock");
        let font = act(&mut reloaded, TerminalAct::Font);
        assert_eq!(font.as_ref(), if first_night { b"0000" } else { b"0001" }, "the font write preserves a choice");
    }
}

#[test]
fn the_look_is_kept_and_full_screen_carried() {
    use root::pages::terminal::{Font, Look, Night, Theme};
    let terminal = Look { terminal: true, ..Look::default() };
    let light = Look { theme: Theme::Light, font: Font::Plex, ..Look::default() };
    let day = Night::Chosen(false);
    let night = Night::Chosen(true);
    for (value, decoded) in [
        (Some(b"100".as_slice()), Some(terminal)),
        (Some(b"011".as_slice()), Some(light)),
        (Some(b"000".as_slice()), Some(Look::default())),
        (Some(b"111".as_slice()), Some(Look { terminal: true, ..light })),
        (Some(b"1".as_slice()), None),
        (Some(b"abc".as_slice()), None),
        (Some(b"1000".as_slice()), Some(Look { night: day, ..terminal })),
        (Some(b"0110".as_slice()), Some(Look { night: day, ..light })),
        (Some(b"1001".as_slice()), Some(Look { night, ..terminal })),
        (Some(b"0111".as_slice()), Some(Look { night, ..light })),
        (Some(b"0000".as_slice()), Some(Look { night: day, ..Look::default() })),
        (Some(b"1111".as_slice()), Some(Look { terminal: true, night, ..light })),
        (Some(b"10000".as_slice()), None),
        (Some(b"1002".as_slice()), None),
        (Some(b"000x".as_slice()), None),
        (Some(b"2000".as_slice()), None),
        (Some(b"0200".as_slice()), None),
        (Some(b"0020".as_slice()), None),
        (Some(b"200".as_slice()), None),
        (Some(b"020".as_slice()), None),
        (Some(b"002".as_slice()), None),
        (None, None),
    ] {
        assert_eq!(value.and_then(|value| records::decode_look(value, false)), decoded, "{value:?}");
        let mut host =
            Host::new(crate::limits::client(), 11, Time::ZERO, wall_at(12 * 60), 0, view::sign_in::Ways::NONE);
        let stored = value
            .map(|value| skein_ui_web::store::Record { key: records::LOOK_KEY.into(), value: value.into() })
            .into_iter()
            .collect();
        host.start(b"/chats/new", stored, None);
        assert_eq!(host.root.pages().look(), decoded.unwrap_or_default(), "{value:?}");
        assert_eq!(host.night(), decoded.unwrap_or_default().night.on(), "night restored before any report: {value:?}");
        let duties = host.report(Report::Start);
        assert_eq!(duties.keep_look, None, "start never writes a look");
        assert_eq!(duties.screen, None, "a reload never asks for full screen");
    }
    for (before, look, bytes) in [
        (terminal, Look { night, ..terminal }, *b"1001"),
        (Look { night, ..terminal }, Look { night: day, ..terminal }, *b"1000"),
        (light, Look { night, ..light }, *b"0111"),
        (Look { night, ..light }, Look { night: day, ..light }, *b"0110"),
    ] {
        assert_eq!(records::encode_look(look).as_ref(), &bytes);
        let mut host = Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
        host.event(Event::LookKept { look: before });
        host.event(Event::Act {
            action: root::Action::Pages(root::pages::Act::Terminal(root::pages::terminal::Act::Night)),
        });
        let duties = host.report(Report::Start);
        assert_eq!(host.night(), look.night.on());
        assert_eq!(duties.keep_look.as_deref(), Some(bytes.as_slice()));
        assert_eq!(duties.screen, None, "night asks no full screen");
        assert!(duties.asked.is_empty(), "the transport carries no kept write");
        assert_eq!(duties.writes, 0);
        assert_eq!(host.report(Report::Start).keep_look, None, "a duty is taken once");
    }
    for on in [true, false] {
        let mut host = Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
        host.out.push(Request::Screen { on });
        let duties = host.report(Report::Start);
        assert_eq!(duties.screen, Some(on));
        assert!(duties.asked.is_empty());
        assert_eq!(host.report(Report::Start).screen, None);
    }
    for (report, listing) in [
        (skein_ui_web::screen::Report::Entered, Some(root::pages::terminal::Listing::Model)),
        (skein_ui_web::screen::Report::Left, None),
        (skein_ui_web::screen::Report::Refused, Some(root::pages::terminal::Listing::Model)),
    ] {
        let mut host = Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
        host.event(Event::LookKept { look: terminal });
        host.event(Event::Act {
            action: root::Action::Pages(root::pages::Act::Terminal(root::pages::terminal::Act::Run {
                command: root::pages::terminal::Command::Model,
            })),
        });
        let duties = host.report(Report::Screen(report));
        assert_eq!(host.root.pages().listing(), listing, "{report:?}");
        assert_eq!(host.root.pages().look(), terminal, "leaving full screen keeps the terminal");
        assert_eq!(duties.screen, None);
        assert_eq!(duties.keep_look, None);
        assert!(duties.asked.is_empty());
    }
}

#[test]
fn root_and_missing_starts_wait_for_me_and_replace_even_the_provisional_home() {
    for path in [b"/".as_slice(), b"/nowhere/invalid"] {
        for projects in [0, 1, 2] {
            let mut host = Host::new(limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
            host.root = root::unlinked(&host.env.limits, 11);
            host.start(path, Vec::new(), None);
            host.client(jig_client::Event::StartUnlinked { kept: List::uncapped() });
            host.client(jig_client::Event::SignIn { with: jig_client::With::Transport });
            host.client(jig_client::Event::Up { up: jig_client::Up::Served { served: true } });
            assert_eq!(host.report(Report::Start).show, None);
            build(&mut host);
            assert_eq!(host.root.pages().address(), &Address::AllHome);
            assert!(!host.view.tree().nodes().iter().any(|n| n.styles.as_slice().contains(&view::look::NEEDS)));
            let link = jig_client_protocol_link::Limits::new(host.env.limits.client.domain, limits::EXCHANGES).unwrap();
            let mut me = jig_client_protocol_link::translate::documents::frame(
                jig_client_test_records::frame_two_projects_record(),
                &link,
            )
            .unwrap();
            let project = me.projects.get(0).unwrap().clone();
            me.projects = List::with_capacity(2);
            for n in 0..projects {
                let mut project = project.clone();
                project.project = 1 + n;
                me.projects.push(project).unwrap();
            }
            host.client(jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: Token::new(0),
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))),
                },
            });
            let expected = if projects == 1 { b"/Tally".as_slice() } else { b"/home".as_slice() };
            assert_eq!(host.report(Report::Start).show, Some((Box::from(expected), true)), "{path:?}, {projects}");
            assert_eq!(host.report(Report::Start).show, None);
        }
    }
}

fn named_start(path: &[u8]) -> Host {
    let mut host = Host::new(limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
    host.root = root::unlinked(&host.env.limits, 11);
    host.start(path, Vec::new(), None);
    host.client(jig_client::Event::StartUnlinked { kept: List::uncapped() });
    host.client(jig_client::Event::SignIn { with: jig_client::With::Transport });
    host.client(jig_client::Event::Up { up: jig_client::Up::Served { served: true } });
    host
}

fn named_me(host: &mut Host, name: &[u8]) {
    let mut me = temper_client_view_kit::fixture_me(name);
    let first = me.projects.get(0).unwrap().clone();
    me.projects = List::from_boxed(Box::new([first]));
    host.client(jig_client::Event::Up {
        up: jig_client::Up::Watched {
            watch: Token::new(0),
            event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))),
        },
    });
}

#[test]
fn named_starts_replace_with_the_resolved_page_or_the_roots_home() {
    let goals = Address::Goals { project: 1, filter: root::GoalsFilter::All };
    let home = Address::Home { project: 1 };
    let work = Address::WorkOverview { project: 1 };
    for (start, name, address, canonical) in [
        (b"/Fabrig/goals".as_slice(), b"fabrig".as_slice(), &goals, b"/fabrig/goals".as_slice()),
        (b"/nobody", b"fabrig", &home, b"/fabrig"),
        (b"/Fabrig/work?show=drafts", b"fabrig", &work, b"/fabrig/work"),
        (b"/fabrig/work", b"renamed", &home, b"/renamed"),
        (b"/projects/1", b"fabrig", &home, b"/fabrig"),
    ] {
        let mut host = named_start(start);
        assert_eq!(host.report(Report::Start).show, None);
        assert!(host.root.pages().root_pending());
        named_me(&mut host, name);
        assert_eq!(host.report(Report::Start).show, Some((canonical.into(), true)), "{start:?}");
        assert_eq!(host.root.pages().address(), address);
        assert_eq!(host.report(Report::Start).show, None);
    }
}

fn named_status_watch(host: &Host, project: u32) -> Token {
    let subject = root::forge::status::watch(project, &host.env.limits.forge).expect("status subject");
    host.out
        .iter()
        .find_map(|request| {
            let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down { down: jig_client::Down::Open { watch, subject: opened, .. } },
            } = request
            else {
                return None;
            };
            (opened == &subject).then_some(*watch)
        })
        .expect("the named entry watches Home status")
}

fn deliver_named_status(host: &mut Host, watch: Token, project: u32) {
    use temper_client_protocol_wire as wire;
    let status = wire::v1::ProjectStatus { status_agent: true, ..hidden::status(project) };
    host.client(jig_client::Event::Up {
        up: jig_client::Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::project_status(&status),
            },
            digest: [0; 32],
        },
    });
}

#[test]
fn named_home_entries_replace_the_path_before_status_and_keep_their_choice() {
    use root::pages::home::{Mode, Status, facts};
    const PROJECT: u32 = 1;
    let address = Address::Home { project: PROJECT };
    let me = temper_client_view_kit::fixture_me(b"fabrig");
    let href = root::address::print_dashboard(PROJECT, Some(&me)).expect("member's Dashboard href");
    for (path, mode) in
        [(href.as_ref(), Mode::Dashboard), (b"/Fabrig", Mode::Brief), (b"/nonmember?view=dashboard", Mode::Brief)]
    {
        let mut host = named_start(path);
        assert_eq!(host.report(Report::Start).show, None, "no path before me");
        named_me(&mut host, b"fabrig");
        let watch = named_status_watch(&host, PROJECT);
        let canonical = Some((b"/fabrig".as_slice().into(), true));
        assert_eq!(host.report(Report::Start).show, canonical, "{path:?}");
        assert_eq!(host.root.pages().address(), &address);
        assert_eq!(facts(&host.root, PROJECT, Wall::EPOCH).mode, mode);
        deliver_named_status(&mut host, watch, PROJECT);
        let delivered = facts(&host.root, PROJECT, Wall::EPOCH);
        assert_eq!(delivered.mode, mode, "unread status does not undo a Dashboard entry");
        let Status::Shown(status) = delivered.status else { panic!("the first status was delivered") };
        assert!(status.brief.is_some() && status.read.is_none());
        assert_eq!(host.report(Report::Start).show, None, "no further address change on delivery");

        let returned = host.report(Report::Returned { path: path.into() });
        assert_eq!(returned.show, canonical, "replace even when the typed address is unchanged");
        assert_eq!(host.root.pages().address(), &address);
        let entry = facts(&host.root, PROJECT, Wall::EPOCH);
        assert_eq!(entry.mode, mode, "return with me already held");
        assert!(matches!(entry.status, Status::Unknown), "return starts a fresh status watch");

        let bare = host.report(Report::Returned { path: b"/fabrig".as_slice().into() });
        assert_eq!(bare.show, None, "the bare path is already canonical");
        assert_eq!(facts(&host.root, PROJECT, Wall::EPOCH).mode, Mode::Brief, "the hint is not kept on the bare path");
    }
}

#[test]
fn all_from_goals_opens_fabrig_dashboard_and_back_restores_the_page() {
    use root::pages::home::{Mode, Status, facts};
    const PROJECT: u32 = 1;
    let from = b"/fabrig/goals?state=ended".as_slice();
    let address = Address::Goals { project: PROJECT, filter: root::GoalsFilter::Ended };
    let mut host = named_start(from);
    named_me(&mut host, b"fabrig");
    assert_eq!(host.report(Report::Start).show, None);
    assert_eq!(host.root.pages().address(), &address);
    build(&mut host);
    let tree = host.tree();
    let at = tree
        .nodes()
        .iter()
        .position(|node| node.styles.as_slice().contains(&view::look::WORK_FILTERS))
        .expect("the shared filters");
    let end = at + usize::try_from(tree.nodes()[at].size).unwrap();
    let all = tree.nodes()[at..end]
        .iter()
        .find(|node| node.role == Role::Link && node.name.as_deref() == Some(b"All"))
        .expect("the shared All link");
    assert!(!all.states.as_slice().contains(&skein_ui::State::Current));
    let id = all.id;
    assert_eq!(host.href(id).as_deref(), Some(b"/fabrig?view=dashboard".as_slice()));
    host.act(id, Act::Press);
    let watch = named_status_watch(&host, PROJECT);
    let opened = host.report(Report::Start);
    assert_eq!(opened.show, Some((b"/fabrig".as_slice().into(), false)), "push canonical Home");
    assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
    deliver_named_status(&mut host, watch, PROJECT);
    let home = facts(&host.root, PROJECT, Wall::EPOCH);
    assert_eq!(home.mode, Mode::Dashboard);
    let Status::Shown(status) = home.status else { panic!("the unread brief arrived") };
    assert!(status.brief.is_some() && status.read.is_none());
    build(&mut host);
    let dashboard = node(&host, Role::Button, b"Dashboard");
    assert!(host.tree().find(dashboard).unwrap().states.as_slice().contains(&skein_ui::State::Pressed));

    let back = host.report(Report::Place { path: from.into() });
    assert_eq!(back.show, None, "no new entry when going back");
    assert_eq!(back.viewport, Some(Viewport::Restore));
    assert_eq!(host.root.pages().address(), &address);
}

#[test]
fn scoped_needs_startup_replaces_the_entry_without_changing_the_destination() {
    use root::address::{InboxDetail, Kind, NeedKey, TaskNeed};
    type Startup<'a> = (&'a [u8], Option<&'a [u8]>, Option<&'a [u8]>, &'a Address);
    let filter = Filter { project: Some(1), kind: Some(Kind::Question), goal: Some(9) };
    let list = Address::Inbox { filter };
    let detail = Address::InboxDetail {
        filter,
        detail: InboxDetail::Need(NeedKey::Task { task: 42, at: Some(TaskNeed::Question(8)) }),
    };
    let unknown = Address::Inbox { filter: Filter { project: Some(99), ..filter } };
    let home = Address::Home { project: 1 };
    let cases: &[Startup<'_>] = &[
        (b"/SHOP/needs?project=99&goal=9&kind=question", None, Some(b"/shop/needs?kind=question&goal=9"), &list),
        (b"/shop/needs/42?kind=question&goal=9&at=question-8", None, None, &detail),
        (
            b"/needs/42?project=1&kind=question&goal=9&at=question-8",
            None,
            Some(b"/shop/needs/42?kind=question&goal=9&at=question-8"),
            &detail,
        ),
        (
            b"/?project=1&kind=question&goal=9",
            Some(b"/needs?project=1&kind=question&goal=9"),
            Some(b"/shop/needs?kind=question&goal=9"),
            &list,
        ),
        (b"/needs?project=99&kind=question&goal=9", None, None, &unknown),
        (b"/unlisted/needs", None, Some(b"/shop"), &home),
        (b"/shop/needs/decided/8?in=99", None, Some(b"/shop"), &home),
    ];
    for &(path, starting, canonical, address) in cases {
        let mut host = named_start(path);
        assert_eq!(host.report(Report::Start).show, starting.map(|path| (path.into(), true)), "{path:?}");
        named_me(&mut host, b"shop");
        assert_eq!(host.report(Report::Start).show, canonical.map(|path| (path.into(), true)), "{path:?}");
        assert_eq!(host.root.pages().address(), address);
        assert_eq!(host.path(address), host.path, "the entry is at the same scope as its page");
        assert_eq!(host.report(Report::Start).show, None);
    }
}

#[test]
fn signed_out_needs_links_return_to_the_same_scope_and_card() {
    let paths = [
        (
            b"/shop/needs/42?kind=question&at=question-8".as_slice(),
            b"https://temper.example/sign-in/google?then=/shop/needs/42%3Fkind%3Dquestion%26at%3Dquestion-8".as_slice(),
        ),
        (
            b"/needs/42?project=1&kind=question&at=question-8",
            b"https://temper.example/sign-in/google?then=/needs/42%3Fproject%3D1%26kind%3Dquestion%26at%3Dquestion-8",
        ),
    ];
    for (path, expected) in paths {
        let ways = view::sign_in::Ways::parse("google", b"https://temper.example");
        let mut host = Host::new(limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, ways);
        host.root = root::unlinked(&host.env.limits, 11);
        host.start(path, Vec::new(), None);
        host.client(jig_client::Event::StartUnlinked { kept: List::uncapped() });
        host.client(jig_client::Event::Up { up: jig_client::Up::SignedOut });
        build(&mut host);
        let google = node(&host, Role::Link, b"Continue with Google");
        assert_eq!(host.href(google).as_deref(), Some(expected), "{path:?}");
    }
}

#[test]
fn renaming_replaces_the_address_and_resolves_links_in_the_next_view() {
    for (path, renamed) in [
        (b"/fabrig/goals".as_slice(), b"/renamed/goals".as_slice()),
        (b"/fabrig/work", b"/renamed/work"),
        (b"/fabrig/needs/42?at=question-8", b"/renamed/needs/42?at=question-8"),
    ] {
        check_renamed_path(path, renamed);
    }
}

fn check_renamed_path(path: &[u8], renamed: &[u8]) {
    let mut host = named_start(path);
    named_me(&mut host, b"fabrig");
    assert_eq!(host.report(Report::Start).show, None, "already canonical");
    let mut page = page(&host.bounds.tree, Primary::Control);
    host.draw(&mut page, &mut Vec::new());
    let brand = node(&host, Role::Link, b"temper home");
    assert_eq!(host.href(brand).as_deref(), Some(b"/fabrig".as_slice()));
    let revision = host.view.revision();
    let address = host.root.pages().address().clone();
    named_me(&mut host, b"renamed");
    assert_eq!(host.report(Report::Start).show, Some((renamed.into(), true)));
    assert_eq!(host.root.pages().address(), &address, "the open page is not reopened");
    let mut ops = Vec::new();
    host.draw(&mut page, &mut ops);
    assert_ne!(host.view.revision(), revision);
    let brand = node(&host, Role::Link, b"temper home");
    assert_eq!(host.href(brand).as_deref(), Some(b"/renamed".as_slice()));
    assert!(ops.iter().any(|op| matches!(op, skein_ui_web::page::Op::Href { node, path }
        if *node == brand && path.as_ref() == b"/renamed")));
    assert_eq!(host.report(Report::Start).show, None);
}

const PLAYGROUND_PROJECT: u32 = 7;
const PLAYGROUND_NAME: &[u8] = b"playground-widget";

fn wire_piece(pieces: &mut Vec<u8>, bytes: &[u8]) {
    pieces.extend_from_slice(&u32::try_from(bytes.len()).expect("fixture piece length").to_be_bytes());
    pieces.extend_from_slice(bytes);
}

fn playground_me(client: &jig_client::DomainLimits) -> w::Me {
    // The box can fill the client's short template list and its document text (client/view.md, 4).
    let mut templates = Vec::new();
    let template_name = vec![b'x'; usize::try_from(client.text).expect("document text bound")];
    for (offset, name) in (0..client.rows).zip(std::iter::repeat(template_name.as_slice())) {
        let number = jig_client::shapes::CHAT + offset;
        let template = w::Template {
            name: None,
            number,
            shown: jig_client_test_records::wire_text(name),
            executor: w::TemplateExecutor::Charter(w::TemplateCharter { value: number }),
            contract: w::TaskContractDocument::Report(w::TaskContractDocumentReport { words: client.text }),
            shallower: 1,
            budget: w::TemplateBudget::AsAllowed(w::TemplateAsAllowed { cap: None }),
            deadline: w::TemplateDeadline::None,
            tracked: None,
            flags: w::TaskFlags {
                conversation: true,
                listed: false,
                retention: w::Retention::Kept,
                ended_by: w::EndedBy::Requester,
            },
            label: number,
            grace: None,
            llm: None,
            resources: List::with_capacity(0),
            cadence: None,
        };
        wire_piece(&mut templates, &template.encode(&w::CEILINGS).expect("box template"));
    }
    let project = w::MeProject {
        left_out: 0,
        members: 0,
        project: PLAYGROUND_PROJECT,
        name: jig_client_test_records::wire_text(PLAYGROUND_NAME),
        role: w::HeldRole::Owner,
        pool: None,
        templates: templates.into_boxed_slice(),
        creating: None,
        models: List::with_capacity(0),
        defaults: List::with_capacity(0),
        public: None,
    };
    let mut projects = Vec::new();
    wire_piece(&mut projects, &project.encode(&w::CEILINGS).expect("box project"));
    let mut me = jig_client_test_records::frame_record();
    me.projects = projects.into_boxed_slice();
    me.deployment_role = Some(w::HeldRole::Owner);
    me.party.name = jig_client_test_records::wire_text(b"Owner");
    me
}

fn fresh_chats_report(host: &mut Host, report: Report, linked: bool) -> Duties {
    let duties = host.report(report);
    build(host);
    assert_chats_rail(host, linked);
    duties
}

fn assert_chats_rail(host: &Host, linked: bool) {
    let nodes = host.tree().nodes();
    assert!(!nodes.iter().any(|node| node.styles.as_slice().contains(&view::look::BEHIND)), "never Behind");
    if linked {
        let foot =
            nodes.iter().position(|node| node.styles.as_slice().contains(&view::look::RAIL_FOOT)).expect("rail foot");
        let end = foot + usize::try_from(nodes[foot].size).expect("foot subtree size");
        let at = (foot + 1..end)
            .find(|at| nodes[*at].region == Some(view::frame::link_region()))
            .expect("link region in foot");
        let status = &nodes[at + 1];
        assert_eq!(nodes[at].size, 1 + status.size, "the link region holds only its own status");
        assert_eq!(status.role, Role::Status);
        assert_eq!(status.name.as_deref(), Some(b"Live".as_slice()));
        assert!(status.styles.as_slice().contains(&view::look::LIVE));
    }
}

fn playground_hello(client: &jig_client::DomainLimits) -> Box<[u8]> {
    use skein_lib::Duration;
    use temper_client_protocol_wire as wire;
    let served = List::from_boxed(Box::new([
        w::Served { owner: w::Owner::Jig, first: w::VERSION, last: w::VERSION },
        w::Served {
            owner: w::Owner::Family(w::Family { number: wire::FORGE }),
            first: wire::CLIENT_VERSION,
            last: wire::CLIENT_VERSION,
        },
    ]));
    let opened = jig_client_test_records::opened_with_layouts(
        w::Hello { stream: [7; 16], served, heartbeat: Duration::from_secs(30) },
        playground_me(client),
        &[jig_client_test_records::family_layout(wire::FORGE, wire::CLIENT_LAYOUT)],
    );
    stream_bytes(&opened)
}

fn opened_playground_chats() -> (Host, u64) {
    let bounds = limits::client_for(true);
    let bytes = playground_hello(&bounds.client.domain);
    let mut host = Host::new(bounds, 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
    host.start(b"/chats", Vec::new(), None);
    fresh_chats_report(&mut host, Report::Start, false);
    fresh_chats_report(&mut host, Report::Heard(Heard::StreamOpened), false);
    let mut pieces = bytes.chunks(usize::try_from(limits::PIECE).expect("stream chunk size"));
    let last = pieces.next_back().expect("opened frame has bytes");
    for bytes in pieces {
        fresh_chats_report(&mut host, Report::Heard(Heard::Piece { bytes: bytes.into() }), false);
    }
    let duties = fresh_chats_report(&mut host, Report::Heard(Heard::Piece { bytes: last.into() }), true);
    let watch = admit_chats(&mut host, duties);
    (host, watch)
}

// Each delivery replaces the one visible row with a different chat.
const INITIAL_CHAT: (u8, &str) = (7, "Plan offline mode");
const NEXT_CHATS: [(u8, &str); 3] =
    [(8, "Fix cursor jitter"), (9, "Queue offline edits"), (10, "Reconnect with backoff")];
fn playground_chip(task: u64, title: &[u8]) -> w::Chip {
    use jig_client_test_records as fixture;
    let w::Fact::Chip(mut chip) = fixture::chip_root_fact() else { panic!("fixture chip") };
    chip.value.task = task;
    chip.value.title = fixture::wire_text(title);
    let waiting = fixture::owner_phase_records().into_iter().next().expect("waiting fixture");
    fixture::chip_from_rows(&[
        w::Fact::Chip(chip),
        w::Fact::ChipPhase(w::ChipPhaseRow {
            parent: Some(0),
            value: w::ChipPhaseOwnerFields { phase: waiting, details: 2 },
        }),
        w::Fact::ChipDetails(Box::new(fixture::wire_owner_chip_details_row())),
    ])
}

fn chats_delivery(watch: u64, (task, title): (u8, &str)) -> Report {
    let chip = playground_chip(u64::from(task), title.as_bytes());
    let mut row = jig_client_test_records::task_line_record_with_chip(chip);
    row.project = PLAYGROUND_PROJECT;
    row.requester = w::Requester::Person(w::RequesterPerson { value: 7 }); // frame_record's person.
    row.label = jig_client::shapes::CHAT;
    row.flags.conversation = true;
    // The live list requests both forge parts, even for a chat with no draft or change.
    row.parts = List::from_boxed(Box::new([w::RowPart::Unknown, w::RowPart::Unknown]));
    let mut rows = Vec::new();
    wire_piece(&mut rows, &row.encode(&w::CEILINGS).expect("chat row"));
    let document = w::DeliveryValue::Tasks(w::Tasks {
        live_tail: None,
        ended_mark: 0,
        rows: rows.into_boxed_slice(),
        more: false,
    });
    let delivered = w::StreamEvent::Delivery(w::Delivery {
        watch,
        document: owned(document.encode(&w::CEILINGS).expect("chat list")),
        digest: [task; 32],
    });
    Report::Heard(Heard::Piece { bytes: stream_bytes(&delivered) })
}

#[test]
fn a_fresh_load_of_a_playgrounds_chats_stays_live() {
    let (mut host, watch) = opened_playground_chats();
    fresh_chats_report(&mut host, chats_delivery(watch, INITIAL_CHAT), true);
    assert!(
        host.tree().nodes().iter().any(|n| n.role == Role::List && n.name.as_deref() == Some(b"Live chats")),
        "the live list is populated: address={:?}, live={:?}",
        host.root.pages().address(),
        host.root.pages().chats().and_then(|chats| chats.live(host.root.client()))
    );
    let link = node(&host, Role::Link, INITIAL_CHAT.1.as_bytes());
    assert_eq!(host.href(link).as_deref(), Some(b"/chats/7".as_slice()), "the title links to the fixture chat");
}

#[test]
fn a_hidden_tab_takes_each_delivery_and_draws_the_latest_when_shown() {
    use skein_ui_web::hidden::Report::{Hidden, Shown};
    let (mut host, watch) = opened_playground_chats();
    fresh_chats_report(&mut host, chats_delivery(watch, INITIAL_CHAT), true);
    let before = host.tree().nodes().to_vec();
    assert!(host.draws_turn(), "a tab never reported hidden is shown");

    assert!(host.report(Report::Visibility(Hidden)).asked.is_empty());
    assert!(!host.draws_turn(), "the turn taking Hidden does not draw");
    for (task, title) in NEXT_CHATS {
        host.report(chats_delivery(watch, (task, title)));
        let latest = host.root.pages().chats().and_then(|chats| chats.live(host.root.client())).expect("live chats");
        assert!(matches!(latest.as_slice(), [row] if row.chip.task == u64::from(task)));
        assert!(!host.draws_turn(), "delivery of T{task} does not draw while hidden");
        assert_eq!(host.tree().nodes(), before);
    }

    assert!(host.report(Report::Visibility(Shown)).asked.is_empty(), "the kept stream need not reopen");
    assert!(host.draws_turn());
    assert!(!build(&mut host).is_empty(), "Shown draws the change");
    assert!(!host.needs_draw(), "the drawing caught up in one build");

    let nodes = host.tree().nodes();
    let list = nodes
        .iter()
        .position(|n| n.role == Role::List && n.name.as_deref() == Some(b"Live chats"))
        .expect("the drawn chat list");
    let end = list + usize::try_from(nodes[list].size).expect("list subtree size");
    let links = nodes[list..end].iter().filter(|n| n.role == Role::Link).map(|n| n.name.as_deref()).collect::<Vec<_>>();
    assert_eq!(links, [Some(NEXT_CHATS[2].1.as_bytes())], "only the latest chat is drawn");
}

#[test]
fn a_stream_let_go_stays_live_and_opens_once_when_shown() {
    use skein_ui_web::hidden::Report::{Hidden, Shown};
    let (mut host, _) = opened_playground_chats();
    assert!(host.report(Report::Visibility(Hidden)).asked.is_empty());
    let let_go = jig_client_shell_web::adapter::fetched(skein_ui_web::fetch::Report::StreamLetGo);
    assert!(host.report(Report::Heard(let_go)).asked.is_empty(), "letting go has no transport duties");
    assert_eq!(host.root.client().link().state, jig_client::Link::Live);
    assert!(!host.draws_turn());

    let duties = host.report(Report::Visibility(Shown));
    assert!(matches!(duties.asked.as_slice(), [Asked::OpenStream { .. }]), "one open on Shown: {duties:?}");
    assert!(host.draws_turn());
    build(&mut host);
    assert_chats_rail(&host, true);
}

fn admit_chats(host: &mut Host, duties: Duties) -> u64 {
    let (exchange, batch) = duties
        .asked
        .into_iter()
        .find_map(|asked| {
            let Asked::Exchange { id, call, .. } = asked else { return None };
            (call.path.as_ref() == b"/jig/v1/batch")
                .then(|| (id, w::Batch::decode(&w::CEILINGS, &mut Reader::new(&call.body)).expect("startup batch")))
        })
        .expect("first page's watches and reads leave in a batch");
    fresh_chats_report(host, Report::Heard(Heard::Begun { exchange, status: 200 }), true);
    let mut watch = None;
    for (place, member) in batch.members.into_boxed().into_iter().enumerate() {
        let reply = match member {
            w::Member::Open(open) => {
                if open.subject.owner == w::Owner::Jig
                    && let w::Subject::Tasks(tasks) =
                        w::Subject::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).expect("watch subject")
                    && tasks.query.project == Some(PLAYGROUND_PROJECT)
                    && tasks.query.parts.iter().any(|part| part.kind == temper_client_protocol_wire::CHAT_PART)
                {
                    assert!(watch.replace(open.watch).is_none(), "one watch for the live chats");
                }
                w::OpenAnswer::Admitted.encode(&w::CEILINGS)
            }
            w::Member::Read(read) => playground_read(read).encode(&w::CEILINGS),
            w::Member::Close(_) => panic!("fresh load opens its watches"),
        }
        .expect("startup batch member reply");
        fresh_chats_report(host, Report::Heard(batch_part(exchange, place, reply)), true);
    }
    fresh_chats_report(host, Report::Heard(Heard::Done { exchange }), true);
    assert!(host.root.forge().playground_running(), "the host has the running playground's fact");
    watch.expect("the fresh page watches the playground chats")
}

fn playground_read(read: w::Owned) -> w::ReadAnswer {
    use temper_client_protocol_wire::{self as wire, v1::Reading};
    if read.owner == w::Owner::Family(w::Family { number: wire::FORGE }) {
        let request = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&read.record)).expect("family scope");
        let reading = Reading::decode(&wire::v1::CEILINGS, &mut Reader::new(&request.record)).expect("forge read");
        if reading.read == wire::v1::Read::Playground {
            let answer = wire::v1::PlaygroundAnswer {
                tours: skein_lib::List::with_capacity(0),
                forge: 1,
                project: Some(PLAYGROUND_PROJECT),
                provider: 1,
                owner: b"playground".as_slice().into(),
                name: b"widget".as_slice().into(),
                state: wire::v1::PlaygroundState::Running,
                cues: List::with_capacity(0),
            };
            return w::ReadAnswer::Value(w::Owned { record: wire::playground_answer(&answer), ..read });
        }
    }
    // The other reads don't supply the live chats watch or its frame.
    w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Unknown })
}

#[test]
fn an_old_root_filter_replaces_at_once_but_a_needs_filter_stays() {
    for (path, replacement) in [
        (b"/?kind=question&goal=9".as_slice(), Some((Box::from(b"/needs?kind=question&goal=9".as_slice()), true))),
        (b"/needs?kind=question", None),
    ] {
        let mut host = Host::new(limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
        host.start(path, Vec::new(), None);
        assert_eq!(host.report(Report::Start).show, replacement);
        assert_eq!(host.root.pages().inbox().unwrap().filter.kind, Some(root::address::Kind::Question));
        assert_eq!(
            host.root.pages().inbox().unwrap().filter.goal,
            if path.starts_with(b"/?") { Some(9) } else { None }
        );
    }
}

#[test]
fn dashboard_work_link_pushes_work_and_both_entries_restore_on_back() {
    const PROJECT: u32 = 1;
    const HOME: &[u8] = b"/fabrig";
    const WORK: &[u8] = b"/fabrig/work";
    let mut host = named_start(b"/fabrig?view=dashboard");
    named_me(&mut host, b"fabrig");
    let watch = named_status_watch(&host, PROJECT);
    deliver_named_status(&mut host, watch, PROJECT);
    assert_eq!(host.report(Report::Start).show, Some((HOME.into(), true)));
    build(&mut host);
    let tile = node(&host, Role::Link, b"Work");
    assert_eq!(host.href(tile).as_deref(), Some(WORK));
    host.act(tile, Act::Press);
    assert_eq!(host.report(Report::Start).show, Some((WORK.into(), false)));
    assert_eq!(host.root.pages().address(), &Address::WorkOverview { project: PROJECT });
    for (path, address) in
        [(HOME, Address::Home { project: PROJECT }), (WORK, Address::WorkOverview { project: PROJECT })]
    {
        let returned = host.report(Report::Place { path: path.into() });
        assert_eq!(returned.show, None);
        assert_eq!(returned.viewport, Some(Viewport::Restore));
        assert_eq!(host.root.pages().address(), &address);
    }
}
