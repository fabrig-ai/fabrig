//! One standing role's file (temper/docs/design/protocol/role-file.md, 2 and 5).
use crate::{FILE_BYTES, Fault, Name, ROLES};
use alloc::boxed::Box;
use jig_domain_contract::{ops::Cadence, recipes::is_name};
use skein_lib::{Decimal, List, Map, bytes, usize_of};
use skein_toml::{Document, Entry, ValueKind};
use temper_protocol_ways::judgement::{
    GRANT_VALUES_LIMIT, GRANT_WAYS_LIMIT, line, name_words, open_toml, read_role_grant,
};
use temper_protocol_ways::{
    CadenceFault, Grant, HEARS_LIMIT, HeardTopic, ReadGrant, read_amount, read_cadence, read_heard_topic, write_grant,
    write_hears,
};

pub(crate) mod checks;

/// The file's role, before links and the deployment's budget ceiling are checked.
#[derive(Debug)]
pub struct RoleFile {
    pub name: Name,
    pub charter: Name,
    pub spec: Box<[u8]>,
    /// Spend units per period.
    pub budget: u64,
    /// None leaves the cadence to the role's template.
    pub cadence: Option<Cadence>,
    pub grant: Option<Grant>,
    pub hears: Box<[HeardTopic]>,
    pub lines: RoleLines,
    pub warnings: Box<[Fault]>,
}

/// One-based lines of the role's top-level keys; zero means absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoleLines {
    pub format: u32,
    pub charter: u32,
    pub brief: u32,
    pub budget: u32,
    pub cadence: u32,
    pub hears: u32,
    pub ways: u32,
    pub may_set: u32,
    pub may_tighten: u32,
}

impl RoleLines {
    const ABSENT: Self =
        Self { format: 0, charter: 0, brief: 0, budget: 0, cadence: 0, hears: 0, ways: 0, may_set: 0, may_tighten: 0 };
}

/// Read the role whose file has the given stem.
/// # Errors
/// Refuses a bad stem, form, format or value, with its path and source line.
pub fn read_role_file(name: &[u8], bytes: &[u8]) -> Result<RoleFile, Box<[Fault]>> {
    let path = bytes::concat(&[ROLES, b"/", name, b".toml"]);
    if !is_name(name) {
        return Err(Box::new([Fault { path, line: 0, why: name_words(name) }]));
    }
    let doc = open_toml(&path, bytes)?;
    let mut reader = Reader { doc, faults: Faults::new() };
    let lines = reader.lines();
    let charter = reader.charter();
    let brief = reader.brief();
    let budget = reader.budget();
    let cadence = reader.cadence();
    let hears = reader.hears(lines.hears);
    let grant = reader.grant(&lines);
    if !reader.faults.0.is_empty() {
        return Err(reader.faults.finish(&path));
    }
    let ReadGrant { grant, mut warnings } = grant;
    for warning in &mut warnings {
        warning.path = bytes::copy_of(&path);
    }
    Ok(RoleFile {
        name: bytes::copy_of(name),
        charter: charter.expect("a missing charter is a fault"),
        spec: spec(&brief.expect("a missing brief is a fault"), grant.as_ref(), &hears),
        budget: budget.expect("a missing budget is a fault"),
        cadence,
        grant,
        hears,
        lines,
        warnings,
    })
}

struct Reader {
    doc: Document,
    faults: Faults,
}

impl Reader {
    fn lines(&mut self) -> RoleLines {
        let root = self.doc.root();
        let mut lines = RoleLines::ABSENT;
        for index in 0..self.doc.table_len(root).expect("the root is a table") {
            let entry = self.doc.entry(root, index).expect("the entry is in the table");
            let key = self.doc.text(entry.key).expect("the key belongs to the document");
            let at = line(entry.line);
            let slot = match key {
                b"format" => &mut lines.format,
                b"charter" => &mut lines.charter,
                b"brief" => &mut lines.brief,
                b"budget" => &mut lines.budget,
                b"cadence" => &mut lines.cadence,
                b"hears" => &mut lines.hears,
                b"ways" => &mut lines.ways,
                b"may_set" => &mut lines.may_set,
                b"may_tighten" => &mut lines.may_tighten,
                _ => {
                    let more: &[u8] = if key == b"person" {
                        b": a role's person is the project's owner with the lowest number"
                    } else {
                        b""
                    };
                    self.faults.add(at, bytes::concat(&[b"unknown key `", key, b"`", more]));
                    continue;
                }
            };
            *slot = at;
        }
        lines
    }

