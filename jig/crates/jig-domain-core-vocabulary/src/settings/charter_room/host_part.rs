//! A host's charter allowance and brief room (jig/docs/design/domain/engine/peers.md, 5.1).
use crate::{Charter, ToolFamilies};
use jig_domain_tasks::Reasons;
use skein_lib::len_u64;

/// One part's price in the host's three measures.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Cost {
    pub rendered: u64,
    pub owned: u64,
    pub encoded: u64,
}

impl Cost {
    pub const ZERO: Self = Self { rendered: 0, owned: 0, encoded: 0 };

    const fn plus(self, other: Self) -> Self {
        Self {
            rendered: self.rendered.saturating_add(other.rendered),
            owned: self.owned.saturating_add(other.owned),
            encoded: self.encoded.saturating_add(other.encoded),
        }
    }
}

/// Rendered framing beyond the literal instruction and model-name bytes.
#[derive(Clone, Copy, Hash, Debug)]
pub struct RenderedText {
    pub instructions_end: u64,
    pub instructions_end_after_newline: u64,
    pub alternatives_frame: u64,
    pub alternative_name_frame: u64,
    pub alternative_separator: u64,
    pub last_alternative_separator: u64,
}

/// A charter with a single declaration set in place of the usual family offers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DeclarationOverride {
    pub charter: u32,
    pub family: u64,
    pub cost: Cost,
}

impl DeclarationOverride {
    /// A matching charter pays for this set when it names the required family, or for no tools otherwise.
    #[must_use]
    pub fn for_charter(self, charter: &Charter) -> Option<Cost> {
        if charter.number != self.charter {
            return None;
        }
        Some(if charter.policy.tools.0 & self.family != 0 { self.cost } else { Cost::ZERO })
    }
}

