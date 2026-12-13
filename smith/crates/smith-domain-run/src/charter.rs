//! Host policy retained by one admitted run (smith/docs/design/domain/run-start.md, section 1.1).
//! Admission checks counts and owned bytes before effects; this module knows no
//! task vocabulary, provider credentials or meaning behind the supplied text.
//!
//! It is policy as data. The run interprets no workflow vocabulary: the names
//! in a charter (of repositories, host declarations, verdicts, kinds and fields) are
//! labels, compared byte for byte, and text is the LLM's to read.

use alloc::boxed::Box;
use core::mem::size_of;

use skein_lib::Duration;

use crate::boundary::Invalid;
use crate::budget::Budget;
use crate::limits::Limits;
use crate::outcome::{self, OutcomeSpec};

pub use crate::conventions::Conventions;

pub use crate::host::{HostEffect, HostTool};

/// What the host keeps for main to finish with (smith/docs/design/domain/budget.md, section 1).
/// Spend is derived from main's completions and is never supplied separately.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Reserve {
    pub turns: u32,
    pub time: Duration,
}

/// Host-selected lifecycle of main; the run answers once in either mode (smith/docs/design/domain/run-start.md, section 1.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mode {
    /// The host permits main to finish with a result accepted by the run.
    Finite,
    /// The host keeps the conversation open; replies wait and this activation parks.
    Open,
}

/// What a run is given when it starts.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Charter {
    pub mode: Mode,
    /// Finite main may reply in text and park without a result.
    pub conversation: bool,

    /// Select supplied concrete history at the root entrance; false starts fresh.
    pub resume: bool,

    /// Idle interval after a settled main wait and yield, bounded by the
    /// receiving waiting limit. Zero parks at once. Wall time continues.
    pub waiting: Duration,

    /// Host-attested UTF-8 role instructions for main, copied verbatim before its
    /// Brief. Empty is allowed; children receive only their own raw task.
    /// Payload counts against receiving `Limits.run_bytes`; excess refuses as
    /// `Invalid::TooLarge` before effects. The rendered session cap still applies.
    pub instructions: Box<[u8]>,

    /// Host-written ordered context for main. Titles and text remain literal;
    /// no role, tools or authority are inferred from them. Count and aggregate
    /// ownership are admitted before discovery, or refuse as `Invalid::TooLarge`.
    pub brief: Brief,

    /// Host-supplied relative guide/check paths, admitted before effects. None
    /// selects AGENTS.md and .smith/hooks. Both owning paths count in `run_bytes`;
    /// workspace authority and lower IO root confinement still apply.
    pub conventions: Option<Conventions>,

    /// Explicit authority supplied by the opener, never inferred from role or text.
    pub grants: Grants,
    /// Host-supplied permitted result forms and their field/text/item rules;
    /// admission refuses malformed or impossible contracts before effects.
    pub outcome: OutcomeSpec,
    /// What the run may spend, across all its conversations.
    pub budget: Budget,
    /// Beside the budget, which also sizes child shares without a reserve.
    pub reserve: Reserve,
    /// The LLM the main conversation starts with.
    pub llm: Llm,
    /// The LLMs a sub-agent may be opened on, each named by its model, which
    /// it lists once.
    pub models: Box<[Llm]>,
    /// Delivery checks' wall bound, from one second to one day; None uses the run's limit.
    pub check_timeout: Option<Duration>,
    /// Host words appended verbatim to main's sub-agent offer, if granted.
    pub more: Option<Box<[u8]>>,
}

impl Charter {
    /// Select the reply policy independently of the tools the mode grants.
    pub(crate) fn reply_mode(&self) -> Mode {
        if self.conversation { Mode::Open } else { self.mode }
    }

    /// Resolve a completion's model index: zero is `llm`, and k + 1 is `models[k]`.
    #[must_use]
    pub fn model(&self, index: u32) -> Option<&Llm> {
        match index.checked_sub(1) {
            Some(child) => self.models.get(usize::try_from(child).ok()?),
            None => Some(&self.llm),
        }
    }

    /// Checked ownership of the policy's boxed values, without encoding them.
    #[must_use]
    pub fn owned_bytes(&self) -> Option<u64> {
        cost(self)
    }
}

