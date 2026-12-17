//! Bounded schema tables and layout checks (data/codec/run-time.md, section 1).

use alloc::boxed::Box;
use skein_lib::{List, Set, bytes, usize_of};

pub(crate) mod constant;
mod fingerprint;
mod grammar;
mod layout;
mod limits;
mod metadata;
mod tokens;
pub use fingerprint::{Fingerprint, Fingerprints, LayoutError, MAX_HELD, Root};
pub use limits::{Bounds, LimitLevel, limit_child, limit_name};

#[cfg(test)]
mod tests;

/// The most bytes in a schema's text.
pub const MAX_TEXT: u32 = 1_048_576;
/// The most declarations in a schema.
pub const MAX_DECLARATIONS: u32 = 4_096;

/// An index in the schema's declarations, in the text's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeclIx(u32);

impl DeclIx {
    /// Makes an index in the schema's declarations.
    #[must_use]
    pub const fn new(index: u32) -> DeclIx {
        DeclIx(index)
    }

    /// The index counted from zero.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// An index in the schema's fields: live fields first, then tombstones, each in text order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FieldIx(u32);

impl FieldIx {
    /// Makes an index in the schema's fields.
    #[must_use]
    pub const fn new(index: u32) -> FieldIx {
        FieldIx(index)
    }

    /// The index counted from zero.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// An index in the schema's variants, in the text's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VariantIx(u32);

impl VariantIx {
    /// Makes an index in the schema's variants.
    #[must_use]
    pub const fn new(index: u32) -> VariantIx {
        VariantIx(index)
    }

    /// The index counted from zero.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// An index in the schema's types, in the text's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypeIx(u32);

impl TypeIx {
    /// Makes an index in the schema's types.
    #[must_use]
    pub const fn new(index: u32) -> TypeIx {
        TypeIx(index)
    }

    /// The index counted from zero.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// A range of the schema's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    /// The first byte of the range.
    pub start: u32,
    /// The byte after the range.
    pub end: u32,
}

/// A record or enumeration in declaration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Declaration {
    /// The declaration's name in the text.
    pub name: Span,
    /// The line of the name token.
    pub line: u32,
    /// The declaration's fields or variants.
    pub shape: Shape,
}

/// An ordered group of fields or variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    /// A record, optionally with a version prefix.
    Record {
        /// Whether the record starts with the family's version.
        versioned: bool,
        /// The first field in the fields table.
        first: FieldIx,
        /// The number of fields.
        count: u32,
    },
    /// An enumeration whose variants hold at most one earlier record.
    Enum {
        /// The first variant in the variants table.
        first: VariantIx,
        /// The number of variants.
        count: u32,
    },
}

/// A named field of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Field {
    /// The field's name in the text.
    pub name: Span,
    /// The line of the name token.
    pub line: u32,
    /// The outermost type in the field's chain.
    pub ty: TypeIx,
}

/// A named variant with an optional record payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Variant {
    /// The variant's name in the text.
    pub name: Span,
    /// The line of the name token.
    pub line: u32,
    /// The record held by the variant, if any.
    pub record: Option<DeclIx>,
    /// Whether the record is boxed without changing its wire bytes.
    pub boxed: bool,
}

/// A part whose former names are kept separately (data/codec/run-time.md, 1.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Named {
    /// A declaration in the schema.
    Declaration(DeclIx),
    /// A field in a record.
    Field(FieldIx),
    /// A variant in an enumeration.
    Variant(VariantIx),
}

/// A field's bounded wire type, with its chain outermost first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    /// A one-byte integer.
    U8,
    /// A two-byte integer.
    U16,
    /// A four-byte integer.
    U32,
    /// An eight-byte integer.
    U64,
    /// A byte, zero or one.
    Bool,
    /// Eight bytes of nanoseconds.
    Duration,
    /// A fixed number of bytes.
    Fixed(u32),
    /// Bounded secret bytes with a length prefix, optionally naming what they hold.
    Secret {
        /// The most bytes after the length.
        bound: u32,
        /// What the bytes hold.
        held: Held,
    },
    /// Bounded UTF-8 bytes with a length prefix.
    Text(u32),
    /// Bounded bytes, optionally naming what they hold.
    Bytes {
        /// The most bytes after the length.
        bound: u32,
        /// What the bytes hold.
        held: Held,
    },
    /// Bounded items with a count prefix.
    List {
        /// The most items after the count.
        bound: u32,
        /// The next type in the chain.
        item: TypeIx,
    },
    /// A presence byte followed by the next type when present.
    Option(TypeIx),
    /// A declaration declared before this type's record.
    Named(DeclIx),
}