/// The application's measured costs, including the bounds of the receiving host.
#[derive(Clone, Copy, Hash, Debug)]
pub struct HostPart {
    /// No rendered bound means only the fixed part is checked.
    pub bound: Option<u64>,
    pub least_brief: u64,
    /// Applies to both decoded ownership and encoded bytes.
    pub allowance: u64,
    /// Frame, with the main model's text and speed empty.
    pub fixed: Cost,
    /// One alternative model's frame, without its text or speed.
    pub model: Cost,
    /// The fixed offer line and declarations for models beyond the named part.
    pub more: Cost,
    pub speed: Cost,
    pub speed_alias: Cost,
    pub always: Cost,
    /// Declarations in `ToolFamilies::JIG` bit order.
    pub families: [Cost; 12],
    pub asking: Cost,
    pub asking_settings: Cost,
    pub declaration_override: Option<DeclarationOverride>,
    /// Rendered costs of the host's own tool families.
    pub inspect: u64,
    pub modify: u64,
    pub shell: u64,
    pub agents: u64,
    /// The brief's owned and encoded floors, with their framing.
    pub floor: Cost,
    pub text: RenderedText,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Measure {
    Owned,
    Encoded,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Fixed {
    pub charter: u32,
    pub wake: Reasons,
    pub measure: Measure,
    pub bytes: u64,
    pub allowance: u64,
    /// Zero when the fixed part alone exceeded the allowance.
    pub floor: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rendered {
    pub charter: u32,
    pub wake: Reasons,
    pub room: u64,
    pub bound: u64,
    pub least_brief: u64,
}

/// A refusal of the fixed part or of the remaining rendered brief room.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Refusal {
    Fixed(Fixed),
    Rendered(Rendered),
}

impl HostPart {
    /// The fixed-part allowance fails before the brief floor, then rendered room.
    /// # Errors
    /// The first failing bound, with the measure and figures for presentation.
    pub fn check(&self, charter: &Charter) -> Result<(), Refusal> {
        let mut declarations = self.declarations(charter);
        if charter.rest && charter.policy.agents {
            declarations = declarations.plus(self.more);
        }
        if let Some(failure) = self.fixed_refusal(charter, declarations) {
            return Err(Refusal::Fixed(failure));
        }
        if let Some(bound) = self.bound {
            for wake in WAKES {
                let room = bound.saturating_sub(self.non_brief(charter, declarations.rendered, wake));
                if room < self.least_brief {
                    return Err(Refusal::Rendered(Rendered {
                        charter: charter.number,
                        wake,
                        room,
                        bound,
                        least_brief: self.least_brief,
                    }));
                }
            }
        }
        Ok(())
    }

    fn declarations(&self, charter: &Charter) -> Cost {
        if let Some(offer) = self.declaration_override
            && let Some(cost) = offer.for_charter(charter)
        {
            return cost;
        }
        let tools = charter.policy.tools.0;
        let families = ToolFamilies::JIG;
        if tools & families.ask.0 != 0 && tools & !(families.ask.0 | families.settings) == 0 {
            return if tools & families.settings != 0 { self.asking.plus(self.asking_settings) } else { self.asking };
        }
        let mut cost = self.always;
        let mut bit = 1_u64;
        for family in self.families {
            if tools & bit != 0 {
                cost = cost.plus(family);
            }
            bit = bit.checked_shl(1).expect("twelve family bits");
        }
        cost
    }

    fn non_brief(&self, charter: &Charter, declarations: u64, wake: Reasons) -> u64 {
        let policy = &charter.policy;
        let mut bytes = self.fixed.rendered.saturating_add(declarations);
        let mut instructions = len_u64(policy.instructions.len());
        let mut newline = policy.instructions.ends_with(b"\n");
        for part in &charter.parts {
            if part.on.meets(wake) {
                instructions = instructions.saturating_add(part_bytes(&part.instructions));
                newline = part.instructions.is_empty() || part.instructions.ends_with(b"\n");
            }
        }
        if instructions != 0 {
            let end = if newline { self.text.instructions_end_after_newline } else { self.text.instructions_end };
            bytes = bytes.saturating_add(instructions).saturating_add(end);
        }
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
        if policy.agents && !policy.alternatives.is_empty() {
            bytes = bytes.saturating_add(self.text.alternatives_frame);
            let mut rest = policy.alternatives.len();
            for model in &policy.alternatives {
                bytes =
                    bytes.saturating_add(len_u64(model.name.len())).saturating_add(self.text.alternative_name_frame);
                rest = rest.saturating_sub(1);
                bytes = bytes.saturating_add(match rest {
                    0 => 0,
                    1 => self.text.last_alternative_separator,
                    _ => self.text.alternative_separator,
                });
            }
        }
        bytes
    }

    fn common_fixed(&self, charter: &Charter, declarations: Cost) -> Cost {
        let policy = &charter.policy;
        let mut bytes = len_u64(policy.instructions.len());
        let mut cost = self.fixed.plus(declarations);
        for model in core::iter::once(&policy.model).chain(policy.alternatives.iter()) {
            bytes = bytes.saturating_add(len_u64(model.name.len()));
            if let Some(effort) = &model.effort {
                bytes = bytes.saturating_add(len_u64(effort.len()));
            }
            if let Some(speed) = model.run_speed() {
                cost = cost.plus(self.speed);
                bytes = bytes.saturating_add(len_u64(speed.name.len()));
                for name in &speed.also {
                    cost = cost.plus(self.speed_alias);
                    bytes = bytes.saturating_add(len_u64(name.len()));
                }
            } else if let Some(name) = model.standard_speed_override() {
                cost = cost.plus(self.speed);
                bytes = bytes.saturating_add(len_u64(name.len()));
            }
        }
        for _ in &policy.alternatives {
            cost = cost.plus(self.model);
        }
        cost.plus(Cost { rendered: 0, owned: bytes, encoded: bytes })
    }

    fn fixed_refusal(&self, charter: &Charter, declarations: Cost) -> Option<Fixed> {
        let common = self.common_fixed(charter, declarations);
        let [owned, encoded] = largest_wakes(charter, common);
        let measures = [(Measure::Owned, owned, self.floor.owned), (Measure::Encoded, encoded, self.floor.encoded)];
        for (measure, (wake, bytes), _) in measures {
            if bytes > self.allowance {
                return Some(Fixed {
                    charter: charter.number,
                    wake,
                    measure,
                    bytes,
                    allowance: self.allowance,
                    floor: 0,
                });
            }
        }
        for (measure, (wake, bytes), floor) in measures {
            if self.allowance.saturating_sub(bytes) < floor {
                return Some(Fixed { charter: charter.number, wake, measure, bytes, allowance: self.allowance, floor });
            }
        }
        None
    }
}

fn part_bytes(instructions: &[u8]) -> u64 {
    // The engine joins instructions with a blank line.
    len_u64(instructions.len()).saturating_add(2)
}

/// The first and later envelopes of reasons that can select parts.
const WAKES: [Reasons; 2] =
    [Reasons(Reasons::ALL.0 & !Reasons::NOTHING_AWAITED.0), Reasons(Reasons::ALL.0 & !Reasons::FIRST.0)];

fn largest_wakes(charter: &Charter, common: Cost) -> [(Reasons, u64); 2] {
    let [first, _] = WAKES;
    let mut owned = (first, common.owned);
    let mut encoded = (first, common.encoded);
    for wake in WAKES {
        let mut bytes = 0_u64;
        for part in &charter.parts {
            if part.on.meets(wake) {
                bytes = bytes.saturating_add(part_bytes(&part.instructions));
            }
        }
        let owned_bytes = common.owned.saturating_add(bytes);
        let encoded_bytes = common.encoded.saturating_add(bytes);
        if owned_bytes > owned.1 {
            owned = (wake, owned_bytes);
        }
        if encoded_bytes > encoded.1 {
            encoded = (wake, encoded_bytes);
        }
    }
    [owned, encoded]
}
