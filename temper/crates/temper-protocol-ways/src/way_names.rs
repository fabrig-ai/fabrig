//! Names and reference text for the way reader (temper/docs/design/protocol/way-reader.md, 1.3).
use crate::{GrantValue, Take};
use jig_domain_contract::ops::REASON_NAMES;
use skein_lib::{Overflow, Writer, bytes};
use temper_protocol_reaches::Kind;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Place {
    Way,
    Takes,
    Recipe,
    Change,
    Branch,
    Delegation,
    Agent,
    ChangeRole,
    Composition,
    Part,
    Later,
    SubAgent,
    Landing,
    Approval,
    Share,
    Reaches,
    Narrow,
    Offer,
    Defaults,
    Combine,
    LandingTarget,
    GateTarget,
    Set,
    Rule,
    DefaultGate,
    Chat,
    GrantLine,
    GrantValue,
}

#[derive(Clone, Copy)]
pub(crate) enum Name {
    Key(&'static [u8]),
    Kind(Kind),
    GrantLine(GrantLine),
    GrantValue(GrantValue),
}

impl Name {
    pub(crate) const fn bytes(self) -> &'static [u8] {
        match self {
            Self::Key(bytes) => bytes,
            Self::Kind(kind) => kind.name(),
            Self::GrantLine(line) => line.name(),
            Self::GrantValue(value) => value.name(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum GrantLine {
    Ways,
    Set,
    Tighten,
}

const WAYS_AFTER_NEWLINE: &[u8] = b"\nWays:";

impl GrantLine {
    pub(crate) const fn name(self) -> &'static [u8] {
        match self {
            Self::Ways => WAYS_AFTER_NEWLINE.split_first().expect("the line begins with its newline").1,
            Self::Set => b"May set:",
            Self::Tighten => b"May tighten:",
        }
    }

    pub(crate) fn has_ways(words: &[u8]) -> bool {
        words.starts_with(Self::Ways.name()) || bytes::find(words, WAYS_AFTER_NEWLINE).is_some()
    }

    pub(crate) fn prefix(text: &[u8]) -> Option<(Self, &[u8])> {
        for row in Place::GrantLine.rows() {
            match row.name {
                Name::GrantLine(line) => {
                    if let Some(rest) = text.strip_prefix(line.name()) {
                        return Some((line, rest));
                    }
                }
                Name::Key(_) | Name::Kind(_) | Name::GrantValue(_) => {}
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug)]
enum For {
    ThisTable,
    EveryRecipe,
    Agent,
    AgentOrPerson,
    AgentOrGathering,
    PersonVerdict,
    Tracked,
    Gathering,
    Gate,
}

impl For {
    const fn note(self) -> &'static [u8] {
        match self {
            Self::ThisTable => b"",
            Self::EveryRecipe => b"For every recipe. ",
            Self::Agent => b"For an agent. ",
            Self::AgentOrPerson => b"For an agent or a person. ",
            Self::AgentOrGathering => b"For an agent or a gathering. ",
            Self::PersonVerdict => b"For a person's verdict. ",
            Self::Gathering => b"For a gathering. ",
            Self::Tracked => b"For a tracked agent or person, or a gathering. ",
            Self::Gate => b"For an agent with a verdict named as a gate. ",
        }
    }
}

#[derive(Clone, Copy)]
struct Row {
    name: Name,
    applies: For,
    form: &'static [u8],
    absent: &'static [u8],
    line: &'static [u8],
}

const fn row(name: &'static [u8], form: &'static [u8], absent: &'static [u8], line: &'static [u8]) -> Row {
    Row { name: Name::Key(name), applies: For::ThisTable, form, absent, line }
}

const fn typed(name: Name, form: &'static [u8], absent: &'static [u8], line: &'static [u8]) -> Row {
    Row { name, applies: For::ThisTable, form, absent, line }
}

const fn recipe(
    applies: For,
    key: &'static [u8],
    form: &'static [u8],
    absent: &'static [u8],
    line: &'static [u8],
) -> Row {
    Row { applies, ..row(key, form, absent, line) }
}

struct Section {
    title: &'static [u8],
    rows: &'static [Row],
}

impl Place {
    const ALL: &[Self] = &[
        Self::Way,
        Self::Takes,
        Self::Recipe,
        Self::Change,
        Self::Branch,
        Self::Delegation,
        Self::Agent,
        Self::ChangeRole,
        Self::Composition,
        Self::Part,
        Self::Later,
        Self::SubAgent,
        Self::Landing,
        Self::Approval,
        Self::Share,
        Self::Reaches,
        Self::Narrow,
        Self::Offer,
        Self::Defaults,
        Self::Combine,
        Self::LandingTarget,
        Self::GateTarget,
        Self::Set,
        Self::Rule,
        Self::DefaultGate,
        Self::Chat,
        Self::GrantLine,
        Self::GrantValue,
    ];

    fn section(self) -> Section {
        let (title, rows): (&[u8], &[Row]) = match self {
            Self::Way => (b"A way's file", WAY),
            Self::Takes => (b"The values of `takes`", TAKES),
            Self::Recipe => (b"A recipe in `[tasks.NAME]`", RECIPE),
            Self::Change => (b"A change recipe", CHANGE),
            Self::Branch => (b"An agent or gathering recipe holding a branch", BRANCH),
            Self::Delegation => (b"A `delegates` entry", DELEGATION),
            Self::Agent => (b"An agent's `executor`", AGENT),
            Self::ChangeRole => (b"A producer's or gate's model keys", CHANGE_ROLE),
            Self::Composition => (b"An `executor.agent` table", COMPOSITION),
            Self::Part => (b"A charter `parts` entry", PART),
            Self::Later => (b"A `later` choice", LATER),
            Self::SubAgent => (b"A `sub_agents` entry", SUB_AGENT),
            Self::Landing => (b"A `landing` table", LANDING),
            Self::Approval => (b"An `approvals` entry", APPROVAL),
            Self::Share => (b"A `share` table", SHARE),
            Self::Reaches => (b"A `reaches` table", REACHES),
            Self::Narrow => (b"A `reaches.narrow` entry", NARROW),
            Self::Offer => (b"The project's `ways.toml`", OFFER),
            Self::Defaults => (b"The project's `[defaults]`", DEFAULTS),
            Self::Combine => (b"The methods in `[defaults.combine]`", COMBINE),
            Self::LandingTarget => (b"The targets in `[defaults.landing]`", LANDING_TARGET),
            Self::GateTarget => (b"The targets in `[defaults.gates]`", GATE_TARGET),
            Self::Set => (b"A `defaults.sets` entry", SET),
            Self::Rule => (b"A `defaults.rules` entry", RULE),
            Self::DefaultGate => (b"A gate recipe in `ways.toml`'s `[tasks.NAME]`", DEFAULT_GATE),
            Self::Chat => (b"The chat's recipe in `[chat]`", CHAT),
            Self::GrantLine => (b"A standing role's grant lines", GRANT_LINE),
            Self::GrantValue => (b"A standing role's grant values", GRANT_VALUE),
        };
        Section { title, rows }
    }

    fn rows(self) -> &'static [Row] {
        self.section().rows
    }

    pub(crate) fn named(self, key: &[u8]) -> Option<Name> {
        for row in self.rows() {
            if row.name.bytes() == key {
                return Some(row.name);
            }
        }
        None
    }

    pub(crate) fn recognizes(self, key: &[u8]) -> bool {
        self.named(key).is_some()
    }
}

const FORMAT: Row = row(b"format", b"Integer; this build reads `1`", b"`1`", b"Select the file format.");
const REACHES_KEY: Row =
    row(b"reaches", b"A reaches table, taken whole", b"Use the layer below", b"Choose what reaches the requester.");
const WAY: &[Row] = &[
    FORMAT,
    row(b"headline", b"1 to 120 bytes of text with no control character", b"Required", b"Name the way for people."),
    row(b"line", b"1 to 160 bytes of text with no control character", b"No line", b"Say what the way does."),
    row(b"start", b"A name in `tasks`", b"Required", b"Start this recipe when work takes the way."),
    row(
        b"tasks",
        b"1 to 8 named recipe tables",
        b"Required",
        b"Define the way's recipes; delegation and gathering may reach at most four levels from `start`.",
    ),
    Row { absent: b"The project default", ..REACHES_KEY },
    row(
        b"takes",
        b"An array of distinct offer inputs; `diff` is alone on a handed change and never combines with `branch`",
        b"Not a chat exit",
        b"Choose what the way's start takes from a chat's offer.",
    ),
];
const TAKES: &[Row] = &[
    row(
        Take::Diff.name(),
        b"Alone on a way starting with a handed change into `base`; otherwise with `words`, `documents` or both, and `offer` must name a landing exit",
        b"Do not land the handed-in code",
        b"Land code from Accept, Save or `work start --from`. A delegate exit uses the first landing exit in `offer` order before its work starts.",
    ),
    row(
        Take::Branch.name(),
        b"On a start holding a branch",
        b"Do not start a branch at the offered commit",
        b"Start the way's branch at the offered commit.",
    ),
    row(
        Take::Words.name(),
        b"On any start",
        b"The offer's title alone",
        b"Use the offer's title and body as the request.",
    ),
    row(
        Take::Documents.name(),
        b"On an agent, a gathering or a change an agent produces",
        b"Do not take the chat's documents",
        b"Start the agent's or each gathered goal's documents at their offered commit; a change's agents read them read-only.",
    ),
];

const EXECUTOR: Row = recipe(
    For::EveryRecipe,
    b"executor",
    b"`change`, `gathering`, `person` or an agent table",
    b"Required",
    b"Choose who or what carries out the recipe.",
);
const CONTRACT: Row = recipe(
    For::AgentOrPerson,
    b"contract",
    b"`report`, `verdict` or `change`; for a person, only `report` or `verdict`",
    b"An agent's `report` or a person's `verdict`",
    b"Choose the form of the result.",
);
const DOING: Row = recipe(
    For::AgentOrPerson,
    b"doing",
    b"1 to 14 bytes of UTF-8 with no ASCII uppercase letter or control character",
    b"The generic running state",
    b"Show this word while the task runs.",
);
const LENS: Row = recipe(
    For::Gate,
    b"lens",
    b"1 to 120 bytes of text with no control character",
    b"No lens",
    b"Say what the review judges by.",
);
const ADVISORY: Row =
    recipe(For::Gate, b"advisory", b"Boolean", b"`false`", b"Let the gate advise without blocking landing.");
const FRESHNESS: Row = recipe(
    For::Gate,
    b"freshness",
    b"`exact` or `clean`",
    b"`clean`",
    b"Count a verdict at the head it judged, or also across clean updates from the landing branch.",
);
const MAX_VERDICTS: Row = recipe(
    For::Gate,
    b"max_verdicts",
    b"Whole number from 1 to 4,294,967,295",
    b"Uncapped",
    b"Limit verdicts for a blocking review used only on agent-produced changes.",
);
const WAKES: Row = recipe(
    For::Agent,
    b"wakes",
    b"Distinct names from `results`, `questions`, `news`, `words` and `timers`",
    b"The charter's wake policy",
    b"Choose when to wake the agent.",
);
const BUDGET: Row = recipe(For::EveryRecipe, b"budget", b"A nonnegative amount in the deployment's unit, up to 184,467,440,737,095,516.15 with at most two decimals", b"The creation's budget", b"Ask for funds at the task's start, within policy and parent limits. A start flag or tool split can set the work's value.");
const DEADLINE: Row = recipe(
    For::EveryRecipe,
    b"deadline",
    b"60 to 31,536,000 whole seconds from the task's start",
    b"The project's template for this kind of work",
    b"Set a deadline within the applicable ceilings. A start can set its own deadline.",
);
const RECIPE: &[Row] = &[
    EXECUTOR,
    CONTRACT,
    DOING,
    recipe(
        For::PersonVerdict,
        b"labels",
        b"1 to 8 distinct names",
        b"`[\"approve\", \"request-changes\"]`",
        b"Give the person the verdicts they can return.",
    ),
    recipe(
        For::AgentOrGathering,
        b"holds",
        b"`[\"branch\"]` or `[]`",
        b"`[]`",
        b"A branch holder is tracked and not a conversation. Only `[chat]` holds a copy.",
    ),
    recipe(
        For::Agent,
        b"conversation",
        b"Boolean",
        b"`false`",
        b"Open a conversation. It ends by result for a copy holder, or by the requester otherwise.",
    ),
    recipe(
        For::Agent,
        b"delegates",
        b"A table of up to 8 recipes of this way, not a producer or gate",
        b"No delegation",
        b"Allow starts named here, within what policy allows.",
    ),
    WAKES,
    BUDGET,
    DEADLINE,
    recipe(
        For::Tracked,
        b"priority",
        b"Integer from 0 to 4,294,967,295",
        b"The project's template for this kind of work",
        b"Order tracked work. A start can set its own priority.",
    ),
    recipe(
        For::AgentOrPerson,
        b"tracked",
        b"Boolean",
        b"`true` for an agent holding a branch; `false` otherwise",
        b"Track the work and give it a priority.",
    ),
    LENS,
    ADVISORY,
    FRESHNESS,
    MAX_VERDICTS,
    recipe(
        For::Gathering,
        b"gathers",
        b"A recipe of this way, not a producer or gate",
        b"Required",
        b"Choose what the gathering starts. If the gathering holds a branch, its child must land into it (`into = \"parent\"`).",
    ),
];

const INTO: Row = row(
    b"into",
    b"`base` or `parent`",
    b"`base`",
    b"Land into the repository's landing branch or into the starting task's held branch.",
);
const GATES: Row = row(
    b"gates",
    b"Up to 8 distinct names of agent recipes of this way with `contract = \"verdict\"`",
    b"The defaults' gates for `into`",
    b"Choose reviews for this landing; `[]` adds none. Covering rules still apply.",
);
const LANDING_KEY: Row = row(
    b"landing",
    b"A landing table",
    b"The defaults' landing requirements for `into`",
    b"Set landing requirements member by member.",
);
const SHARE_KEY: Row = row(
    b"share",
    b"A nonempty share table",
    b"The landing uses the project's packing",
    b"Narrow how this landing shares a turn. The project's `batch`, `landing_members` and `by` still apply.",
);
const CHANGE: &[Row] = &[
    INTO,
    row(
        b"producer",
        b"`handed` or an agent recipe of this way with `contract = \"change\"` and no `later` choice",
        b"Required",
        b"Choose who produces the change. A copy's offered change uses `handed` and lands into `base`. The change tool can set an agent producer.",
    ),
    GATES,
    LANDING_KEY,
    row(
        b"priority",
        b"Integer from 0 to 4,294,967,295",
        b"The goal's priority",
        b"Set the change's own place in its queue. A start can set its own priority for the starting change.",
    ),
    SHARE_KEY,
];
const BRANCH: &[Row] = &[
    row(b"lands", b"`whole`", b"`whole`", b"Land the held branch as one landing."),
    row(
        b"into",
        b"`base` or `parent`; `base` only for a gathering",
        b"`base`",
        INTO.line,
    ),
    GATES,
    LANDING_KEY,
    SHARE_KEY,
    row(
        b"catch_up",
        b"`when-needed` or `after-each-landing`",
        b"`when-needed`",
        b"Catch up when the holder or its closer asks, or automatically after each landing into the branch's base. Set only in the branch's recipe.",
    ),
];
const SHARE: &[Row] = &[
    row(
        b"alone",
        b"Boolean",
        b"`false`",
        b"Land on its own when `true`. Do not set `with` or `at_most` alongside `true`.",
    ),
    row(
        b"with",
        b"1 to 16 distinct names of way files in the tree",
        b"Any way, or no way",
        b"Share a landing only with changes of these ways. List this way explicitly to share with it.",
    ),
    row(
        b"at_most",
        b"Integer from 1 to 65,535",
        b"The project's `batch`",
        b"Limit the number of changes that may share this landing.",
    ),
    row(b"combine", b"`merge` or `squash`", b"The train's `combine`", b"Choose how this change's prefix is made."),
];
const DELEGATION: &[Row] = &[row(
    b"at_most",
    b"Integer from 0 to 4,294,967,295",
    b"No recipe limit on starts",
    b"Limit the number of starts for this delegated recipe.",
)];

const MODEL: Row = row(
    b"model",
    b"1 to 128 bytes of text with no control character",
    b"The settings charter's order at each run",
    b"Name a catalogue model for the run.",
);
const EFFORT: Row = row(
    b"effort",
    b"1 to 32 bytes of text with no control character",
    b"The charter's effort for the model, then the model's default",
    b"Choose how much effort the model uses.",
);
const SPEED: Row = row(
    b"speed",
    b"1 to 32 bytes of text with no colon or control character",
    b"The charter's speed for the model, then the model's default, then `standard`",
    b"Choose a model speed or `standard`.",
);
const SUB_AGENTS: Row = row(
    b"sub_agents",
    b"Up to 8 model tables, no model twice",
    b"The settings charter's sub-agents at each run; `[]` names none",
    b"Name models the run's sub-agents may use.",
);
const AGENT: &[Row] = &[
    row(
        b"agent",
        b"A charter name or a table composing charter files",
        b"Required",
        b"Name the agent's words; a project's way uses charter files in its repository.",
    ),
    row(
        b"settings",
        b"A charter name offered by the deployment",
        b"The named charter's settings, or the composition's first file's settings",
        b"Choose whose settings the agent runs by.",
    ),
    MODEL,
    EFFORT,
    SPEED,
    SUB_AGENTS,
    row(
        b"later",
        b"A model choice table; not for a producer or gate",
        b"Each member the recipe's first, else the charter's later phase",
        b"Choose models for runs after the first activation.",
    ),
];
const CHANGE_ROLE: &[Row] = &[
    Row { absent: b"The settings charter's first model", ..MODEL },
    EFFORT,
    SPEED,
    Row { absent: b"No sub-agents", ..SUB_AGENTS },
];
const COMPOSITION: &[Row] = &[
    row(
        b"instructions",
        b"1 to 8 charter file names",
        b"Required",
        b"Join the files' instructions in the order given.",
    ),
    row(b"parts", b"Up to 16 part tables", b"No parts", b"Add instructions selected by the reasons for a run."),
];
const PART: &[Row] = &[
    row(
        b"on",
        b"One or more distinct names from the activation reasons above",
        b"Required",
        b"Select these instructions when a run has one of these reasons.",
    ),
    row(b"file", b"A charter file name", b"Required", b"Take this part's instructions from the file."),
];
const LATER: &[Row] = &[MODEL, EFFORT, SPEED, SUB_AGENTS];
const SUB_AGENT: &[Row] = &[
    Row { absent: b"Required", ..MODEL },
    Row { absent: b"Use the model's default effort", ..EFFORT },
    Row { absent: b"Use the model's default speed or `standard`", ..SPEED },
];

const CI: Row = row(b"ci", b"Boolean", b"Use the layer below", b"Require passing CI to land.");
const UP_TO_DATE: Row = row(
    b"up_to_date",
    b"Boolean",
    b"Use the layer below",
    b"Require the head to include the landing branch before landing.",
);
const APPROVALS: Row = row(
    b"approvals",
    b"Up to 4 approval tables, no role twice",
    b"Use the layer below",
    b"Require approvals by people on the forge. An agent's verdict does not count.",
);
const LANDING: &[Row] = &[CI, UP_TO_DATE, APPROVALS];
const APPROVAL: &[Row] = &[
    row(
        b"role",
        b"`owner` (role 0) or a role number from 0 to 4,294,967,295",
        b"Required",
        b"Choose whose approvals count.",
    ),
    row(b"people", b"Integer from 1 to 16", b"Required", b"Set how many distinct people must approve."),
    Row {
        applies: For::ThisTable,
        line: b"Count an approval at the head it approved, or also across clean updates from the landing branch.",
        ..FRESHNESS
    },
];

pub(crate) const CLASS_FORM: &[u8] = b"`decide`, `ask` or `must-ask`";
const fn kind(kind: Kind, line: &'static [u8]) -> Row {
    typed(Name::Kind(kind), CLASS_FORM, b"`must-ask` in a written table", line)
}
const REACHES: &[Row] = &[
    kind(Kind::Wording, b"Classify wording choices."),
    kind(Kind::Retry, b"Classify retries."),
    kind(Kind::Implementation, b"Classify implementation choices."),
    kind(Kind::Tests, b"Classify changes to tests."),
    kind(Kind::Dependency, b"Classify dependency choices."),
    kind(Kind::Departure, b"Classify departures from the agreed plan."),
    kind(Kind::Findings, b"Classify findings to act on."),
    row(b"narrow", b"Up to 13 narrow items", b"No narrow items", b"Classify a worded case within a kind."),
];
const NARROW: &[Row] = &[
    row(b"kind", b"One of the seven kind keys in `reaches`", b"Required", b"Choose which kind the item narrows."),
    row(b"words", b"1 to 120 bytes of text with no control character", b"Required", b"Describe the narrower case."),
    row(b"class", CLASS_FORM, b"Required", b"Choose what reaches the requester for this case."),
];

const OFFER: &[Row] = &[
    FORMAT,
    row(
        b"offer",
        b"At least one distinct way name",
        b"Required",
        b"Offer these ways to the project. Those with `takes` are the chat's exits, in this order.",
    ),
    row(
        b"default",
        b"An offered way name that is not a landing exit",
        b"The first offered way that is not a landing exit",
        b"Choose which way a start uses when it names none.",
    ),
    row(
        b"defaults",
        b"A project defaults table",
        b"Use the stock defaults and project settings",
        b"Set defaults shared across the project's ways.",
    ),
    row(
        b"tasks",
        b"Up to 8 named default gate recipes",
        b"No project default gate recipes",
        b"Define gates for `defaults` to name.",
    ),
    row(
        b"chat",
        b"A chat recipe table",
        b"The stock's chat recipe",
        b"Set how the project's chat runs. The chat is not a way.",
    ),
];
const CHAT: &[Row] = &[
    row(
        b"executor",
        b"An agent executor table",
        b"Required",
        b"Choose the chat's charter and optional settings and models.",
    ),
    row(b"contract", b"`report`", b"`report`", b"Give the chat a report contract."),
    row(b"holds", b"`[\"copy\"]`", b"Required", b"Give the chat its own copy."),
    row(b"conversation", b"`true`", b"Required", b"Run the chat in a conversation."),
    Row { applies: For::ThisTable, ..WAKES },
    Row { applies: For::ThisTable, ..BUDGET },
    Row { applies: For::ThisTable, ..DEADLINE },
];
const DEFAULTS: &[Row] = &[
    row(
        b"landing",
        b"A table of landing tables, keyed by `base` and `held`",
        b"Use the stock's landing requirements",
        b"Set member-by-member landing defaults for each target.",
    ),
    row(
        b"gates",
        b"A table of gate-name lists, keyed by `base` and `held`",
        b"Use the stock's gates",
        b"Choose default reviews for each target.",
    ),
    Row { absent: b"The project's classes settings, or the stock classes table", ..REACHES_KEY },
    row(
        b"sets",
        b"Up to 6 named path sets",
        b"No default path sets",
        b"Name groups of paths for the project's default rules.",
    ),
    row(
        b"rules",
        b"Up to 8 path rules",
        b"No default path rules",
        b"Add landing requirements by path. No way or start can lift a covering rule.",
    ),
    row(
        b"combine",
        b"A table of `main` and `other` methods",
        b"Use the project's landing settings",
        b"Set how trains combine their members; a member's `share.combine` can override it.",
    ),
];
const COMBINE: &[Row] = &[
    row(b"main", b"`merge` or `squash`", b"`merge`", b"Combine train members into the repository's landing branch."),
    row(b"other", b"`merge` or `squash`", b"`squash`", b"Combine train members into any other branch."),
];
const LANDING_TARGET: &[Row] = &[
    row(
        b"base",
        b"A landing table",
        b"The stock requires CI and an up-to-date head, with no approvals",
        b"Set defaults for landing into the repository's landing branch.",
    ),
    row(
        b"held",
        b"A landing table",
        b"The stock requires neither CI nor an up-to-date head, with no approvals",
        b"Set defaults for landing into a branch held by the starting task.",
    ),
];
const DEFAULT_GATE_NAMES: &[u8] = b"Up to 8 distinct gate recipe names from `ways.toml`'s `tasks`";
const GATE_TARGET: &[Row] = &[
    row(
        b"base",
        DEFAULT_GATE_NAMES,
        b"The stock `review` gate for ways that use this default; stock rule 1 adds no review",
        b"Set default reviews for landing into the repository's landing branch.",
    ),
    row(
        b"held",
        DEFAULT_GATE_NAMES,
        b"No stock gates",
        b"Set default reviews for landing into a branch held by the starting task.",
    ),
];
const SET: &[Row] = &[
    row(b"name", b"A name unique among the default path sets", b"Required", b"Name a path set for rules to refer to."),
    row(
        b"patterns",
        b"1 to 6 path patterns, each 1 to 80 bytes",
        b"Required",
        b"Include paths matching any pattern in the set.",
    ),
    row(
        b"reaches",
        CLASS_FORM,
        b"No class; the set can still serve landing rules",
        b"Set the minimum class for a choice touching this path set.",
    ),
];
const RULE: &[Row] = &[
    row(
        b"sets",
        b"1 to 6 distinct names from `defaults.sets`",
        b"Required",
        b"Add requirements to changes touching one of these sets, unless `unless_only` reverses the test.",
    ),
    row(b"unless_only", b"Boolean", b"`false`", b"Match all changes except those touching only the named sets."),
    Row { absent: b"This rule adds no CI requirement", ..CI },
    Row { absent: b"This rule adds no up-to-date requirement", ..UP_TO_DATE },
    Row { absent: b"This rule adds no approvals", ..APPROVALS },
    row(b"gates", DEFAULT_GATE_NAMES, b"This rule adds no gates", b"Add these gates wherever the rule matches."),
];
const DEFAULT_GATE: &[Row] = &[
    row(
        EXECUTOR.name.bytes(),
        b"An agent table with a named charter and no `later`",
        b"Required",
        b"Choose the agent for a default review.",
    ),
    row(CONTRACT.name.bytes(), b"`verdict`", b"Required", b"Take the review as a verdict."),
    Row { applies: For::ThisTable, ..DOING },
    Row { applies: For::ThisTable, ..LENS },
    Row { applies: For::ThisTable, ..ADVISORY },
    Row { applies: For::ThisTable, ..FRESHNESS },
];

const GRANT_LINE: &[Row] = &[
    typed(
        Name::GrantLine(GrantLine::Ways),
        b"1 to 16 distinct comma-separated way names",
        b"No grant; a `May` line without `Ways:` is a fault",
        b"Let this standing role start the named ways.",
    ),
    typed(
        Name::GrantLine(GrantLine::Set),
        b"1 to 8 distinct comma-separated grant values",
        b"No values may be set",
        b"Let the standing role set these values within the floor.",
    ),
    typed(
        Name::GrantLine(GrantLine::Tighten),
        b"Distinct comma-separated names from `ci`, `up_to_date` and `approvals`",
        b"No values may only be tightened",
        b"Let the standing role add these requirements but not remove them.",
    ),
];
const fn grant(value: GrantValue, line: &'static [u8]) -> Row {
    let form = if value.can_tighten() { b"`May set:` or `May tighten:`".as_slice() } else { b"`May set:` only" };
    typed(Name::GrantValue(value), form, b"Not granted", line)
}
const GRANT_VALUE: &[Row] = &[
    grant(GrantValue::Ci, b"Grant control of the requirement for passing CI."),
    grant(GrantValue::UpToDate, b"Grant control of the requirement for an up-to-date head."),
    grant(GrantValue::Approvals, b"Grant control of the required approvals."),
    grant(GrantValue::Llm, b"Grant the choice of model, effort and speed."),
    grant(GrantValue::Producer, b"Grant the choice of change producer."),
    grant(GrantValue::Priority, b"Grant the choice of a task's priority."),
    grant(GrantValue::Deadline, b"Grant the choice of a task's deadline."),
];

/// Render the way reader's table as the `way-file` help page.
///
/// # Errors
/// The writer has no room for the whole page.
pub fn way_file_reference(out: &mut Writer) -> Result<(), Overflow> {
    out.put(b"# A way's parts\n\nKind: reference\n\n")?;
    out.put(b"Read the keys and values for way files, project defaults and standing roles' grants.\n")?;
    out.put(b"\nKeep project ways in `.temper/ways/NAME.toml`, their charters in `.temper/charters/NAME.md` and offers in `.temper/ways.toml`.\n")?;
    out.put(b"A way and `ways.toml` are TOML files of at most 65,536 bytes each. A way takes its name from its file stem.\n")?;
    out.put(b"A name is 1 to 32 lowercase ASCII letters, digits or hyphens, starting with a letter. For examples, read temper help way-gallery.\n")?;
    out.put(b"\nThe work's own value wins over the way, then project defaults apply member by member. The floor always applies.\n")?;
    out.put(b"A start can set its own CI, up-to-date and approval requirements for landings into `base`. Covering rules still add their requirements and gates.\n")?;
    out.put(b"A goal's Always ask can replace `reaches`. Fixed waits and path-set classes still apply.\n")?;
    out.put(b"Floor reviews use the project's reviewer.\n")?;
    out.put(b"A change made by a task relays its producer's questions to that task. Way files and project defaults do not set the route.\n")?;
    out.put(b"A start or the change tool can set models. The catalogue, settings charter and authority limit the choice at creation.\n")?;
    out.put(b"The file reader accepts model choices by their form. When work starts, choices the deployment cannot use fall back to the charter's.\n")?;
    for place in Place::ALL {
        let section = place.section();
        out.put(b"\n## ")?;
        out.put(section.title)?;
        out.put(b"\n")?;
        match place {
            Place::Part => activation_reasons(out)?,
            Place::Agent => out.put(b"\nAn effort or speed without a model names the first model of the phase's order.\n")?,
            Place::ChangeRole => out.put(b"\nThe role's choice is completed at change start if the recipe names any model member.\n")?,
            Place::Share => out.put(b"\nFor landings by turn. A landing into a held branch takes one change, so only `combine` applies there.\n")?,
            Place::Rule => out.put(b"\nA default path rule needs at least one of `ci`, `up_to_date`, `approvals` and `gates`.\n")?,
            Place::GrantLine => out.put(b"\nWrite grant lines once each, from the first byte of a line. A value may appear only once across both `May` lines.\n")?,
            Place::Way | Place::Takes | Place::Recipe | Place::Change | Place::Branch | Place::Delegation
            | Place::Composition | Place::Later | Place::SubAgent | Place::Landing | Place::Approval
            | Place::Reaches | Place::Narrow | Place::Offer | Place::Defaults | Place::Combine
            | Place::LandingTarget | Place::GateTarget | Place::Set | Place::DefaultGate | Place::Chat | Place::GrantValue => {}
        }
        for row in section.rows {
            out.put(b"\n### `")?;
            out.put(row.name.bytes())?;
            out.put(b"`\n\n")?;
            out.put(row.applies.note())?;
            out.put(row.line)?;
            out.put(b"\n\nForm: ")?;
            out.put(row.form)?;
            out.put(b".\nIf omitted: ")?;
            out.put(row.absent)?;
            out.put(b".\n")?;
        }
    }
    Ok(())
}

fn activation_reasons(out: &mut Writer) -> Result<(), Overflow> {
    out.put(b"\nActivation reasons: ")?;
    let mut first = true;
    for reason in REASON_NAMES {
        if !first {
            out.put(b", ")?;
        }
        out.put(b"`")?;
        out.put(reason)?;
        out.put(b"`")?;
        first = false;
    }
    out.put(b".\n")
}

#[cfg(test)]
mod tests;
