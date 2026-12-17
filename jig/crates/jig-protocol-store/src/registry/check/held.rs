//! Held rows' judgments, without a map census (protocol/store/layouts.md, 5.3 and 7).
use super::{conversion, derive, history_type, unkeyed_type};
use crate::registry::{Digest, Layouts, Row, Text, texts, variant};
use crate::{JobLayout, OwnerSets, Unplanned, ValueType};
use alloc::boxed::Box;
use skein_codec::{
    layout::{Underived, Why, Workspace},
    schema::{Schema, Span},
};
use skein_lib::{List, Map};

/// How a held layout reaches the binary. Jobs are taken as pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldLayout {
    Planned,
    Converted { job: &'static str },
}

/// Judge rows taken as held against one binary, sharing its planning texts and layouts.
#[derive(Debug)]
pub struct HeldLayouts {
    sets: OwnerSets,
    layouts: Layouts,
    binary: Option<texts::Binary>,
    kept: Map<Box<[u8]>, Option<Digest>>,
}

impl HeldLayouts {
    /// Check the binary texts once. If they fail, each declared row is refused.
    #[must_use]
    pub fn new(sets: &OwnerSets) -> Self {
        Self::with_prepared(sets, &[])
    }

    /// [`Self::new`] reading each text some supplied schema equals byte for byte from it
    /// and parsing the rest, as an open does (protocol/store/opening-owners.md, 1). The
    /// schemas hold no verdict: a judge given them answers as one given none.
    #[must_use]
    pub fn with_prepared(sets: &OwnerSets, prepared: &'static [Schema]) -> Self {
        let mut layouts = Layouts::new();
        layouts.prepared_schemas = prepared;
        let binary = texts::Binary::new(sets, &mut layouts).ok();
        Self { sets: *sets, layouts, binary, kept: Map::uncapped() }
    }

    /// Use the open's row planner and log-held rule. `kept` supplies the row's root,
    /// variant, text and held texts. Jobs are pending; no census retirement exception
    /// is available. Missing or malformed texts cannot be covered by a written job.
    pub fn judge(&mut self, family: &str, number: u16, kept: &JobLayout) -> Result<HeldLayout, Unplanned> {
        let unkeyed = unkeyed_type(&self.sets, family, number);
        let ty = match unkeyed {
            Some((_, ty)) if kept.held.is_empty() => ty,
            Some(_) => return Err(Unplanned::Text),
            None => declared(&self.sets, family, number).ok_or(Unplanned::Undeclared)?,
        };
        let binary = self.binary.as_mut().ok_or(Unplanned::Text)?;
        let digest = row_text(&mut self.layouts, &mut self.kept, &kept.text)?;
        let mut held = List::uncapped();
        for text in &kept.held {
            held.push(row_text(&mut self.layouts, &mut self.kept, text)?).expect("uncapped held texts");
        }
        let fingerprint = binary
            .layout(&self.layouts, digest, kept.root.as_bytes(), variant(kept.variant.as_deref()), &held)
            .ok_or(Unplanned::Text)?;
        let row = Row {
            value: crate::registry_v1::Layout {
                root: Box::from(kept.root.as_bytes()),
                variant: match &kept.variant {
                    Some(name) => Some(Box::from(name.as_bytes())),
                    None => None,
                },
                layout: fingerprint,
                text: digest,
                held,
            },
            stored: true,
            retire: false,
            later: false,
        };
        let current = binary.text(family).ok_or(Unplanned::Text)?;
        let held = if unkeyed.is_some() {
            List::uncapped()
        } else {
            binary.held(&mut self.layouts, current).ok_or(Unplanned::Text)?
        };
        let why = match derive(binary, &self.layouts, &row, current, &ty, &held, None) {
            Ok(None) => return Ok(HeldLayout::Planned),
            Ok(Some(plan)) if plan.keeps() || Workspace::new().fit(&plan) => return Ok(HeldLayout::Planned),
            Ok(Some(_)) => Unplanned::Underived(Underived {
                why: Why::Deep,
                decl: Span { start: 0, end: 0 },
                part: None,
                old: false,
            }),
            Err(why) => why,
        };
        match why {
            Unplanned::Underived(_) if !history_type(&self.sets, family, number) => {
                if let Some(job) = pending_job(&self.sets, family, number, fingerprint) {
                    return Ok(HeldLayout::Converted { job });
                }
            }
            Unplanned::Underived(_)
            | Unplanned::Text
            | Unplanned::Undeclared
            | Unplanned::Retired
            | Unplanned::Unkept(_)
            | Unplanned::Unread(_) => {}
        }
        Err(why)
    }
}

fn pending_job(sets: &OwnerSets, family: &str, number: u16, fingerprint: Digest) -> Option<&'static str> {
    for set in sets.sets {
        for job in set.jobs {
            if let Some(from) = conversion(job, family, number) {
                let takes = match from {
                    crate::Layouts::One(from) => from == fingerprint,
                    crate::Layouts::Unplanned => true,
                };
                if takes {
                    return Some(job.name);
                }
            }
        }
    }
    None
}

fn declared(sets: &OwnerSets, family: &str, number: u16) -> Option<ValueType> {
    let mut declaration = None;
    for set in sets.sets {
        for found in set.families {
            if found.name == family {
                for ty in found.types {
                    if ty.number == number {
                        declaration = Some(*ty);
                    }
                }
            }
        }
    }
    declaration
}

fn row_text(
    layouts: &mut Layouts,
    kept: &mut Map<Box<[u8]>, Option<Digest>>,
    bytes: &[u8],
) -> Result<Digest, Unplanned> {
    if let Some(digest) = kept.get(bytes) {
        return digest.ok_or(Unplanned::Text);
    }
    let digest = insert(layouts, bytes);
    kept.insert(Box::from(bytes), digest).expect("uncapped kept texts");
    digest.ok_or(Unplanned::Text)
}

fn insert(layouts: &mut Layouts, bytes: &[u8]) -> Option<Digest> {
    let digest = texts::digest(bytes);
    if let Some(text) = layouts.texts.get_mut(&digest) {
        // A row naming the binary's text holds those bytes as a stored text too.
        if text.bytes.as_ref() != bytes {
            return None;
        }
        text.stored = true;
    } else {
        layouts
            .texts
            .insert(digest, Text { verified: true, ..Text::stored(Box::from(bytes)) })
            .expect("uncapped texts");
        if texts::parse(layouts, digest).is_none() {
            layouts.texts.remove(&digest).expect("unparsed text");
            return None;
        }
    }
    Some(digest)
}
