//! Window fetch carries exchanges; the pure half bounds and retires answers.
//! The loop asks each next piece (skein/docs/design/ui/web/README.md, 4.2, and skein/docs/design/ui/web/effects.md, 1).
use super::{Cache, Exchange, Report};
use crate::inbox::Inbox;
use skein_lib::usize_of;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    AbortController, ReadableStreamDefaultReader, Request, RequestCache, RequestCredentials, RequestInit, RequestMode,
    Response,
};

pub struct Fetch<R> {
    shared: Rc<Shared<R>>,
}
struct Shared<R> {
    fetch: RefCell<super::Fetch>,
    controllers: RefCell<BTreeMap<u64, AbortController>>,
    readers: RefCell<BTreeMap<u64, ExchangeReader>>,
    inbox: Rc<Inbox<R>>,
    wrap: fn(Report) -> R,
    stream: RefCell<Option<WebStream>>,
}
struct ExchangeReader {
    reader: Option<ReadableStreamDefaultReader>,
    reading: bool,
}
struct WebStream {
    ticket: u64,
    controller: AbortController,
    reader: Option<ReadableStreamDefaultReader>,
    reading: bool,
}
impl<R> Clone for Fetch<R> {
    fn clone(&self) -> Self {
        Self { shared: Rc::clone(&self.shared) }
    }
}
impl<R: 'static> Fetch<R> {
    #[must_use]
    pub fn new(capacity: u32, inbox: Rc<Inbox<R>>, wrap: fn(Report) -> R) -> Self {
        Self {
            shared: Rc::new(Shared {
                fetch: RefCell::new(super::Fetch::new(capacity)),
                controllers: RefCell::new(BTreeMap::new()),
                readers: RefCell::new(BTreeMap::new()),
                inbox,
                wrap,
                stream: RefCell::new(None),
            }),
        }
    }
    pub fn exchange(&self, exchange: &Exchange) {
        if let Some(bound) = exchange.pieces {
            assert!(bound > 0, "an exchange piece holds a byte");
        }
        let ticket = self.shared.fetch.borrow_mut().begin(exchange.id, exchange.bound, exchange.keep);
        let Some(ticket) = ticket else {
            self.shared.inbox.raise((self.shared.wrap)(Report::Failed { exchange: exchange.id }));
            return;
        };
        let Ok(controller) = AbortController::new() else {
            self.shared.fail(ticket);
            return;
        };
        self.shared.controllers.borrow_mut().insert(ticket, controller.clone());
        let Ok(request) = request(exchange, &controller) else {
            self.shared.fail(ticket);
            return;
        };
        let promise = web_sys::window().expect("browser window").fetch_with_request(&request);
        let keep = exchange.keep;
        let bound = exchange.bound;
        let pieces = exchange.pieces;
        let shared = Rc::clone(&self.shared);
        let failed = Rc::clone(&shared);
        listen(
            &promise,
            move |value| {
                let Ok(response) = value.dyn_into::<Response>() else {
                    shared.fail(ticket);
                    return;
                };
                if shared.fetch.borrow().remaining(ticket).is_none() {
                    return;
                }
                let status = response.status();
                let mut headers = Vec::new();
                for name in keep {
                    match response.headers().get(name) {
                        Ok(Some(value)) if value.len() <= usize_of(bound) => {
                            headers.push((name.to_ascii_lowercase(), value));
                        }
                        Ok(None) => {}
                        Ok(Some(_)) | Err(_) => {
                            shared.fail(ticket);
                            return;
                        }
                    }
                }
                if let Some(piece_bound) = pieces {
                    let reader = match response.body() {
                        Some(body) => {
                            let Ok(reader) = body.get_reader().dyn_into::<ReadableStreamDefaultReader>() else {
                                shared.fail(ticket);
                                return;
                            };
                            Some(reader)
                        }
                        None => None,
                    };
                    shared.readers.borrow_mut().insert(ticket, ExchangeReader { reader, reading: false });
                    let report = shared.fetch.borrow_mut().open_exchange(ticket, piece_bound, status, &headers);
                    shared.report(ticket, report);
                } else if let Some(body) = response.body() {
                    let Ok(reader) = body.get_reader().dyn_into::<ReadableStreamDefaultReader>() else {
                        shared.fail(ticket);
                        return;
                    };
                    read(Rc::clone(&shared), ticket, status, headers, reader.clone());
                } else {
                    shared.finish(ticket, status, &headers);
                }
            },
            move |_| failed.fail(ticket),
        );
    }
    pub fn open_stream(&self, path: &[u8], headers: &[crate::transport::Header], bound: u32) {
        self.close_stream();
        let ticket = self.shared.fetch.borrow_mut().open_stream(bound);
        let Ok(controller) = AbortController::new() else {
            self.shared.end_stream(ticket);
            return;
        };
        self.shared.stream.replace(Some(WebStream {
            ticket,
            controller: controller.clone(),
            reader: None,
            reading: false,
        }));
        let headers = headers
            .iter()
            .map(|(name, value)| Ok((std::str::from_utf8(name)?.into(), std::str::from_utf8(value)?.into())))
            .collect::<Result<Vec<_>, std::str::Utf8Error>>();
        let Ok(headers) = headers else {
            self.shared.end_stream(ticket);
            return;
        };
        let exchange = Exchange {
            id: 0,
            path: path.into(),
            method: "GET".into(),
            headers,
            body: Box::from([]),
            bound,
            pieces: None,
            cache: Cache::Browser,
            keep: &[],
        };
        let Ok(request) = request(&exchange, &controller) else {
            self.shared.end_stream(ticket);
            return;
        };
        let promise = web_sys::window().expect("browser window").fetch_with_request(&request);
        let (shared, failed) = (Rc::clone(&self.shared), Rc::clone(&self.shared));
        listen(
            &promise,
            move |value| {
                let Ok(response) = value.dyn_into::<Response>() else {
                    shared.end_stream(ticket);
                    return;
                };
                if response.status() != 200 {
                    shared.refuse_stream(ticket, response.status());
                }
                let reader =
                    response.body().and_then(|body| body.get_reader().dyn_into::<ReadableStreamDefaultReader>().ok());
                let Some(reader) = reader else {
                    shared.end_stream(ticket);
                    return;
                };
                let opened = {
                    let mut stream = shared.stream.borrow_mut();
                    if let Some(stream) = stream.as_mut().filter(|stream| stream.ticket == ticket) {
                        stream.reader = Some(reader);
                        true
                    } else {
                        false
                    }
                };
                if opened && response.status() == 200 {
                    shared.inbox.raise((shared.wrap)(Report::StreamOpened));
                }
            },
            move |_| failed.end_stream(ticket),
        );
    }
    pub fn close_stream(&self) {
        let ticket = self.shared.fetch.borrow().stream_ticket();
        if let Some(ticket) = ticket {
            self.shared.end_stream(ticket);
        }
    }
    pub(crate) fn let_go_stream(&self) {
        let report = self.shared.fetch.borrow_mut().let_go_stream();
        self.shared.ended_stream(report);
    }
    pub(crate) fn inbox(&self) -> &Inbox<R> {
        &self.shared.inbox
    }
    pub fn read_on(&self) {
        read_stream(&self.shared);
    }
    pub fn read_on_exchange(&self, exchange: u32) {
        let ticket = self.shared.fetch.borrow().exchange_ticket(exchange);
        if let Some(ticket) = ticket {
            read_exchange(&self.shared, ticket);
        }
    }
    pub fn abandon(&self, id: u32) {
        let ticket = self.shared.fetch.borrow_mut().abandon(id);
        if let Some(ticket) = ticket {
            self.shared.readers.borrow_mut().remove(&ticket);
            if let Some(controller) = self.shared.controllers.borrow_mut().remove(&ticket) {
                controller.abort();
            }
        }
    }
}
impl<R: 'static> Shared<R> {
    fn end_stream(&self, ticket: u64) {
        let report = self.fetch.borrow_mut().end_stream(ticket);
        self.ended_stream(report);
    }
    fn refuse_stream(&self, ticket: u64, status: u16) {
        let report = self.fetch.borrow_mut().refuse_stream(ticket, status);
        if let Some(report) = report {
            self.inbox.raise((self.wrap)(report));
        }
    }
    fn ended_stream(&self, report: Option<Report>) {
        if let Some(report) = report {
            let stream = self.stream.borrow_mut().take();
            if let Some(stream) = stream {
                stream.controller.abort();
            }
            self.inbox.raise((self.wrap)(report));
        }
    }
    fn report(&self, ticket: u64, report: Option<Report>) {
        if let Some(report) = report {
            if self.fetch.borrow().remaining(ticket).is_none() {
                self.controllers.borrow_mut().remove(&ticket);
                self.readers.borrow_mut().remove(&ticket);
            }
            self.inbox.raise((self.wrap)(report));
        }
    }
    fn fail(&self, ticket: u64) {
        if let Some(controller) = self.controllers.borrow_mut().remove(&ticket) {
            controller.abort();
        }
        let report = self.fetch.borrow_mut().fail(ticket);
        self.report(ticket, report);
    }
    fn end_exchange(&self, ticket: u64) {
        let report = self.fetch.borrow_mut().end_exchange(ticket);
        self.report(ticket, report);
    }
    fn finish(&self, ticket: u64, status: u16, headers: &[(String, String)]) {
        let report = self.fetch.borrow_mut().finish(ticket, status, headers);
        self.report(ticket, report);
    }
}
fn request(exchange: &Exchange, controller: &AbortController) -> Result<Request, JsValue> {
    let path = std::str::from_utf8(&exchange.path).map_err(|_| JsValue::from_str("path is UTF-8"))?;
    if !path.starts_with('/') || path.starts_with("//") || path.contains('\\') {
        return Err(JsValue::from_str("exchange path stays on the origin"));
    }
    let init = RequestInit::new();
    init.set_method(&exchange.method);
    match exchange.cache {
        Cache::Browser => {}
        Cache::NoStore => init.set_cache(RequestCache::NoStore),
    }
    init.set_credentials(RequestCredentials::SameOrigin);
    init.set_mode(RequestMode::SameOrigin);
    init.set_signal(Some(&controller.signal()));
    let headers = web_sys::Headers::new()?;
    for (name, value) in &exchange.headers {
        headers.append(name, value)?;
    }
    init.set_headers_headers(&headers);
    if !exchange.body.is_empty() {
        init.set_body_opt_u8_array(Some(&js_sys::Uint8Array::from(exchange.body.as_ref())));
    }
    Request::new_with_str_and_init(path, &init)
}
fn read<R: 'static>(
    shared: Rc<Shared<R>>,
    ticket: u64,
    status: u16,
    headers: Vec<(String, String)>,
    reader: ReadableStreamDefaultReader,
) {
    let failed = Rc::clone(&shared);
    let mut headers = Some(headers);
    listen(
        &reader.read(),
        move |result| {
            if shared.fetch.borrow().remaining(ticket).is_none() {
                return;
            }
            let done = js_sys::Reflect::get(&result, &JsValue::from_str("done")).ok().and_then(|v| v.as_bool());
            if done == Some(true) {
                shared.finish(ticket, status, &headers.take().expect("one response"));
                return;
            }
            let Ok(value) = js_sys::Reflect::get(&result, &JsValue::from_str("value")) else {
                shared.fail(ticket);
                return;
            };
            let Ok(bytes) = value.dyn_into::<js_sys::Uint8Array>() else {
                shared.fail(ticket);
                return;
            };
            let remaining = shared.fetch.borrow().remaining(ticket).expect("exchange still live");
            if bytes.length() > remaining {
                shared.fail(ticket);
                return;
            }
            let report = shared.fetch.borrow_mut().piece(ticket, &bytes.to_vec());
            shared.report(ticket, report);
            read(Rc::clone(&shared), ticket, status, headers.take().expect("one response"), reader.clone());
        },
        move |_| failed.fail(ticket),
    );
}
fn listen(promise: &js_sys::Promise, resolve: impl FnMut(JsValue) + 'static, reject: impl FnMut(JsValue) + 'static) {
    let resolve = Closure::wrap(Box::new(resolve) as Box<dyn FnMut(JsValue)>);
    let reject = Closure::wrap(Box::new(reject) as Box<dyn FnMut(JsValue)>);
    let _next = promise.then2(&resolve, &reject);
    // The promise holds the functions; browser GC frees both captures after settlement.
    let _resolve = resolve.into_js_value();
    let _reject = reject.into_js_value();
}

