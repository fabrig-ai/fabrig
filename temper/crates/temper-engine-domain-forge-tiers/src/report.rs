//! Report bytes to failing test ids (temper/docs/design/domain/after-landing-runs.md, sections 1 and 3).
//!
//! This boundary reads the two report encodings; the connector top owns
//! artifact retrieval and run conclusions.
use crate::{Failures, Format, Limits, ManyTests, Outcome, TestId, Unreadable};
use alloc::boxed::Box;
use skein_lib::{List, Stack, Writer, bytes};

/// Reads a report, sorting and deduplicating its bounded failing ids.
pub fn report(format: Format, file: &[u8], limits: &Limits) -> Result<Failures, Unreadable> {
    Ok(keys(read(format, file, *limits, KeyForm::Tier)?, limits.failing_tests))
}

/// What a whole report says about one requested test.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum TestObservation {
    NotListed,
    Skipped,
    Passed,
    Failed,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Enumeration {
    /// In the same order as the requested ids. On a cut, absence is not evidence.
    pub tests: Box<[TestObservation]>,
    pub complete: bool,
}

/// Read only the requested tests from a `JUnit` report. A lines report or an
/// unreadable `JUnit` document has no enumeration.
#[must_use]
pub fn enumerate(format: Format, file: &[u8], cut: bool, wanted: Box<[TestId]>) -> Option<Enumeration> {
    observations(format, file, cut, wanted, false)
}

/// A proof requires evidence that tests ran, not just that cases were listed.
#[must_use]
pub fn enumerate_for_proof(format: Format, file: &[u8], cut: bool, wanted: Box<[TestId]>) -> Option<Enumeration> {
    observations(format, file, cut, wanted, true)
}

fn observations(format: Format, file: &[u8], cut: bool, wanted: Box<[TestId]>, proof: bool) -> Option<Enumeration> {
    if format == Format::Lines {
        return None;
    }
    let mut limit = 0;
    let mut tests = List::with_capacity(u32::try_from(wanted.len()).ok()?);
    for id in &wanted {
        limit = limit.max(u32::try_from(id.len()).ok()?);
        tests.push(TestObservation::NotListed).expect("one observation per id");
    }
    let mut enumeration = Wanted { ids: wanted, tests, ran: false, proof };
    let (_, suite) = junit_read(
        file,
        Limits { failing_tests: 0, test_id_bytes: limit },
        KeyForm::Tier,
        true,
        cut,
        None,
        Some(&mut enumeration),
    )
    .ok()?;
    if !suite || (proof && !enumeration.ran) {
        return None;
    }
    Some(Enumeration { tests: enumeration.tests.into_boxed(), complete: !cut })
}

struct Wanted {
    ids: Box<[TestId]>,
    tests: List<TestObservation>,
    ran: bool,
    proof: bool,
}

fn enumerated(wanted: &mut Wanted, case: &Case) {
    wanted.ran |= !case.skipped;
    let outcome = if case.failed && !(case.skipped && wanted.proof) {
        TestObservation::Failed
    } else if case.skipped {
        TestObservation::Skipped
    } else {
        TestObservation::Passed
    };
    let Some(test) = &case.id else { return };
    for (id, observed) in wanted.ids.iter().zip(wanted.tests.iter_mut()) {
        if *id == test.key {
            *observed = (*observed).max(outcome);
        }
    }
}

/// The names a whole tier report keeps without changing its many judgement.
#[must_use]
pub fn many_tests(format: Format, file: &[u8], limits: &Limits, cut: bool) -> Option<ManyTests> {
    let mut names = ManyNames { tests: List::with_capacity(limits.failing_tests), more: 0 };
    match format {
        Format::Lines => {
            let mut from = 0_usize;
            for (at, byte) in file.iter().enumerate() {
                if *byte == b'\n' {
                    many_line(&mut names, file.get(from..at).expect("line within file"), *limits);
                    from = at.checked_add(1).expect("position within file");
                }
            }
            if !cut {
                many_line(&mut names, file.get(from..).expect("last line within file"), *limits);
            }
        }
        Format::Junit => {
            if junit_read(file, *limits, KeyForm::Tier, true, cut, Some(&mut names), None).is_err() {
                if !cut {
                    return None;
                }
                names.tests.clear();
                names.more = 0;
            }
        }
    }
    if names.more == 0 && !cut {
        return None;
    }
    let mut tests = List::with_capacity(limits.failing_tests);
    for test in names.tests.into_boxed() {
        tests.push(test.id).expect("bounded names");
    }
    Some(ManyTests { tests: tests.into_boxed(), more: names.more, cut })
}

