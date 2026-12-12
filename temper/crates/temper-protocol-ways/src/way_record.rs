//! The work's change and branch texts (temper/docs/design/protocol/way-reader.md, 1.1).
use crate::way_doing::{self, DOING_LINE_BYTES};
use crate::way_landing::{
    catch_up, freshness, into, landing_fields, lens, patterns, questions, require_landing_fields,
};
use crate::way_llm::{self, Later, Outer};
use crate::way_names::Place;
use crate::way_recipe::{gate_names, max_verdicts, priority};
use crate::way_share::{self, Source};
use crate::way_toml::{File, line, member};
use crate::{
    Approval, CatchUp, CharterScope, Combine, Fault, Freshness, GateCharter, GateFrom, Into, Questions,
    ResolvedLanding, Share, WayChange, WayGate, WayRule,
};
use alloc::boxed::Box;
use skein_lib::{Buffer, Decimal, List, Set, bytes};
use skein_toml::{Limits, Table, Value};

// A resolved rule may repeat all six defaults' sets, each with six patterns.
// Each pattern byte can occupy six bytes of escaped TOML (\u00XX).
const RULE_PATTERNS: u32 = 36;
const RULES: u32 = 8;
const GATES: u32 = 17; // Eight way recipes, eight defaults recipes, and the stock fallback.
// In addition to the landing/rules text, each role can write nine triples of
// bounded names (up to 384 escaped bytes per triple), plus their TOML keys.
const RECORD_BYTES: u32 = 232_000 + (1 + GATES) * DOING_LINE_BYTES;
const LIMITS: Limits = Limits { input_bytes: RECORD_BYTES, depth: 8, entries: 1536 };
const LANDING_LIMITS: Limits = Limits { input_bytes: 160_000, depth: 8, entries: 1024 };
const PATH: &[u8] = b"change";

/// Read the resolved text a change or branch landing keeps.
/// # Errors
/// The text is not a valid work record.
pub fn read_change(text: &[u8]) -> Result<WayChange, Box<[Fault]>> {
    let mut file = match File::open_bounded(text, false, &LIMITS) {
        Ok(file) => file,
        Err(faults) => return Err(faults.boxed(PATH)),
    };
    let parsed = extract(&mut file);
    if file.faults.count() == 0 {
        return Ok(parsed.expect("the record's required members were read"));
    }
    Err(file.faults.boxed(PATH))
}

fn extract(file: &mut File) -> Option<WayChange> {
    let root = file.doc.root();
    file.record_keys(
        root,
        &[
            b"into",
            b"questions",
            b"producer",
            b"handed",
            b"landing",
            b"gates",
            b"rules",
            b"priority",
            b"share",
            b"catch_up",
        ],
    );
    let into = if let Some(raw) = file.required(root, b"into", 0) { into(file, raw) } else { None };
    let questions = if let Some(raw) = file.required(root, b"questions", 0) { questions(file, raw) } else { None };
    let handed = file.boolean(root, b"handed").unwrap_or(false);
    if handed && into == Some(Into::Parent) {
        file.faults.add(file.at(root, b"into"), member(b"into", b"a handed change lands into `base`"));
    }
    let mut producer = None;
    let mut producer_recipe = None;
    let mut producer_llm = None;
    let mut producer_doing = None;
    if let Some(raw) = file.value(root, b"producer")
        && let Some(table) = file.table(raw, b"producer", b"a producer charter table")
    {
        if handed {
            file.faults.add(line(raw.line), member(b"producer", b"a handed change has no producer charter"));
        }
        producer_llm =
            way_llm::fields(file, table, Outer::Record(&[b"charter", b"scope", b"recipe", b"doing"]), Later::Procedure);
        if let Some(raw) = file.value(table, b"recipe") {
            producer_recipe = file.name(raw, b"recipe", b"a producer recipe name");
        }
        producer_doing = way_doing::field(file, table);
        producer = charter(file, table, line(raw.line));
    }
    let mut landing = None;
    if let Some(raw) = file.required(root, b"landing", 0)
        && let Some(table) = file.table(raw, b"landing", b"a resolved landing table")
    {
        file.keys(table, Place::Landing);
        landing = resolved_landing(file, table, line(raw.line));
    }
    let gates = if let Some(raw) = file.required(root, b"gates", 0) {
        read_gates(file, raw, producer.is_some() && !handed)
    } else {
        None
    };
    let mut rules = None;
    if let Some(raw) = file.required(root, b"rules", 0) {
        rules = read_rules(file, raw, gates.as_deref());
    }
    let priority = match file.value(root, b"priority") {
        Some(raw) => priority(file, raw),
        None => None,
    };
    let share = match file.value(root, b"share") {
        Some(raw) => way_share::read_share(file, raw, Source::Record),
        None => None,
    };
    let catch_up = match file.value(root, b"catch_up") {
        Some(raw) if handed || file.value(root, b"producer").is_some() => {
            file.bad(raw, b"catch_up", b"only a branch's landing has a catch-up policy");
            CatchUp::WhenNeeded
        }
        Some(raw) => catch_up(file, raw).unwrap_or(CatchUp::WhenNeeded),
        None => CatchUp::WhenNeeded,
    };
    let gates = gates?;
    let rules = rules?;
    check_path_only(file, root, &rules);
    Some(WayChange {
        into: into?,
        questions: questions?,
        producer,
        producer_recipe,
        producer_llm,
        producer_doing,
        handed,
        landing: landing?,
        gates,
        rules,
        priority,
        share,
        catch_up,
    })
}

