//! Resolve earlier declarations and cache their encoded bounds without recursion.

use super::grammar::Parsed;
use super::{
    DeclIx, Declaration, Field, FieldIx, Held, SchemaError, Shape, Span, Type, TypeIx, VariantIx, Wrong, add, spelled,
};
use skein_lib::{List, Map, Set};

fn error(line: u32, at: Span, wrong: Wrong) -> SchemaError {
    SchemaError { line, at, wrong }
}

fn sum(left: u64, right: u64, line: u32, at: Span) -> Result<u64, SchemaError> {
    left.checked_add(right).ok_or(error(line, at, Wrong::Overflow))
}

fn resolve(known: &Map<&[u8], DeclIx>, text: &[u8], name: Span, line: u32) -> Result<DeclIx, SchemaError> {
    known.get(spelled(text, name)).copied().ok_or(error(line, name, Wrong::Undeclared))
}

fn resolve_field(
    parsed: &mut Parsed,
    text: &[u8],
    known: &Map<&[u8], DeclIx>,
    field: Field,
) -> Result<u32, SchemaError> {
    let mut end = field.ty.index();
    // Every wrapper advances to the next type; the chain ends within the table.
    for _ in 0..parsed.schema.types.len() {
        let ty = parsed.schema.ty(TypeIx::new(end));
        let name = *parsed.references.get(end).expect("one reference span per type");
        match ty {
            Type::List { item, .. } | Type::Option(item) => {
                end = item.index();
            }
            Type::Named(_) => {
                let at = resolve(known, text, name, field.line)?;
                *parsed.schema.types.get_mut(end).expect("type belongs to this table") = Type::Named(at);
                break;
            }
            Type::Bytes { bound, held: Held::Pieces(_) } => {
                let at = resolve(known, text, name, field.line)?;
                *parsed.schema.types.get_mut(end).expect("type belongs to this table") =
                    Type::Bytes { bound, held: Held::Pieces(at) };
                break;
            }
            Type::Secret { bound, held: Held::Pieces(_) } => {
                let at = resolve(known, text, name, field.line)?;
                *parsed.schema.types.get_mut(end).expect("type belongs to this table") =
                    Type::Secret { bound, held: Held::Pieces(at) };
                break;
            }
            Type::U8
            | Type::U16
            | Type::U32
            | Type::U64
            | Type::Bool
            | Type::Duration
            | Type::Fixed(_)
            | Type::Secret { held: Held::Opaque | Held::Record { .. }, .. }
            | Type::Text(_)
            | Type::Bytes { held: Held::Opaque | Held::Record { .. }, .. } => break,
        }
    }
    Ok(end)
}

fn field_size(parsed: &mut Parsed, text: &[u8], known: &Map<&[u8], DeclIx>, field: Field) -> Result<u64, SchemaError> {
    let end = resolve_field(parsed, text, known, field)?;
    let mut size = 0;
    for at in (field.ty.index()..=end).rev() {
        size = match parsed.schema.ty(TypeIx::new(at)) {
            Type::U8 | Type::Bool => 1,
            Type::U16 => 2,
            Type::U32 => 4,
            Type::U64 | Type::Duration => 8,
            Type::Fixed(bound) => u64::from(bound),
            Type::Bytes { bound, .. } | Type::Secret { bound, .. } | Type::Text(bound) => {
                sum(4, u64::from(bound), field.line, field.name)?
            }
            Type::Named(at) => u64::from(parsed.schema.most_bytes(at)),
            Type::Option(_) => sum(1, size, field.line, field.name)?,
            Type::List { bound, .. } => {
                let contents =
                    size.checked_mul(u64::from(bound)).ok_or(error(field.line, field.name, Wrong::Overflow))?;
                sum(4, contents, field.line, field.name)?
            }
        };
    }
    Ok(size)
}

