//! The kept Whiteboard cut (temper/docs/design/protocol/setup/playground-laying.md, 6).
use super::{Store, engine, jig, protocol, tasks};
use engine::{Deployment, Key, Record, Write};
use jig::settings::ModelName;
use protocol::codec;
use skein_lib::Reader;
use temper_engine_service_vocabulary::store::WIRES;
use temper_protocol_store as forge;

const TAG: &[u8] = b"WBLAID01";
pub const REWRITE: &str = "rerun whiteboard_laid_image_matches_fresh_laying with SKEIN_CODEGEN_WRITE=1";

#[derive(Debug)]
pub struct Unreadable(pub &'static str);

impl std::fmt::Display for Unreadable {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "cannot open laid Whiteboard ({}); {REWRITE}", self.0)
    }
}

/// The envelope names the cut's three independently encoded parts.
#[derive(Debug)]
pub struct Parts<'a> {
    pub store: &'a [u8],
    pub forge: &'a [u8],
    pub numbers: &'a [u8],
}

impl<'a> Parts<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Self, Unreadable> {
        u32::try_from(bytes.len()).map_err(|_| Unreadable("image size"))?;
        let mut input = Reader::new(bytes);
        if input.bytes(count(TAG.len())) != Some(TAG) {
            return Err(Unreadable("image tag"));
        }
        let store = take(&mut input).ok_or(Unreadable("store part"))?;
        let forge = take(&mut input).ok_or(Unreadable("forge part"))?;
        let numbers = take(&mut input).ok_or(Unreadable("numbers part"))?;
        if !input.is_empty() {
            return Err(Unreadable("trailing bytes"));
        }
        Ok(Self { store, forge, numbers })
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::from(TAG);
        for part in [self.store, self.forge, self.numbers] {
            put(&mut out, part);
        }
        out
    }
}

impl Store {
    /// Keep only the writes and catalogue changes of a fresh laying's memory store.
    #[must_use]
    pub fn capture_laid(mut self) -> Self {
        assert_eq!(self.applied, 0, "capture from the first commit");
        assert!(self.directory.is_none() && self.bootstrap.is_none());
        self.laid_catalogues = Some(std::collections::BTreeMap::new());
        self.stage_bootstrap()
    }

    /// Take the cut once, after the laying commit and before the restart.
    #[must_use]
    pub fn take_laid(&mut self, forge: &[u8], header: Deployment) -> Vec<u8> {
        assert!(self.idle() && self.held.is_empty());
        assert_eq!(self.applied, header.commits + 1);
        let commits = self.bootstrap.take().expect("capture the laying's commits");
        let mut changes = self.laid_catalogues.take().expect("capture the laying's catalogue");
        let limits = self.shape.checked.codec();
        let mut names = codec::names(&self.models);
        let mut store = Vec::new();
        store.extend(count(commits.len()).to_be_bytes());
        for (number, writes) in commits {
            put_catalogue(&mut store, changes.remove(&(number - 1)), &mut names);
            store.extend(number.to_be_bytes());
            store.extend(count(writes.len()).to_be_bytes());
            for write in writes {
                put_write(&mut store, write, limits, &names);
            }
        }
        put_catalogue(&mut store, changes.remove(&self.applied), &mut names);
        assert!(changes.is_empty(), "all catalogue changes have a commit boundary");
        let numbers = codec::core::encode(&jig::CoreRecord::Deployment(header), limits).expect("encode pre-lay header");
        Parts { store: &store, forge, numbers: &numbers }.encode()
    }

    /// Replay the ordered writes through the store used by an ordinary restart.
    pub fn rebuild_laid(limits: &engine::Limits, parts: &Parts<'_>) -> Result<(Self, Deployment), Unreadable> {
        let mut store = Self::with_limits(limits);
        let codec = *store.shape.checked.codec();
        let jig::CoreRecord::Deployment(header) =
            codec::core::decode(parts.numbers, &codec).map_err(|_| Unreadable("numbers header"))?
        else {
            return Err(Unreadable("numbers header"));
        };
        store.replay_laid(parts.store, &codec, header).ok_or(Unreadable("store commits or catalogue"))?;
        Ok((store, header))
    }

    fn replay_laid(&mut self, bytes: &[u8], codec: &codec::View, header: Deployment) -> Option<()> {
        let mut input = Reader::new(bytes);
        let commits = input.u32()?;
        if u64::from(commits) != header.commits.checked_add(1)? || commits < 2 {
            return None;
        }
        let mut names = codec::names(&self.models);
        let mut mark = false;
        for number in 1..=u64::from(commits) {
            self.load_catalogue(&mut input, &mut names)?;
            if input.u64()? != number || (number == u64::from(commits) && self.header() != header) {
                return None;
            }
            let mut writes = Vec::new();
            let mut kept_header = None;
            for _ in 0..input.u32()? {
                let write = read_write(&mut input, codec, &self.shape.route_bounds, &names)?;
                match &write {
                    Write::Wires => mark = true,
                    Write::Save(Record::Core(jig::Record::Core(jig::CoreRecord::Deployment(header)))) => {
                        kept_header = Some(header.commits);
                    }
                    _ => {}
                }
                writes.push(write);
            }
            if kept_header != Some(number) {
                return None;
            }
            self.submit(number, writes.into_boxed_slice(), 0);
            if self.tick(false) != Ok(Some(number)) {
                return None;
            }
        }
        self.load_catalogue(&mut input, &mut names)?;
        (mark && input.is_empty()).then_some(())
    }

