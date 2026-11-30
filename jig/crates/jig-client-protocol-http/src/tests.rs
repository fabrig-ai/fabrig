use super::*;
use jig_client_protocol_link::{Heard, Message};
use skein_http::{Header, Method};
use skein_lib::{Token, bytes};
mod drift;
mod fixtures;
mod frames;
mod stream;
use fixtures::{credential, mapping};
const EXCHANGE: u64 = 11;
const ROUTES: [&[u8]; 14] = [
    b"/jig/v1/request",
    b"/jig/v1/read",
    b"/jig/v1/watch",
    b"/jig/v1/unwatch",
    b"/jig/v1/stream-gone",
    b"/jig/v1/sign-in/link",
    b"/jig/v1/sign-in/deployment",
    b"/jig/v1/sign-out",
    b"/jig/v1/authorize",
    b"/jig/v1/approval/ask",
    b"/jig/v1/approval/read",
    b"/jig/v1/approval/decide",
    b"/jig/v1/sign-in/approval",
    b"/jig/v1/link/ask",
];
const STATUSES: [u16; 4] = [201, 401, 500, 503];
#[test]
fn a_keyed_request_is_a_post_under_the_prefix_with_its_bearer() {
    let call = exchange(&mapping(), Some(&credential()), Message::Request(Box::from(*b"keyed")));
    assert_eq!(call.method, Method::Post);
    assert_eq!(call.path.as_ref(), b"/jig/v1/request");
    assert_eq!(call.body.as_ref(), b"keyed");
    let bearer = Header {
        name: Box::from(*b"Authorization"),
        value: Box::from(*b"Bearer CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQ"),
    };
    assert!(call.headers.as_slice().contains(&bearer));
    assert!(call.headers.as_slice().contains(&Header {
        name: bytes::copy_of(b"Content-Type"),
        value: bytes::copy_of(b"application/octet-stream"),
    }));
}
#[test]
fn each_message_maps_to_its_route_under_the_prefix() {
    for (message, route) in fixtures::messages().into_iter().zip(ROUTES) {
        let call = exchange(&mapping(), None, message);
        assert_eq!(call.method, Method::Post, "{route:?}");
        assert_eq!(call.path.as_ref(), route, "{route:?}");
        assert!(call.headers.as_slice().contains(&Header {
            name: bytes::copy_of(b"Content-Type"),
            value: bytes::copy_of(b"application/octet-stream")
        }));
    }
}
#[test]
fn a_message_with_no_credential_carries_no_bearer() {
    let call = exchange(&mapping(), None, Message::SignOut);
    assert_eq!(call.headers.len(), 1);
    assert_eq!(call.headers.as_slice()[0].name.as_ref(), b"Content-Type");
}
#[test]
fn a_status_other_than_200_is_lost() {
    for status in STATUSES {
        assert_eq!(
            answered(Token::new(EXCHANGE), status, Box::new([])),
            Heard::Lost { exchange: Token::new(EXCHANGE) },
            "{status}"
        );
    }
}
#[test]
fn a_whole_successful_response_is_a_reply() {
    assert_eq!(
        answered(Token::new(EXCHANGE), 200, Box::from(*b"reply")),
        Heard::Reply { exchange: Token::new(EXCHANGE), message: Box::from(*b"reply") }
    );
}
#[test]
fn a_printed_link_gives_its_host_and_secret() {
    let result = printed(
        &mapping(),
        b"http://127.0.0.1:8080/jig/v1/sign-in/link?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
    )
    .unwrap();
    assert_eq!(result.host.as_ref(), b"127.0.0.1:8080");
    assert_eq!(result.secret.expose(), &fixtures::LINK_SECRET);
}
#[test]
fn the_page_and_route_forms_give_the_same_host_and_secret() {
    let mapping = Mapping::with_page(b"/jig", b"/sign-in").unwrap();
    for (host, url) in [
        (
            b"127.0.0.1:8367".as_slice(),
            b"http://127.0.0.1:8367/sign-in?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
        ),
        (
            b"127.0.0.1:8367".as_slice(),
            b"http://127.0.0.1:8367/jig/v1/sign-in/link?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
        ),
        (
            b"[::1]:9400".as_slice(),
            b"http://[::1]:9400/sign-in?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
        ),
        (
            b"[::1]:9400".as_slice(),
            b"http://[::1]:9400/jig/v1/sign-in/link?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
        ),
    ] {
        let result = printed(&mapping, url).unwrap();
        assert_eq!(result.host.as_ref(), host);
        assert_eq!(result.secret.expose(), &fixtures::LINK_SECRET);
    }
}
#[test]
fn an_asked_link_url_has_the_printed_links_bytes_and_round_trips() {
    let secret = skein_lib::Secret::new(Box::new([7; 32]));
    let url = link_url(&mapping(), b"127.0.0.1:8080", &secret);
    assert_eq!(
        url.as_ref(),
        b"http://127.0.0.1:8080/jig/v1/sign-in/link?secret=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc"
    );
    let with_page = Mapping::with_page(b"/jig", b"/sign-in").unwrap();
    assert_eq!(
        link_url(&with_page, b"127.0.0.1:8080", &secret).as_ref(),
        b"http://127.0.0.1:8080/sign-in?secret=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc"
    );
    for (prefix, host, bytes) in
        [(b"/jig".as_slice(), b"127.0.0.1:8080".as_slice(), [7; 32]), (b"/other", b"[::1]:8081", [255; 32])]
    {
        let secret = skein_lib::Secret::new(Box::new(bytes));
        let mapping = Mapping::new(prefix).unwrap();
        let with_page = Mapping::with_page(prefix, b"/sign-in").unwrap();
        let url = link_url(&mapping, host, &secret);
        let page_url = link_url(&with_page, host, &secret);
        assert_ne!(page_url, url);
        for (reader, url) in [(&mapping, &url), (&with_page, &url), (&with_page, &page_url)] {
            let parsed = printed(reader, url).unwrap();
            assert_eq!(parsed.host.as_ref(), host);
            assert_eq!(parsed.secret, secret);
        }
    }
}