/// What a bytes or secret field holds, without changing its encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Held {
    /// Bytes whose content the schema does not name.
    Opaque,
    /// A record of another family.
    Record {
        /// The held record's family in the text.
        family: Span,
        /// The held record's name in the text.
        name: Span,
    },
    /// Pieces whose items are an earlier declaration of this schema.
    Pieces(DeclIx),
}

/// A schema refusal naming its source token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SchemaError {
    /// The source line of the refusal.
    pub line: u32,
    /// The token named by the refusal.
    pub at: Span,
    /// Why the schema was refused.
    pub wrong: Wrong,
}

/// Why a schema was refused, by characters, grammar or layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wrong {
    /// The text passed its byte ceiling.
    Long,
    /// The declarations passed their ceiling.
    Many,
    /// A byte outside a comment is no token character.
    Character,
    /// The text ended where a token was wanted.
    End,
    /// A different token was wanted.
    Expected(Expected),
    /// A name is no identifier.
    Name,
    /// A bound is no decimal u32.
    Bound,
    /// A family name is no family word.
    Family,
    /// A family version is no decimal u16.
    Version,
    /// A type was used before its declaration.
    Undeclared,
    /// A variant's payload is no record.
    NotRecord,
    /// An enumeration has no variants.
    NoVariants,
    /// An enumeration has more than 256 variants.
    ManyVariants,
    /// A declaration's name was used before.
    DuplicateType,
    /// A field's name was used before in its record.
    DuplicateField,
    /// A variant's name was used before in its enumeration.
    DuplicateVariant,
    /// A former name repeats a current or former name in its scope.
    Former,
    /// A default is not a value of its field's type.
    Default,
    /// The encoded worst case overflows u64.
    Overflow,
    /// The declaration's encoded worst case exceeds u32.
    Large,
}

/// The token wanted by the grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Expected {
    /// A name after was.
    Name,
    /// A tombstone's = or a value after = or some.
    Default,
    /// The family keyword.
    Family,
    /// An opening brace.
    Open,
    /// A colon after a field's name.
    Colon,
    /// The record keyword after versioned.
    Record,
    /// A type word.
    Type,
    /// A record, versioned record or enumeration.
    Declaration,
}

/// A schema's owned text and bounded tables (data/codec/run-time.md, section 1.3).
#[derive(Clone, Debug)]
pub struct Schema {
    text: Box<[u8]>,
    family: Span,
    version: u16,
    prepared_family: Option<Fingerprint>,
    declarations: List<Declaration>,
    fields: List<Field>,
    tombstones: List<(FieldIx, u32)>,
    droppable: List<bool>,
    variants: List<Variant>,
    types: List<Type>,
    // Names are spans of the text. Keep just their declaration indices, in name order.
    names: Box<[DeclIx]>,
    minimum: List<u32>,
    maximum: List<u32>,
    former: List<Span>,
    declaration_former: List<Span>,
    field_former: List<Span>,
    variant_former: List<Span>,
    defaults: List<Option<Span>>,
    encodings: List<Option<Span>>,
    pool: List<u8>,
}

impl Schema {
    /// Immutable tables retain their items, not the grammar's growth slack.
    fn fitted(self) -> Self {
        Self {
            declarations: List::from_boxed(self.declarations.into_boxed()),
            fields: List::from_boxed(self.fields.into_boxed()),
            tombstones: List::from_boxed(self.tombstones.into_boxed()),
            droppable: List::from_boxed(self.droppable.into_boxed()),
            variants: List::from_boxed(self.variants.into_boxed()),
            types: List::from_boxed(self.types.into_boxed()),
            minimum: List::from_boxed(self.minimum.into_boxed()),
            maximum: List::from_boxed(self.maximum.into_boxed()),
            former: List::from_boxed(self.former.into_boxed()),
            declaration_former: List::from_boxed(self.declaration_former.into_boxed()),
            field_former: List::from_boxed(self.field_former.into_boxed()),
            variant_former: List::from_boxed(self.variant_former.into_boxed()),
            defaults: List::from_boxed(self.defaults.into_boxed()),
            encodings: List::from_boxed(self.encodings.into_boxed()),
            pool: List::from_boxed(self.pool.into_boxed()),
            ..self
        }
    }