fn record_size(
    parsed: &mut Parsed,
    text: &[u8],
    known: &Map<&[u8], DeclIx>,
    versioned: bool,
    first: FieldIx,
    count: u32,
    record: DeclIx,
) -> Result<(u64, u64), SchemaError> {
    let (dropped, dropped_count) = parsed.schema.tombstones(record);
    let mut names = Set::with_capacity(add(count, dropped_count));
    let mut maximum = if versioned { 2 } else { 0 };
    let mut minimum = maximum;
    for (first, count, live) in [(first, count, true), (dropped, dropped_count, false)] {
        for at in first.index()..add(first.index(), count) {
            let field = parsed.schema.field(FieldIx::new(at));
            if !names.insert(spelled(text, field.name)).expect("at most one name per field or tombstone") {
                return Err(error(field.line, field.name, Wrong::DuplicateField));
            }
            if live {
                let size = field_size(parsed, text, known, field)?;
                maximum = sum(maximum, size, field.line, field.name)?;
                minimum = sum(minimum, u64::from(parsed.schema.fewest_bytes(field.ty)), field.line, field.name)?;
            } else {
                resolve_field(parsed, text, known, field)?;
            }
        }
    }
    Ok((minimum, maximum))
}

fn enum_size(
    parsed: &mut Parsed,
    text: &[u8],
    known: &Map<&[u8], DeclIx>,
    declaration: Declaration,
    first: VariantIx,
    count: u32,
) -> Result<(u64, u64), SchemaError> {
    if count == 0 {
        return Err(error(declaration.line, declaration.name, Wrong::NoVariants));
    }
    if count > 256 {
        return Err(error(declaration.line, declaration.name, Wrong::ManyVariants));
    }
    let mut names = Set::with_capacity(count);
    let mut maximum = 0;
    let mut minimum = u64::MAX;
    for at in first.index()..add(first.index(), count) {
        let variant = parsed.schema.variant(VariantIx::new(at));
        if !names.insert(spelled(text, variant.name)).expect("at most one name per variant") {
            return Err(error(variant.line, variant.name, Wrong::DuplicateVariant));
        }
        let (least, most) = match *parsed.payloads.get(at).expect("one payload span per variant") {
            Some(name) => {
                let record = resolve(known, text, name, variant.line)?;
                match parsed.schema.declaration(record).shape {
                    Shape::Enum { .. } => return Err(error(variant.line, variant.name, Wrong::NotRecord)),
                    Shape::Record { .. } => {}
                }
                parsed.schema.variants.get_mut(at).expect("variant belongs to this table").record = Some(record);
                let least = *parsed.schema.minimum.get(record.index()).expect("earlier record has its minimum");
                (u64::from(least), u64::from(parsed.schema.most_bytes(record)))
            }
            None => (0, 0),
        };
        minimum = minimum.min(least);
        maximum = maximum.max(most);
    }
    Ok((sum(1, minimum, declaration.line, declaration.name)?, sum(1, maximum, declaration.line, declaration.name)?))
}

/// Uses the original text to borrow member names while resolving types in the owned schema.
pub(super) fn check(parsed: &mut Parsed, text: &[u8]) -> Result<(), SchemaError> {
    let mut known = Map::with_capacity(parsed.schema.declarations());
    for index in 0..parsed.schema.declarations() {
        let at = DeclIx::new(index);
        let declaration = parsed.schema.declaration(at);
        let (minimum, maximum) = match declaration.shape {
            Shape::Record { versioned, first, count } => {
                record_size(parsed, text, &known, versioned, first, count, at)?
            }
            Shape::Enum { first, count } => enum_size(parsed, text, &known, declaration, first, count)?,
        };
        let name = spelled(text, declaration.name);
        if known.contains_key(name) {
            return Err(error(declaration.line, declaration.name, Wrong::DuplicateType));
        }
        let Ok(maximum) = u32::try_from(maximum) else {
            return Err(error(declaration.line, declaration.name, Wrong::Large));
        };
        let minimum = u32::try_from(minimum).expect("minimum does not exceed the checked maximum");
        known.insert(name, at).expect("at most one name per declaration");
        parsed.schema.minimum.push(minimum).expect("at most one minimum per declaration");
        parsed.schema.maximum.push(maximum).expect("at most one maximum per declaration");
    }
    let mut names = List::with_capacity(known.len());
    for (_, at) in &known {
        names.push(*at).expect("one index per declaration");
    }
    parsed.schema.names = names.into_boxed();
    Ok(())
}
