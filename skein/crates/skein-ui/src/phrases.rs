//! Typed language data (skein's ui/README.md, section 9).
//! Loading checks every owner's declared phrase, its forms and typed holes.
//! Each phrase's capacity is the longest form in any loaded language with
//! every hole at its bound. Saying allocates its measured final bytes, within
//! that capacity, and preserves reference spans for the owner's semantic builder.
//! A loaded book owns flat blocks of plain data, with one allocation to copy each nonempty block.
//! No domain vocabulary, platform language or application is known here.

use alloc::boxed::Box;
use skein_lib::{Decimal, Duration, List, Wall, WideDecimal, Writer, usize_of};

/// A phrase in an owner's closed vocabulary.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PhraseId {
    pub owner: crate::tree::Owner,
    pub number: u16,
}
impl PhraseId {
    fn key(self) -> u64 {
        u64::from(self.owner.number).checked_shl(16).expect("u32 owner and u16 phrase fit u64") | u64::from(self.number)
    }
    fn from_key(key: u64) -> Self {
        let owner = key.checked_shr(16).expect("an id has 16 phrase bits");
        Self {
            owner: crate::tree::Owner { number: u32::try_from(owner).expect("the key starts with a u32 owner") },
            number: u16::try_from(key & u64::from(u16::MAX)).expect("the key ends with a u16 phrase"),
        }
    }
}
/// The declared type of a phrase's hole.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum HoleKind {
    /// An unsigned count.
    Number,
    /// A count wider than `u64`, without plural selection.
    WideNumber,
    /// An amount in the owner's units.
    Amount,
    /// A duration.
    Span,
    /// A wall-clock instant.
    Wall,
    /// The UTC date, with an English month abbreviation and unpadded day.
    Date,
    /// The UTC date followed by a comma and the hour and minute.
    Moment,
    /// A name copied unchanged.
    Name,
    /// A reference whose name is copied unchanged.
    Reference,
}
/// A typed fact given to a phrase.
#[derive(Debug)]
pub enum Hole {
    /// An unsigned count.
    Number(u64),
    /// A count wider than `u64`.
    WideNumber(u128),
    /// An amount in the owner's units.
    Amount(u64),
    /// A duration.
    Span(Duration),
    /// A wall-clock instant.
    Wall(Wall),
    /// An owned name.
    Name(Box<[u8]>),
    /// An owner reference number and its name; the saying preserves its span.
    Reference { number: u64, name: Box<[u8]> },
}
impl Hole {
    fn has_kind(&self, kind: HoleKind) -> bool {
        let own = match self {
            Hole::Number(_) => HoleKind::Number,
            Hole::WideNumber(_) => HoleKind::WideNumber,
            Hole::Amount(_) => HoleKind::Amount,
            Hole::Span(_) => HoleKind::Span,
            Hole::Wall(_) => HoleKind::Wall,
            Hole::Name(_) => HoleKind::Name,
            Hole::Reference { .. } => HoleKind::Reference,
        };
        match kind {
            HoleKind::Wall | HoleKind::Date | HoleKind::Moment => own == HoleKind::Wall,
            HoleKind::Number
            | HoleKind::WideNumber
            | HoleKind::Amount
            | HoleKind::Span
            | HoleKind::Name
            | HoleKind::Reference => own == kind,
        }
    }
}
/// One declared hole; `bytes` bounds names and reference names only.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct HoleShape {
    pub kind: HoleKind,
    pub bytes: u32,
}
/// An owner's phrase contract, independent of any language's word order.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct PhraseShape {
    pub id: PhraseId,
    pub holes: Box<[HoleShape]>,
    /// The index of a number that selects a plural form, or one unnumbered form.
    pub plural: Option<u16>,
}
/// A language's closed plural rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PluralRule {
    /// One for one, other for every other count.
    English,
}
/// A plural form selected by the language's rule.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum PluralClass {
    /// A singular count.
    One,
    /// Any other count, or a phrase with no plural selector.
    Other,
}
/// Integer duration units selected by language data; fractions are truncated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpanUnit {
    /// Nanoseconds.
    Nanos,
    /// Milliseconds.
    Millis,
    /// Seconds.
    Seconds,
    /// Minutes.
    Minutes,
    /// Hours.
    Hours,
}
impl SpanUnit {
    fn divisor(self) -> u64 {
        match self {
            SpanUnit::Nanos => 1,
            SpanUnit::Millis => 1_000_000,
            SpanUnit::Seconds => 1_000_000_000,
            SpanUnit::Minutes => 60_000_000_000,
            SpanUnit::Hours => 3_600_000_000_000,
        }
    }
}
/// Wall-clock presentation selected by language data.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WallFormat {
    /// Nanoseconds since the epoch.
    Nanos,
    /// Whole seconds since the epoch.
    Seconds,
    /// UTC hour and minute, with two digits each.
    Clock,
}
/// One segment, in the language's own order.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Segment {
    /// Literal words owned by the phrasebook.
    Text(Box<[u8]>),
    /// The declared hole at this index, with its type checked at load.
    Hole { index: u16, kind: HoleKind },
}
/// One plural form of a phrase.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Form {
    pub class: PluralClass,
    pub segments: Box<[Segment]>,
}
/// All forms for a phrase, in one language.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Phrase {
    pub id: PhraseId,
    pub forms: Box<[Form]>,
}
/// A language's words and number/time presentations, given at start.
#[derive(Clone, Debug)]
pub struct Language {
    pub plural: PluralRule,
    pub span_unit: SpanUnit,
    pub wall: WallFormat,
    pub phrases: Box<[Phrase]>,
}
/// Bounds on loaded data and on copied names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PhraseLimits {
    pub languages: u16,
    pub phrases: u32,
    pub holes: u16,
    /// Total segments across every form and language.
    pub segments: u32,
    /// Total literal bytes across every form and language.
    pub text_bytes: u32,
    pub hole_bytes: u32,
}
/// A load or saying refusal; no partial phrase is emitted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Invalid {
    /// Data exceeds its configured counts or bytes.
    Limit,
    /// A capacity calculation does not fit.
    Overflow,
    /// A declared phrase is absent.
    Missing { id: PhraseId },
    /// A phrase occurs twice.
    Duplicate { id: PhraseId },
    /// A language or caller names an undeclared phrase.
    Unknown { id: PhraseId },
    /// A form's holes do not match its owner's declaration.
    Holes { id: PhraseId },
    /// Required plural forms are absent or duplicated.
    Forms { id: PhraseId },
    /// The selected language was not loaded.
    Language,
    /// Typed values do not fit the phrase's shape.
    Values { id: PhraseId },
}
#[derive(Clone, Copy, Debug)]
struct Block {
    start: u32,
    end: u32,
}
impl Block {
    const EMPTY: Self = Self { start: 0, end: 0 };