    fn entry(&self, key: &[u8]) -> Option<Entry> {
        self.doc.get(self.doc.root(), key)
    }

    fn required(&mut self, key: &[u8], why: &[u8]) -> Option<Entry> {
        let entry = self.entry(key);
        if entry.is_none() {
            self.faults.add(1, bytes::concat(&[b"no `", key, b"`: ", why]));
        }
        entry
    }

    fn charter(&mut self) -> Option<Name> {
        let entry = self.required(b"charter", b"name a charter of .temper/charters/")?;
        if let ValueKind::String(text) = entry.value.kind
            && let Some(name) = self.doc.text(text)
            && is_name(name)
        {
            return Some(bytes::copy_of(name));
        }
        self.faults.field(
            line(entry.line),
            b"charter",
            b"a name of 1 to 32 lowercase letters, digits and `-`, from a letter",
        );
        None
    }

    fn brief(&mut self) -> Option<Box<[u8]>> {
        let entry = self.required(b"brief", b"write the role's brief")?;
        if let ValueKind::String(text) = entry.value.kind
            && let Some(brief) = self.doc.text(text)
            && !brief.is_empty()
            && brief.len() <= usize_of(FILE_BYTES)
        {
            let brief = bytes::copy_of(brief);
            self.brief_lines(&brief, line(entry.line));
            return Some(brief);
        }
        self.faults.field(line(entry.line), b"brief", b"1 to 65,536 bytes of UTF-8 text");
        None
    }

    fn brief_lines(&mut self, mut brief: &[u8], at: u32) {
        for index in 1..=brief.len() {
            for (prefix, why) in [
                (b"Ways:".as_slice(), b" is a grant's `Ways:`; name the ways in `ways`".as_slice()),
                (b"May set:", b" is a grant's `May set:`; name the values in `may_set`"),
                (b"May tighten:", b" is a grant's `May tighten:`; name the values in `may_tighten`"),
                (b"Hears:", b" is a topic's `Hears:`; name the topics in `hears`"),
            ] {
                if brief.starts_with(prefix) {
                    let n = Decimal::of(u64::try_from(index).expect("bounded brief lines"));
                    self.faults.add(at, bytes::concat(&[b"`brief`: its line ", n.as_bytes(), why]));
                }
            }
            let Some(end) = bytes::find(brief, b"\n") else { break };
            brief = brief.get(end.saturating_add(1)..).expect("after a newline in the brief");
        }
    }

    fn budget(&mut self) -> Option<u64> {
        let entry = self.required(b"budget", b"name a budget per period")?;
        if let ValueKind::String(text) = entry.value.kind
            && let Some(amount) = self.doc.text(text)
            && let Some(budget) = read_amount(amount)
        {
            if budget > 0 {
                return Some(budget);
            }
            self.faults.field(line(entry.line), b"budget", b"an amount above 0");
        } else {
            self.faults.field(
                line(entry.line),
                b"budget",
                b"an amount with at most two decimals, as \"130\" or \"1.25\"",
            );
        }
        None
    }

    fn cadence(&mut self) -> Option<Cadence> {
        let entry = self.entry(b"cadence")?;
        let parsed = if let ValueKind::String(text) = entry.value.kind {
            read_cadence(self.doc.text(text).expect("text in the document"), false)
        } else {
            Err(CadenceFault::Form)
        };
        let why: &[u8] = match parsed {
            Ok(cadence) => return Some(cadence),
            Err(CadenceFault::Form) => b"a string TIME/PERIOD, as \"2026-12-14T06:00Z/7d\"",
            Err(CadenceFault::Time) => b"TIME is a UTC minute, as 2026-12-14T06:00Z",
            Err(CadenceFault::Period) => b"PERIOD is a whole number then `h` or `d`, from 1 hour to 366 days",
        };
        self.faults.field(line(entry.line), b"cadence", why);
        None
    }

