//! A charter's brief room, by its host part's costs
//! (temper/docs/design/domain/agent/room.md, 4).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

use alloc::boxed::Box;
use jig_domain_core::settings::charter_room::{DeclarationOverride, wake_models};
use jig_domain_core::tasks::Reasons;
use jig_domain_core::{Charter, ToolFamilies};
use skein_lib::{Decimal, Writer};

mod admission;
pub use admission::{check_configured, engine_refusal, engine_terms, engine_words};
mod settings;
pub use settings::{
    LimitChange, ModelLimits, RUN_BYTES_SETTING, carried_charter, journal_run_bytes, next_start_refusal,
    preview_refusal, settings_refusal,
};
#[cfg(test)]
mod tests;
mod wake;
use wake::Joined;
pub use wake::{Measure, WAKES, Wake, WakeRoom, whole_room};

/// A run's least brief room (temper/docs/design/domain/agent/tools.md).
pub const BRIEF_ROOM: u64 = 2_048;

/// One cost in smith's three measures (domain/agent/room.md, 4.4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Cost {
    /// Rendered host bytes, against the local agent's host bound.
    pub rendered: u64,
    /// Decoded charter ownership, against its allowance.
    pub owned: u64,
    /// Encoded charter bytes, against its allowance.
    pub encoded: u64,
}

impl Cost {
    pub const ZERO: Self = Self { rendered: 0, owned: 0, encoded: 0 };
    #[must_use]
    pub const fn plus(self, other: Self) -> Self {
        Self {
            rendered: self.rendered.saturating_add(other.rendered),
            owned: self.owned.saturating_add(other.owned),
            encoded: self.encoded.saturating_add(other.encoded),
        }
    }
}

/// Measured declarations and frame, and their receiving bounds (domain/agent/room.md, 4.4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HostPart {
    /// Smith's host part in the receiving profile; none without a local agent.
    pub bound: Option<u64>,
    /// The smaller of the hub's and the receiving worker's charter allowance.
    pub allowance: u64,
    /// Rendered mechanics; owned and encoded frame with the main name and effort empty.
    pub fixed: Cost,
    /// One alternative model beyond its name and effort payloads, without a speed.
    pub model: Cost,
    /// Smith's fixed offer line and declarations for models beyond the named part.
    pub more: Cost,
    /// Adding a speed with prices, before its name and any aliases.
    pub speed: Cost,
    /// One alias beyond its text payload.
    pub speed_alias: Cost,
    /// Non-asking declarations offered whatever the charter's families.
    pub always: Cost,
    /// `ToolFamilies::JIG`'s bit order, delegate first, ask last.
    pub families: [Cost; 12],
    /// The copy chat's `decided` when Message alone offers it.
    pub copy_answer: Cost,
    /// An asking charter's own declarations.
    pub asking: Cost,
    /// The asking form of `propose_settings`.
    pub asking_settings: Cost,
    /// Measured declarations in place of one charter's family offers.
    pub declaration_override: Option<DeclarationOverride>,
    /// Smith's rendered families, paid where the policy turns them on.
    pub inspect: u64,
    pub modify: u64,
    pub shell: u64,
    pub agents: u64,
    /// The brief's six sections at their profile budgets, owned and encoded with titles and framing; rendered zero.
    pub floor: Cost,
}

/// A fixed part past its allowance or leaving less than the brief's floor.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Unfit {
    pub charter: u32,
    pub wake: Wake,
    pub measure: Measure,
    pub bytes: u64,
    pub allowance: u64,
    /// The floor in the failing measure; zero where the fixed part passed the allowance itself.
    pub floor: u64,
}

/// Fixed-part admission precedes rendered-room admission.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Refusal {
    Fixed(Unfit),
    Rendered(Short),
}

impl Refusal {
    #[must_use]
    pub fn words(&self) -> Box<[u8]> {
        match self {
            Self::Fixed(unfit) => unfit.words(),
            Self::Rendered(short) => short.words(),
        }
    }
}

/// A charter that leaves its brief less than [`BRIEF_ROOM`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Short {
    pub charter: u32,
    pub wake: Wake,
    /// Zero where the non-brief part alone passes the bound.
    pub room: u64,
    pub bound: u64,
}