/// Host-written context for one main activation, retained with its Charter.
/// No context is derived or reordered; empty context is valid. Section count
/// and owning bytes are bounded at admission, with `Invalid::TooLarge` terminal
/// refusal before effects. Children receive their caller's raw task instead.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Brief {
    /// Sections in host-supplied order, including empty or duplicate titles.
    /// Array cells and every title/text payload count in `Limits.run_bytes`;
    /// exact count above `Limits.brief_sections` refuses before traversal/effects.
    pub sections: Box<[Section]>,
}

/// One host-attested UTF-8 title and text, rendered literally for main.
/// Empty payloads and repeated titles are valid; owning bytes count against
/// receiving `Limits.run_bytes`, or refuse before effects as `Invalid::TooLarge`.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Section {
    /// Host-written title, emitted after `## ` without interpretation or escaping.
    /// Empty and duplicate titles are allowed; payload counts in `Limits.run_bytes`.
    /// Excess aggregate storage refuses at admission as `Invalid::TooLarge`.
    pub title: Box<[u8]>,

    /// Host-written section body, emitted verbatim with paragraph termination.
    /// Empty text is allowed; payload counts in `Limits.run_bytes`. Excess
    /// aggregate storage refuses before effects as `Invalid::TooLarge`.
    pub text: Box<[u8]>,
}

/// What the LLM may do besides talking. Data, never derived from a role.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Grants {
    /// The host tools' contract version, carried without interpretation (protocol/charter.md, 2).
    pub contract: u16,

    /// Main-only waiting authority. When absent the main session cannot call
    /// `wait`; children never inherit it.
    pub wait: bool,

    /// Separately granted main-only delivery with required host field caps.
    /// Final Change permission does not grant this tool; children never inherit it.
    /// Admission checks minimum container/name/value fit before session or IO.
    pub deliver: Option<outcome::ChangeSpec>,
    /// Main-only unchecked saving, granted only with delivery.
    pub save: bool,
    /// The tools that act on the workspace, which conversations run themselves.
    pub tools: Tools,
    /// Asking for sub-agents: conversations of the LLM's own, opened by the run.
    pub agents: bool,
    /// Host-declared main-only tools. Names, descriptions, schemas, effects and
    /// relay deadlines are admitted as bounded data before session or IO.
    pub host_tools: Box<[HostTool]>,
}

/// The families of tools a conversation has: those it runs on the workspace,
/// and those the run serves. Host declarations stay with main.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Families {
    /// Tools offered or granted by this record; their names confer no additional authority.
    pub tools: Tools,
    /// Whether this conversation may ask its run to open sub-agents.
    pub agents: bool,
}

impl Families {
    /// The families `grants` give.
    pub(crate) fn of(grants: &Grants) -> Families {
        Families { tools: grants.tools, agents: grants.agents }
    }

    /// Whether these families are among `wider`'s.
    pub(crate) fn within(self, wider: Families) -> bool {
        let (Tools { inspect, modify, shell }, wide) = (self.tools, wider.tools);
        (!inspect || wide.inspect)
            && (!modify || wide.modify)
            && (!shell || wide.shell)
            && (!self.agents || wider.agents)
    }
}

/// The tool families a conversation runs on the workspace.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Tools {
    /// Read, list and search.
    pub inspect: bool,
    /// Write and edit, in the writable repositories.
    pub modify: bool,
    /// Run commands.
    pub shell: bool,
}

/// A provider speed selected for an LLM, with names it may be served under and their rates.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Speed {
    pub name: Box<[u8]>,
    pub also: Box<[Box<[u8]>]>,
    pub prices: crate::Prices,
}

/// An LLM to talk to.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Llm {
    /// Host model rates; unit zero refuses before discovery.
    pub prices: crate::Prices,

    /// Opaque configured replay dialect; history requires an exact match.
    pub dialect: u32,

    /// Optional host account named by the charter; none sends no credential.
    pub account: Option<u32>,
    pub endpoint: Endpoint,
    pub model: Box<[u8]>,
    /// Reasoning effort requested by this activation, absent for the provider default.
    pub effort: Option<Effort>,
    /// Usable input tokens for this conversation.
    pub window: u32,
    /// A display-only token reference; absent uses the configured window.
    pub context_reference: Option<u32>,
    /// Output tokens reserved for one completion, thinking included.
    pub output: u32,
    /// The speed every completion of this LLM asks for; `None` for the provider's default.
    pub speed: Option<Speed>,
}