    fn bounds(self) -> core::ops::Range<usize> {
        usize_of(self.start)..usize_of(self.end)
    }
}
#[derive(Clone, Copy, Debug)]
struct Declaration {
    holes: Block,
    plural: Option<u16>,
    capacity: u32,
}
#[derive(Clone, Copy, Debug)]
struct Presentation {
    plural: PluralRule,
    span_unit: SpanUnit,
    wall: WallFormat,
}
#[derive(Clone, Copy, Debug)]
struct Forms {
    one: Block,
    other: Block,
}
#[derive(Clone, Copy, Debug)]
enum PackedSegment {
    Text(Block),
    Hole { index: u16, kind: HoleKind },
}
/// Checked language data and the capacities shared across its languages.
#[derive(Clone, Debug)]
pub struct Phrasebook {
    ids: Box<[u64]>,
    declarations: Box<[Declaration]>,
    holes: Box<[HoleShape]>,
    languages: Box<[Presentation]>,
    // In sorted id order, with an entry for each language in its input order.
    forms: Box<[Forms]>,
    segments: Box<[PackedSegment]>,
    text: Box<[u8]>,
    limits: PhraseLimits,
}
/// A reference's name span in the saying, for the caller's binding table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReferenceSpan {
    pub start: u32,
    pub end: u32,
    pub number: u64,
}
/// Words and their reference positions, with no action tokens assigned here.
#[derive(PartialEq, Eq, Debug)]
pub struct Saying {
    pub text: Box<[u8]>,
    pub references: Box<[ReferenceSpan]>,
}