#[derive(Debug)]
struct CountedTest {
    id: TestId,
    listings: u32,
}
struct ManyNames {
    tests: List<CountedTest>,
    more: u32,
}
fn many_line(names: &mut ManyNames, line: &[u8], limits: Limits) {
    let id = line.strip_suffix(b"\r").unwrap_or(line);
    if !id.is_empty() {
        let id = if id.len() > index(limits.test_id_bytes) { None } else { Some(Box::from(id)) };
        many_insert(names, id);
    }
}
fn many_insert(names: &mut ManyNames, id: Option<TestId>) {
    let Some(id) = id else {
        names.more = names.more.saturating_add(1);
        return;
    };
    for old in names.tests.iter_mut() {
        if old.id == id {
            old.listings = old.listings.saturating_add(1);
            return;
        }
    }
    let mut next = CountedTest { id, listings: 1 };
    for old in names.tests.iter_mut() {
        if next.id < old.id {
            core::mem::swap(old, &mut next);
        }
    }
    if let Err(dropped) = names.tests.push(next) {
        names.more = names.more.saturating_add(dropped.listings);
    }
}

fn keys(failures: NamedFailures, capacity: u32) -> Failures {
    match failures {
        NamedFailures::Many => Failures::Many,
        NamedFailures::Tests(tests) => {
            let mut ids = List::with_capacity(capacity);
            for test in tests {
                ids.push(test.key).expect("bounded tests");
            }
            Failures::Tests(ids.into_boxed())
        }
    }
}

/// A failed test's repair key and unjoined name (domain/forge/change/repairs.md).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NamedTest {
    pub key: TestId,
    pub name: TestId,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NamedFailures {
    Many,
    Tests(Box<[NamedTest]>),
}

/// Reads repair keys without losing the case name used by the fuzzy prefix.
pub fn named_report(format: Format, file: &[u8], limits: &Limits) -> Result<NamedFailures, Unreadable> {
    read(format, file, *limits, KeyForm::Repair)
}

#[derive(Clone, Copy)]
enum KeyForm {
    Tier,
    Repair,
}
fn read(format: Format, file: &[u8], limits: Limits, form: KeyForm) -> Result<NamedFailures, Unreadable> {
    match format {
        Format::Lines => Ok(lines(file, limits)),
        Format::Junit => junit_cases(file, limits, form, true),
    }
}

/// A gate's failed cases only, safe to send as a selection
/// (temper/docs/design/domain/landing-search-by-test.md, 2).
#[must_use]
pub fn selection(format: Format, file: &[u8], limits: &Limits) -> Option<Failures> {
    let failures = keys(
        match format {
            Format::Lines => lines(file, *limits),
            Format::Junit => junit_cases(file, *limits, KeyForm::Tier, false).ok()?,
        },
        limits.failing_tests,
    );
    match &failures {
        Failures::Many => Some(failures),
        Failures::Tests(tests) => {
            if tests.is_empty() {
                return None;
            }
            for test in tests {
                if !selection_id(test) {
                    return Some(Failures::Many);
                }
            }
            Some(failures)
        }
    }
}

#[expect(clippy::disallowed_methods, reason = "this report boundary validates ids before a gate can send them as text")]
fn selection_id(test: &[u8]) -> bool {
    if core::str::from_utf8(test).is_err() {
        return false;
    }
    for byte in test {
        if *byte < 32 || *byte == 127 {
            return false;
        }
    }
    true
}

/// A failed run without a readable, nonempty report is a runner fault.
#[must_use]
pub fn failed(report: Option<Result<Failures, Unreadable>>) -> Outcome {
    match report {
        None | Some(Err(Unreadable)) => Outcome::Fault,
        Some(Ok(Failures::Many)) => Outcome::Failed(Failures::Many),
        Some(Ok(Failures::Tests(tests))) => {
            if tests.is_empty() {
                Outcome::Fault
            } else {
                Outcome::Failed(Failures::Tests(tests))
            }
        }
    }
}

fn lines(file: &[u8], limits: Limits) -> NamedFailures {
    let mut failures = NamedFailures::Tests(Box::new([]));
    let mut from = 0_usize;
    for (at, byte) in file.iter().enumerate() {
        if *byte == b'\n' {
            line(&mut failures, file.get(from..at).expect("line lies within file"), limits);
            from = at.checked_add(1).expect("position within file");
        }
    }
    line(&mut failures, file.get(from..).expect("last line lies within file"), limits);
    failures
}