impl Llm {
    /// Refuse a speed the configured program cannot request, before opening a run.
    pub fn check_program_speed(&self, program: &[u8]) -> Result<(), Invalid> {
        if let Some(speed) = &self.speed
            && !(program == b"claude_code" && speed.name.as_ref() == b"fast")
        {
            return Err(Invalid::ProgramSpeed { speed: speed.name.clone(), program: Box::from(program) });
        }
        Ok(())
    }
}

/// A provider endpoint the agent is configured with: which provider, where,
/// with which credentials. The protocol layer holds all of that; the domain
/// only names it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Endpoint(
    /// Host-configured numeric provider endpoint name, echoed without address resolution or authority inference.
    pub u32,
);

fn valid_mode(mode: Mode, conversation: bool, grants: &Grants) -> bool {
    if grants.save && grants.deliver.is_none() {
        return false;
    }
    match mode {
        Mode::Finite => true,
        Mode::Open => !conversation && grants.wait && grants.deliver.is_none(),
    }
}

/// Admit the charter and derive its guide bound from the host bytes left.
/// Counts are checked before anything that compares names in pairs.
pub(crate) fn check(charter: &Charter, workspace: Option<&crate::Workspace>, limits: &Limits) -> Result<u32, Invalid> {
    let Charter {
        mode,
        conversation,
        instructions: _,
        brief,
        grants,
        outcome,
        budget,
        reserve,
        llm,
        models,
        resume: _,
        waiting,
        conventions,
        check_timeout,
        more: _,
    } = charter;
    if let Some(bound) = check_timeout
        && (*bound < Duration::from_secs(1) || *bound > Duration::from_secs(86_400))
    {
        return Err(Invalid::MalformedCharter);
    }
    if !valid_mode(*mode, *conversation, grants) {
        return Err(Invalid::MalformedCharter);
    }
    // Exact conversion: an overflowing count must refuse even at a u32::MAX cap.
    match u32::try_from(brief.sections.len()) {
        Ok(sections) if sections <= limits.brief_sections => {}
        Ok(_) | Err(_) => return Err(Invalid::TooLarge),
    }
    if let Err(problem) = check_llm(llm, limits.effort_bytes) {
        return Err(problem.invalid());
    }
    let checks = if outcome.change.is_some() || grants.deliver.is_some() { Some(limits.check_timeout) } else { None };
    match crate::budget::admit(budget, *reserve, llm, &limits.budget, checks) {
        Ok(()) => {}
        Err(reason) => return Err(Invalid::Budget(reason)),
    }
    if *waiting > limits.waiting {
        return Err(Invalid::Budget(crate::BudgetRefusal::Ceiling(crate::Ceiling::Time(limits.waiting))));
    }
    if count(models.len()) > limits.models || repeated_model(models) {
        return Err(Invalid::Llm);
    }
    for model in models {
        if let Err(problem) = check_llm(model, limits.effort_bytes) {
            return Err(problem.invalid());
        }
    }
    if let Some(conventions) = conventions
        && !crate::conventions::valid(conventions)
    {
        return Err(Invalid::Conventions);
    }
    crate::workspace::admit(workspace, limits)?;
    let owned = match cost(charter) {
        Some(bytes) => match crate::workspace::cost(workspace) {
            Some(workspace_bytes) => bytes.checked_add(workspace_bytes),
            None => None,
        },
        None => None,
    };
    match owned {
        Some(bytes) if bytes <= limits.run_bytes => {}
        Some(_) | None => return Err(Invalid::TooLarge),
    }
    crate::workspace::check(workspace, limits)?;
    if !outcome::valid_lines(outcome, grants.deliver.as_ref()) {
        return Err(Invalid::MalformedCharter);
    }
    if count(grants.host_tools.len()) > limits.host_tools
        || repeated_host_tool(&grants.host_tools)
        || !valid_host_tools(&grants.host_tools, limits)
    {
        return Err(Invalid::Grants);
    }
    if !outcome::is_valid(outcome, limits) {
        return Err(Invalid::Outcome);
    }
    if let Some(spec) = &grants.deliver
        && !outcome::valid_change(spec, limits)
    {
        return Err(Invalid::Grants);
    }
    if (outcome.change.is_some() || grants.deliver.is_some())
        && (count(crate::workspace::directories(workspace).len()) > crate::MAX_DIRECTORIES
            || limits.delivery_timeout == Duration::ZERO)
    {
        return Err(Invalid::Workspace);
    }
    let writable = has_writable(workspace);
    if outcome.change.is_some() && !writable {
        return Err(Invalid::Outcome);
    }
    if grants.deliver.is_some() && !writable {
        return Err(Invalid::Grants);
    }
    check_window_parts(charter, workspace, limits)
}