    /// The schema's copied text.
    #[must_use]
    pub fn text(&self) -> &[u8] {
        &self.text
    }

    /// The bytes named by a range of the text.
    #[must_use]
    pub fn spelled(&self, span: Span) -> &[u8] {
        spelled(&self.text, span)
    }

    /// The family's name in the text.
    #[must_use]
    pub fn family(&self) -> Span {
        self.family
    }

    /// The family's version.
    #[must_use]
    pub fn version(&self) -> u16 {
        self.version
    }

    /// The number of declarations in text order.
    #[must_use]
    pub fn declarations(&self) -> u32 {
        self.declarations.len()
    }

    /// The declaration at its table index.
    #[must_use]
    pub fn declaration(&self, at: DeclIx) -> Declaration {
        *self.declarations.get(at.0).expect("declaration index belongs to this schema")
    }

    /// The field at its table index.
    #[must_use]
    pub fn field(&self, at: FieldIx) -> Field {
        *self.fields.get(at.0).expect("field index belongs to this schema")
    }

    /// The first tombstone and count for a record, in text order after all live fields.
    /// The count is zero for an enumeration or a record without tombstones.
    #[must_use]
    pub fn tombstones(&self, record: DeclIx) -> (FieldIx, u32) {
        *self.tombstones.get(record.index()).expect("declaration index belongs to this schema")
    }

    /// Whether the field is marked `droppable`. Tombstones are never marked.
    #[must_use]
    pub fn droppable(&self, at: FieldIx) -> bool {
        *self.droppable.get(at.index()).expect("field index belongs to this schema")
    }

    /// The variant at its table index.
    #[must_use]
    pub fn variant(&self, at: VariantIx) -> Variant {
        *self.variants.get(at.0).expect("variant index belongs to this schema")
    }

    /// The type at its table index.
    #[must_use]
    pub fn ty(&self, at: TypeIx) -> Type {
        *self.types.get(at.0).expect("type index belongs to this schema")
    }

    /// Former names in text order, empty when the part has none.
    #[must_use]
    pub fn was(&self, named: Named) -> &[Span] {
        let range = match named {
            Named::Declaration(at) => self.declaration_former.get(at.index()),
            Named::Field(at) => self.field_former.get(at.index()),
            Named::Variant(at) => self.variant_former.get(at.index()),
        }
        .expect("named part belongs to this schema");
        self.former.as_slice().get(usize_of(range.start)..usize_of(range.end)).expect("former names range")
    }

    /// The default's encoding, including implicit none for an option.
    #[must_use]
    pub fn default(&self, at: FieldIx) -> Option<&[u8]> {
        match *self.encodings.get(at.index()).expect("field belongs to this schema") {
            Some(range) => {
                Some(self.pool.as_slice().get(usize_of(range.start)..usize_of(range.end)).expect("encoding range"))
            }
            None => match self.ty(self.field(at).ty) {
                Type::Option(_) => Some(&[0]),
                Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
                | Type::Bool
                | Type::Duration
                | Type::Fixed(_)
                | Type::Secret { .. }
                | Type::Text(_)
                | Type::Bytes { .. }
                | Type::List { .. }
                | Type::Named(_) => None,
            },
        }
    }

    /// The explicit default's source range, for tools retaining its spelling.
    #[must_use]
    pub fn default_span(&self, at: FieldIx) -> Option<Span> {
        *self.defaults.get(at.index()).expect("field belongs to this schema")
    }

    /// Looks up a declaration by name in the ordered table.
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<DeclIx> {
        let mut names = self.names.as_ref();
        while let Some((left, rest)) = names.split_at_checked(names.len() / 2) {
            let (at, right) = rest.split_first()?;
            match self.spelled(self.declaration(*at).name).cmp(name) {
                core::cmp::Ordering::Less => names = right,
                core::cmp::Ordering::Equal => return Some(*at),
                core::cmp::Ordering::Greater => names = left,
            }
        }
        None
    }