fn line(failures: &mut NamedFailures, line: &[u8], limits: Limits) {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    if !line.is_empty() {
        if line.len() > index(limits.test_id_bytes) {
            *failures = NamedFailures::Many;
        } else {
            let name = last_word(line);
            insert(failures, NamedTest { key: Box::from(line), name: Box::from(name) }, limits);
        }
    }
}

fn index(value: u32) -> usize {
    skein_lib::usize_of(value)
}

fn insert(failures: &mut NamedFailures, test: NamedTest, limits: Limits) {
    let tests = match failures {
        NamedFailures::Many => return,
        NamedFailures::Tests(tests) => tests,
    };
    for old in tests.iter() {
        if old.key == test.key {
            return;
        }
    }
    if tests.len() >= index(limits.failing_tests) {
        *failures = NamedFailures::Many;
        return;
    }
    let capacity = u32::try_from(tests.len()).expect("bounded ids").checked_add(1).expect("room for an id");
    let mut ordered = List::with_capacity(capacity);
    let mut new = Some(test);
    for old in tests.iter() {
        if let Some(test) = &new
            && test.key < old.key
        {
            let test = new.take().expect("new id is pending");
            ordered.push(test).expect("one new id fits");
        }
        ordered.push(old.clone()).expect("old ids fit");
    }
    if let Some(test) = new {
        ordered.push(test).expect("one new id fits");
    }
    *tests = ordered.into_boxed();
}

#[derive(Debug)]
struct Case {
    // None is an id past the byte bound, remembered only if the case fails.
    id: Option<NamedTest>,
    failed: bool,
    skipped: bool,
}

fn junit_cases(file: &[u8], limits: Limits, form: KeyForm, errors: bool) -> Result<NamedFailures, Unreadable> {
    let (failures, _) = junit_read(file, limits, form, errors, false, None, None)?;
    Ok(failures)
}

#[expect(clippy::manual_map, reason = "step code matches optional case ids without closures")]
fn junit_read(
    file: &[u8],
    limits: Limits,
    form: KeyForm,
    errors: bool,
    cut: bool,
    mut names: Option<&mut ManyNames>,
    mut wanted: Option<&mut Wanted>,
) -> Result<(NamedFailures, bool), Unreadable> {
    let mut failures = NamedFailures::Tests(Box::new([]));
    // The artifact bounds the nesting; the stack grows only as tags arrive.
    let Ok(capacity) = u32::try_from(file.len()) else { return Err(Unreadable) };
    let mut elements = Stack::with_capacity(capacity);
    let mut suite = false;
    let mut case: Option<Case> = None;
    let mut from = 0_usize;
    for (at, byte) in file.iter().enumerate() {
        if at < from {
            continue;
        }
        if *byte != b'<' {
            if elements.is_empty() && !space(*byte) {
                return Err(Unreadable);
            }
            continue;
        }
        let rest = file.get(at..).expect("tag starts within file");
        let special = if rest.starts_with(b"<!--") {
            Some(b"-->".as_slice())
        } else if rest.starts_with(b"<![CDATA[") {
            Some(b"]]>".as_slice())
        } else if rest.starts_with(b"<?") {
            Some(b"?>".as_slice())
        } else {
            None
        };
        if let Some(end) = special {
            let Some(position) = bytes::find(rest, end) else {
                if cut {
                    break;
                }
                return Err(Unreadable);
            };
            from = at.checked_add(position).ok_or(Unreadable)?.checked_add(end.len()).ok_or(Unreadable)?;
            continue;
        }
        let Some(end) = tag_end(rest)? else {
            if cut {
                break;
            }
            return Err(Unreadable);
        };
        from = at.checked_add(end).ok_or(Unreadable)?.checked_add(1).ok_or(Unreadable)?;
        let tag = rest.get(1..end).ok_or(Unreadable)?;
        let closing = tag.starts_with(b"/");
        let tag = tag.strip_prefix(b"/").unwrap_or(tag);
        let self_closing = tag.ends_with(b"/");
        let tag = tag.strip_suffix(b"/").unwrap_or(tag);
        let name_end = word_end(tag);
        let name = tag.get(..name_end).ok_or(Unreadable)?;
        let attributes = tag.get(name_end..).ok_or(Unreadable)?;
        if name.is_empty() {
            return Err(Unreadable);
        }
        element(&mut elements, name, attributes, closing, self_closing, &mut suite)?;
        if name == b"testcase" {
            if closing {
                let ended = case.take().ok_or(Unreadable)?;
                if let Some(wanted) = &mut wanted {
                    enumerated(wanted, &ended);
                }
                if ended.failed && wanted.is_none() {
                    if let Some(names) = &mut names {
                        let id = match &ended.id {
                            Some(test) => Some(test.key.clone()),
                            None => None,
                        };
                        many_insert(names, id);
                    }
                    match ended.id {
                        Some(id) => insert(&mut failures, id, limits),
                        None => failures = NamedFailures::Many,
                    }
                }
            } else {
                if case.is_some() {
                    return Err(Unreadable);
                }
                let name = attribute(attributes, Attribute::Name)?.ok_or(Unreadable)?;
                let class = attribute(attributes, Attribute::Class)?.unwrap_or(b"");
                let id = case_id(name, class, limits.test_id_bytes, form)?;
                let opened = Case { id, failed: false, skipped: false };
                if self_closing {
                    if let Some(wanted) = &mut wanted {
                        enumerated(wanted, &opened);
                    }
                } else {
                    case = Some(opened);
                }
            }
        } else if !closing && let Some(case) = &mut case {
            case.failed |= name == b"failure" || (errors && name == b"error");
            case.skipped |= name == b"skipped";
        }
    }
    if !cut && (!suite || !elements.is_empty() || case.is_some()) {
        return Err(Unreadable);
    }
    Ok((failures, suite))
}