#[test]
fn a_printed_link_under_another_prefix_is_refused() {
    assert_eq!(
        printed(
            &mapping(),
            b"http://127.0.0.1:8080/other/v1/sign-in/link?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM"
        ),
        Err(Unlinked::NoSecret)
    );
}

#[test]
fn a_page_link_requires_its_exact_form_and_a_configured_page() {
    let with_page = Mapping::with_page(b"/jig", b"/sign-in").unwrap();
    for url in [
        b"http://127.0.0.1:8367/sign-in".as_slice(),
        b"http://127.0.0.1:8367/sign-in?other=1&secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
        b"http://127.0.0.1:8367/sign-in?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM&other=1".as_slice(),
        b"http://127.0.0.1:8367/sign-in?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM#fragment".as_slice(),
        b"http://127.0.0.1:8367/sign-in?secret=AA".as_slice(),
        b"http://127.0.0.1:8367/sign-in?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMA".as_slice(),
        b"http://127.0.0.1:8367/sign-in/?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
        b"http://127.0.0.1:8367/sign-inx?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
        b"http://127.0.0.1:8367/sign-in/x?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
    ] {
        for mapping in [&mapping(), &with_page] {
            assert_eq!(printed(mapping, url), Err(Unlinked::NoSecret), "{url:?}");
        }
    }
    assert_eq!(
        printed(&mapping(), b"http://127.0.0.1:8367/sign-in?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM"),
        Err(Unlinked::NoSecret)
    );
    for (url, expected) in [
        (
            b"https://127.0.0.1:8367/sign-in?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
            Unlinked::NotHttp,
        ),
        (b"http://example/sign-in?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(), Unlinked::Address),
    ] {
        assert_eq!(printed(&with_page, url), Err(expected));
    }
}

#[test]
fn a_link_page_is_bounded_and_outside_the_prefix() {
    let mut too_long = [b'a'; 65];
    too_long[0] = b'/';
    for page in
        [b"".as_slice(), b"/", b"sign-in", b"/sign-in/", &too_long, b"/sign?in", b"/sign#in", b"/jig", b"/jig/x"]
    {
        assert_eq!(Mapping::with_page(b"/jig", page), Err(Unmapped::Page), "{page:?}");
    }
    let mut longest = [b'a'; 64];
    longest[0] = b'/';
    for page in [b"/sign-in".as_slice(), b"/jigsaw", &longest] {
        assert!(Mapping::with_page(b"/jig", page).is_ok(), "{page:?}");
    }
    for prefix in [b"".as_slice(), b"/", b"jig", b"/jig/", &too_long] {
        assert_eq!(Mapping::new(prefix), Err(Unmapped::Prefix));
        assert_eq!(Mapping::with_page(prefix, b"/sign-in"), Err(Unmapped::Prefix));
    }
}

mod public;

#[test]
fn debug_of_a_keyed_call_shows_lengths_never_the_bearer_or_body() {
    const CANARY: &[u8] = b"canary-jig-call-7f3a9c";
    const ENCODED_CREDENTIAL: &[u8] = b"CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQ";
    let credential = credential();
    let call = exchange(&mapping(), Some(&credential), Message::SignInLink(bytes::copy_of(CANARY)));
    let compact = alloc::fmt::format(format_args!("{call:?}"));
    let pretty = alloc::fmt::format(format_args!("{call:#?}"));
    for debug in [&compact, &pretty] {
        assert!(bytes::find(debug.as_bytes(), credential.expose()).is_none());
        assert!(bytes::find(debug.as_bytes(), ENCODED_CREDENTIAL).is_none());
        assert!(bytes::find(debug.as_bytes(), CANARY).is_none());
        let normalized = debug.replace([' ', '\n', '\r', '\t'], "");
        for secret in [credential.expose(), ENCODED_CREDENTIAL, CANARY] {
            let numbers = alloc::fmt::format(format_args!("{secret:?}")).replace(' ', "");
            assert!(!normalized.contains(numbers.trim_matches(['[', ']'])));
        }
        let name = alloc::fmt::format(format_args!("{:?}", b"Authorization".as_slice())).replace(' ', "");
        assert!(normalized.contains(name.trim_matches(['[', ']'])));
        assert!(debug.contains("value_len: "));
        assert!(debug.contains("body_len: "));
    }
    // The fixture's 40 bytes encode to 54; "Bearer " adds 7. The canary is 22 bytes.
    assert_eq!(
        compact,
        concat!(
            "Call { method: Post, path: [47, 106, 105, 103, 47, 118, 49, 47, 115, 105, 103, 110, 45, 105, 110, 47, 108, 105, 110, 107], ",
            "headers: [Header { name: [67, 111, 110, 116, 101, 110, 116, 45, 84, 121, 112, 101], value_len: 24 }, ",
            "Header { name: [65, 117, 116, 104, 111, 114, 105, 122, 97, 116, 105, 111, 110], value_len: 61 }], body_len: 22 }"
        )
    );
}

#[test]
fn the_stream_names_the_version_under_its_prefix() {
    for (version, path) in
        [(28, b"/jig/v1/stream?version=28".as_slice()), (u32::MAX, b"/jig/v1/stream?version=4294967295".as_slice())]
    {
        let call = stream(&mapping(), None, version, None);
        assert_eq!(call.method, Method::Get);
        assert_eq!(call.path.as_ref(), path);
    }
}
