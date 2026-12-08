use super::fixtures;
use skein_lib::{Queue, Time, Token};
const LISTENER: Token = Token::new(70);
const SOCKET: Token = Token::new(71);
const OWNER: Token = Token::new(0);
const CONNECTION: Token = Token::new(1);
const STALL_AT: Time = Time::from_nanos(30_000_000_000);

fn accepted() -> (crate::server::Server, Queue<crate::server::Routed>) {
    let mut server = fixtures::server();
    let mut out = Queue::with_capacity(16);
    assert!(server.advance(&mut out));
    let Some(crate::server::Routed::Io(skein_io::Request::Listen { owner, .. })) = out.pop() else {
        panic!("listener requested")
    };
    assert_eq!(owner, OWNER);
    server
        .up(skein_io::Event::Listening { owner: OWNER, listener: LISTENER, addr: fixtures::http::address() }, &mut out);
    server.up(skein_io::Event::Accepted { owner: OWNER, socket: SOCKET, peer: fixtures::http::address() }, &mut out);
    let Some(crate::server::Routed::Io(skein_io::Request::Bind { socket, .. })) = out.pop() else {
        panic!("socket bound")
    };
    assert_eq!(socket, SOCKET);
    assert_eq!(server.listening(), fixtures::http::address().socket());
    (server, out)
}
#[test]
fn an_accepted_connection_hands_its_call_to_the_mount() {
    let (mut server, mut out) = accepted();
    let head = fixtures::server_head(&mut server, &mut out);
    assert_eq!(head.method, skein_http::Method::Post);
    assert_eq!(&*head.target, b"/jig/v1/sign-in/link");
}
fn refused(bytes: &[u8], expected: u16) {
    let mut service = fixtures::started();
    let mut call = fixtures::request(&mut service, bytes);
    let (status, _) = fixtures::answered(&mut service, &mut call);
    assert_eq!(status, expected);
    assert_eq!(service.engine.as_ref().expect("engine").clients.early.len(), 0, "nothing reached the root");
}
#[test]
fn a_post_outside_jig_is_answered_not_found() {
    refused(b"POST /elsewhere HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n", 404);
}
#[test]
fn a_get_of_the_printed_links_route_serves_temper_with_no_referrer() {
    let mut service = fixtures::started();
    let mut call = fixtures::request(
        &mut service,
        b"GET /jig/v1/sign-in/link?secret=AAAA HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n",
    );
    let (status, headers) = fixtures::answered(&mut service, &mut call);
    assert_eq!(status, 200);
    assert_eq!(fixtures::header(&headers, b"referrer-policy"), Some(b"no-referrer".as_slice()));
    assert_eq!(service.engine.as_ref().expect("engine").clients.early.len(), 0, "nothing reached the root");
}
#[test]
fn a_get_of_the_printed_links_page_serves_temper_with_no_referrer() {
    let mut service = fixtures::started();
    let mut call = fixtures::request(
        &mut service,
        b"GET /sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n",
    );
    let (status, headers) = fixtures::answered(&mut service, &mut call);
    assert_eq!(status, 200);
    assert_eq!(fixtures::header(&headers, b"referrer-policy"), Some(b"no-referrer".as_slice()));
    assert_eq!(service.engine.as_ref().expect("engine").clients.early.len(), 0, "nothing reached the root");
}
#[test]
fn a_host_off_the_list_is_answered_421_with_nothing_done() {
    refused(b"POST /jig/v1/read HTTP/1.1\r\nHost: evil.test:7100\r\nContent-Type: application/octet-stream\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", 421);
}
#[test]
fn a_post_not_octet_stream_is_answered_415_with_nothing_done() {
    refused(b"POST /jig/v1/read HTTP/1.1\r\nHost: 127.0.0.1:7100\r\nContent-Type: text/plain\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", 415);
}
#[test]
fn a_cookie_without_the_browser_header_is_answered_403_with_nothing_done() {
    refused(b"POST /jig/v1/read HTTP/1.1\r\nHost: 127.0.0.1:7100\r\nCookie: jig-sign-in=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\r\nContent-Type: application/octet-stream\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", 403);
}
#[test]
fn a_post_under_jig_reaches_the_component_as_its_message() {
    let mut service = fixtures::started();
    fixtures::listening(&mut service);
    let link = service.engine.as_mut().expect("engine").clients.links.pop().expect("printed link");
    let body = fixtures::http::link_body(&link);
    let mut peer = fixtures::http::Peer::new(
        service.engine.as_mut().expect("engine"),
        b"POST",
        b"/jig/v1/sign-in/link",
        &body,
        None,
    );
    peer.pump(service.engine.as_mut().expect("engine"), false);
    assert_eq!(service.engine.as_ref().expect("engine").clients.early.len(), 1, "sign in reached the root");
}
#[test]
fn the_printed_link_names_the_bound_address_and_the_secret() {
    let secret = skein_lib::Secret::new(Box::new([0; 32]));
    assert_eq!(
        &*crate::clients::printed::link(fixtures::http::address().socket().unwrap(), &secret),
        b"http://127.0.0.1:7100/sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
    );
}