/// Bytes of the host part left for a run's brief after all other charter and
/// workspace bytes counted at admission (smith/docs/design/domain/run.md, section 4), including
/// empty-guide scaffolding. Compare with `brief_bytes`; the current brief is
/// ignored. Returns `None` if the non-brief bytes exceed `limits.host_part`,
/// the count overflows, or the remaining room cannot be represented as a `u32`.
#[must_use]
pub fn brief_room(charter: &Charter, workspace: Option<&crate::Workspace>, limits: &Limits) -> Option<u32> {
    let remaining = limits.host_part.checked_sub(non_brief_host_bytes(charter, workspace, limits)?)?;
    u32::try_from(remaining).ok()
}

/// Charter ownership available after the prepared workspace is charged against
/// `run_bytes`. Returns `None` on overflow or when the workspace alone exceeds it.
#[must_use]
pub fn charter_room(workspace: Option<&crate::Workspace>, limits: &Limits) -> Option<u64> {
    limits.run_bytes.checked_sub(crate::workspace::cost(workspace)?)
}

fn non_brief_host_bytes(charter: &Charter, workspace: Option<&crate::Workspace>, limits: &Limits) -> Option<u64> {
    let outcome = &charter.outcome;
    let grants = &charter.grants;
    let mut host = crate::prompt::non_brief_host_bytes(charter, workspace, 0)?;
    match charter.mode {
        Mode::Finite => {
            host =
                host.checked_add(limits.schema_costs.finish(outcome)?)?.checked_add(limits.schema_costs.finish_text)?;
        }
        Mode::Open => {}
    }
    if let Some(change) = &grants.deliver {
        host = host.checked_add(limits.schema_costs.deliver(change)?)?.checked_add(limits.schema_costs.deliver_text)?;
    }
    for tool in &grants.host_tools {
        for text in [&tool.name, &tool.description, &tool.schema] {
            host = host.checked_add(len(text)?)?;
        }
    }
    Some(host)
}

fn check_window_parts(
    charter: &Charter,
    workspace: Option<&crate::Workspace>,
    limits: &Limits,
) -> Result<u32, Invalid> {
    let llm = &charter.llm;
    let models = &charter.models;
    let host = match non_brief_host_bytes(charter, workspace, limits) {
        Some(bytes) => match crate::prompt::brief_bytes(&charter.brief) {
            Some(brief) => bytes.checked_add(brief),
            None => None,
        },
        None => None,
    };
    let remaining = match host {
        Some(bytes) if bytes <= limits.host_part => limits.host_part.checked_sub(bytes).expect("host fits"),
        Some(_) | None => return Err(Invalid::HostPart { bound: limits.host_part }),
    };
    if !has_spare(llm, limits) {
        return Err(Invalid::Llm);
    }
    if !has_room(llm, limits) {
        return Err(Invalid::Room { bound: limits.room });
    }
    for model in models {
        if !has_spare(model, limits) {
            return Err(Invalid::Llm);
        }
        if !has_room(model, limits) {
            return Err(Invalid::Room { bound: limits.room });
        }
    }
    let directories = u64::from(count(crate::workspace::directories(workspace).len()));
    let guide = if directories == 0 {
        limits.guide_bytes
    } else {
        // A nonempty guide adds its bytes and at most two paragraph separators
        // beyond the empty guide's already measured heading and cut marker.
        let per_directory = remaining.checked_div(directories).expect("present directories");
        u32::try_from(per_directory.saturating_sub(2).min(u64::from(limits.guide_bytes)))
            .expect("guide capped within u32")
    };
    Ok(guide)
}