    fn array(&mut self, key: &[u8], max: u32, why: &[u8]) -> Option<Box<[Name]>> {
        let entry = self.entry(key)?;
        if let ValueKind::Array(array) = entry.value.kind {
            let count = self.doc.array_len(array).expect("the array is in the document");
            if count <= max {
                let mut values = List::with_capacity(count);
                for index in 0..count {
                    let element = self.doc.element(array, index).expect("an index in the array");
                    let ValueKind::String(text) = element.kind else {
                        self.faults.field(line(entry.line), key, why);
                        return None;
                    };
                    let text = self.doc.text(text).expect("the string is in the document");
                    values.push(bytes::copy_of(text)).expect("the array's items fit");
                }
                return Some(values.into_boxed());
            }
        }
        self.faults.field(line(entry.line), key, why);
        None
    }

    fn hears(&mut self, at: u32) -> Box<[HeardTopic]> {
        let Some(names) = self.array(b"hears", HEARS_LIMIT, b"an array of at most 4 topic strings") else {
            return Box::default();
        };
        let mut topics: List<HeardTopic> = List::with_capacity(HEARS_LIMIT);
        for name in &names {
            match read_heard_topic(name) {
                Ok(topic) => {
                    let mut duplicate = false;
                    for heard in &topics {
                        duplicate |= heard.same_topic(&topic);
                    }
                    if duplicate {
                        self.faults.add(at, bytes::concat(&[b"`hears` names `", name, b"` twice"]));
                    } else {
                        topics.push(topic).expect("checked topic count");
                    }
                }
                Err(why) => self.faults.field(at, b"hears", why),
            }
        }
        topics.into_boxed()
    }

    fn grant(&mut self, lines: &RoleLines) -> ReadGrant {
        let ways = self.array(b"ways", GRANT_WAYS_LIMIT, b"an array of 1 to 16 way names");
        let set = self.array(b"may_set", GRANT_VALUES_LIMIT, b"an array of 1 to 8 value names");
        let tighten = self.array(b"may_tighten", GRANT_VALUES_LIMIT, b"an array of 1 to 8 value names");
        let empty = ReadGrant { grant: None, warnings: Box::default() };
        // Do not turn a malformed `ways` into a missing `ways`.
        if lines.ways != 0 && ways.is_none() {
            return empty;
        }
        match read_role_grant(
            at(ways.as_deref(), lines.ways),
            at(set.as_deref(), lines.may_set),
            at(tighten.as_deref(), lines.may_tighten),
        ) {
            Ok(grant) => grant,
            Err(faults) => {
                for fault in faults {
                    self.faults.add(fault.line, fault.why);
                }
                empty
            }
        }
    }
}

struct Faults(Map<(u32, u32), Box<[u8]>>);

impl Faults {
    fn new() -> Self {
        // Local faults take file bytes (grant values can contribute two faults each).
        Self(Map::with_capacity(FILE_BYTES.saturating_mul(2)))
    }

    fn field(&mut self, at: u32, key: &[u8], why: &[u8]) {
        self.add(at, bytes::concat(&[b"`", key, b"`: ", why]));
    }

    fn add(&mut self, at: u32, why: Box<[u8]>) {
        let _prior = self.0.insert((at, self.0.len()), why).expect("the file bounds its faults");
    }

    fn finish(self, path: &[u8]) -> Box<[Fault]> {
        let mut faults = List::with_capacity(self.0.len());
        for ((line, _), why) in &self.0 {
            faults.push(Fault { path: path.into(), line: *line, why: why.clone() }).expect("faults counted");
        }
        faults.into_boxed()
    }
}

fn at(names: Option<&[Name]>, line: u32) -> Option<(&[Name], u32)> {
    Some((names?, line))
}

fn spec(mut brief: &[u8], grant: Option<&Grant>, hears: &[HeardTopic]) -> Box<[u8]> {
    for _ in 0..brief.len() {
        let Some(trimmed) = brief.strip_suffix(b"\n") else { break };
        brief = trimmed;
    }
    if grant.is_none() && hears.is_empty() {
        return bytes::copy_of(brief);
    }
    let grant = if let Some(grant) = grant { write_grant(grant) } else { Box::default() };
    bytes::concat(&[brief, b"\n\n", &grant, &write_hears(hears)])
}
