//! Rules by branch (temper/docs/design/protocol/landing-file.md, 3).
use super::{FileRule, Reader};
use alloc::boxed::Box;
use skein_lib::{List, bytes};
use skein_toml::{Entry, Table, Value, ValueKind};
use temper_engine_domain_forge_vocabulary::{
    GateLast, GatePattern, JudgeFreshness,
    settings::{LandingRule, Refusal, RuleApproval, RuleGate, rule_checks},
};
use temper_protocol_ways::judgement::{as_table, line};

const RULE: &[u8] = b"[[rules]]";
const PATTERN: &[u8] = b"pattern";
const GATES: &[u8] = b"gates";
const APPROVALS: &[u8] = b"approvals";
const INLINE_ARRAY: &[u8] = b"an array of inline tables";

impl Reader {
    pub(super) fn rules(&mut self, root: Table) -> Box<[FileRule]> {
        let Some(entry) = self.doc.get(root, b"rules") else { return Box::default() };
        let array = match entry.value.kind {
            ValueKind::Array(array) | ValueKind::ArrayOfTables(array) => array,
            ValueKind::Table(_)
            | ValueKind::String(_)
            | ValueKind::Boolean(_)
            | ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::DateTime { .. } => {
                self.faults.field(line(entry.line), b"rules", b"an array of tables");
                return Box::default();
            }
        };
        let count = self.len(array);
        if count == 0 {
            self.faults.field(line(entry.line), b"rules", b"at least one rule; leave it out for the stock's rules");
        }
        let mut rules = List::with_capacity(count);
        for index in 0..count {
            if let Some(rule) = self.rule(self.element(array, index)) {
                rules.push(rule).expect("one slot per rule");
            }
        }
        rules.into_boxed()
    }

    fn rule(&mut self, value: Value) -> Option<FileRule> {
        let at = line(value.line);
        let Some(table) = as_table(value) else {
            self.faults.field(at, b"rules", b"an array of tables");
            return None;
        };
        self.keys(table, &[PATTERN, b"enforce", b"ci", b"up_to_date", b"pull_request", GATES, APPROVALS, b"sets"], &[]);
        if let Some(sets) = self.doc.get(table, b"sets") {
            self.faults.field(line(sets.line), b"sets", &Refusal::RuleSets.words());
        }
        let pattern = self.required(table, PATTERN, RULE, at);
        let pattern = self.pattern(pattern);
        let enforce = self.required(table, b"enforce", RULE, at);
        let enforce = self.boolean(enforce, b"enforce");
        let pull_request = match self.doc.get(table, b"pull_request") {
            Some(entry) => self.boolean(Some(entry), b"pull_request"),
            None => Some(true),
        };
        let ci = self.required(table, b"ci", RULE, at);
        let ci = self.rule_wait(ci, b"ci", pull_request, rule_checks::CI_WITHOUT_PULL_REQUEST);
        let up_to_date = self.required(table, b"up_to_date", RULE, at);
        let up_to_date =
            self.rule_wait(up_to_date, b"up_to_date", pull_request, rule_checks::UPDATE_WITHOUT_PULL_REQUEST);
        let gates = self.gates(table);
        let approvals = self.approvals(table);
        Some(FileRule {
            line: at,
            rule: LandingRule {
                pattern: pattern?,
                enforce: enforce?,
                ci: ci?,
                up_to_date: up_to_date?,
                gates,
                approvals,
                sets: Box::default(),
                pull_request: pull_request?,
            },
        })
    }

    fn rule_wait(&mut self, entry: Option<Entry>, key: &[u8], pull_request: Option<bool>, why: &[u8]) -> Option<bool> {
        let entry = entry?;
        let wait = self.boolean(Some(entry), key)?;
        if wait && pull_request == Some(false) {
            self.faults.field(line(entry.line), key, why);
        }
        Some(wait)
    }

    fn pattern(&mut self, entry: Option<Entry>) -> Option<GatePattern> {
        let entry = entry?;
        let at = line(entry.line);
        let table = self.inline(entry.value, at, PATTERN, b"an inline table")?;
        self.keys(table, &[b"segments", b"last", b"value"], &[]);
        let segments = self.required(table, b"segments", PATTERN, at);
        let segments = self.segments(segments);
        let last = self.required(table, b"last", PATTERN, at);
        let exact = self.exact(last);
        let value = self.required(table, b"value", PATTERN, at);
        let value = self.pattern_value(value);
        let value = value?;
        let last = if exact? { GateLast::Exact(value) } else { GateLast::Open(value) };
        Some(GatePattern { segments: segments?, last })
    }