fn has_writable(workspace: Option<&crate::Workspace>) -> bool {
    for directory in crate::workspace::directories(workspace) {
        if directory.writable {
            return true;
        }
    }
    false
}

/// The bytes a charter holds beyond its fixed size: each part held in a box
/// at its fixed size, plus its payload. `None` past a `u64`.
pub(crate) fn cost(charter: &Charter) -> Option<u64> {
    let mut cost = len(&charter.instructions)?.checked_add(llm_cost(&charter.llm)?)?;
    if let Some(more) = &charter.more {
        cost = cost.checked_add(len(more)?)?;
    }
    let section_bytes = u64::try_from(size_of::<Section>()).ok()?;
    let sections = skein_lib::len_u64(charter.brief.sections.len());
    cost = cost.checked_add(sections.checked_mul(section_bytes)?)?;
    for section in &charter.brief.sections {
        cost = cost.checked_add(len(&section.title)?)?.checked_add(len(&section.text)?)?;
    }
    if let Some(conventions) = &charter.conventions {
        // The Box wrappers live inline in Charter, priced by Slab<Run>.
        cost = cost.checked_add(len(&conventions.guide)?)?;
        if let Some(hooks) = &conventions.hooks {
            cost = cost.checked_add(len(hooks)?)?;
        }
    }
    let llm = u64::try_from(size_of::<Llm>()).ok()?;
    for model in &charter.models {
        cost = cost.checked_add(llm)?.checked_add(llm_cost(model)?)?;
    }
    let host_tool = u64::try_from(size_of::<HostTool>()).ok()?;
    for tool in &charter.grants.host_tools {
        cost = cost
            .checked_add(host_tool)?
            .checked_add(len(&tool.name)?)?
            .checked_add(len(&tool.description)?)?
            .checked_add(len(&tool.schema)?)?;
    }
    if let Some(spec) = &charter.grants.deliver {
        cost = cost.checked_add(outcome::change_cost(spec)?)?;
    }
    cost.checked_add(outcome::cost(&charter.outcome)?)
}

fn llm_cost(llm: &Llm) -> Option<u64> {
    let mut bytes = len(&llm.model)?;
    if let Some(effort) = &llm.effort {
        bytes = bytes.checked_add(len(effort)?)?;
    }
    if let Some(speed) = &llm.speed {
        bytes = bytes.checked_add(len(&speed.name)?)?;
        let cell = u64::try_from(size_of::<Box<[u8]>>()).ok()?;
        for name in &speed.also {
            bytes = bytes.checked_add(cell)?.checked_add(len(name)?)?;
        }
    }
    Some(bytes)
}

/// A malformed record, shared by charter admission and the child lookup.
pub(crate) enum LlmProblem {
    Price(crate::Rate),
    PriceUnit,
    Speed,
    Effort,
    Size,
}

impl LlmProblem {
    fn invalid(self) -> Invalid {
        match self {
            Self::Price(rate) => Invalid::Price(rate),
            Self::PriceUnit | Self::Speed | Self::Effort | Self::Size => Invalid::Llm,
        }
    }

    pub(crate) const fn words(&self) -> &'static [u8] {
        match self {
            Self::Price(_) => b"its prices must be positive",
            Self::PriceUnit => b"its price unit must be positive",
            Self::Speed => b"its speed is invalid",
            Self::Effort => b"its effort is outside the permitted bound",
            Self::Size => b"its window or output is outside the configured bounds",
        }
    }
}

pub(crate) fn check_llm(llm: &Llm, effort_bytes: u32) -> Result<(), LlmProblem> {
    check_prices(llm.prices)?;
    if let Some(speed) = &llm.speed {
        check_prices(speed.prices)?;
        if !speed_name(&speed.name) || speed.also.len() > 2 {
            return Err(LlmProblem::Speed);
        }
        for name in &speed.also {
            if !speed_name(name) {
                return Err(LlmProblem::Speed);
            }
        }
    }
    if let Some(effort) = &llm.effort
        && effort.len() > usize::try_from(effort_bytes).expect("effort bound fits usize")
    {
        return Err(LlmProblem::Effort);
    }
    if llm.window == 0 || llm.output == 0 {
        return Err(LlmProblem::Size);
    }
    Ok(())
}