impl Phrasebook {
    /// Take bounded language data only after its whole shape has been checked.
    pub fn load(
        shapes: Box<[PhraseShape]>,
        languages: Box<[Language]>,
        limits: &PhraseLimits,
    ) -> Result<Phrasebook, Invalid> {
        if shapes.len() > usize_of(limits.phrases)
            || languages.is_empty()
            || languages.len() > usize::from(limits.languages)
        {
            return Err(Invalid::Limit);
        }
        // Only ids order declarations: duplicate ids are refused before their
        // holes or forms are checked.
        let order = declaration_order(&shapes)?;
        let count = u32::try_from(shapes.len()).expect("shapes fit their u32 limit");
        let mut ids = List::allocated(count);
        for position in &order {
            let shape = shapes.get(usize_of(*position)).expect("the declaration order names a shape");
            ids.push(shape.id.key()).expect("declared shapes fit their limit");
            if shape.holes.len() > usize::from(limits.holes) {
                return Err(Invalid::Limit);
            }
            for hole in &shape.holes {
                if hole.bytes > limits.hole_bytes {
                    return Err(Invalid::Limit);
                }
            }
            if let Some(index) = shape.plural {
                let hole = shape.holes.get(usize::from(index)).ok_or(Invalid::Holes { id: shape.id })?;
                if hole.kind != HoleKind::Number {
                    return Err(Invalid::Holes { id: shape.id });
                }
            }
        }
        let ids = ids.into_boxed();
        let mut segments = 0_u32;
        let mut text = 0_u32;
        let mut checked = List::allocated(u32::try_from(languages.len()).expect("languages fit their u16 limit"));
        for mut language in languages {
            if language.phrases.len() > usize_of(limits.phrases) {
                return Err(Invalid::Limit);
            }
            let aligned = declarations_match(&shapes, &language.phrases);
            if !aligned {
                language.phrases.sort_unstable();
                check_phrase_ids(&ids, &language.phrases)?;
            }
            let language = CheckedLanguage { language, aligned };
            for (index, position) in order.iter().enumerate() {
                let words = language.phrase(index, *position);
                let position = if aligned || ids.get(index) == Some(&words.id.key()) {
                    *position
                } else {
                    let Ok(index) = ids.binary_search(&words.id.key()) else {
                        return Err(Invalid::Unknown { id: words.id });
                    };
                    *order.get(index).expect("ids and positions have the same order")
                };
                let shape = shapes.get(usize_of(position)).expect("the declaration order names a shape");
                check_forms(shape, words)?;
                for form in &words.forms {
                    for segment in &form.segments {
                        segments = segments.checked_add(1).ok_or(Invalid::Overflow)?;
                        match segment {
                            Segment::Text(bytes) => {
                                text = text.checked_add(crate::tree::length(bytes)).ok_or(Invalid::Overflow)?;
                            }
                            Segment::Hole { .. } => {}
                        }
                    }
                }
            }
            checked.push(language).expect("one checked entry for each language");
        }
        if segments > limits.segments || text > limits.text_bytes {
            return Err(Invalid::Limit);
        }
        pack(ids, &shapes, &order, checked.as_slice(), segments, text, *limits)
    }
    /// The checked loading envelope, for a composing root to price its words.
    #[must_use]
    pub const fn limits(&self) -> &PhraseLimits {
        &self.limits
    }
    /// The longest bound of any loaded language's form for this phrase.
    #[must_use]
    pub fn capacity(&self, id: PhraseId) -> Option<u32> {
        let index = self.ids.binary_search(&id.key()).ok()?;
        let declared = self.declarations.get(index).expect("declarations have the id table's order");
        Some(declared.capacity)
    }
    /// Say typed facts in a selected loaded language, with measured bounded bytes.
    pub fn say(&self, language: u16, id: PhraseId, values: &[Hole]) -> Result<Saying, Invalid> {
        let Ok(index) = self.ids.binary_search(&id.key()) else {
            return Err(Invalid::Unknown { id });
        };
        let declared = self.declarations.get(index).expect("declarations have the id table's order");
        let holes = self.holes.get(declared.holes.bounds()).expect("declaration's packed holes");
        if values.len() != holes.len() {
            return Err(Invalid::Values { id });
        }
        for (declared, value) in holes.iter().zip(values) {
            if !value.has_kind(declared.kind) {
                return Err(Invalid::Values { id });
            }
            match value {
                Hole::Name(bytes) | Hole::Reference { name: bytes, .. } => {
                    if crate::tree::length(bytes) > declared.bytes {
                        return Err(Invalid::Values { id });
                    }
                }
                Hole::Number(_) | Hole::WideNumber(_) | Hole::Amount(_) | Hole::Span(_) | Hole::Wall(_) => {}
            }
        }
        let language = usize::from(language);
        let presentation = *self.languages.get(language).ok_or(Invalid::Language)?;
        let class = select_class(id, declared.plural, presentation.plural, values)?;
        let entry = index
            .checked_mul(self.languages.len())
            .expect("phrase's form row fits")
            .checked_add(language)
            .expect("language's form entry fits");
        let forms = self.forms.get(entry).expect("every phrase was packed for each language");
        let form = match class {
            PluralClass::One => forms.one,
            PluralClass::Other => forms.other,
        };
        let segments = self.segments.get(form.bounds()).expect("form's packed segments");
        let mut size = 0_u32;
        for segment in segments {
            let bytes = match segment {
                PackedSegment::Text(block) => block.end.checked_sub(block.start).expect("literal range is ordered"),
                PackedSegment::Hole { index, kind } => {
                    measure(values.get(usize::from(*index)).expect("hole was checked"), *kind, presentation)
                }
            };
            size = size.checked_add(bytes).ok_or(Invalid::Overflow)?;
        }
        assert!(size <= declared.capacity, "saying fits its loaded capacity");
        let mut writer = Writer::new(usize_of(size));
        let mut references = List::with_capacity(u32::try_from(values.len()).expect("hole count fits u32"));
        for segment in segments {
            match segment {
                PackedSegment::Text(block) => {
                    let bytes = self.text.get(block.bounds()).expect("segment's packed literal");
                    writer.put(bytes).expect("literal fits the measured saying");
                }
                PackedSegment::Hole { index, kind } => {
                    let value = values.get(usize::from(*index)).expect("hole was checked");
                    let start = u32::try_from(writer.written()).expect("saying size fits u32");
                    write(value, *kind, presentation, &mut writer);
                    match value {
                        Hole::Reference { number, .. } => {
                            let end = u32::try_from(writer.written()).expect("saying size fits u32");
                            references
                                .push(ReferenceSpan { start, end, number: *number })
                                .expect("references fit the declared holes");
                        }
                        Hole::Number(_)
                        | Hole::WideNumber(_)
                        | Hole::Amount(_)
                        | Hole::Span(_)
                        | Hole::Wall(_)
                        | Hole::Name(_) => {}
                    }
                }
            }
        }
        let text = writer.finish();
        Ok(Saying { text, references: references.into_boxed() })
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "the flat form table is allocated once at the checked phrase-language product, which can exceed u32"
)]
fn pack(
    ids: Box<[u64]>,
    shapes: &[PhraseShape],
    order: &[u32],
    languages: &[CheckedLanguage],
    segment_count: u32,
    text_bytes: u32,
    limits: PhraseLimits,
) -> Result<Phrasebook, Invalid> {
    use alloc::vec::Vec;

    let form_count = shapes.len().checked_mul(languages.len()).ok_or(Invalid::Overflow)?;
    if core::alloc::Layout::array::<Forms>(form_count).is_err() {
        return Err(Invalid::Overflow);
    }
    let mut forms = Vec::with_capacity(form_count);
    let mut declarations = List::allocated(u32::try_from(shapes.len()).expect("shapes fit their u32 limit"));
    let mut presentations = List::allocated(u32::try_from(languages.len()).expect("languages fit their u16 limit"));
    let mut segments = List::allocated(segment_count);
    let mut text = Writer::new(usize_of(text_bytes));
    let mut hole_count = 0_u32;
    for shape in shapes {
        let count = u32::try_from(shape.holes.len()).expect("holes fit their u16 limit");
        hole_count = hole_count.checked_add(count).expect("each declared hole has a checked segment");
    }
    let mut holes = List::allocated(hole_count);
    for checked in languages {
        let Language { plural, span_unit, wall, .. } = checked.language;
        let presentation = Presentation { plural, span_unit, wall };
        presentations.push(presentation).expect("one presentation per language");
    }
    for (index, position) in order.iter().enumerate() {
        let shape = shapes.get(usize_of(*position)).expect("the declaration order names a shape");
        let start = holes.len();
        for hole in &shape.holes {
            holes.push(*hole).expect("room for every declared hole");
        }
        let hole_block = Block { start, end: holes.len() };
        let mut capacity = 0;
        for language in languages {
            let phrase = language.phrase(index, *position);
            let mut ranges = Forms { one: Block::EMPTY, other: Block::EMPTY };
            for form in &phrase.forms {
                capacity = capacity.max(form_capacity(shape, &language.language, form)?);
                let block = pack_form(form, &mut segments, &mut text);
                match form.class {
                    PluralClass::One => ranges.one = block,
                    PluralClass::Other => ranges.other = block,
                }
            }
            forms.push(ranges);
        }
        let declared = Declaration { holes: hole_block, plural: shape.plural, capacity };
        declarations.push(declared).expect("one declaration per shape");
    }
    Ok(Phrasebook {
        ids,
        declarations: declarations.into_boxed(),
        holes: holes.into_boxed(),
        languages: presentations.into_boxed(),
        forms: forms.into_boxed_slice(),
        segments: segments.into_boxed(),
        text: text.finish(),
        limits,
    })
}