fn resolved_landing(file: &mut File, table: Table, at: u32) -> Option<ResolvedLanding> {
    require_landing_fields(file, table, at);
    let parsed = landing_fields(file, table);
    Some(ResolvedLanding { ci: parsed.ci?, up_to_date: parsed.up_to_date?, approvals: parsed.approvals? })
}

fn charter(file: &mut File, table: Table, at: u32) -> Option<GateCharter> {
    let name = if let Some(raw) = file.required(table, b"charter", at) {
        file.name(raw, b"charter", b"a charter name")
    } else {
        None
    };
    let scope = if let Some(raw) = file.required(table, b"scope", at) {
        match file.string(raw) {
            Some(b"project") => Some(CharterScope::Project),
            Some(b"deployment") => Some(CharterScope::Deployment),
            Some(b"composed") => Some(CharterScope::Composed),
            Some(_) | None => {
                file.bad(raw, b"scope", b"`project`, `deployment` or `composed`");
                None
            }
        }
    } else {
        None
    };
    Some(GateCharter { name: name?, scope: scope? })
}

fn read_gates(file: &mut File, raw: Value, produced: bool) -> Option<Box<[WayGate]>> {
    let array = file.bounded(raw, b"gates", b"an array of at most 17 gates", 0, GATES, true)?;
    let mut gates = List::with_capacity(file.elements(array).end);
    let mut way = Set::with_capacity(GATES);
    let mut defaults = Set::with_capacity(GATES);
    for index in file.elements(array) {
        let raw = file.element(array, index);
        let Some(gate) = gate(file, raw, produced) else { continue };
        let names = match gate.from {
            GateFrom::Way => &mut way,
            GateFrom::Defaults => &mut defaults,
        };
        if !names.insert(gate.name.clone()).expect("a slot per gate") {
            file.bad(raw, b"gates", b"a gate name may appear only once for each `from`");
        }
        gates.push(gate).expect("a slot per gate");
    }
    Some(gates.into_boxed())
}

