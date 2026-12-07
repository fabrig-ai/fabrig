//! JSON-RPC admission, routing and tool selection (skein/docs/design/net/mcp.md, 4–8 and 11).

use skein_json::{Document, Kind, ParseError, tokenizer};
use skein_lib::{Queue, bytes, usize_of};

use crate::{
    Line, Out, Revision, Server, json,
    reply::{Fault, Fixed},
};

const VERSION: &[u8] = b"io.modelcontextprotocol/protocolVersion";
const CAPABILITIES: &[u8] = b"io.modelcontextprotocol/clientCapabilities";

impl Server {
    /// Reads one framed line and emits any resulting replies, calls and cancels.
    pub fn line(&mut self, line: Line, out: &mut Queue<Out>) {
        if self.ended {
            return;
        }
        match line {
            Line::Message(line) if line.len() <= usize_of(self.bounds.line_bytes) => self.read(&line, out),
            Line::Message(_) | Line::Oversized => self.refuse(Fault::LINE, None, out),
        }
    }

    fn read(&mut self, line: &[u8], out: &mut Queue<Out>) {
        if blank(line) {
            return;
        }
        let document = match json::parse(line, self.bounds.depth) {
            Ok(document) => document,
            Err(ParseError::Tokenizer(tokenizer::Error::TooDeep)) => return self.refuse(Fault::DEPTH, None, out),
            Err(ParseError::Tokenizer(_) | ParseError::Document(_)) => return self.refuse(Fault::PARSE, None, out),
        };
        match json::kind(&document, 0) {
            Kind::ObjectStart => self.message(&document, 0, out),
            Kind::ArrayStart => self.batch(&document, out),
            Kind::ObjectEnd
            | Kind::ArrayEnd
            | Kind::Key
            | Kind::String
            | Kind::Number
            | Kind::True
            | Kind::False
            | Kind::Null
            | Kind::Long => self.refuse(Fault::OBJECT, None, out),
        }
    }

    fn batch(&mut self, document: &Document, out: &mut Queue<Out>) {
        if self.legacy != Some(Revision::Mar2025) {
            return self.refuse(Fault::ARRAY, None, out);
        }
        let end = document.len().checked_sub(1).expect("the array has a closing token");
        let mut index = 1;
        let mut count = 0_u32;
        for _ in 0..self.bounds.batch {
            if index == end {
                break;
            }
            count = count.checked_add(1).expect("counting at most the batch bound");
            index = json::after(document, index);
        }
        if index != end {
            return self.refuse(Fault::BATCH_BOUND, None, out);
        }
        if count == 0 {
            return self.refuse(Fault::EMPTY_BATCH, None, out);
        }
        self.batches.begin(count);
        index = 1;
        for _ in 0..count {
            if json::kind(document, index) == Kind::ObjectStart {
                self.message(document, index, out);
            } else {
                self.refuse(Fault::OBJECT, None, out);
            }
            index = json::after(document, index);
        }
        self.batches.finish_reading(out);
    }

    fn message(&mut self, document: &Document, object: u32, out: &mut Queue<Out>) {
        let id = match json::field(document, object, b"id") {
            Ok(Some(index)) => {
                let Some(id) = json::request_id(document, index, self.bounds.id_bytes) else {
                    return self.refuse(Fault::ID, None, out);
                };
                Some(id)
            }
            Ok(None) => None,
            Err(_) => return self.refuse(Fault::ID, None, out),
        };
        // A batch member with no envelope is an invalid member, not a notification.
        // Malformed notifications with an envelope remain silent, as on their own line.
        if object != 0
            && id.is_none()
            && document.member(object, b"jsonrpc").is_none()
            && document.member(object, b"method").is_none()
        {
            return self.refuse(Fault::OBJECT, None, out);
        }
        if text_field(document, object, b"jsonrpc") != Some(b"2.0".as_slice()) {
            if let Some(id) = &id {
                self.refuse(Fault::JSONRPC, Some(id), out);
            }
            return;
        }
        let Some(method) = text_field(document, object, b"method") else {
            if let Some(id) = &id {
                self.refuse(Fault::METHOD_TYPE, Some(id), out);
            }
            return;
        };
        if let Some(id) = &id {
            if let Err(fault) = self.request(document, object, id, method, out) {
                self.refuse(fault, Some(id), out);
            }
        } else if method == b"notifications/cancelled" {
            self.cancellation(document, object, out);
        }
    }

    fn refuse(&mut self, fault: Fault, id: Option<&[u8]>, out: &mut Queue<Out>) {
        let write = fault.line(id);
        self.batches.reply(write, out);
    }