fn pack_form(form: &Form, segments: &mut List<PackedSegment>, text: &mut Writer) -> Block {
    let start = segments.len();
    for segment in &form.segments {
        let packed = match segment {
            Segment::Text(bytes) => {
                let start = u32::try_from(text.written()).expect("literal byte total was checked");
                text.put(bytes).expect("room for every checked literal");
                let end = u32::try_from(text.written()).expect("literal byte total was checked");
                PackedSegment::Text(Block { start, end })
            }
            Segment::Hole { index, kind } => PackedSegment::Hole { index: *index, kind: *kind },
        };
        segments.push(packed).expect("room for every checked segment");
    }
    Block { start, end: segments.len() }
}

fn select_class(id: PhraseId, plural: Option<u16>, rule: PluralRule, values: &[Hole]) -> Result<PluralClass, Invalid> {
    let Some(index) = plural else {
        return Ok(PluralClass::Other);
    };
    let count = match values.get(usize::from(index)).expect("plural index was checked") {
        Hole::Number(count) => *count,
        Hole::WideNumber(_)
        | Hole::Amount(_)
        | Hole::Span(_)
        | Hole::Wall(_)
        | Hole::Name(_)
        | Hole::Reference { .. } => return Err(Invalid::Values { id }),
    };
    match rule {
        PluralRule::English => {
            if count == 1 {
                Ok(PluralClass::One)
            } else {
                Ok(PluralClass::Other)
            }
        }
    }
}