    fn load_catalogue(&mut self, input: &mut Reader<'_>, names: &mut Box<[ModelName]>) -> Option<()> {
        match input.u8()? {
            0 => Some(()),
            1 => {
                *names = (0..input.u32()?)
                    .map(|_| {
                        let name = take(input)?.into();
                        let efforts = (0..input.u32()?).map(|_| Some(take(input)?.into())).collect::<Option<_>>()?;
                        Some(ModelName { name, efforts })
                    })
                    .collect::<Option<_>>()?;
                self.catalogue(names.clone());
                Some(())
            }
            _ => None,
        }
    }
}

fn put_catalogue(out: &mut Vec<u8>, catalogue: Option<Box<[ModelName]>>, names: &mut Box<[ModelName]>) {
    let Some(catalogue) = catalogue else {
        out.push(0);
        return;
    };
    out.push(1);
    out.extend(count(catalogue.len()).to_be_bytes());
    for model in &catalogue {
        put(out, &model.name);
        out.extend(count(model.efforts.len()).to_be_bytes());
        for effort in &model.efforts {
            put(out, effort);
        }
    }
    *names = catalogue;
}

fn put_write(out: &mut Vec<u8>, write: Write, limits: &codec::View, names: &[ModelName]) {
    match write {
        Write::Save(Record::Core(row)) => {
            out.push(0);
            put(out, &protocol::keys::encode(&row.key(), u32::MAX).expect("jig key fits"));
            put(out, &codec::encode(&row, limits, names).expect("jig record fits"));
            if let jig::Record::Tasks(tasks::Stored::Live(row)) = row {
                // The live mirror holds the joined row even on a hot-only write.
                let cold = tasks::Stored::LiveCold {
                    number: row.number,
                    instructions: row.instructions().map(Box::from),
                    spec: Box::new(row.spec),
                    contract: row.contract,
                    authority: row.authority,
                };
                put(out, &codec::tasks::encode(&cold, &limits.tasks, names).expect("cold task fits"));
            }
        }
        Write::Save(Record::Forge { row }) => {
            out.push(1);
            let key = temper_engine_domain_forge::stored_key(&row);
            put(out, &forge::keys::encode(&key, u32::MAX).expect("forge key fits"));
            put(out, &forge::records::encode(&row));
        }
        Write::Erase(Key::Core(key)) => {
            out.push(2);
            put(out, &protocol::keys::encode(&key, u32::MAX).expect("jig key fits"));
        }
        Write::Wires => {
            out.push(3);
            put(out, &wires());
        }
        Write::CopySettingsRevision(number) => {
            out.push(4);
            out.extend(number.to_be_bytes());
        }
        other => panic!("a laid Whiteboard commit has an unsupported write: {other:?}"),
    }
}

fn read_write(
    input: &mut Reader<'_>,
    limits: &codec::View,
    bounds: &forge::Bounds,
    names: &[ModelName],
) -> Option<Write> {
    match input.u8()? {
        0 => {
            let key = protocol::keys::decode(take(input)?)?;
            let value = take(input)?;
            let row = if let jig::Key::Tasks(tasks::Key::Live(_)) = key {
                jig::Record::Tasks(codec::tasks::decode_live(value, take(input)?, &limits.tasks, names).ok()?)
            } else {
                codec::decode(&key, value, limits, names)?
            };
            (row.key() == key).then_some(Write::Save(Record::Core(row)))
        }
        1 => {
            let key = take(input)?;
            let row = forge::records::row(key, take(input)?, bounds).ok()?;
            Some(Write::Save(Record::Forge { row: Box::new(row) }))
        }
        2 => Some(Write::Erase(Key::Core(protocol::keys::decode(take(input)?)?))),
        3 => (take(input)? == wires().as_ref()).then_some(Write::Wires),
        4 => Some(Write::CopySettingsRevision(input.u32()?)),
        _ => None,
    }
}

fn wires() -> Box<[u8]> {
    use protocol::component_v3::{CEILINGS, Record as _, Wire, Wires};
    let wires =
        WIRES.iter().map(|wire| Wire { name: wire.name.as_bytes().into(), version: wire.version }).collect::<Vec<_>>();
    let wires = skein_lib::List::from_boxed(wires.into_boxed_slice());
    Wires { wires }.encode(&CEILINGS).expect("start mark fits")
}

fn count(len: usize) -> u32 {
    u32::try_from(len).expect("Whiteboard image fits in u32 bytes")
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend(count(bytes.len()).to_be_bytes());
    out.extend(bytes);
}

fn take<'a>(input: &mut Reader<'a>) -> Option<&'a [u8]> {
    let len = input.u32()?;
    input.bytes(len)
}

#[cfg(test)]
mod tests {
    use super::Parts;

    #[test]
    fn unreadable_laid_parts_name_the_regeneration() {
        let bytes = Parts { store: b"store", forge: b"forge", numbers: b"numbers" }.encode();
        let mut other = bytes.clone();
        other[0] = b'X';
        for (bytes, why) in [(&other[..], "image tag"), (&bytes[..bytes.len() - 1], "numbers part")] {
            let error = Parts::read(bytes).expect_err("unreadable cut").to_string();
            assert!(error.contains(why), "{error}");
            assert!(error.contains("whiteboard_laid_image_matches_fresh_laying"), "{error}");
            assert!(error.contains("SKEIN_CODEGEN_WRITE=1"), "{error}");
        }
    }
}