fn element(
    elements: &mut Stack<Box<[u8]>>,
    name: &[u8],
    attributes: &[u8],
    closing: bool,
    self_closing: bool,
    suite: &mut bool,
) -> Result<(), Unreadable> {
    if closing {
        if self_closing || !trim(attributes).is_empty() {
            return Err(Unreadable);
        }
        let opened = elements.pop().ok_or(Unreadable)?;
        if opened.as_ref() != name {
            return Err(Unreadable);
        }
    } else {
        if elements.is_empty() {
            if *suite || (name != b"testsuites" && name != b"testsuite") {
                return Err(Unreadable);
            }
            *suite = true;
        }
        if !self_closing && elements.push(Box::from(name)).is_err() {
            return Err(Unreadable);
        }
    }
    Ok(())
}

// Quotes may contain '>'; '<' in a tag is never a terminator.
fn tag_end(tag: &[u8]) -> Result<Option<usize>, Unreadable> {
    let mut quote = None;
    for (at, byte) in tag.iter().enumerate().skip(1) {
        match quote {
            Some(open) => {
                if *byte == open {
                    quote = None;
                }
            }
            None => match byte {
                b'\'' | b'"' => quote = Some(*byte),
                b'>' => return Ok(Some(at)),
                b'<' => return Err(Unreadable),
                _ => {}
            },
        }
    }
    Ok(None)
}

fn space(byte: u8) -> bool {
    byte == b' ' || byte == b'\t' || byte == b'\r' || byte == b'\n'
}

fn word_end(bytes: &[u8]) -> usize {
    for (at, byte) in bytes.iter().enumerate() {
        if space(*byte) || *byte == b'=' {
            return at;
        }
    }
    bytes.len()
}

