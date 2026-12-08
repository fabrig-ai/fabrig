use super::fixtures;
use crate::clients::bundle::{Answer, route};
use skein_http::Method;
use skein_lib::{List, bytes};
use temper_client_domain_forge::address::print_handed_preview;

const ETAG: Fields = &[(b"If-None-Match", b"\"0011223344556677\"")];
type Fields = &'static [(&'static [u8], &'static [u8])];
type Row = (bool, Method, &'static [u8], Fields, Answer);
const ROUTES: [Row; 22] = [
    (false, Method::Get, b"/", &[], Answer::NoBundle),
    (false, Method::Get, b"/jig/v1/sign-in/link?secret=AAAA", &[], Answer::NoBundle),
    (false, Method::Get, b"/sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", &[], Answer::NoBundle),
    (false, Method::Get, b"/sign-in", &[], Answer::NoBundle),
    (false, Method::Get, b"/bundle/x", &[], Answer::NotFound),
    (false, Method::Get, b"/robots.txt", &[], Answer::NotFound),
    (false, Method::Post, b"/", &[], Answer::NotFound),
    (true, Method::Post, b"/bundle/0123456789abcdef/boot.js", &[], Answer::NotAllowed),
    (true, Method::Get, b"/bundle/0123456789abcdef/boot.js", &[], Answer::File),
    (true, Method::Get, b"/bundle/0123456789abcdef/boot.js", &[(b"Accept-Encoding", b"gzip")], Answer::Gzip),
    (true, Method::Get, b"/bundle/0123456789abcdef/boot.js", &[(b"Accept-Encoding", b"gzip;q=0")], Answer::File),
    (true, Method::Get, b"/bundle/0123456789abcdef/module.wasm", &[(b"Accept-Encoding", b"gzip")], Answer::File),
    (true, Method::Get, b"/bundle/0123456789abcdef/boot.js.gz", &[], Answer::NotFound),
    (true, Method::Get, b"/bundle/fedcba9876543210/boot.js", &[], Answer::NotFound),
    (true, Method::Get, b"/bundle/0123456789abcdef/missing.js", &[], Answer::NotFound),
    (true, Method::Get, b"/robots.txt", &[], Answer::Root),
    (true, Method::Get, b"/jig/v1/sign-in/link?secret=AAAA", &[], Answer::Page),
    (true, Method::Get, b"/sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", &[], Answer::Page),
    (true, Method::Get, b"/sign-in", &[], Answer::Page),
    (true, Method::Post, b"/sign-in", &[], Answer::NotAllowed),
    (true, Method::Get, b"/chats/7", &[], Answer::Page),
    (true, Method::Get, b"/chats/7", ETAG, Answer::NotModified),
];
#[test]
fn each_head_is_routed_in_the_designs_order() {
    let bundle = fixtures::bundle::bundle();
    for (bundled, method, target, headers, answer) in ROUTES {
        let head = fixtures::bundle::head(method, target, headers);
        assert_eq!(route(bundled.then_some(&bundle), &head), answer, "{method:?} {target:?}");
    }
    // Google's route is claimed before page routing, even without Google configured.
    let (_, _, status, _) = get(b"/sign-in/google", b"");
    assert_eq!(status, 404);
}
#[test]
fn if_none_match_is_a_star_or_a_list_of_tags_compared_weakly() {
    let bundle = fixtures::bundle::bundle();
    let rows: [(&[u8], Answer); 12] = [
        (b"\"0011223344556677\"", Answer::NotModified),
        (b"*", Answer::NotModified),
        (b" * ", Answer::NotModified),
        (b"W/\"0011223344556677\"", Answer::NotModified),
        (b"\"stale\", \"0011223344556677\"", Answer::NotModified),
        (b"\"0011223344556677\",\"stale\"", Answer::NotModified),
        (b"\"stale\",\tW/\"0011223344556677\" ", Answer::NotModified),
        (b"\"stale\"", Answer::Page),
        (b"0011223344556677", Answer::Page),
        (b"\"0011223344556677", Answer::Page),
        (b"\"stale\" \"0011223344556677\"", Answer::Page),
        (b"", Answer::Page),
    ];
    for (value, answer) in rows {
        let head = fixtures::bundle::head(Method::Get, b"/chats/7", &[(b"If-None-Match", value)]);
        assert_eq!(route(Some(&bundle), &head), answer, "{value:?}");
    }
}
fn get(target: &[u8], field: &[u8]) -> (crate::Service, fixtures::http::Peer, u16, Box<[skein_http::Header]>) {
    let mut service = fixtures::started();
    service.adopt_bundle(fixtures::bundle::bundle());
    let (peer, status, headers) = reply(&mut service, b"GET", target, field);
    (service, peer, status, headers)
}

fn reply(
    service: &mut crate::Service,
    method: &[u8],
    target: &[u8],
    field: &[u8],
) -> (fixtures::http::Peer, u16, Box<[skein_http::Header]>) {
    let request = bytes::concat(&[
        method,
        b" ",
        target,
        b" HTTP/1.1\r\nHost: 127.0.0.1:7100\r\nConnection: close\r\n",
        field,
        b"\r\n",
    ]);
    let mut peer = fixtures::request(service, &request);
    let (status, headers) = fixtures::answered(service, &mut peer);
    (peer, status, headers)
}

const MARKED_PAGE: &[u8] = b"<!doctype html>\n<html lang=\"en\"><head>\n<meta charset=\"utf-8\"><title>t</title>\n<link rel=\"stylesheet\" href=\"/bundle/0123456789abcdef/main.css\">\n<script type=\"module\" src=\"/bundle/0123456789abcdef/boot.js\"></script>\n<meta name=\"temper-handed-preview\" content=\"static\">\n</head><body></body></html>";
const REVALIDATE: &[u8] = b"If-None-Match: \"0011223344556677\"\r\n";
const CSP: &[u8] = b"content-security-policy";
const READER_CSP: &[u8] = b"default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; worker-src 'self'; manifest-src 'self'; frame-src about:";

fn seed_snapshot(service: &mut crate::Service, run: &temper_engine_domain::Assignment) {
    use temper_engine_domain as root;
    use temper_engine_domain_forge as forge;
    const HTML: &[u8] = b"<p>Handed snapshot</p>";
    let mut copy = forge::CopyRecord::new(run.task, forge::tag(1, 41), [1; 32]);
    copy.handed_files = 1;
    let rows = [
        forge::Stored::Copy(Box::new(copy)),
        forge::Stored::HandedFile(forge::HandedFileRecord {
            task: run.task,
            number: 1,
            name: b"snapshot.html".as_slice().into(),
            size: u32::try_from(HTML.len()).unwrap(),
            sha256: skein_lib::sha256::digest(HTML),
            attempt: run.attempt,
            at: 1,
            received: u32::try_from(HTML.len()).unwrap(),
        }),
        forge::Stored::HandedPiece {
            task: run.task,
            number: 1,
            index: 0,
            piece: forge::ChatFilePiece { bytes: HTML.into() },
        },
    ];
    let engine = service.engine.as_mut().unwrap();
    let commit = engine.domain.deployment().commits.checked_add(1).unwrap();
    fixtures::commit(
        &mut engine.store,
        commit,
        Box::new(rows.clone().map(|row| root::Write::Save(root::Record::Forge { row: Box::new(row) }))),
    );
    let Some(jig_protocol_store::Event::Committed { .. }) = engine.store.host.above.pop() else {
        panic!("the snapshot fixture was committed");
    };
    for record in rows {
        engine.step(root::Event::Forge(Box::new(forge::Event::Restore { record })));
    }
}

#[test]
fn a_reader_page_and_its_revalidation_do_not_read_the_file() {
    let (mut service, run) = fixtures::claimed_chat();
    seed_snapshot(&mut service, &run);
    let mut bundle = fixtures::bundle::bundle();
    bundle.page = MARKED_PAGE.into();
    service.adopt_bundle(bundle);
    for (number, kept) in [(1, true), (2, false)] {
        let engine = service.engine.as_ref().unwrap();
        assert_eq!(engine.domain.forge().handed_file(run.task, number).is_some(), kept);
        let printed = print_handed_preview(run.task, number);
        let with_query = bytes::concat(&[&printed, b"/?ignored=1"]);
        for (path, field, expected, body) in [
            (printed.as_ref(), b"".as_slice(), 200, MARKED_PAGE),
            (with_query.as_ref(), REVALIDATE, 304, b"".as_slice()),
        ] {
            let (peer, status, headers) = reply(&mut service, b"GET", path, field);
            let engine = service.engine.as_ref().unwrap();
            assert_eq!(status, expected, "{path:?}");
            assert_eq!(fixtures::bundle::body(&peer), body);
            assert_eq!(fixtures::header(&headers, b"cache-control"), Some(b"no-cache".as_slice()));
            assert_eq!(fixtures::header(&headers, b"etag"), Some(b"\"0011223344556677\"".as_slice()));
            let mut policies = 0_u32;
            for header in &headers {
                if header.name.as_ref() == CSP {
                    policies = policies.checked_add(1).unwrap();
                }
            }
            assert_eq!(policies, 1);
            for (name, value) in fixtures::bundle::POLICY {
                let expected = if name == CSP { READER_CSP } else { value };
                assert_eq!(fixtures::header(&headers, name), Some(expected), "{name:?} on {path:?}");
            }
            assert!(engine.clients.early.is_empty() && engine.events.is_empty(), "the listener asks no domain read");
            assert!(engine.store.idle(), "the listener asks no store read");
        }
    }
}

#[test]
fn every_other_reply_keeps_the_ordinary_policy() {
    const PREVIEW: &[u8] = b"/chats/7/files/9/preview";
    const UNMARKED: &[u8] = b"<head><title>unmarked</title></head>";
    const COMMENTED: &[u8] = b"<head><!-- <meta name=\"temper-handed-preview\" content=\"static\"> --></head>";
    const IN_BODY: &[u8] = b"<head></head><body><meta name=\"temper-handed-preview\" content=\"static\"></body>";
    const IN_TITLE: &[u8] = b"<head><title><meta name=\"temper-handed-preview\" content=\"static\"></title></head>";
    const WRONG_DECLARATION: &[u8] = b"<head><meta name=\"temper-handed-preview\" content=\"interactive\"></head>";
    let mut service = fixtures::started();
    let mut installed = None;
    // The unbundled row runs first; only adopt again when the next row changes the page.
    for (page, method, target, statuses) in [
        (None, b"GET".as_slice(), PREVIEW, [200, 200]),
        (Some(UNMARKED), b"GET", PREVIEW, [200, 304]),
        (Some(COMMENTED), b"GET", PREVIEW, [200, 304]),
        (Some(IN_BODY), b"GET", PREVIEW, [200, 304]),
        (Some(IN_TITLE), b"GET", PREVIEW, [200, 304]),
        (Some(WRONG_DECLARATION), b"GET", PREVIEW, [200, 304]),
        (Some(MARKED_PAGE), b"GET", b"/chats/7", [200, 304]),
        (Some(MARKED_PAGE), b"GET", b"/chats/07/files/9/preview", [200, 304]),
        (Some(MARKED_PAGE), b"GET", b"/chats/7/files/9/preview//", [200, 304]),
        (Some(MARKED_PAGE), b"GET", b"/bundle/0123456789abcdef/boot.js?/chats/7/files/9/preview", [200, 200]),
        (Some(MARKED_PAGE), b"GET", b"/bundle/0123456789abcdef/missing.js", [404, 404]),
        (Some(MARKED_PAGE), b"GET", b"/robots.txt", [200, 304]),
        (Some(MARKED_PAGE), b"GET", b"/sw.js", [200, 200]),
        (Some(MARKED_PAGE), b"POST", PREVIEW, [405, 405]),
    ] {
        if page != installed {
            let mut bundle = fixtures::bundle::bundle();
            bundle.page = page.expect("the unbundled row runs first").into();
            service.adopt_bundle(bundle);
            installed = page;
        }
        for (field, expected) in [b"".as_slice(), REVALIDATE].into_iter().zip(statuses) {
            let (_, status, headers) = reply(&mut service, method, target, field);
            assert_eq!(status, expected, "{method:?} {target:?}");
            for (name, value) in fixtures::bundle::POLICY {
                assert_eq!(fixtures::header(&headers, name), Some(value), "{name:?} on {method:?} {target:?}");
            }
        }
    }
}
#[test]
fn a_bundle_file_is_served_immutable_with_its_kind() {
    let (_, peer, status, headers) = get(b"/bundle/0123456789abcdef/boot.js", b"");
    assert_eq!(status, 200);
    assert_eq!(fixtures::header(&headers, b"content-type"), Some(b"text/javascript".as_slice()));
    assert_eq!(fixtures::header(&headers, b"cache-control"), Some(b"public, max-age=31536000, immutable".as_slice()));
    assert_eq!(fixtures::bundle::body(&peer), b"boot();");
}
#[test]
fn the_page_is_served_with_its_etag_for_revalidation() {
    let (_, peer, status, headers) = get(b"/chats/7", b"");
    assert_eq!(status, 200);
    assert_eq!(fixtures::header(&headers, b"content-type"), Some(b"text/html; charset=utf-8".as_slice()));
    assert_eq!(fixtures::header(&headers, b"cache-control"), Some(b"no-cache".as_slice()));
    assert_eq!(fixtures::header(&headers, b"etag"), Some(b"\"0011223344556677\"".as_slice()));
    assert_eq!(fixtures::bundle::body(&peer), b"<!doctype html><title>t</title>");
}
#[test]
fn push_root_files_are_fixed_revalidated_and_allowed_by_the_page_policy() {
    use crate::clients::bundle::{MANIFEST, SERVICE_WORKER};
    for (path, kind, body) in [
        (b"/sw.js".as_slice(), b"text/javascript".as_slice(), SERVICE_WORKER),
        (b"/manifest.webmanifest".as_slice(), b"application/manifest+json".as_slice(), MANIFEST),
    ] {
        let (_, peer, status, headers) = get(path, b"If-None-Match: *\r\n");
        assert_eq!(status, 200);
        assert_eq!(fixtures::header(&headers, b"content-type"), Some(kind));
        assert_eq!(fixtures::header(&headers, b"cache-control"), Some(b"no-cache".as_slice()));
        assert_eq!(fixtures::bundle::body(&peer), body);
        let policy = fixtures::header(&headers, b"content-security-policy").unwrap();
        for source in [b"worker-src 'self'".as_slice(), b"manifest-src 'self'"] {
            let mut found = false;
            for part in policy.windows(source.len()) {
                found |= part == source;
            }
            assert!(found);
        }
        let head = fixtures::bundle::head(Method::Post, path, &[]);
        assert_eq!(route(Some(&fixtures::bundle::bundle()), &head), Answer::NotAllowed);
    }
}
#[test]
fn the_served_service_worker_opens_needs_for_notification_presses() {
    let (_, peer, status, _) = get(b"/sw.js", b"");
    assert_eq!(status, 200);
    let body = fixtures::bundle::body(&peer);
    assert_eq!(body, crate::clients::bundle::SERVICE_WORKER);
    for (path, expected) in [
        (b"`/needs?project=${project}`".as_slice(), true),
        (b"\"/needs\"".as_slice(), true),
        (b"/?project=".as_slice(), false),
    ] {
        let mut found = false;
        for part in body.windows(path.len()) {
            found |= part == path;
        }
        assert_eq!(found, expected, "{path:?}");
    }
}
#[test]
fn a_matching_etag_is_answered_not_modified() {
    let (_, peer, status, headers) = get(b"/chats/7", b"If-None-Match: \"0011223344556677\"\r\n");
    assert_eq!(status, 304);
    assert_eq!(fixtures::header(&headers, b"etag"), Some(b"\"0011223344556677\"".as_slice()));
    assert_eq!(fixtures::bundle::body(&peer), b"");
}
#[test]
fn a_file_longer_than_one_send_arrives_whole() {
    let (_, peer, status, headers) = get(b"/bundle/0123456789abcdef/module.wasm", b"");
    assert_eq!(status, 200);
    assert_eq!(fixtures::header(&headers, b"content-type"), Some(b"application/wasm".as_slice()));
    assert!(fixtures::bundle::WASM_BYTES > crate::limits::server(&jig_protocol_config_fixtures::small()).http.send);
    assert_eq!(fixtures::bundle::body(&peer), &*fixtures::bundle::wasm());
}
#[test]
fn the_printed_links_route_serves_the_page() {
    let (service, peer, status, _) = get(b"/jig/v1/sign-in/link?secret=AAAA", b"");
    assert_eq!(status, 200);
    assert_eq!(fixtures::bundle::body(&peer), b"<!doctype html><title>t</title>");
    assert_eq!(service.engine.as_ref().expect("engine").clients.early.len(), 0, "nothing reached the root");
}

#[test]
fn the_printed_links_page_serves_the_page_with_the_page_policy() {
    let (service, peer, status, headers) = get(b"/sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", b"");
    assert_eq!(status, 200);
    assert_eq!(fixtures::bundle::body(&peer), b"<!doctype html><title>t</title>");
    assert_eq!(fixtures::header(&headers, b"content-type"), Some(b"text/html; charset=utf-8".as_slice()));
    assert_eq!(fixtures::header(&headers, b"cache-control"), Some(b"no-cache".as_slice()));
    assert_eq!(fixtures::header(&headers, b"etag"), Some(b"\"0011223344556677\"".as_slice()));
    for (name, value) in fixtures::bundle::POLICY {
        assert_eq!(fixtures::header(&headers, name), Some(value));
    }
    assert_eq!(service.engine.as_ref().expect("engine").clients.early.len(), 0, "nothing reached the root");
}

#[test]
fn without_a_bundle_the_root_and_printed_link_serve_temper_with_the_page_policy() {
    for target in ["/", "/jig/v1/sign-in/link?secret=AAAA"] {
        no_bundle_page(target);
    }
}

#[test]
fn without_a_bundle_the_printed_links_page_serves_temper_with_the_page_policy() {
    no_bundle_page("/sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
}

#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary tests format requests and inspect the fixed HTML answer as UTF-8 text"
)]
fn no_bundle_page(target: &str) {
    let mut service = fixtures::started();
    let request = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:7100\r\nConnection: close\r\n\r\n");
    let mut peer = fixtures::request(&mut service, request.as_bytes());
    let (status, headers) = fixtures::answered(&mut service, &mut peer);
    assert_eq!(status, 200);
    assert_eq!(fixtures::header(&headers, b"content-type"), Some(b"text/html; charset=utf-8".as_slice()));
    for (name, value) in fixtures::bundle::POLICY {
        assert_eq!(fixtures::header(&headers, name), Some(value));
    }
    let body = core::str::from_utf8(fixtures::bundle::body(&peer)).unwrap();
    assert!(body.starts_with("<!doctype html>"));
    assert!(body.contains("lang=\"en\""));
    assert!(body.contains("<title>temper</title>"));
    assert!(body.contains("<h1>temper</h1>"));
    for paragraph in [
        "This temper was built without its browser client.",
        "Open the link in a terminal with temper open DIRECTORY LINK.",
        "To serve the browser, build temper with the wasm32-unknown-unknown target, or name a bundle's directory in application.clients.bundle, and restart temper.",
    ] {
        assert!(body.contains(&format!("<p>{paragraph}</p>")));
    }
    assert_eq!(body.matches("<p>").count(), 3);
    for tag in ["<script", "<style", "<img"] {
        assert!(!body.contains(tag));
    }
    assert_eq!(service.engine.as_ref().unwrap().clients.early.len(), 0, "nothing reached the root");
}

