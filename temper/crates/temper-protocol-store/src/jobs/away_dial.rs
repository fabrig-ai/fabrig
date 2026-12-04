//! Convert Away spells at open (temper/docs/design/protocol/store-versions.md, 1).
use super::refusal;
use alloc::boxed::Box;
use jig_protocol_store::{JobAnswer, JobPage, JobRefusal, JobWrite};
use skein_codec::{
    schema::{self, DeclIx, FieldIx, Schema, Shape, VariantIx},
    value::Value,
};
use skein_lib::List;
use temper_engine_domain_forge_vocabulary::{Dial, DialPosition, Stored};

pub(super) fn page(page: &JobPage) -> Result<JobAnswer, JobRefusal> {
    if page.rows.is_empty() {
        return Ok(JobAnswer { writes: Box::new([]), through: None, counts: Box::new([0]) });
    }
    let Some(layout) = &page.layout else { return Err(refusal(None, "away-dial rows have no layout")) };
    if layout.root.as_ref() != "Row" || layout.variant.as_deref() != Some("away") {
        return Err(refusal(None, "not an Away layout"));
    }
    let Ok(old) = schema::parse(&layout.text) else { return Err(refusal(None, "unreadable Away schema text")) };
    let Some(fields) = AwayFields::of(&old) else { return Err(refusal(None, "unreadable Away layout")) };
    // Row, tag and payload, seven fields and the two optional numbers fit in 16 nodes.
    let mut value = Value::with_room(16);
    let mut writes = List::uncapped();
    let mut bytes = page.room.bytes;
    let mut last = None;
    let mut hands_off = 0_u64;
    for row in &page.rows {
        let Some(dial) = fields.read(&old, &mut value, row.at_version(old.version())?) else {
            return Err(refusal(Some(row.key.clone()), "unreadable Away value"));
        };
        let write = JobWrite::Put { key: row.key.clone(), value: crate::records::encode(&Stored::Dial(dial)) };
        let cost = write.bytes();
        if writes.len() == page.room.writes || cost > bytes {
            let Some(key) = last else {
                return Err(refusal(Some(row.key.clone()), "row exceeds the away-dial job edge"));
            };
            return Ok(JobAnswer {
                writes: writes.into_boxed(),
                through: Some(Box::from(key)),
                counts: Box::new([hands_off]),
            });
        }
        bytes = bytes.checked_sub(cost).expect("put fits the remaining room");
        writes.push(write).expect("uncapped job writes");
        last = Some(row.key.as_ref());
        if dial.position == DialPosition::HandsOff {
            hands_off = hands_off.saturating_add(1);
        }
    }
    Ok(JobAnswer { writes: writes.into_boxed(), through: None, counts: Box::new([hands_off]) })
}

struct AwayFields {
    root: DeclIx,
    tag: VariantIx,
    value: FieldIx,
    party: FieldIx,
    project: FieldIx,
    until: FieldIx,
    off: FieldIx,
}

impl AwayFields {
    fn of(text: &Schema) -> Option<Self> {
        let root = text.root(b"Row", Some(b"away"))?;
        let tag = root.variant?;
        let away = text.variant(tag).record?;
        Some(Self {
            root: root.decl,
            tag,
            value: field(text, root.decl, b"value")?,
            party: field(text, away, b"party")?,
            project: field(text, away, b"project")?,
            until: field(text, away, b"until")?,
            off: field(text, away, b"off")?,
        })
    }

    fn read(&self, text: &Schema, value: &mut Value, bytes: Box<[u8]>) -> Option<Dial> {
        let node = value.decode(text, self.root, bytes).ok()?;
        let variant = value.field(node, self.value).ok()?;
        if value.tag(variant).ok()? != self.tag {
            return None;
        }
        let held = value.payload(variant).ok()??;
        let party = value.uint(value.field(held, self.party).ok()?).ok()?;
        let project = u32::try_from(value.uint(value.field(held, self.project).ok()?).ok()?).ok()?;
        let until = value.some(value.field(held, self.until).ok()?).ok()?;
        let off = value.some(value.field(held, self.off).ok()?).ok()?;
        let position = if until.is_none() && off.is_none() { DialPosition::HandsOff } else { DialPosition::AsSet };
        Some(Dial { party, project, position })
    }
}

fn field(text: &Schema, decl: DeclIx, name: &[u8]) -> Option<FieldIx> {
    let Shape::Record { first, count, .. } = text.declaration(decl).shape else { return None };
    for offset in 0..count {
        let at = FieldIx::new(first.index().checked_add(offset)?);
        if text.spelled(text.field(at).name) == name {
            return Some(at);
        }
    }
    None
}