fn read_exchange<R: 'static>(shared: &Rc<Shared<R>>, ticket: u64) {
    let report = shared.fetch.borrow_mut().read_on_exchange(ticket);
    if let Some(report) = report {
        shared.report(ticket, Some(report));
        return;
    }
    let reader = {
        let mut readers = shared.readers.borrow_mut();
        let Some(exchange) = readers.get_mut(&ticket) else {
            return;
        };
        if exchange.reading {
            return;
        }
        exchange.reading = true;
        exchange.reader.clone()
    };
    let Some(reader) = reader else {
        shared.end_exchange(ticket);
        return;
    };
    let (shared, failed) = (Rc::clone(shared), Rc::clone(shared));
    listen(
        &reader.read(),
        move |result| {
            let Some(remaining) = shared.fetch.borrow().remaining(ticket) else {
                return;
            };
            if js_sys::Reflect::get(&result, &JsValue::from_str("done")).ok().and_then(|v| v.as_bool()) == Some(true) {
                shared.end_exchange(ticket);
                return;
            }
            let bytes = js_sys::Reflect::get(&result, &JsValue::from_str("value"))
                .ok()
                .and_then(|value| value.dyn_into::<js_sys::Uint8Array>().ok());
            let Some(bytes) = bytes else {
                shared.fail(ticket);
                return;
            };
            if bytes.length() > remaining {
                shared.fail(ticket);
                return;
            }
            if let Some(exchange) = shared.readers.borrow_mut().get_mut(&ticket) {
                exchange.reading = false;
            }
            let report = shared.fetch.borrow_mut().exchange_piece(ticket, bytes.to_vec().into());
            if let Some(report) = report {
                shared.report(ticket, Some(report));
            } else {
                read_exchange(&shared, ticket);
            }
        },
        move |_| failed.fail(ticket),
    );
}