/// The stock charter that can answer a question of its copy's work.
pub const COPY_CHAT_CHARTER: u32 = 17;

impl HostPart {
    /// An empty measurement table, before the service fills it and sets its allowance.
    pub const EMPTY: Self = Self {
        bound: None,
        allowance: 0,
        fixed: Cost::ZERO,
        model: Cost::ZERO,
        more: Cost::ZERO,
        speed: Cost::ZERO,
        speed_alias: Cost::ZERO,
        always: Cost::ZERO,
        families: [Cost::ZERO; 12],
        copy_answer: Cost::ZERO,
        asking: Cost::ZERO,
        asking_settings: Cost::ZERO,
        declaration_override: None,
        inspect: 0,
        modify: 0,
        shell: 0,
        agents: 0,
        floor: Cost::ZERO,
    };

    /// Fixed parts, declarations and the selected instructions, with each enabled family.
    #[must_use]
    pub fn non_brief(&self, charter: &Charter, reasons: Reasons) -> u64 {
        self.rendered(charter, Joined::of(&charter.policy.instructions, &charter.parts, reasons), reasons)
    }

    fn rendered(&self, charter: &Charter, joined: Joined, reasons: Reasons) -> u64 {
        let policy = &charter.policy;
        let mut bytes = self.fixed.rendered.saturating_add(self.offers(charter).rendered);
        bytes = bytes.saturating_add(joined.bytes).saturating_add(joined.tail);
        for (enabled, cost) in [
            (policy.inspect, self.inspect),
            (policy.modify, self.modify),
            (policy.shell, self.shell),
            (policy.agents, self.agents),
        ] {
            if enabled {
                bytes = bytes.saturating_add(cost);
            }
        }
        let (_, [alternatives, subagents]) = wake_models(policy, reasons);
        let mut rest = alternatives.len().saturating_add(subagents.len());
        if policy.agents && rest != 0 {
            // Smith counts the alternative-model offer as host text; the main model and efforts add none.
            bytes = bytes.saturating_add(skein_lib::len_u64(b"run's main LLM, or pick from: ".len()));
            for model in alternatives.iter().chain(subagents) {
                bytes = bytes.saturating_add(skein_lib::len_u64(model.name.len())).saturating_add(2);
                rest = rest.saturating_sub(1);
                bytes = bytes.saturating_add(match rest {
                    0 => 0,
                    1 => 4,
                    2.. => 2,
                });
            }
            bytes = bytes.saturating_add(skein_lib::len_u64(b".\n".len()));
        }
        bytes
    }

    /// The least rendered brief room across the two wakes, zero at or past the bound.
    #[must_use]
    pub fn room(&self, charter: &Charter) -> u64 {
        let [first, later] = WAKES;
        let non_brief = self.non_brief(charter, first.reasons()).max(self.non_brief(charter, later.reasons()));
        self.bound.unwrap_or(u64::MAX).saturating_sub(non_brief)
    }

    fn offers(&self, charter: &Charter) -> Cost {
        let declarations = self.declarations(charter);
        if charter.rest && charter.policy.agents { declarations.plus(self.more) } else { declarations }
    }

    /// Costs offered at the widest authority, without instructions or models.
    fn declarations(&self, charter: &Charter) -> Cost {
        if let Some(offer) = self.declaration_override
            && let Some(cost) = offer.for_charter(charter)
        {
            return Cost { rendered: cost.rendered, owned: cost.owned, encoded: cost.encoded };
        }
        if asking(charter.policy.tools) {
            return if charter.policy.tools.0 & ToolFamilies::JIG.settings != 0 {
                self.asking.plus(self.asking_settings)
            } else {
                self.asking
            };
        }
        let mut cost = self.always;
        let tools = charter.policy.tools.0;
        if charter.number == COPY_CHAT_CHARTER
            && tools & ToolFamilies::JIG.message.0 != 0
            && tools & ToolFamilies::JIG.control.0 == 0
        {
            cost = cost.plus(self.copy_answer);
        }
        let mut bit = 1_u64;
        for family in self.families {
            if charter.policy.tools.0 & bit != 0 {
                cost = cost.plus(family);
            }
            bit = bit.checked_shl(1).expect("twelve family bits");
        }
        cost
    }

