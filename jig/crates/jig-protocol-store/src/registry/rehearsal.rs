//! Decode stored heads by their own texts before the open plans any change
//! (protocol/store/opening-rehearsal.md, 1, and protocol/store/layouts.md, 4).
use super::{Digest, Layouts, head, rehead, rows, texts};
use crate::{
    OpenRefusal, Store,
    owner_set::{RETENTION_TYPE, TASKS_FAMILY, WORK_TYPE},
};
use alloc::boxed::Box;
use skein_codec::{
    schema::{DeclIx, FieldIx, Held, Root, Schema, Shape, Type},
    value::{Node, Value},
};

#[derive(Debug)]
pub(crate) struct Decoder {
    layouts: Box<Layouts>,
    unregistered_work: Option<Digest>,
}
impl Decoder {
    pub(crate) fn load(store: &mut Store) -> Result<Self, OpenRefusal> {
        let mut layouts = Box::new(Layouts::new());
        layouts.prepared_schemas = store.prepared_schemas;
        rows::open(store, &mut layouts, false)?;
        Ok(Self { layouts, unregistered_work: None })
    }

    pub(crate) fn family(&mut self) {
        texts::clear(&mut self.layouts);
    }

    pub(crate) fn decode(&mut self, family: &str, number: u16, value: &mut Value, bytes: Box<[u8]>) -> Result<(), u16> {
        self.decoded(family, number, value, bytes)?;
        Ok(())
    }

    // Work rows without their own registration carry the retention layout id (13).
    // The first Work registration uses that same id, so those rows need no rewrite.
    fn unregistered_work_schema(&mut self, id: u16) -> Option<&Schema> {
        if id != jig_protocol_store_tasks::tasks_v13::VERSION
            || self.layouts.orders.contains_key(&(Box::from(TASKS_FAMILY), WORK_TYPE))
        {
            return None;
        }
        let retention = &self.layouts.rows.get(&(Box::from(TASKS_FAMILY), RETENTION_TYPE, id))?.value;
        if retention.root.as_ref() != b"Row" || retention.variant.as_deref() != Some(b"retention") {
            return None;
        }
        let digest = match self.unregistered_work {
            Some(digest) => digest,
            None => {
                let digest = texts::keep(&mut self.layouts, jig_protocol_store_tasks::SCHEMA.as_bytes(), false)?;
                self.unregistered_work = Some(digest);
                digest
            }
        };
        texts::parse(&mut self.layouts, digest)?;
        self.layouts.texts.get(&digest)?.schema()
    }

    pub(crate) fn transcript(
        &mut self,
        family: &str,
        number: u16,
        smith: &str,
        value: &mut Value,
        bytes: Box<[u8]>,
    ) -> Result<Box<[u8]>, u16> {
        let (schema, decl, node) = self.decoded(family, number, value, bytes)?;
        let version = schema.version();
        let Shape::Record { first, count, .. } = schema.declaration(decl).shape else { return Err(version) };
        for offset in 0..count {
            let field = FieldIx::new(first.index().checked_add(offset).ok_or(version)?);
            if let Type::Bytes { held: Held::Record { family, .. }, .. } = schema.ty(schema.field(field).ty)
                && schema.spelled(family) == smith.as_bytes()
            {
                let node = value.field(node, field).or(Err(version))?;
                return Ok(Box::from(value.content(node).or(Err(version))?));
            }
        }
        Err(version)
    }

    pub(crate) fn decoded(
        &mut self,
        family: &str,
        number: u16,
        value: &mut Value,
        bytes: Box<[u8]>,
    ) -> Result<(&Schema, DeclIx, Node), u16> {
        let id = head(&bytes).ok_or(0_u16)?;
        let key = (Box::from(family), number, id);
        if let Some(row) = self.layouts.rows.get(&key) {
            let digest = row.value.text;
            texts::parse(&mut self.layouts, digest).ok_or(id)?;
            let row = self.layouts.rows.get(&key).ok_or(id)?;
            let text = self.layouts.texts.get(&digest).ok_or(id)?;
            let schema = text.schema().ok_or(id)?;
            let root = schema.root(&row.value.root, row.value.variant.as_deref()).ok_or(id)?;
            return decode_root(schema, root, value, bytes);
        }
        if family == TASKS_FAMILY && number == WORK_TYPE {
            let schema = self.unregistered_work_schema(id).ok_or(id)?;
            let root = schema.root(b"Row", Some(b"work")).ok_or(id)?;
            return decode_root(schema, root, value, bytes);
        }
        Err(id)
    }
}

fn decode_root<'a>(
    schema: &'a Schema,
    root: Root,
    value: &mut Value,
    mut bytes: Box<[u8]>,
) -> Result<(&'a Schema, DeclIx, Node), u16> {
    let version = schema.version();
    // Decoders read the family's version. Only this owned copy's head is changed.
    rehead(&mut bytes, version);
    let node = value.decode(schema, root.decl, bytes).or(Err(version))?;
    if let Some(expected) = root.variant {
        let tagged = match schema.declaration(root.decl).shape {
            Shape::Enum { .. } => node,
            Shape::Record { first, .. } => value.field(node, first).or(Err(version))?,
        };
        if value.tag(tagged) != Ok(expected) {
            return Err(version);
        }
    }
    Ok((schema, root.decl, node))
}
