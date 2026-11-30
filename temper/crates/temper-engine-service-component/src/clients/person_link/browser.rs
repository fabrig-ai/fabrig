//! The cookie-free Forgejo OAuth return and its pages (temper/docs/design/domain/forge/adoption-person.md, 4).
use super::{CODE_BYTES, Clients, Links, google};
use alloc::boxed::Box;
use skein_http::{Method, server::Call};
use skein_lib::{Decimal, Duration, Queue, Secret, Time, Token, Writer, bytes, usize_of};

pub(in crate::clients) fn claims(target: &[u8]) -> bool {
    let (path, _) = google::split(target);
    path.starts_with(b"/forges/") && path.ends_with(b"/link")
}

pub(super) fn path(forge: u16) -> Box<[u8]> {
    join(&[b"/forges/", Decimal::of(u64::from(forge)).as_bytes(), b"/link"])
}

impl Clients {
    pub(super) fn link_origin(&self) -> Option<Box<[u8]>> {
        if let Some(public) = &self.public {
            let base = public.base();
            Some(bytes::copy_of(base.strip_suffix(b"/").expect("origin separator")))
        } else {
            let host = super::super::printed::address_text(self.server.listening()?)?;
            Some(join(&[b"http://", &host]))
        }
    }

    pub(in crate::clients) fn link_call(&mut self, call: Token, head: &Call, forges: &crate::forges::Forges) {
        self.forge_page_open(call);
        let (path, query) = google::split(&head.target);
        let Some(number) = link_number(path) else {
            self.forge_page(call, 404, b"");
            return;
        };
        let Some(origin) = self.link_origin() else {
            self.forge_page(call, 404, b"");
            return;
        };
        let authority = match origin.strip_prefix(b"https://") {
            Some(host) => Some(host),
            None => origin.strip_prefix(b"http://"),
        };
        if head.header(b"host") != authority {
            self.forge_page(call, 404, b"");
            return;
        }
        if head.method != Method::Get {
            self.forge_page(call, 405, b"");
            return;
        }
        let redirect = join(&[&origin, path]);
        if self.stopping.is_none()
            && query.len() <= usize_of(self.query_bytes)
            && let Some((state, answer)) = returned(query)
            && let Some(start) = self.person_links.take_start(number, &redirect, &state, self.env.now)
        {
            match answer {
                Answer::Error(error) => self.forge_page(call, 200, &denied(number, &start.host, &error)),
                Answer::Code(code) => {
                    let deadline = start.deadline;
                    let host = start.host.clone();
                    match self.person_links.returned(call, start, code, &mut self.io) {
                        Ok(()) => self.server.hold(call, deadline),
                        Err(why) => self.forge_page(call, 200, &failure(number, &host, why)),
                    }
                }
            }
        } else {
            let host = web_host(forges, number).unwrap_or(b"the forge");
            self.forge_page(call, 200, &unknown(number, host));
        }
    }

    pub(in crate::clients) fn link_advance(&mut self) {
        let env = self.env.with(self.person_links.fetch);
        let mut replies = Queue::uncapped();
        self.person_links.advance(&env, self.stopping.is_some(), &mut self.io, &mut replies);
        while let Some((call, page)) = replies.pop() {
            self.server.release(call);
            self.forge_page(call, 200, &page);
        }
    }
}

fn web_host(forges: &crate::forges::Forges, number: u16) -> Option<&[u8]> {
    let forge = forges.get(number)?;
    let (_, host, _, _) = crate::startup::sign_in_url(forge.web.as_deref()?)?;
    Some(host)
}

impl Links {
    fn take_start(&mut self, forge: u16, redirect: &[u8], state: &Secret, now: Time) -> Option<super::Start> {
        self.expire(now);
        let mut found = None;
        for (token, start) in &self.starts {
            if start.forge == forge && start.authorization.admits(redirect, state.expose()) {
                found = Some(*token);
            }
        }
        self.starts.remove(&found?)
    }
}

fn link_number(path: &[u8]) -> Option<u16> {
    u16::try_from(bytes::decimal(path.strip_prefix(b"/forges/")?.strip_suffix(b"/link")?)?).ok()
}

enum Answer {
    Code(Secret),
    Error(Box<[u8]>),
}