#[expect(clippy::manual_find, reason = "step code uses bounded loops, not iterator closures")]
fn form(phrase: &Phrase, class: PluralClass) -> Option<&Form> {
    for form in &phrase.forms {
        if form.class == class {
            return Some(form);
        }
    }
    None
}
// Traverse a matching language in id order without moving any of its forms.
// A different source order requires its own sort.
#[derive(Debug)]
struct CheckedLanguage {
    language: Language,
    aligned: bool,
}
impl CheckedLanguage {
    fn phrase(&self, index: usize, position: u32) -> &Phrase {
        let source = if self.aligned { usize_of(position) } else { index };
        self.language.phrases.get(source).expect("every declaration has a phrase")
    }
}

#[expect(clippy::stable_sort_primitive, reason = "the stable sort merges ordered runs in phrase tables")]
fn declaration_order(shapes: &[PhraseShape]) -> Result<Box<[u32]>, Invalid> {
    let count = u32::try_from(shapes.len()).expect("shapes fit their u32 limit");
    let mut order = List::allocated(count);
    for (index, shape) in shapes.iter().enumerate() {
        let position = u32::try_from(index).expect("shape index fits its u32 limit");
        let id = u128::from(shape.id.key()).checked_shl(32).expect("phrase ids fit above the position");
        order.push(id | u128::from(position)).expect("one position per shape");
    }
    let mut order = order.into_boxed();
    order.sort();
    let mut previous = None;
    let mut positions = List::allocated(count);
    for entry in order {
        let id = entry.checked_shr(32).expect("the high bits hold the id");
        let position = u32::try_from(entry & u128::from(u32::MAX)).expect("the low bits hold the position");
        if previous == Some(id) {
            let shape = shapes.get(usize_of(position)).expect("source position was enumerated");
            return Err(Invalid::Duplicate { id: shape.id });
        }
        previous = Some(id);
        positions.push(position).expect("one position per shape");
    }
    Ok(positions.into_boxed())
}