fn trim(bytes: &[u8]) -> &[u8] {
    for (at, byte) in bytes.iter().enumerate() {
        if !space(*byte) {
            return bytes.get(at..).expect("within attributes");
        }
    }
    b""
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Attribute {
    Name,
    Class,
}

fn attribute(attributes: &[u8], wanted: Attribute) -> Result<Option<&[u8]>, Unreadable> {
    let wanted = match wanted {
        Attribute::Name => b"name".as_slice(),
        Attribute::Class => b"classname".as_slice(),
    };
    let mut rest = attributes;
    let mut found = None;
    // Each iteration consumes at least one byte; malformed attributes refuse.
    for _ in 0..attributes.len() {
        rest = trim(rest);
        if rest.is_empty() {
            break;
        }
        let end = word_end(rest);
        if end == 0 {
            return Err(Unreadable);
        }
        let key = rest.get(..end).ok_or(Unreadable)?;
        rest = trim(rest.get(end..).ok_or(Unreadable)?);
        rest = trim(rest.strip_prefix(b"=").ok_or(Unreadable)?);
        let (&quote, value) = rest.split_first().ok_or(Unreadable)?;
        if quote != b'\'' && quote != b'"' {
            return Err(Unreadable);
        }
        let end = bytes::find(value, &[quote]).ok_or(Unreadable)?;
        let attr = value.get(..end).ok_or(Unreadable)?;
        if key == wanted {
            found = Some(attr);
        }
        rest = value.get(end.checked_add(1).ok_or(Unreadable)?..).ok_or(Unreadable)?;
        if let Some(byte) = rest.first()
            && !space(*byte)
        {
            return Err(Unreadable);
        }
    }
    Ok(found)
}

fn last_word(line: &[u8]) -> &[u8] {
    let mut end = line.len();
    for (at, byte) in line.iter().enumerate().rev() {
        if byte.is_ascii_whitespace() {
            let from = at.checked_add(1).expect("within line");
            if from < end {
                return line.get(from..end).expect("last word");
            }
            end = at;
        }
    }
    line.get(..end).expect("last word")
}

fn case_id(name: &[u8], class: &[u8], limit: u32, form: KeyForm) -> Result<Option<NamedTest>, Unreadable> {
    let Some(name) = decode(name, limit)? else { return Ok(None) };
    let Some(class) = decode(class, limit)? else { return Ok(None) };
    let (prefix, separator) = match form {
        KeyForm::Tier => (b"".as_slice(), b".".as_slice()),
        KeyForm::Repair => (b"test ".as_slice(), b" ".as_slice()),
    };
    let class_length = if class.is_empty() { 0 } else { class.len().checked_add(separator.len()).ok_or(Unreadable)? };
    let Some(length) = prefix.len().checked_add(class_length) else { return Ok(None) };
    let Some(length) = length.checked_add(name.len()) else { return Ok(None) };
    if length > index(limit) {
        return Ok(None);
    }
    let mut id = Writer::new(length);
    id.put(prefix).expect("key's prefix");
    if !class.is_empty() {
        id.put(&class).expect("key's class");
        id.put(separator).expect("key's separator");
    }
    id.put(&name).expect("key's name");
    Ok(Some(NamedTest { key: id.finish(), name }))
}

fn decode(raw: &[u8], limit: u32) -> Result<Option<TestId>, Unreadable> {
    let capacity = raw.len().min(index(limit));
    let mut decoded = List::with_capacity(u32::try_from(capacity).expect("capacity bounded by u32"));
    let mut oversized = false;
    let mut from = 0_usize;
    for (at, byte) in raw.iter().enumerate() {
        if at < from {
            continue;
        }
        if *byte != b'&' {
            if decoded.push(*byte).is_err() {
                oversized = true;
            }
            continue;
        }
        let rest = raw.get(at.checked_add(1).ok_or(Unreadable)?..).ok_or(Unreadable)?;
        let end = bytes::find(rest, b";").ok_or(Unreadable)?;
        let entity = rest.get(..end).ok_or(Unreadable)?;
        let character = entity_char(entity).ok_or(Unreadable)?;
        let mut buffer = [0_u8; 4];
        let utf8 = character.encode_utf8(&mut buffer);
        for byte in utf8.as_bytes() {
            if decoded.push(*byte).is_err() {
                oversized = true;
            }
        }
        from = at.checked_add(end).ok_or(Unreadable)?.checked_add(2).ok_or(Unreadable)?;
    }
    if oversized { Ok(None) } else { Ok(Some(decoded.into_boxed())) }
}

fn entity_char(entity: &[u8]) -> Option<char> {
    match entity {
        b"amp" => Some('&'),
        b"lt" => Some('<'),
        b"gt" => Some('>'),
        b"quot" => Some('"'),
        b"apos" => Some('\''),
        _ => {
            let numeric = entity.strip_prefix(b"#")?;
            let (digits, base) = match numeric.strip_prefix(b"x") {
                Some(hex) => (hex, 16_u32),
                None => (numeric, 10_u32),
            };
            if digits.is_empty() {
                return None;
            }
            let mut value = 0_u32;
            for byte in digits {
                let digit = char::from(*byte).to_digit(base)?;
                value = value.checked_mul(base)?.checked_add(digit)?;
            }
            // XML 1.0 character references exclude NUL and surrogate codepoints.
            if value != 9
                && value != 10
                && value != 13
                && !(0x20..=0xD7FF).contains(&value)
                && !(0xE000..=0xFFFD).contains(&value)
                && !(0x0001_0000..=0x0010_FFFF).contains(&value)
            {
                return None;
            }
            char::from_u32(value)
        }
    }
}