fn gate(file: &mut File, raw: Value, produced: bool) -> Option<WayGate> {
    let table = file.table(raw, b"gates", b"a resolved gate table")?;
    let llm = way_llm::fields(
        file,
        table,
        Outer::Record(&[
            b"from",
            b"name",
            b"charter",
            b"scope",
            b"path_only",
            b"advisory",
            b"freshness",
            b"lens",
            b"max_verdicts",
            b"doing",
        ]),
        Later::Procedure,
    );
    let at = line(raw.line);
    let from = if let Some(raw) = file.required(table, b"from", at) {
        match file.string(raw) {
            Some(b"way") => Some(GateFrom::Way),
            Some(b"defaults") => Some(GateFrom::Defaults),
            Some(_) | None => {
                file.bad(raw, b"from", b"`way` or `defaults`");
                None
            }
        }
    } else {
        None
    };
    let name = if let Some(raw) = file.required(table, b"name", at) {
        file.name(raw, b"name", b"a gate recipe name")
    } else {
        None
    };
    let charter = charter(file, table, at);
    let path_only = file.boolean(table, b"path_only").unwrap_or(false);
    let advisory = file.boolean(table, b"advisory").unwrap_or(false);
    // Work without a written freshness counts only its exact head.
    let mut freshness_value = Freshness::Exact;
    if let Some(raw) = file.value(table, b"freshness")
        && let Some(found) = freshness(file, raw)
    {
        freshness_value = found;
    }
    let mut lens_text = None;
    if let Some(raw) = file.value(table, b"lens") {
        lens_text = lens(file, raw);
    }
    let from = from?;
    let name = name?;
    if from == GateFrom::Way && file.value(table, b"path_only").is_some() {
        let why = bytes::concat(&[b"`path_only` is only for a defaults gate: `", &name, b"`"]);
        file.faults.add(file.at(table, b"path_only"), why);
    }
    let mut limit = None;
    if let Some(raw) = file.value(table, b"max_verdicts") {
        limit = max_verdicts(file, raw);
        if !produced || from != GateFrom::Way || advisory {
            file.bad(raw, b"max_verdicts", b"only for a blocking review from the way on an agent-produced change");
        }
    }
    Some(WayGate {
        from,
        name,
        charter: charter?,
        path_only,
        advisory,
        freshness: freshness_value,
        lens: lens_text,
        max_verdicts: limit,
        llm,
        doing: way_doing::field(file, table),
    })
}

fn read_rules(file: &mut File, raw: Value, gates: Option<&[WayGate]>) -> Option<Box<[WayRule]>> {
    let array = file.bounded(raw, b"rules", b"an array of at most 8 resolved rules", 0, RULES, true)?;
    let mut rules = List::with_capacity(file.elements(array).end);
    for index in file.elements(array) {
        let raw = file.element(array, index);
        if let Some(rule) = rule(file, raw, gates) {
            rules.push(rule).expect("a slot per rule");
        }
    }
    Some(rules.into_boxed())
}

fn rule(file: &mut File, raw: Value, all: Option<&[WayGate]>) -> Option<WayRule> {
    let table = file.table(raw, b"rules", b"a resolved rule table")?;
    file.record_keys(table, &[b"patterns", b"ci", b"up_to_date", b"gates", b"approvals", b"unless_only"]);
    let at = line(raw.line);
    let patterns = if let Some(raw) = file.required(table, b"patterns", at) {
        patterns(file, raw, RULE_PATTERNS, b"an array of 1 to 36 path patterns")
    } else {
        None
    };
    let landing = resolved_landing(file, table, at);
    let gates = if let Some(raw) = file.required(table, b"gates", at) { gate_names(file, raw, b"gates") } else { None };
    if let Some(all) = all
        && let Some(gates) = &gates
    {
        for name in gates {
            if !has_default_gate(all, name) {
                let why = bytes::concat(&[b"`gates` names `", name, b"`, which is no resolved default gate"]);
                file.faults.add(file.name_line(table, b"gates", name), why);
            }
        }
    }
    let unless_only = file.boolean(table, b"unless_only").unwrap_or(false);
    let landing = landing?;
    Some(WayRule {
        patterns: patterns?,
        unless_only,
        ci: landing.ci,
        up_to_date: landing.up_to_date,
        approvals: landing.approvals,
        gates: gates?,
    })
}

fn check_path_only(file: &mut File, root: Table, rules: &[WayRule]) {
    let Some(gates) = file.array_at(root, b"gates", true) else { return };
    'gates: for index in file.elements(gates) {
        let raw = file.element(gates, index);
        let Some(table) = crate::way_toml::as_table(raw) else { continue };
        let Some(from) = file.value(table, b"from") else { continue };
        if file.value(table, b"path_only").is_none() || file.string(from) != Some(b"defaults") {
            continue;
        }
        let Some(raw) = file.value(table, b"name") else { continue };
        let Some(name) = file.string(raw) else { continue };
        for rule in rules {
            for gate in &rule.gates {
                if gate.as_ref() == name {
                    continue 'gates;
                }
            }
        }
        let why = bytes::concat(&[b"`path_only` gate `", name, b"` is not named by any rule"]);
        file.faults.add(file.at(table, b"path_only"), why);
    }
}