fn declarations_match(shapes: &[PhraseShape], phrases: &[Phrase]) -> bool {
    if shapes.len() != phrases.len() {
        return false;
    }
    for (shape, phrase) in shapes.iter().zip(phrases) {
        if shape.id != phrase.id {
            return false;
        }
    }
    true
}

fn check_phrase_ids(ids: &[u64], phrases: &[Phrase]) -> Result<(), Invalid> {
    for pair in phrases.windows(2) {
        let earlier = pair.first().expect("window has two phrases");
        let later = pair.last().expect("window has two phrases");
        if earlier.id == later.id {
            return Err(Invalid::Duplicate { id: later.id });
        }
    }
    if phrases.len() != ids.len() {
        let count = u32::try_from(phrases.len()).expect("phrases fit their u32 limit");
        let mut supplied = List::allocated(count);
        for words in phrases {
            supplied.push(words.id.key()).expect("language phrases fit their limit");
        }
        for id in ids {
            if supplied.as_slice().binary_search(id).is_err() {
                return Err(Invalid::Missing { id: PhraseId::from_key(*id) });
            }
        }
        return Err(Invalid::Limit);
    }
    Ok(())
}
fn check_forms(shape: &PhraseShape, words: &Phrase) -> Result<(), Invalid> {
    let needed = if shape.plural.is_some() { 2 } else { 1 };
    if words.forms.len() != needed
        || form(words, PluralClass::Other).is_none()
        || (shape.plural.is_some() && form(words, PluralClass::One).is_none())
    {
        return Err(Invalid::Forms { id: shape.id });
    }
    for form in &words.forms {
        for segment in &form.segments {
            match segment {
                Segment::Text(_) => {}
                Segment::Hole { index, kind } => {
                    let hole = shape.holes.get(usize::from(*index)).ok_or(Invalid::Holes { id: shape.id })?;
                    if hole.kind != *kind {
                        return Err(Invalid::Holes { id: shape.id });
                    }
                }
            }
        }
        for (index, _hole) in shape.holes.iter().enumerate() {
            let mut seen = 0_u32;
            for segment in &form.segments {
                match segment {
                    Segment::Text(_) => {}
                    Segment::Hole { index: hole, .. } => {
                        if usize::from(*hole) == index {
                            seen = seen.checked_add(1).ok_or(Invalid::Overflow)?;
                        }
                    }
                }
            }
            if seen != 1 {
                return Err(Invalid::Holes { id: shape.id });
            }
        }
    }
    Ok(())
}
fn width(value: u64) -> u32 {
    crate::tree::length(Decimal::of(value).as_bytes())
}
fn form_capacity(shape: &PhraseShape, language: &Language, form: &Form) -> Result<u32, Invalid> {
    let mut capacity = 0_u32;
    for segment in &form.segments {
        let bytes = match segment {
            Segment::Text(bytes) => crate::tree::length(bytes),
            Segment::Hole { index, .. } => {
                let hole = shape.holes.get(usize::from(*index)).expect("hole was checked");
                match hole.kind {
                    HoleKind::Number => {
                        if shape.plural == Some(*index) && form.class == PluralClass::One {
                            1
                        } else {
                            20
                        }
                    }
                    HoleKind::WideNumber => WideDecimal::DIGITS,
                    HoleKind::Amount => 20,
                    HoleKind::Name | HoleKind::Reference => hole.bytes,
                    HoleKind::Span => {
                        width(u64::MAX.checked_div(language.span_unit.divisor()).expect("duration unit is nonzero"))
                    }
                    HoleKind::Date => 6,
                    HoleKind::Moment => 13,
                    HoleKind::Wall => match language.wall {
                        WallFormat::Nanos => 20,
                        WallFormat::Seconds => width(Wall::from_nanos(u64::MAX).as_secs()),
                        WallFormat::Clock => 5,
                    },
                }
            }
        };
        capacity = capacity.checked_add(bytes).ok_or(Invalid::Overflow)?;
    }
    Ok(capacity)
}
fn measure(hole: &Hole, kind: HoleKind, language: Presentation) -> u32 {
    match hole {
        Hole::Number(value) | Hole::Amount(value) => width(*value),
        Hole::WideNumber(value) => crate::tree::length(WideDecimal::of(*value).as_bytes()),
        Hole::Span(value) => {
            width(value.as_nanos().checked_div(language.span_unit.divisor()).expect("duration unit is nonzero"))
        }
        Hole::Wall(value) => match kind {
            HoleKind::Date => date_width(*value),
            HoleKind::Moment => date_width(*value).checked_add(7).expect("moment width fits"),
            HoleKind::Wall => match language.wall {
                WallFormat::Nanos => width(value.as_nanos()),
                WallFormat::Seconds => width(value.as_secs()),
                WallFormat::Clock => 5,
            },
            HoleKind::Number
            | HoleKind::WideNumber
            | HoleKind::Amount
            | HoleKind::Span
            | HoleKind::Name
            | HoleKind::Reference => {
                unreachable!("wall kind was checked")
            }
        },
        Hole::Name(bytes) | Hole::Reference { name: bytes, .. } => crate::tree::length(bytes),
    }
}
fn decimal(value: u64, writer: &mut Writer) {
    writer.put(Decimal::of(value).as_bytes()).expect("decimal fits the measured saying");
}
fn write(hole: &Hole, kind: HoleKind, language: Presentation, writer: &mut Writer) {
    match hole {
        Hole::Number(value) | Hole::Amount(value) => decimal(*value, writer),
        Hole::WideNumber(value) => {
            writer.put(WideDecimal::of(*value).as_bytes()).expect("wide decimal fits the measured saying");
        }
        Hole::Span(value) => decimal(
            value.as_nanos().checked_div(language.span_unit.divisor()).expect("duration unit is nonzero"),
            writer,
        ),
        Hole::Wall(value) => match kind {
            HoleKind::Date => date(*value, writer),
            HoleKind::Moment => {
                date(*value, writer);
                writer.put(b", ").expect("moment separator fits");
                clock(*value, writer);
            }
            HoleKind::Wall => match language.wall {
                WallFormat::Nanos => decimal(value.as_nanos(), writer),
                WallFormat::Seconds => decimal(value.as_secs(), writer),
                WallFormat::Clock => clock(*value, writer),
            },
            HoleKind::Number
            | HoleKind::WideNumber
            | HoleKind::Amount
            | HoleKind::Span
            | HoleKind::Name
            | HoleKind::Reference => {
                unreachable!("wall kind was checked")
            }
        },
        Hole::Name(bytes) | Hole::Reference { name: bytes, .. } => {
            writer.put(bytes).expect("name fits the measured saying");
        }
    }
}