    fn request(
        &mut self,
        document: &Document,
        object: u32,
        id: &[u8],
        method: &[u8],
        out: &mut Queue<Out>,
    ) -> Result<(), Fault> {
        if self.call_in_flight(id).is_some() {
            return Err(Fault::IN_FLIGHT);
        }
        let params = field(document, Some(object), b"params", Fault::PARAMS)?;
        let meta = match params {
            Some(params) if json::kind(document, params) == Kind::ObjectStart => {
                field(document, Some(params), b"_meta", Fault::PROTOCOL_VERSION)?
            }
            Some(_) => return Err(Fault::PARAMS),
            None => None,
        };
        let protocol = field(document, meta, VERSION, Fault::PROTOCOL_VERSION)?;
        let method = if method.len() > usize_of(self.bounds.name_bytes) { b"" } else { method };
        let revision = if let Some(protocol) = protocol {
            let version =
                name(json::text(document, protocol), self.bounds.name_bytes).ok_or(Fault::PROTOCOL_VERSION)?;
            let capabilities = field(document, meta, CAPABILITIES, Fault::CAPABILITIES)?;
            match capabilities {
                Some(index) if json::kind(document, index) == Kind::ObjectStart => {}
                Some(_) | None => return Err(Fault::CAPABILITIES),
            }
            if version != Revision::Modern.version() {
                let write = Fault::unsupported(id, version);
                self.batches.reply(write, out);
                return Ok(());
            }
            Revision::Modern
        } else {
            match method {
                b"initialize" => return self.initialize(document, params, id, out),
                b"ping" => {
                    self.fixed(id, Fixed::Ping, out);
                    return Ok(());
                }
                _ => self.legacy.ok_or(Fault::NO_PROTOCOL)?,
            }
        };
        match method {
            b"server/discover" if revision == Revision::Modern => self.fixed(id, Fixed::Discover, out),
            b"tools/list" => {
                if field(document, params, b"cursor", Fault::CURSOR)?.is_some() {
                    return Err(Fault::CURSOR);
                }
                self.fixed(id, Fixed::List(revision), out);
            }
            b"tools/call" => {
                let Some(params) = params else { return Err(Fault::TOOL) };
                let name = name(text_field(document, params, b"name"), self.bounds.name_bytes).ok_or(Fault::TOOL)?;
                if !self.names.contains(name) {
                    return Err(Fault::TOOL);
                }
                let arguments = match field(document, Some(params), b"arguments", Fault::ARGUMENTS)? {
                    Some(index) if json::kind(document, index) == Kind::ObjectStart => {
                        // Compact spelling never grows a JSON value: any escaped byte
                        // was already escaped with at least that many bytes on input.
                        json::raw(document, index, self.bounds.line_bytes).ok_or(Fault::ARGUMENTS)?
                    }
                    Some(_) => return Err(Fault::ARGUMENTS),
                    None => bytes::copy_of(b"{}"),
                };
                self.start_call(id, revision, name, arguments, out);
            }
            _ => return Err(Fault::METHOD),
        }
        Ok(())
    }

    fn initialize(
        &mut self,
        document: &Document,
        params: Option<u32>,
        id: &[u8],
        out: &mut Queue<Out>,
    ) -> Result<(), Fault> {
        if self.legacy.is_some() {
            return Err(Fault::INITIALIZED);
        }
        let params = params.ok_or(Fault::LEGACY_VERSION)?;
        let offered = name(text_field(document, params, b"protocolVersion"), self.bounds.name_bytes)
            .ok_or(Fault::LEGACY_VERSION)?;
        let revision = Revision::negotiate(offered);
        self.legacy = Some(revision);
        self.fixed(id, Fixed::Initialize(revision), out);
        Ok(())
    }

    fn fixed(&mut self, id: &[u8], fixed: Fixed, out: &mut Queue<Out>) {
        let write = self.builtins.line(id, fixed);
        self.batches.reply(write, out);
    }

    fn cancellation(&mut self, document: &Document, object: u32, out: &mut Queue<Out>) {
        let Ok(Some(params)) = json::field(document, object, b"params") else { return };
        let Ok(Some(index)) = json::field(document, params, b"requestId") else { return };
        if let Some(id) = json::request_id(document, index, self.bounds.id_bytes) {
            self.cancel(&id, out);
        }
    }
}

fn name(text: Option<&[u8]>, bound: u32) -> Option<&[u8]> {
    let text = text?;
    if text.len() <= usize_of(bound) { Some(text) } else { None }
}

fn field(document: &Document, object: Option<u32>, key: &[u8], duplicate: Fault) -> Result<Option<u32>, Fault> {
    let Some(object) = object else { return Ok(None) };
    match json::field(document, object, key) {
        Ok(index) => Ok(index),
        Err(_) => Err(duplicate),
    }
}

fn text_field<'a>(document: &'a Document, object: u32, key: &[u8]) -> Option<&'a [u8]> {
    let index = json::field(document, object, key).ok()??;
    json::text(document, index)
}

fn blank(line: &[u8]) -> bool {
    for &byte in line {
        match byte {
            b' ' | b'\r' | b'\t' | b'\n' => {}
            _ => return false,
        }
    }
    true
}