#[test]
fn a_client_asking_gets_the_compressed_answer() {
    const FIELDS: [&[u8]; 4] = [b"content-type", b"content-encoding", b"vary", b"cache-control"];
    let (_, peer, status, headers) = get(b"/bundle/0123456789abcdef/boot.js", b"Accept-Encoding: gzip\r\n");
    assert_eq!(status, 200);
    assert_eq!(fixtures::bundle::body(&peer), b"compressed boot");
    assert_eq!(fixtures::header(&headers, b"content-type"), Some(b"text/javascript".as_slice()));
    assert_eq!(fixtures::header(&headers, b"content-encoding"), Some(b"gzip".as_slice()));
    assert_eq!(fixtures::header(&headers, b"vary"), Some(b"Accept-Encoding".as_slice()));
    assert_eq!(fixtures::header(&headers, b"cache-control"), Some(b"public, max-age=31536000, immutable".as_slice()));
    for (name, value) in fixtures::bundle::POLICY {
        assert_eq!(fixtures::header(&headers, name), Some(value));
    }
    let mut names = List::with_capacity(u32::try_from(FIELDS.len()).expect("bundle fields"));
    for field in &headers {
        if FIELDS.contains(&field.name.as_ref()) {
            names.push(field.name.as_ref()).expect("four bundle fields");
        }
    }
    assert_eq!(names.into_boxed().as_ref(), FIELDS);
}
#[test]
fn a_client_not_asking_gets_the_plain_one() {
    let (_, peer, status, headers) = get(b"/bundle/0123456789abcdef/boot.js", b"");
    assert_eq!(status, 200);
    assert_eq!(fixtures::bundle::body(&peer), b"boot();");
    assert_eq!(fixtures::header(&headers, b"vary"), Some(b"Accept-Encoding".as_slice()));
    assert_eq!(fixtures::header(&headers, b"content-encoding"), None);
}
#[test]
fn a_file_with_no_form_says_neither_field() {
    let (_, _, status, headers) = get(b"/bundle/0123456789abcdef/module.wasm", b"Accept-Encoding: gzip\r\n");
    assert_eq!(status, 200);
    assert_eq!(fixtures::header(&headers, b"vary"), None);
    assert_eq!(fixtures::header(&headers, b"content-encoding"), None);
}
