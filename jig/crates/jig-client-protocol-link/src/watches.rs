//! Fresh wire names and one terminal per watch (protocol/client/README.md, 5).
use crate::{Limits, Request};
use jig_client_domain::Family;
use jig_client_domain::contract::{Delivery, WatchEnd, WatchEvent};
use jig_client_protocol_wire as w;
use skein_lib::{Map, Queue, Token};
#[derive(Debug)]
pub(crate) struct Opening {
    pub(crate) name: u64,
    pub(crate) parts: skein_lib::List<jig_client_domain::contract::PartAsk>,
    pub(crate) owner: w::Owner,
    pub(crate) version: u32,
    pub(crate) subject: Option<w::Owned>,
    pub(crate) holds: Option<[u8; 32]>,
    pub(crate) live: bool,
    pub(crate) admitted: bool,
    pub(crate) closing: bool,
    // The request's order, without reserving an exchange (protocol/client/README.md, 10).
    pub(crate) held: Option<Token>,
}
#[derive(Debug)]
pub(crate) struct Watches(pub(crate) Map<Token, Opening>);
impl Watches {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self(Map::with_capacity(limits.client().watches))
    }
    pub(crate) fn named(&self, name: u64) -> Option<Token> {
        for (token, opening) in &self.0 {
            if opening.name == name {
                return Some(*token);
            }
        }
        None
    }
    pub(crate) fn end(&mut self, watch: Token, end: WatchEnd, out: &mut Queue<Request>) {
        if self.0.remove(&watch).is_some() {
            out.push(Request::Ended { watch, end });
        }
    }
    pub(crate) fn opened(&mut self, watch: Token, out: &mut Queue<Request>) {
        if let Some(opening) = self.0.get_mut(&watch)
            && !opening.live
            && !opening.closing
        {
            opening.live = true;
            out.push(Request::Watch { watch, event: WatchEvent::Opened });
        }
    }
    pub(crate) fn answered(&mut self, watch: Token, out: &mut Queue<Request>) {
        self.0.get_mut(&watch).expect("answered watch").holds = None;
        self.opened(watch, out);
    }
    pub(crate) fn alive(&self, out: &mut Queue<Request>) {
        for (watch, opening) in &self.0 {
            if !opening.closing {
                out.push(Request::Watch { watch: *watch, event: WatchEvent::Alive });
            }
        }
    }
    pub(crate) fn unchanged(&mut self, name: u64, out: &mut Queue<Request>) -> Result<(), crate::Undecodable> {
        let Some(watch) = self.named(name) else { return Ok(()) };
        let opening = self.0.get_mut(&watch).expect("named watch");
        if opening.closing {
            return Ok(());
        }
        if opening.subject.is_some() || opening.holds.take().is_none() {
            return Err(crate::Undecodable::Malformed);
        }
        self.opened(watch, out);
        out.push(Request::Watch { watch, event: WatchEvent::Unchanged });
        Ok(())
    }
    pub(crate) fn delivery(
        &mut self,
        watch: Token,
        record: w::Owned,
        digest: Option<[u8; 32]>,
        limits: &Limits,
        out: &mut Queue<Request>,
    ) -> Result<(), crate::Undecodable> {
        let opening = self.0.get(&watch).expect("named watch");
        if record.owner != opening.owner || record.version != opening.version {
            return Err(crate::Undecodable::Version);
        }
        match &record.owner {
            w::Owner::Family(owner) => {
                if skein_lib::length::len_u64(record.record.len()) > limits.client().document_bytes {
                    return Err(crate::Undecodable::TooLarge);
                }
                let family = owner.number;
                let Some(digest) = digest else { return Err(crate::Undecodable::Malformed) };
                self.answered(watch, out);
                out.push(Request::FamilyDelivery {
                    watch,
                    record: Family { family, version: record.version, bytes: record.record },
                    digest,
                });
                Ok(())
            }
            w::Owner::Jig => {
                let value = crate::translate::watches::delivery(&record.record, limits)?;
                check_delivery(&value, &opening.parts)?;
                self.answered(watch, out);
                let digest = match digest {
                    Some(digest) => digest,
                    None => {
                        // The stream's implicit me comes in Opened without a
                        // digest or a subject envelope. Its layout was checked.
                        let mut hash = skein_lib::sha256::Sha256::new();
                        hash.update(&w::LAYOUT);
                        hash.update(&record.record);
                        hash.finish()
                    }
                };
                out.push(Request::Watch { watch, event: WatchEvent::Document { value, digest } });
                Ok(())
            }
        }
    }
}

fn check_delivery(
    value: &Delivery,
    asks: &skein_lib::List<jig_client_domain::contract::PartAsk>,
) -> Result<(), crate::Undecodable> {
    use crate::translate::queries::{check_parts, check_rows};
    match value {
        Delivery::Tasks(tasks) => check_rows(&tasks.rows, asks),
        Delivery::Inbox(inbox) => {
            for row in &inbox.needs {
                check_parts(&row.parts, asks)?;
            }
            for row in &inbox.updates {
                if !row.parts.is_empty() {
                    return Err(crate::Undecodable::Malformed);
                }
            }
            Ok(())
        }
        Delivery::Settings(_)
        | Delivery::Project(_)
        | Delivery::Me(_)
        | Delivery::Task(_)
        | Delivery::Proposal(_)
        | Delivery::Tree(_)
        | Delivery::Chips(_)
        | Delivery::Run(_)
        | Delivery::RunState(_)
        | Delivery::Deployment(_)
        | Delivery::Accounts(_)
        | Delivery::Terminal(_)
        | Delivery::Summary(_) => Ok(()),
    }
}