fn has_default_gate(gates: &[WayGate], name: &[u8]) -> bool {
    for gate in gates {
        if gate.from == GateFrom::Defaults && gate.name.as_ref() == name {
            return true;
        }
    }
    false
}

/// Write the work's fully resolved landing, including its ordered gates and rules.
#[must_use]
pub fn write_change(change: &WayChange) -> Box<[u8]> {
    let mut text = Text::new(RECORD_BYTES);
    let into: &[u8] = match change.into {
        Into::Parent => b"parent",
        Into::Base => b"base",
    };
    text.quoted(b"into", into);
    let questions: &[u8] = match change.questions {
        Questions::Up => b"up",
        Questions::None => b"none",
    };
    text.quoted(b"questions", questions);
    if let Some(priority) = change.priority {
        text.whole(b"priority", u64::from(priority));
    }
    if change.catch_up == CatchUp::AfterEachLanding && change.producer.is_none() && !change.handed {
        text.quoted(b"catch_up", b"after-each-landing");
    }
    if change.gates.is_empty() {
        text.put(b"gates = []\n");
    }
    if change.rules.is_empty() {
        text.put(b"rules = []\n");
    }
    if change.handed {
        text.put(b"handed = true\n");
    } else if let Some(producer) = &change.producer {
        text.put(b"\n[producer]\n");
        text.charter(producer);
        if let Some(recipe) = &change.producer_recipe {
            text.quoted(b"recipe", recipe);
        }
        if let Some(word) = &change.producer_doing {
            text.quoted(b"doing", word);
        }
        if let Some(llm) = &change.producer_llm {
            way_llm::write_fields(&mut text, llm, b"\n[[producer.sub_agents]]\n");
        }
    }
    text.put(b"\n[landing]\n");
    text.landing(change.landing.ci, change.landing.up_to_date, &change.landing.approvals);
    for gate in &change.gates {
        text.put(b"\n[[gates]]\n");
        let from: &[u8] = match gate.from {
            GateFrom::Way => b"way",
            GateFrom::Defaults => b"defaults",
        };
        text.quoted(b"from", from);
        text.quoted(b"name", &gate.name);
        text.charter(&gate.charter);
        if gate.path_only {
            text.put(b"path_only = true\n");
        }
        if gate.advisory {
            text.put(b"advisory = true\n");
        }
        text.quoted(b"freshness", freshness_text(gate.freshness));
        if let Some(lens) = &gate.lens {
            text.quoted(b"lens", lens);
        }
        if let Some(limit) = gate.max_verdicts {
            text.whole(b"max_verdicts", u64::from(limit));
        }
        if let Some(word) = &gate.doing {
            text.quoted(b"doing", word);
        }
        if let Some(llm) = &gate.llm {
            way_llm::write_fields(&mut text, llm, b"\n[[gates.sub_agents]]\n");
        }
    }
    for rule in &change.rules {
        text.put(b"\n[[rules]]\n");
        text.strings(b"patterns", &rule.patterns);
        if rule.unless_only {
            text.put(b"unless_only = true\n");
        }
        text.landing(rule.ci, rule.up_to_date, &rule.approvals);
        text.strings(b"gates", &rule.gates);
    }
    if let Some(share) = &change.share {
        text.share(share);
    }
    text.finish()
}

/// Read the work's retained landing overrides, keeping omitted members distinct from empty ones.
/// # Errors
/// A malformed landing text does not describe a work's values.
pub fn read_landing(text: &[u8]) -> Result<crate::Landing, Box<[Fault]>> {
    const WORK: &[u8] = b"landing";
    let mut file = match File::open_bounded(text, false, &LANDING_LIMITS) {
        Ok(file) => file,
        Err(faults) => return Err(faults.boxed(WORK)),
    };
    let root = file.doc.root();
    file.record_keys(root, &[WORK]);
    let parsed = match file.required(root, WORK, 0) {
        Some(raw) => crate::way_landing::landing(&mut file, raw, WORK),
        None => None,
    };
    if file.faults.count() != 0 {
        return Err(file.faults.boxed(WORK));
    }
    Ok(parsed.expect("a landing table with no fault"))
}