    /// The fewest encoded bytes of a type (data/codec/run-time.md, section 1.3).
    #[must_use]
    pub fn fewest_bytes(&self, at: TypeIx) -> u32 {
        match self.ty(at) {
            Type::U8 | Type::Bool | Type::Option(_) => 1,
            Type::U16 => 2,
            Type::U32 | Type::Bytes { .. } | Type::Secret { .. } | Type::Text(_) | Type::List { .. } => 4,
            Type::U64 | Type::Duration => 8,
            Type::Fixed(bound) => bound,
            Type::Named(at) => *self.minimum.get(at.0).expect("earlier declaration has its minimum"),
        }
    }

    /// The declaration's encoded worst case at its ceilings.
    #[must_use]
    pub fn most_bytes(&self, at: DeclIx) -> u32 {
        *self.maximum.get(at.0).expect("checked declaration has its worst case")
    }

    /// Every declaration's encoded worst case in one pass with one named-limit map.
    /// Equal to `most_bytes_within` at each declaration: a mismatch gives no
    /// bounds, and overflow ends the valid prefix. Unnamed limits use their ceilings.
    #[must_use]
    pub fn bounds_within(&self, names: &[&str], values: &[u32]) -> Bounds {
        limits::bounds_within(self, names, values)
    }

    /// The encoded worst case with matching named limits no larger than the text's bounds.
    /// Returns `None` for unequal slice lengths or arithmetic overflow.
    #[must_use]
    pub fn most_bytes_within(&self, at: DeclIx, names: &[&str], values: &[u32]) -> Option<u64> {
        limits::most_bytes_within(self, at, names, values)
    }
}

/// Copies, parses and checks one version of a codec family.
pub fn parse(text: &[u8]) -> Result<Schema, SchemaError> {
    if text.len() > usize_of(MAX_TEXT) {
        return Err(SchemaError { line: 1, at: Span { start: 0, end: 0 }, wrong: Wrong::Long });
    }
    // A token occupies at least one text byte. Allocate once at that bound,
    // and check characters in the same pass that retains their spans.
    let mut tokens = List::with_capacity(u32::try_from(text.len()).expect("text passed its ceiling"));
    let final_line = tokens::scan(text, &mut tokens)?;
    let parser = grammar::Parser::new(bytes::copy_of(text), tokens, final_line);
    let mut parsed = parser.parse()?;
    layout::check(&mut parsed, text)?;
    metadata::check(&mut parsed.schema)?;
    Ok(parsed.schema.fitted())
}

/// Parses each distinct text in order and keeps its family fingerprint (data/codec/run-time.md, 1.4).
/// Malformed texts are left for readers to refuse with their own parse.
#[must_use]
pub fn prepare(texts: &[&str]) -> Box<[Schema]> {
    let capacity = u32::try_from(texts.len()).expect("the binary's texts fit a u32 count");
    let mut schemas = List::with_capacity(capacity);
    let mut seen = Set::with_capacity(capacity);
    for &text in texts {
        if seen.insert(text).expect("no more distinct texts than inputs")
            && let Ok(mut schema) = parse(text.as_bytes())
        {
            schema.prepared_family = Some(schema.family_fingerprint());
            schemas.push(schema).expect("no more prepared schemas than inputs");
        }
    }
    schemas.into_boxed()
}

/// Finds a supplied schema by its whole text (data/codec/run-time.md, 1.4).
#[must_use]
#[expect(clippy::manual_find, reason = "step code uses no closures")]
pub fn prepared<'a>(schemas: &'a [Schema], text: &[u8]) -> Option<&'a Schema> {
    for schema in schemas {
        if schema.text() == text {
            return Some(schema);
        }
    }
    None
}

fn spelled(text: &[u8], span: Span) -> &[u8] {
    let start = usize_of(span.start);
    let end = usize_of(span.end);
    text.get(start..end).expect("span belongs to the schema text")
}

fn add(left: u32, right: u32) -> u32 {
    left.checked_add(right).expect("table indices and lines are bounded by the text ceiling")
}