fn returned(query: &[u8]) -> Option<(Secret, Answer)> {
    let mut rest = Some(query);
    let mut state = None;
    let mut answer = None;
    for _ in 0..=query.len() {
        let Some(value) = rest.take() else { break };
        let field = match bytes::find(value, b"&") {
            Some(at) => {
                rest = value.get(at.checked_add(1)?..);
                value.get(..at)?
            }
            None => value,
        };
        let separator = bytes::find(field, b"=")?;
        let name = google::decode(field.get(..separator)?)?;
        let value = field.get(separator.checked_add(1)?..)?;
        match name.as_ref() {
            b"state" if state.is_none() => state = Some(Secret::new(google::decode(value)?)),
            b"code" if answer.is_none() => answer = Some(Answer::Code(Secret::new(google::decode(value)?))),
            b"error" if answer.is_none() => {
                let error = google::decode(value)?;
                if error.len() > 64 || !crate::startup::application::sign_in::visible(&error) {
                    return None;
                }
                answer = Some(Answer::Error(error));
            }
            b"state" | b"code" | b"error" => return None,
            _ => {}
        }
    }
    Some((state?, answer?))
}

fn page(heading: &[u8], paragraphs: &[&[u8]]) -> Box<[u8]> {
    join(&[
        b"<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>temper</title></head><body><main><h1>",
        heading,
        b"</h1>",
        &join(paragraphs),
        b"</main></body></html>",
    ])
}

fn again(forge: u16) -> Box<[u8]> {
    join(&[
        b"<p>Nothing was linked. Start again with <code>forge link ",
        Decimal::of(u64::from(forge)).as_bytes(),
        b"</code>.</p>",
    ])
}

pub(super) fn unknown(forge: u16, host: &[u8]) -> Box<[u8]> {
    page(
        b"This link can't continue",
        &[
            b"<p>The link for ",
            &escape(host),
            b" was used already, it's too old, or temper didn't start it.</p>",
            &again(forge),
        ],
    )
}

fn denied(forge: u16, host: &[u8], error: &[u8]) -> Box<[u8]> {
    page(&join(&[&escape(host), b" didn't authorize temper"]), &[b"<p>", &escape(error), b"</p>", &again(forge)])
}

pub(super) fn failure(forge: u16, host: &[u8], what: &[u8]) -> Box<[u8]> {
    page(&join(&[b"temper couldn't read who you are on ", &escape(host)]), &[b"<p>", what, b"</p>", &again(forge)])
}

pub(super) fn success(forge: u16, host: &[u8], login: &[u8], code: &[u8; CODE_BYTES], life: Duration) -> Box<[u8]> {
    let nanos = life.as_nanos();
    let minutes = Decimal::of(nanos.div_ceil(60_000_000_000));
    let number = Decimal::of(u64::from(forge));
    page(
        b"One step left",
        &[
            b"<p>",
            &escape(host),
            b" says you're <strong>",
            &escape(login),
            b"</strong>. Nothing was linked yet.</p>",
            b"<p>To link that account to you in temper, give temper this code within ",
            minutes.as_bytes(),
            b" minutes, from a client signed in as you: <code>forge link ",
            number.as_bytes(),
            b" ",
            code.get(..5).expect("first half of code"),
            b"-",
            code.get(5..).expect("second half of code"),
            b"</code> with <code>temper ctl</code>.</p><p>It works for whoever started this link alone.</p>",
        ],
    )
}

pub(super) fn join(parts: &[&[u8]]) -> Box<[u8]> {
    let mut size = 0_usize;
    for part in parts {
        size = size.checked_add(part.len()).expect("bounded bytes");
    }
    let mut writer = Writer::new(size);
    for part in parts {
        writer.put(part).expect("measured bytes");
    }
    writer.finish()
}

fn escape(value: &[u8]) -> Box<[u8]> {
    let mut size = 0_usize;
    for byte in value {
        size = size.checked_add(escaped(byte).len()).expect("bounded page");
    }
    let mut writer = Writer::new(size);
    for byte in value {
        writer.put(escaped(byte)).expect("measured escaping");
    }
    writer.finish()
}

fn escaped(byte: &u8) -> &[u8] {
    match byte {
        b'&' => b"&amp;",
        b'<' => b"&lt;",
        b'>' => b"&gt;",
        b'"' => b"&quot;",
        b'\'' => b"&#39;",
        _ => core::slice::from_ref(byte),
    }
}