    fn segments(&mut self, entry: Option<Entry>) -> Option<Box<[Box<[u8]>]>> {
        let why = b"an array of texts";
        let array = self.array(entry?, b"segments", why)?;
        let count = self.len(array);
        let mut segments = List::with_capacity(count);
        for index in 0..count {
            let value = self.element(array, index);
            if let Some(text) = self.text(value) {
                segments.push(bytes::copy_of(text)).expect("one slot per segment");
            } else {
                self.faults.field(line(value.line), b"segments", why);
            }
        }
        Some(segments.into_boxed())
    }

    fn exact(&mut self, entry: Option<Entry>) -> Option<bool> {
        let entry = entry?;
        match self.text(entry.value) {
            Some(b"exact") => Some(true),
            Some(b"open") => Some(false),
            Some(_) | None => {
                self.faults.field(line(entry.line), b"last", b"\"exact\" or \"open\"");
                None
            }
        }
    }

    fn pattern_value(&mut self, entry: Option<Entry>) -> Option<Box<[u8]>> {
        let entry = entry?;
        if let Some(text) = self.text(entry.value) {
            return Some(bytes::copy_of(text));
        }
        self.faults.field(line(entry.line), b"value", b"text");
        None
    }

    fn gates(&mut self, table: Table) -> Box<[RuleGate]> {
        let Some(entry) = self.doc.get(table, GATES) else { return Box::default() };
        let Some(array) = self.array(entry, GATES, INLINE_ARRAY) else { return Box::default() };
        let count = self.len(array);
        let mut gates = List::with_capacity(count);
        for index in 0..count {
            if let Some(gate) = self.gate(self.element(array, index)) {
                gates.push(gate).expect("one slot per gate");
            }
        }
        gates.into_boxed()
    }

    fn gate(&mut self, value: Value) -> Option<RuleGate> {
        let at = line(value.line);
        let table = self.inline(value, at, GATES, INLINE_ARRAY)?;
        self.keys(table, &[b"number", b"blocking", b"freshness"], &[]);
        let number = self.required(table, b"number", GATES, at);
        let number = self.u32(number, b"number");
        let blocking = self.required(table, b"blocking", GATES, at);
        let blocking = self.boolean(blocking, b"blocking");
        let freshness = self.freshness(table, GATES, at);
        Some(RuleGate { number: number?, blocking: blocking?, freshness: freshness? })
    }

    fn approvals(&mut self, table: Table) -> Box<[RuleApproval]> {
        let Some(entry) = self.doc.get(table, APPROVALS) else { return Box::default() };
        let Some(array) = self.array(entry, APPROVALS, INLINE_ARRAY) else { return Box::default() };
        let count = self.len(array);
        let mut approvals = List::with_capacity(count);
        for index in 0..count {
            if let Some(approval) = self.approval(self.element(array, index)) {
                approvals.push(approval).expect("one slot per approval");
            }
        }
        approvals.into_boxed()
    }

    fn approval(&mut self, value: Value) -> Option<RuleApproval> {
        let at = line(value.line);
        let table = self.inline(value, at, APPROVALS, INLINE_ARRAY)?;
        self.keys(table, &[b"role", b"people", b"freshness"], &[]);
        let role = self.required(table, b"role", APPROVALS, at);
        let role = self.u32(role, b"role");
        let people = self.required(table, b"people", APPROVALS, at);
        let people = self.u32(people, b"people");
        let freshness = self.freshness(table, APPROVALS, at);
        Some(RuleApproval { role: role?, people: people?, freshness: freshness? })
    }

    fn u32(&mut self, entry: Option<Entry>, key: &[u8]) -> Option<u32> {
        let n = self.whole(entry, key, 0, u64::from(u32::MAX))?;
        Some(u32::try_from(n).expect("whole within u32"))
    }

    fn freshness(&mut self, table: Table, header: &[u8], at: u32) -> Option<JudgeFreshness> {
        let entry = self.required(table, b"freshness", header, at)?;
        match self.text(entry.value) {
            Some(b"exact") => Some(JudgeFreshness::Exact),
            Some(b"clean") => Some(JudgeFreshness::Clean),
            Some(_) | None => {
                self.faults.field(line(entry.line), b"freshness", b"\"exact\" or \"clean\"");
                None
            }
        }
    }
}