#[test]
fn closing_ends_a_held_call_after_its_component_finishes() {
    let (mut server, mut out) = accepted();
    fixtures::server_head(&mut server, &mut out);
    while server.advance(&mut out) {
        while out.pop().is_some() {}
    }
    server.close(&mut out);
    while out.pop().is_some() {}
    // The component has closed and no response is queued for the held call.
    server.finish();
    while server.advance(&mut out) {}
    assert_eq!(server.next_deadline(), None);
    let Some(crate::server::Routed::Io(skein_io::Request::CloseAfterFlush { entity })) = out.pop() else {
        panic!("held connection closed")
    };
    assert_eq!(entity, SOCKET);
}

#[test]
fn closing_sends_a_queued_response_before_ending_its_call() {
    let (mut server, mut out) = accepted();
    let (call, _) = fixtures::server_call(&mut server, &mut out);
    while server.advance(&mut out) {
        while out.pop().is_some() {}
    }
    fixtures::server_response(&mut server, call, &mut out);
    server.close(&mut out);
    server.finish();
    while out.pop().is_some() {}
    assert!(server.advance(&mut out));
    assert!(server.advance(&mut out));
    let Some(crate::server::Routed::Io(skein_io::Request::Stream { stream, .. })) = out.pop() else {
        panic!("queued response sent before closing")
    };
    assert_eq!(stream, SOCKET);
    while server.advance(&mut out) {}
    assert_eq!(server.next_deadline(), None);
}

#[test]
fn a_completed_closing_response_drains_while_the_server_serves() {
    let (mut server, mut out) = accepted();
    let (call, _) = fixtures::server_call(&mut server, &mut out);
    while server.advance(&mut out) {
        while out.pop().is_some() {}
    }
    server.answer(call, skein_http::server::Request::Discard, &mut out);
    fixtures::server_response(&mut server, call, &mut out);
    let mut completed = false;
    while server.advance(&mut out) {
        while let Some(event) = out.pop() {
            match event {
                crate::server::Routed::Io(skein_io::Request::Stream {
                    down: skein_lib::stream::Down::Demand { room, .. },
                    ..
                }) if room > 0 => {
                    server.up(skein_io::Event::Stream { owner: CONNECTION, up: skein_lib::stream::Up::Room }, &mut out);
                }
                crate::server::Routed::Http { event: skein_http::server::Event::Done(reuse), .. } => {
                    assert_eq!(reuse, skein_http::server::Reuse::Close);
                    completed = true;
                }
                crate::server::Routed::Io(_)
                | crate::server::Routed::Call { .. }
                | crate::server::Routed::Http { .. } => {}
            }
        }
    }
    assert!(completed, "response completed");
    server.done(call, &mut out);
    let Some(crate::server::Routed::Io(skein_io::Request::CloseAfterFlush { entity })) = out.pop() else {
        panic!("completed response drains")
    };
    assert_eq!(entity, SOCKET);
}

#[test]
fn closing_waits_for_the_component_before_ending_its_call() {
    let (mut server, mut out) = accepted();
    fixtures::server_head(&mut server, &mut out);
    while server.advance(&mut out) {
        while out.pop().is_some() {}
    }
    server.close(&mut out);
    while out.pop().is_some() {}
    assert!(!server.advance(&mut out));
    assert_eq!(server.next_deadline(), Some(STALL_AT));
}