    /// All three costs on a set of reasons, including resumable parts as standing sessions read them.
    #[must_use]
    pub fn on_wake(&self, charter: &Charter, reasons: Reasons) -> Cost {
        let joined = Joined::of(&charter.policy.instructions, &charter.parts, reasons);
        let mut cost = self.fixed_without_words(charter, reasons).plus(word_cost(joined.bytes));
        cost.rendered = self.rendered(charter, joined, reasons);
        cost
    }

    fn fixed_without_words(&self, charter: &Charter, reasons: Reasons) -> Cost {
        let policy = &charter.policy;
        let mut bytes = 0_u64;
        let mut cost = self.fixed.plus(self.offers(charter));
        let (main, [alternatives, subagents]) = wake_models(policy, reasons);
        for model in core::iter::once(main).chain(alternatives).chain(subagents) {
            bytes = bytes.saturating_add(skein_lib::len_u64(model.name.len()));
            if let Some(effort) = &model.effort {
                bytes = bytes.saturating_add(skein_lib::len_u64(effort.len()));
            }
            if let Some(speed) = model.run_speed() {
                cost = cost.plus(self.speed);
                bytes = bytes.saturating_add(skein_lib::len_u64(speed.name.len()));
                for name in &speed.also {
                    cost = cost.plus(self.speed_alias);
                    bytes = bytes.saturating_add(skein_lib::len_u64(name.len()));
                }
            } else if let Some(name) = model.standard_speed_override() {
                cost = cost.plus(self.speed);
                bytes = bytes.saturating_add(skein_lib::len_u64(name.len()));
            }
        }
        for _ in alternatives.iter().chain(subagents) {
            cost = cost.plus(self.model);
        }
        cost.plus(word_cost(bytes))
    }

    fn fixed_on_wake(&self, charter: &Charter, wake: Wake) -> Cost {
        self.fixed_without_words(charter, wake.reasons())
            .plus(word_cost(wake.word_bytes(&charter.policy.instructions, &charter.parts)))
    }

    /// Refuse the largest fixed part, with the first wake winning ties.
    pub fn check_fixed(&self, charter: &Charter) -> Result<(), Unfit> {
        let [first, later] = WAKES;
        let first_cost = self.fixed_on_wake(charter, first);
        let later_cost = self.fixed_on_wake(charter, later);
        let owned = largest(first, first_cost.owned, later, later_cost.owned);
        let encoded = largest(first, first_cost.encoded, later, later_cost.encoded);
        let fixed = [(Measure::Owned, owned, self.floor.owned), (Measure::Encoded, encoded, self.floor.encoded)];
        for (measure, (wake, bytes), _) in fixed {
            if bytes > self.allowance {
                return Err(Unfit {
                    charter: charter.number,
                    wake,
                    measure,
                    bytes,
                    allowance: self.allowance,
                    floor: 0,
                });
            }
        }
        for (measure, (wake, bytes), floor) in fixed {
            if self.allowance.saturating_sub(bytes) < floor {
                return Err(Unfit { charter: charter.number, wake, measure, bytes, allowance: self.allowance, floor });
            }
        }
        Ok(())
    }

    /// Without a local agent there is no rendered bound to check.
    pub fn check_rendered(&self, charter: &Charter) -> Result<(), Short> {
        let Some(bound) = self.bound else { return Ok(()) };
        for wake in WAKES {
            let room = bound.saturating_sub(self.non_brief(charter, wake.reasons()));
            if room < BRIEF_ROOM {
                return Err(Short { charter: charter.number, wake, room, bound });
            }
        }
        Ok(())
    }

    /// Both checks at settings entrances and over configured and restored charters at startup.
    pub fn check(&self, charter: &Charter) -> Result<(), Refusal> {
        if let Err(unfit) = self.check_fixed(charter) {
            return Err(Refusal::Fixed(unfit));
        }
        match self.check_rendered(charter) {
            Ok(()) => Ok(()),
            Err(short) => Err(Refusal::Rendered(short)),
        }
    }
}

fn largest(first: Wake, first_bytes: u64, later: Wake, later_bytes: u64) -> (Wake, u64) {
    if later_bytes > first_bytes { (later, later_bytes) } else { (first, first_bytes) }
}

const fn word_cost(bytes: u64) -> Cost {
    Cost { rendered: 0, owned: bytes, encoded: bytes }
}

