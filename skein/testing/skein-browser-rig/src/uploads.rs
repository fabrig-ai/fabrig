//! The fixed file-input page reports what it receives (skein/docs/design/testing/browser-operations.md, 1).

use super::{Event, Expect, PAGE, Request, Rig, Stage, query};
use skein_browser::boundary::Upload;
use skein_lib::{Duration, List, Token};

const CHOOSE: Token = Token::new(300);
const ATTACH: Token = Token::new(301);
const PRESS: Token = Token::new(302);
const CHOSEN: Token = Token::new(303);
const DROP_TARGET: Token = Token::new(304);
const DROP: Token = Token::new(305);
const DROPPED: Token = Token::new(306);
const PASTE_TARGET: Token = Token::new(307);
const PASTE: Token = Token::new(308);
const PASTED: Token = Token::new(309);

fn file(name: &[u8], kind: &[u8], bytes: &[u8]) -> List<Upload> {
    List::from_boxed(Box::new([Upload { name: name.into(), kind: kind.into(), bytes: bytes.into() }]))
}

impl Rig {
    pub(super) fn upload_event(&mut self, event: Event) -> Result<(), Event> {
        let request = match event {
            Event::Opened { page: PAGE } => {
                self.stage = Stage::Finding;
                Request::Choose { page: PAGE, op: CHOOSE, files: file(b"a.txt", b"text/plain", b"hello") }
            }
            Event::Done { op: CHOOSE } => Request::Find { page: PAGE, op: ATTACH, query: query(b"button", b"Attach") },
            Event::Found { op: ATTACH, seen, more: 0 } => {
                assert_eq!(seen.len(), 1);
                Request::Press { page: PAGE, op: PRESS, node: seen.get(0).expect("Attach button").node, at: None }
            }
            Event::Done { op: PRESS } => report(CHOSEN, b"input,change: a.txt text/plain 5"),
            Event::Met { op: CHOSEN, .. } => {
                Request::Find { page: PAGE, op: DROP_TARGET, query: query(b"button", b"Drop here") }
            }
            Event::Found { op: DROP_TARGET, seen, more: 0 } => {
                assert_eq!(seen.len(), 1);
                Request::Drop {
                    page: PAGE,
                    op: DROP,
                    node: seen.get(0).expect("drop target").node,
                    files: file(b"data.bin", b"application/octet-stream", b"\x00\xff\x01"),
                }
            }
            Event::Done { op: DROP } => {
                report(DROPPED, b"dragenter,dragover,drop: data.bin application/octet-stream 3")
            }
            Event::Met { op: DROPPED, .. } => {
                Request::Find { page: PAGE, op: PASTE_TARGET, query: query(b"textbox", b"Paste here") }
            }
            Event::Found { op: PASTE_TARGET, seen, more: 0 } => {
                assert_eq!(seen.len(), 1);
                Request::Paste {
                    page: PAGE,
                    op: PASTE,
                    node: seen.get(0).expect("paste target").node,
                    files: file(b"figure.png", b"image/png", b"\x89PNG"),
                }
            }
            Event::Done { op: PASTE } => report(PASTED, b"paste: figure.png image/png 4"),
            Event::Met { op: PASTED, .. } => {
                self.close_browser();
                return Ok(());
            }
            event => return Err(event),
        };
        self.ask(request);
        Ok(())
    }
}

fn report(op: Token, heading: &[u8]) -> Request {
    Request::Await {
        page: PAGE,
        op,
        query: query(b"heading", heading),
        expect: Expect::Present,
        within: Duration::from_secs(3),
    }
}
