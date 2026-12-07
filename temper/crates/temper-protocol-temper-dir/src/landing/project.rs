//! Landing figures and defaults (temper/docs/design/protocol/landing-file.md, 4).
use super::{LandingLines, Reader, TOML_INTEGER_MAX};
use skein_toml::{Entry, Table};
use temper_engine_domain_forge_vocabulary::settings::{
    COPY_IDLE_SECONDS, Flakes, GATE_TIMEOUT_MS, LandingWait, LandingWay, ProjectLanding, REPAIR_ATTEMPTS,
    REPAIR_DEADLINE_MS, REPAIR_GOALS, RepairSettings,
};
use temper_protocol_ways::judgement::{as_table, line};

const FIELD_NAMES: &[&[u8]] = &[
    b"by",
    b"batch",
    b"landing_attempts",
    b"sign_off",
    b"flakes",
    b"gate_retries",
    b"gate_timeout_ms",
    b"tier_retries",
    b"verification_bound_ms",
    b"wait",
    b"repairs",
    b"copy_idle_ask_seconds",
];
const FORBIDDEN: &[super::Forbidden] = &[
    (b"combine", b"`combine` is .temper/ways.toml's, in its [defaults]"),
    (
        b"hook_timeout_max_seconds",
        b"`hook_timeout_max_seconds`: moved to the deployment's limit forge.hook_timeout_max_ms (temper-limits)",
    ),
    (
        b"live_copies_per_person",
        b"`live_copies_per_person`: moved to the deployment's limit forge.live_copies_per_person (temper-limits)",
    ),
    (b"temper_dir_sign_off", b"`temper_dir_sign_off` is `sign_off` here"),
];

impl Reader {
    pub(super) fn project(&mut self, root: Table) -> (ProjectLanding, LandingLines) {
        let mut landing = ProjectLanding::default();
        let Some(entry) = self.doc.get(root, b"landing") else { return (landing, LandingLines::ABSENT) };
        let Some(table) = as_table(entry.value) else {
            self.faults.field(line(entry.line), b"landing", b"a table");
            return (landing, LandingLines::ABSENT);
        };
        self.keys(table, FIELD_NAMES, FORBIDDEN);
        if let Some(entry) = self.doc.get(table, b"by") {
            match self.text(entry.value) {
                Some(b"queue") => landing.by = LandingWay::Queue,
                Some(b"turn") => landing.by = LandingWay::Turn,
                Some(_) | None => self.faults.field(line(entry.line), b"by", b"\"queue\" or \"turn\""),
            }
        }
        if let Some(n) = self.whole(self.doc.get(table, b"batch"), b"batch", 1, u64::from(u16::MAX)) {
            landing.batch = u16::try_from(n).expect("whole within u16");
        }
        landing.landing_attempts = self.short(table, b"landing_attempts", 1).unwrap_or(landing.landing_attempts);
        landing.temper_dir_sign_off =
            self.boolean(self.doc.get(table, b"sign_off"), b"sign_off").unwrap_or(landing.temper_dir_sign_off);
        landing.flakes = self.flakes(self.doc.get(table, b"flakes"));
        landing.gate_retries = self.short(table, b"gate_retries", 0).unwrap_or(landing.gate_retries);
        landing.gate_timeout_ms = self
            .whole(
                self.doc.get(table, b"gate_timeout_ms"),
                b"gate_timeout_ms",
                *GATE_TIMEOUT_MS.start(),
                *GATE_TIMEOUT_MS.end(),
            )
            .unwrap_or(landing.gate_timeout_ms);
        landing.tier_retries = self.short(table, b"tier_retries", 0).unwrap_or(landing.tier_retries);
        landing.verification_bound_ms = self
            .whole(self.doc.get(table, b"verification_bound_ms"), b"verification_bound_ms", 0, TOML_INTEGER_MAX)
            .unwrap_or(landing.verification_bound_ms);
        if let Some(entry) = self.doc.get(table, b"wait") {
            match self.text(entry.value) {
                Some(b"cleared") => landing.wait = LandingWait::Cleared,
                Some(b"landed") => landing.wait = LandingWait::Landed,
                Some(_) | None => self.faults.field(line(entry.line), b"wait", b"\"cleared\" or \"landed\""),
            }
        }
        landing.repairs = self.repairs(self.doc.get(table, b"repairs"));
        if let Some(n) = self.whole(
            self.doc.get(table, b"copy_idle_ask_seconds"),
            b"copy_idle_ask_seconds",
            u64::from(*COPY_IDLE_SECONDS.start()),
            u64::from(*COPY_IDLE_SECONDS.end()),
        ) {
            landing.copy_idle_ask_seconds = u32::try_from(n).expect("whole within u32");
        }
        let lines = LandingLines {
            batch: self.key_line(table, b"batch"),
            flakes: self.key_line(table, b"flakes"),
            repairs: self.key_line(table, b"repairs"),
        };
        (landing, lines)
    }

    fn short(&mut self, table: Table, key: &[u8], least: u8) -> Option<u8> {
        let n = self.whole(self.doc.get(table, key), key, u64::from(least), u64::from(u8::MAX))?;
        Some(u8::try_from(n).expect("whole within u8"))
    }

    fn flakes(&mut self, entry: Option<Entry>) -> Option<Flakes> {
        let entry = entry?;
        if self.text(entry.value) == Some(b"none") {
            return Some(Flakes::Never);
        }
        let at = line(entry.line);
        let table = self.inline(entry.value, at, b"flakes", b"\"none\" or an inline table { rerun = N }")?;
        self.keys(table, &[b"rerun"], &[]);
        let rerun = self.required(table, b"rerun", b"flakes", at);
        let n = self.whole(rerun, b"rerun", 0, u64::from(u32::MAX))?;
        Some(Flakes::Rerun(u32::try_from(n).expect("whole within u32")))
    }

    fn repairs(&mut self, entry: Option<Entry>) -> Option<RepairSettings> {
        let entry = entry?;
        let table = self.inline(entry.value, line(entry.line), b"repairs", b"an inline table")?;
        self.keys(table, &[b"repair_goals", b"repair_attempts", b"repair_deadline_ms"], &[]);
        let goals = self.whole(
            self.doc.get(table, b"repair_goals"),
            b"repair_goals",
            u64::from(*REPAIR_GOALS.start()),
            u64::from(*REPAIR_GOALS.end()),
        );
        let attempts = self.whole(
            self.doc.get(table, b"repair_attempts"),
            b"repair_attempts",
            u64::from(*REPAIR_ATTEMPTS.start()),
            u64::from(*REPAIR_ATTEMPTS.end()),
        );
        let deadline = self.whole(
            self.doc.get(table, b"repair_deadline_ms"),
            b"repair_deadline_ms",
            *REPAIR_DEADLINE_MS.start(),
            *REPAIR_DEADLINE_MS.end(),
        );
        Some(RepairSettings {
            goals: u8::try_from(goals.unwrap_or(2)).expect("repair goals within u8"),
            attempts: u8::try_from(attempts.unwrap_or(2)).expect("repair attempts within u8"),
            deadline_ms: deadline.unwrap_or(86_400_000),
        })
    }
}