impl Short {
    /// Name the charter, its room and bound, with thousands' commas.
    #[must_use]
    pub fn words(&self) -> Box<[u8]> {
        self.words_with_minimum(BRIEF_ROOM)
    }

    /// The rendered-room diagnostic for the engine's configured brief floor.
    #[must_use]
    pub fn words_with_minimum(&self, least_brief: u64) -> Box<[u8]> {
        let charter = Decimal::of(u64::from(self.charter));
        let room = Decimal::of(self.room);
        let bound = Decimal::of(self.bound);
        let minimum = Decimal::of(least_brief);
        let parts: [&[u8]; 10] = [
            b"charter ",
            charter.as_bytes(),
            b" on a ",
            self.wake.name(),
            b" wake leaves its brief ",
            room.as_bytes(),
            b" bytes of its host part's ",
            bound.as_bytes(),
            b"; it needs at least ",
            minimum.as_bytes(),
        ];
        words(&parts, &[1, 5, 7, 9])
    }
}

impl Unfit {
    /// The fixed-part diagnostic (domain/agent/room.md, 4.5).
    #[must_use]
    pub fn words(&self) -> Box<[u8]> {
        let charter = Decimal::of(u64::from(self.charter));
        let bytes = Decimal::of(self.bytes);
        let allowance = Decimal::of(self.allowance);
        let wake = self.wake.name();
        let measure = self.measure.name();
        if self.floor != 0 {
            let left = Decimal::of(self.allowance.saturating_sub(self.bytes));
            let floor = Decimal::of(self.floor);
            return words(
                &[
                    b"charter ",
                    charter.as_bytes(),
                    b" on a ",
                    wake,
                    b" wake is ",
                    bytes.as_bytes(),
                    b" bytes ",
                    measure,
                    b" before its brief, leaving its brief ",
                    left.as_bytes(),
                    b" of the ",
                    floor.as_bytes(),
                    b" its floor needs; trim its text, parts or tool families",
                ],
                &[1, 5, 9, 11],
            );
        }
        words(
            &[
                b"charter ",
                charter.as_bytes(),
                b" on a ",
                wake,
                b" wake is ",
                bytes.as_bytes(),
                b" bytes ",
                measure,
                b" before its brief, past its allowance of ",
                allowance.as_bytes(),
                b"; trim its text, parts or tool families",
            ],
            &[1, 5, 9],
        )
    }
}

fn words(parts: &[&[u8]], figures: &[usize]) -> Box<[u8]> {
    let mut length = 0_usize;
    for (index, part) in parts.iter().enumerate() {
        length = length.checked_add(part.len()).expect("bounded refusal text");
        if figures.contains(&index) {
            length = length
                .checked_add(part.len().saturating_sub(1).checked_div(3).expect("nonzero divisor"))
                .expect("bounded comma count");
        }
    }
    let mut out = Writer::new(length);
    for (index, part) in parts.iter().enumerate() {
        if figures.contains(&index) {
            for (offset, digit) in part.iter().enumerate() {
                if offset != 0 && part.len().saturating_sub(offset).is_multiple_of(3) {
                    out.put(b",").expect("measured comma");
                }
                out.put(core::slice::from_ref(digit)).expect("measured digit");
            }
        } else {
            out.put(part).expect("measured words");
        }
    }
    out.finish()
}

/// Whether a charter offers only the asking family's tools and optional settings
/// (temper/docs/design/domain/agent/tools.md).
#[must_use]
pub fn asking(tools: jig_domain_core::tasks::Tools) -> bool {
    let families = ToolFamilies::JIG;
    tools.0 & families.ask.0 != 0 && tools.0 & !(families.ask.0 | families.settings) == 0
}

/// Whether the charter and task authority offer the decided tool (temper/docs/design/domain/agent/tools.md, 7).
#[must_use]
pub fn offers_decided(
    charter: jig_domain_core::tasks::Tools,
    authority: jig_domain_core::tasks::Tools,
    copy: bool,
) -> bool {
    let families = ToolFamilies::JIG;
    let mask = if copy { families.control.0 | families.message.0 } else { families.control.0 };
    !asking(charter) && charter.0 & authority.0 & mask != 0
}