fn clock(value: Wall, writer: &mut Writer) {
    let hours = value
        .as_secs()
        .checked_div(3600)
        .expect("hour divisor is nonzero")
        .checked_rem(24)
        .expect("day divisor is nonzero");
    let minutes = value
        .as_secs()
        .checked_div(60)
        .expect("minute divisor is nonzero")
        .checked_rem(60)
        .expect("hour divisor is nonzero");
    if hours < 10 {
        writer.put(b"0").expect("hour fits");
    }
    decimal(hours, writer);
    writer.put(b":").expect("separator fits");
    if minutes < 10 {
        writer.put(b"0").expect("minute fits");
    }
    decimal(minutes, writer);
}

fn civil_date(value: Wall) -> Option<(&'static [u8], u64)> {
    let date = crate::date::civil(value)?;
    Some((crate::date::month_name(date.month)?, u64::from(date.day)))
}
fn date_width(value: Wall) -> u32 {
    let (month, day) = civil_date(value).expect("Wall's civil date fits");
    crate::tree::length(month)
        .checked_add(1)
        .expect("month width fits")
        .checked_add(width(day))
        .expect("date width fits")
}
fn date(value: Wall, writer: &mut Writer) {
    let (month, day) = civil_date(value).expect("Wall's civil date fits");
    writer.put(month).expect("month fits the measured saying");
    writer.put(b" ").expect("date separator fits");
    decimal(day, writer);
}

/// Whether these limits are representable: every edge bound they size is finite
/// and every capacity they derive fits (programming-model.md, 6.3).
/// Checks room for two forms per phrase. Individual forms' byte capacities
/// are checked against their loaded data by [`Phrasebook::load`].
#[must_use]
pub fn valid(limits: &PhraseLimits) -> bool {
    limits.phrases.checked_mul(2).is_some()
}