fn read_stream<R: 'static>(shared: &Rc<Shared<R>>) {
    let report = shared.fetch.borrow_mut().read_on();
    if let Some(report) = report {
        shared.inbox.raise((shared.wrap)(report));
        return;
    }
    let next = {
        let mut slot = shared.stream.borrow_mut();
        let Some(stream) = slot.as_mut() else {
            return;
        };
        if stream.reading {
            return;
        }
        let Some(reader) = stream.reader.clone() else {
            return;
        };
        stream.reading = true;
        (stream.ticket, reader)
    };
    let (ticket, reader) = next;
    let (shared, failed) = (Rc::clone(shared), Rc::clone(shared));
    listen(
        &reader.read(),
        move |result| {
            if shared.fetch.borrow().stream_ticket() != Some(ticket) {
                return;
            }
            if js_sys::Reflect::get(&result, &JsValue::from_str("done")).ok().and_then(|v| v.as_bool()) == Some(true) {
                shared.end_stream(ticket);
                return;
            }
            let bytes = js_sys::Reflect::get(&result, &JsValue::from_str("value"))
                .ok()
                .and_then(|value| value.dyn_into::<js_sys::Uint8Array>().ok());
            let Some(bytes) = bytes else {
                shared.end_stream(ticket);
                return;
            };
            if let Some(stream) = shared.stream.borrow_mut().as_mut() {
                stream.reading = false;
            }
            let report = shared.fetch.borrow_mut().stream_piece(ticket, bytes.to_vec().into());
            if let Some(report) = report {
                shared.inbox.raise((shared.wrap)(report));
            } else {
                read_stream(&shared);
            }
        },
        move |_| failed.end_stream(ticket),
    );
}