/// Write the work's own landing overrides, preserving omitted members.
#[must_use]
pub fn write_landing(landing: &crate::Landing) -> Box<[u8]> {
    let mut text = Text::new(512);
    text.put(b"[landing]\n");
    if let Some(ci) = landing.ci {
        text.put(if ci { b"ci = true\n" } else { b"ci = false\n" });
    }
    if let Some(up_to_date) = landing.up_to_date {
        text.put(if up_to_date { b"up_to_date = true\n" } else { b"up_to_date = false\n" });
    }
    if let Some(approvals) = &landing.approvals {
        text.approvals(approvals);
    }
    text.finish()
}

fn freshness_text(freshness: Freshness) -> &'static [u8] {
    match freshness {
        Freshness::Exact => b"exact",
        Freshness::Clean => b"clean",
    }
}

pub(crate) struct Text {
    buffer: Buffer,
}

impl Text {
    pub(crate) fn new(capacity: u32) -> Self {
        Self { buffer: Buffer::with_capacity(capacity) }
    }

    pub(crate) fn put(&mut self, value: &[u8]) {
        self.buffer.put(value).expect("the values of a work text fit its bound");
    }

    pub(crate) fn quoted(&mut self, key: &[u8], value: &[u8]) {
        self.put(key);
        self.put(b" = ");
        self.string(value);
        self.put(b"\n");
    }

    fn string(&mut self, value: &[u8]) {
        self.put(b"\"");
        for &byte in value {
            match byte {
                b'"' => self.put(b"\\\""),
                b'\\' => self.put(b"\\\\"),
                0..=31 | 127 => {
                    self.put(&[b'\\', b'u', b'0', b'0', bytes::hex_digit(byte >> 4), bytes::hex_digit(byte & 15)]);
                }
                _ => self.put(&[byte]),
            }
        }
        self.put(b"\"");
    }

    pub(crate) fn strings(&mut self, key: &[u8], values: &[Box<[u8]>]) {
        self.put(key);
        self.put(b" = [");
        for (index, value) in values.iter().enumerate() {
            if index != 0 {
                self.put(b", ");
            }
            self.string(value);
        }
        self.put(b"]\n");
    }

    fn whole(&mut self, key: &[u8], value: u64) {
        self.put(key);
        self.put(b" = ");
        self.put(Decimal::of(value).as_bytes());
        self.put(b"\n");
    }

    fn share(&mut self, share: &Share) {
        self.put(b"\n[share]\n");
        if share.alone {
            self.put(b"alone = true\n");
        }
        if let Some(with) = &share.with {
            self.strings(b"with", with);
        }
        if let Some(at_most) = share.at_most {
            self.whole(b"at_most", u64::from(at_most));
        }
        if let Some(combine) = share.combine {
            let name: &[u8] = match combine {
                Combine::Merge => b"merge",
                Combine::Squash => b"squash",
            };
            self.quoted(b"combine", name);
        }
    }

    fn charter(&mut self, charter: &GateCharter) {
        self.quoted(b"charter", &charter.name);
        let scope: &[u8] = match charter.scope {
            CharterScope::Project => b"project",
            CharterScope::Deployment => b"deployment",
            CharterScope::Composed => b"composed",
        };
        self.quoted(b"scope", scope);
    }

    fn landing(&mut self, ci: bool, up_to_date: bool, approvals: &[Approval]) {
        self.put(if ci { b"ci = true\n" } else { b"ci = false\n" });
        self.put(if up_to_date { b"up_to_date = true\n" } else { b"up_to_date = false\n" });
        self.approvals(approvals);
    }

    fn approvals(&mut self, approvals: &[Approval]) {
        self.put(b"approvals = [");
        for (index, approval) in approvals.iter().enumerate() {
            if index != 0 {
                self.put(b", ");
            }
            self.put(b"{ role = ");
            self.put(Decimal::of(u64::from(approval.role)).as_bytes());
            self.put(b", people = ");
            self.put(Decimal::of(u64::from(approval.people)).as_bytes());
            self.put(b", freshness = \"");
            self.put(freshness_text(approval.freshness));
            self.put(b"\" }");
        }
        self.put(b"]\n");
    }

    pub(crate) fn finish(&self) -> Box<[u8]> {
        self.buffer.to_boxed()
    }
}