const ANSWERED: [(bool, &[u8]); 9] = [
    (true, b"GET /chats/7 HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n"),
    (true, b"GET /bundle/0123456789abcdef/boot.js HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n"),
    (true, b"GET /robots.txt HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n"),
    (true, b"GET / HTTP/1.1\r\nHost: 127.0.0.1:7100\r\nIf-None-Match: \"0011223344556677\"\r\n\r\n"),
    (true, b"GET /bundle/fedcba9876543210/boot.js HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n"),
    (true, b"DELETE /chats/7 HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n"),
    (false, b"GET /jig/v1/sign-in/link?secret=AAAA HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n"),
    (false, b"GET /sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA HTTP/1.1\r\nHost: 127.0.0.1:7100\r\n\r\n"),
    (false, b"POST /jig/v1/read HTTP/1.1\r\nHost: evil.test:7100\r\nContent-Type: application/octet-stream\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
];
#[test]
fn each_answer_carries_the_policys_five_fields() {
    let mut service = fixtures::started();
    // Serve the unbundled rows first, then adopt the bundle for the other rows.
    for bundled in [false, true] {
        if bundled {
            service.adopt_bundle(fixtures::bundle::bundle());
        }
        for (with_bundle, bytes) in ANSWERED {
            if with_bundle != bundled {
                continue;
            }
            let mut peer = fixtures::request(&mut service, bytes);
            let (_, headers) = fixtures::answered(&mut service, &mut peer);
            for (name, value) in fixtures::bundle::POLICY {
                assert_eq!(fixtures::header(&headers, name), Some(value), "{name:?} on {bytes:?}");
            }
            if !peer.is_closed() {
                peer.close(service.engine.as_mut().expect("engine"));
            }
        }
    }
}
#[test]
fn the_policy_keeps_a_field_the_answer_already_holds() {
    let mut response = skein_http::server::Response {
        status: 200,
        headers: Box::new([skein_http::Header {
            name: Box::from(b"referrer-policy".as_slice()),
            value: Box::from(b"same-origin".as_slice()),
        }]),
        body: skein_http::server::Body::None,
        close: false,
    };
    jig_protocol_engine_clients_http::server::policy::add(&mut response);
    let mut held = 0_u32;
    for header in &response.headers {
        if header.name.eq_ignore_ascii_case(b"Referrer-Policy") {
            assert_eq!(&*header.value, b"same-origin");
            held = held.checked_add(1).unwrap();
        }
    }
    assert_eq!(held, 1);
    assert_eq!(response.headers.len(), 5);
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test inspects the fixed CSP directives as UTF-8")]
fn the_playground_and_service_share_the_push_page_policy() {
    use crate::clients::policy::{FIELDS, playground_fields};

    for ((name, value), (service_name, service_value)) in playground_fields().into_iter().zip(FIELDS) {
        assert_eq!(name, service_name);
        if name == b"Content-Security-Policy" {
            assert_eq!(value, service_value);
            for policy in [service_value, value] {
                let mut connections = 0_u32;
                for directive in core::str::from_utf8(policy).unwrap().split("; ") {
                    if directive.starts_with("connect-src") {
                        assert_eq!(directive, "connect-src 'self'");
                        connections = connections.checked_add(1).unwrap();
                    }
                }
                assert_eq!(connections, 1);
            }
        } else {
            assert_eq!(value, service_value);
        }
    }
}

#[expect(clippy::disallowed_macros, reason = "the tests compare and parse the checked-in template")]
const PLAYGROUND_HEADERS: &str = include_str!("../clients/playground-headers");

#[test]
fn the_playgrounds_headers_file_is_the_policys() {
    assert!(PLAYGROUND_HEADERS.is_ascii());
    assert_eq!(PLAYGROUND_HEADERS.as_bytes(), &*crate::clients::policy::headers(b"{bundle}"));
    assert_eq!(
        &*crate::clients::policy::headers(b"/bundle/0123"),
        b"/*: Content-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; worker-src 'self'; manifest-src 'self'\n\
/*: X-Content-Type-Options: nosniff\n\
/*: Cross-Origin-Opener-Policy: same-origin\n\
/*: Cross-Origin-Resource-Policy: same-origin\n\
/*: Referrer-Policy: no-referrer\n\
/bundle/0123/*: Cache-Control: public, max-age=31536000, immutable\n\
/*: Cache-Control: no-cache\n"
    );
}

#[test]
fn the_playgrounds_headers_apply_policy_to_the_page_and_cache_the_bundle() {
    let text = PLAYGROUND_HEADERS.replace("{bundle}", "/bundle/digest");
    let fields_for = temper_playground_serve_tool::headers(&text);
    let page = fields_for("/");
    assert!(page.get("Content-Security-Policy").expect("page policy").contains("worker-src 'self'"));
    for (name, value) in [
        ("X-Content-Type-Options", "nosniff"),
        ("Cross-Origin-Opener-Policy", "same-origin"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        ("Referrer-Policy", "no-referrer"),
        ("Cache-Control", "no-cache"),
    ] {
        assert_eq!(page.get(name).expect("page header"), value, "{name}");
    }
    let file = fields_for("/bundle/digest/boot.js");
    assert_eq!(file.get("Cache-Control").expect("bundle cache policy"), "public, max-age=31536000, immutable");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture converts the shared path's ASCII bytes to a header lookup")]
fn a_preview_address_on_the_static_playground_keeps_ordinary_policy() {
    let text = PLAYGROUND_HEADERS.replace("{bundle}", "/bundle/digest");
    let fields_for = temper_playground_serve_tool::headers(&text);
    let path = temper_client_domain_forge::address::print_handed_preview(7, 9);
    let fields = fields_for(core::str::from_utf8(&path).unwrap());
    for (name, value) in fixtures::bundle::POLICY {
        let name = core::str::from_utf8(name).unwrap();
        let mut found = 0_u32;
        for (field, shown) in &fields {
            if field.eq_ignore_ascii_case(name) {
                assert_eq!(shown.as_bytes(), value, "{name}");
                found = found.checked_add(1).unwrap();
            }
        }
        assert_eq!(found, 1, "{name}");
    }
}

// A one-byte read body is deliberately withheld to retain each mounted call.
const HELD_READ_HEAD: &[u8] = b"POST /jig/v1/read HTTP/1.1\r\nHost: 127.0.0.1:7100\r\nContent-Type: application/octet-stream\r\nContent-Length: 1\r\n\r\n";
// An empty request waits for admission too.
const EMPTY_READ_HEAD: &[u8] = b"POST /jig/v1/read HTTP/1.1\r\nHost: 127.0.0.1:7100\r\nContent-Type: application/octet-stream\r\nContent-Length: 0\r\n\r\n";
#[test]
fn a_call_past_the_mounts_room_waits_until_its_peer_closes() {
    let mut service = fixtures::started();
    fixtures::listening(&mut service);
    let capacity = fixtures::engine().jig.limits.clients_http.calls;
    let mut peers = skein_lib::List::with_capacity(capacity);
    for number in 0..capacity {
        let socket = Token::new(fixtures::http::SOCKET.raw().checked_add(u64::from(number)).unwrap());
        let mut peer = fixtures::http::Peer::raw_on(service.engine.as_mut().expect("engine"), HELD_READ_HEAD, socket);
        peer.hold_body(service.engine.as_mut().expect("engine"));
        assert!(peers.push(peer).is_ok(), "one peer per mounted call");
    }
    let waiting_socket = Token::new(fixtures::http::SOCKET.raw().checked_add(u64::from(capacity)).unwrap());
    let mut waiting =
        fixtures::http::Peer::raw_on(service.engine.as_mut().expect("engine"), EMPTY_READ_HEAD, waiting_socket);
    waiting.pump(service.engine.as_mut().expect("engine"), false);
    assert!(waiting.received().is_empty(), "the full mapping leaves the request unanswered");
    assert_eq!(service.engine.as_ref().expect("engine").clients.early.len(), 0, "nothing reached the root");
    assert_eq!(waiting.closed(), 0, "the waiting connection remains open");
    waiting.close(service.engine.as_mut().expect("engine"));
    assert_eq!(waiting.closed(), 1);
    peers.get_mut(0).unwrap().close(service.engine.as_mut().expect("engine"));
    let link = service.engine.as_mut().expect("engine").clients.links.pop().expect("printed link");
    let body = fixtures::http::link_body(&link);
    let mut admitted = fixtures::http::Peer::new(
        service.engine.as_mut().expect("engine"),
        b"POST",
        b"/jig/v1/sign-in/link",
        &body,
        None,
    );
    admitted.handoff(service.engine.as_mut().expect("engine"));
    assert_eq!(
        service.engine.as_ref().expect("engine").clients.early.len(),
        1,
        "the released slot mounts another call"
    );
}

#[test]
fn listener_limits_accept_stock_and_refuse_zero_connections_or_stall() {
    let mut limits = crate::limits::server(&fixtures::engine().jig.limits);
    assert!(crate::server::valid(&limits));
    limits.connections = 0;
    assert!(!crate::server::valid(&limits));
    limits = crate::limits::server(&fixtures::engine().jig.limits);
    limits.stall = skein_lib::Duration::ZERO;
    assert!(!crate::server::valid(&limits));
    limits = crate::limits::server(&fixtures::engine().jig.limits);
    limits.http.read = 0;
    assert!(!crate::server::valid(&limits));
    limits = crate::limits::server(&fixtures::engine().jig.limits);
    limits.http.head = 1;
    assert!(!crate::server::valid(&limits));
    limits = crate::limits::server(&fixtures::engine().jig.limits);
    limits.http.send = 0;
    assert!(!crate::server::valid(&limits));
    limits = crate::limits::server(&fixtures::engine().jig.limits);
    limits.http.response = 122; // The server's longest answer needs 123 bytes.
    assert!(!crate::server::valid(&limits));
    limits = crate::limits::server(&fixtures::engine().jig.limits);
    limits.http.send = u32::MAX - 12; // Eight hex digits and four framing bytes.
    assert!(crate::server::valid(&limits));
    limits.http.send += 1;
    assert!(!crate::server::valid(&limits));
}