fn check_prices(prices: crate::Prices) -> Result<(), LlmProblem> {
    match prices.check() {
        Ok(()) if prices.unit != 0 => Ok(()),
        Ok(()) => Err(LlmProblem::PriceUnit),
        Err(rate) => Err(LlmProblem::Price(rate)),
    }
}

fn speed_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > 32 {
        return false;
    }
    for &byte in name {
        if !(byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_') {
            return false;
        }
    }
    true
}

fn repeated_model(models: &[Llm]) -> bool {
    for (index, llm) in models.iter().enumerate() {
        for other in models.get(index.saturating_add(1)..).unwrap_or_default() {
            if other.model == llm.model {
                return true;
            }
        }
    }
    false
}

fn repeated_host_tool(host_tools: &[HostTool]) -> bool {
    for (index, host_tool) in host_tools.iter().enumerate() {
        for other in host_tools.get(index.saturating_add(1)..).unwrap_or_default() {
            if other.name == host_tool.name {
                return true;
            }
        }
    }
    false
}

/// A length as a count, saturating: anything past a `u32` is past every limit.
pub(crate) fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

#[expect(clippy::unnecessary_wraps, reason = "retains the private accounting signature across its callers")]
pub(crate) fn len(bytes: &[u8]) -> Option<u64> {
    Some(skein_lib::len_u64(bytes.len()))
}

/// Smith-owned tool names that a host declaration cannot take (smith/docs/design/domain/run.md, section 5.1).
pub(crate) const RESERVED_NAMES: [&[u8]; 13] = [
    b"finish",
    b"deliver",
    b"save",
    b"wait",
    b"sub_agent",
    b"read",
    b"list",
    b"search",
    b"write",
    b"remove",
    b"edit",
    b"shell",
    b"permission_prompt",
];

fn valid_host_tools(tools: &[HostTool], limits: &Limits) -> bool {
    if !tools.is_empty()
        && (limits.host_timeout == Duration::ZERO
            || limits.host_timeout_max == Duration::ZERO
            || limits.host_backoff == Duration::ZERO
            || limits.host_input_bytes < 2
            || limits.host_input_bytes > u32::try_from(crate::HostInput::CAPACITY).expect("fixed input cap")
            || limits.host_reply_bytes > u32::try_from(crate::HostAnswer::CAPACITY).expect("fixed answer cap"))
    {
        return false;
    }
    for tool in tools {
        if tool.name.is_empty()
            || tool.description.is_empty()
            || tool.schema.is_empty()
            || tool.timeout == Duration::ZERO
        {
            return false;
        }
        for reserved in RESERVED_NAMES {
            if tool.name.as_ref() == reserved {
                return false;
            }
        }
    }
    true
}

pub(crate) fn line(llm: &Llm, material: u64) -> u64 {
    u64::from(llm.window)
        .checked_sub(u64::from(llm.output))
        .expect("admitted window holds output")
        .checked_sub(material)
        .expect("admitted model leaves compaction material above its line")
}

fn threshold(llm: &Llm, limits: &Limits) -> Option<u64> {
    let [numerator, denominator] = limits.compaction_threshold;
    u64::from(llm.window).checked_mul(u64::from(numerator))?.checked_div(u64::from(denominator))
}

fn spare(llm: &Llm, limits: &Limits) -> Option<u64> {
    u64::from(llm.window).checked_sub(threshold(llm, limits)?)
}

fn room(llm: &Llm, limits: &Limits) -> Option<u64> {
    let outputs = u64::from(llm.output).checked_mul(2).expect("two u32 outputs fit u64");
    threshold(llm, limits)?.checked_sub(outputs)
}

pub(crate) fn has_spare(llm: &Llm, limits: &Limits) -> bool {
    match spare(llm, limits) {
        Some(headroom) => match u64::from(llm.output).checked_add(limits.compaction_material) {
            Some(required) => headroom >= required,
            None => false,
        },
        None => false,
    }
}

pub(crate) fn has_room(llm: &Llm, limits: &Limits) -> bool {
    match room(llm, limits) {
        Some(room) => room >= limits.room,
        None => false,
    }
}

/// Provider effort name, bounded to 32 UTF-8 bytes by the charter codec.
pub type Effort = Box<[u8]>;
