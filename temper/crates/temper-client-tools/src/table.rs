//! The tools available to this host (client/ctl/tools.md).
pub use crate::charter::CHARTER_COPY_AT;
use crate::jig::{
    argv::{self, Usage},
    call::{Call, Parsed},
    rows,
    table::{Keyed, Kind, Occurs, Reach, Tool, flag, positional},
};
use crate::root::call_style::help_for;
/// A tool's first word: a noun of temper's, or one of the client's own names.
#[derive(Debug)]
pub struct Group {
    pub name: &'static [u8],
    pub line: &'static [u8],
}
const ROLE_START_RETIRED: &[u8] = b"role start: a project's roles are its .temper/roles/: add a file there";
/// Point the retired command at the project's repository files.
const ROLE_START: Tool = Tool {
    name: b"role start",
    line: b"Retired; refuses any arguments with exit 2 before contacting the project",
    prints: ROLE_START_RETIRED,
    result: b"",
    forms: &[&[]],
    keyed: Keyed::Never,
    reach: Reach::Retired,
    area: 2,
    notes: b"Land the role file to start it. Use its `hears` key for forge topics\nand its `cadence` key for the first turn and period (TIME/PERIOD).\n",
};
const ROLE_SHOW: Tool = Tool {
    prints: b"The task document, then `from .temper/roles/NAME.toml at COMMIT` (whole commit) or `not from a file`, its open talk, then its whole status or report with note number, revision and time, or `no status yet` / `no report yet`",
    ..rows::ROLE_SHOW
};

/// In `temper ctl help`'s order.
pub const GROUPS: &[Group] = &[
    Group { name: rows::SIGN_IN.name, line: rows::SIGN_IN.line },
    Group { name: b"sign-out", line: b"End the sign-in and leave the token empty" },
    Group { name: b"link", line: b"Write a fresh one-time sign-in link to a private file" },
    Group { name: b"pending", line: b"List the requests DIR keeps, without reaching the engine" },
    Group { name: b"help", line: b"Read the page ctl and the groups, a group's tools, or one tool's record" },
    Group { name: MCP.name, line: MCP.line },
    Group { name: b"me", line: b"Read your party: its projects, what it may start, and what waits on it" },
    Group { name: b"inbox", line: b"Read what waits on your party, then its updates" },
    Group { name: rows::WAITS.name, line: rows::WAITS.line },
    Group { name: b"task", line: b"Tasks: read one and its parts, exchange chat files, and act on it" },
    Group { name: b"documents", line: b"Documents: read a task's files, their versions and their changes" },
    Group { name: b"chat", line: b"Chats: start, read, attend or close one" },
    Group { name: b"offer", line: b"Offers: read your chats' standing offers" },
    Group { name: b"decided", line: b"Decided for you: read or overturn a decision" },
    Group { name: b"dial", line: b"Dials: read or set your position on a project" },
    Group { name: b"work", line: b"Work: start a piece of work in one of the project's ways" },
    Group { name: b"milestone", line: b"Milestones: say whole, list and show their goals" },
    Group { name: b"goal", line: b"Goals: read one and its reds after landing" },
    Group { name: b"role", line: b"Standing roles: list, read their status or report, and talk" },
    Group { name: b"proposal", line: b"Proposals: read, decide or withdraw one" },
    Group { name: b"hold", line: b"Placed holds: lift one you may lift" },
    Group { name: b"change", line: b"Changes: read the way to landing" },
    Group { name: b"finding", line: b"Findings: file, read, hand on and triage them" },
    Group { name: b"need", line: b"Needs: ask a person with choices and why" },
    Group { name: b"tier", line: b"Tiers: hold or release a repository's after-landing tier" },
    Group { name: b"follow", line: b"Follows: read a project's follows and their lag and parity" },
    Group { name: b"landing", line: b"Landings: read one or a project's landings" },
    Group { name: b"repository", line: b"Repositories: make, copy or adopt one into a project" },
    Group {
        name: b"forge",
        line: b"Forges: read them, set one up, connect it, accept an installation, read what it reaches",
    },
    Group {
        name: b"account",
        line: b"LLM accounts: read them, connect one, manage its keys and sources, move one in or out",
    },
    Group { name: b"model", line: b"Models: read those your party may use" },
    Group { name: b"settings", line: b"The settings: read them, change them, or propose a change to their owners" },
    Group { name: b"charter", line: b"Charters: copy a deployment charter's words into a project file" },
    Group {
        name: b"way",
        line: b"Ways: list a project's ways, copy a gallery way, or move work to the newest revision",
    },
    Group { name: b"revision", line: b"Settings revisions: read one or the history, move running work to the newest" },
    Group { name: b"party", line: b"Parties: make a service and reissue its credential" },
    Group {
        name: b"project",
        line: b"Projects: make or delete one, read periods and pools, set spend, visibility and roles",
    },
    Group { name: b"push", line: b"Push devices: list, add or remove your subscriptions" },
    Group { name: b"playground", line: b"The playground: start it, or end it and set up temper" },
    Group {
        name: b"deployment",
        line: b"Read the deployment's store census, take a checkpoint, or turn budgets on or off",
    },
    Group { name: b"worker", line: b"Workers: list, add, change places, remove, pause, drain or resume" },
];
pub const TOOLS: &[&Tool] = &[
    &rows::ME,
    &rows::INBOX,
    &rows::TASKS,
    &rows::TASK,
    &rows::CHAT,
    &rows::ACTIVITY,
    &rows::TURN,
    &rows::RUN,
    &rows::CHAT_CREATE,
    &rows::MESSAGE,
    &rows::CLOSE,
    &rows::ANSWER,
    &rows::DECIDE,
    &rows::RELEASE,
    &rows::STOP,
    &rows::CANCEL,
    &rows::TREE,
    &crate::adopt::ROW,
    &rows::SIGN_IN,
    &rows::SIGN_OUT,
    &rows::PENDING,
    &rows::HELP,
    &rows::ACCOUNTS,
    &rows::MODELS,
    &rows::CONNECT,
    &rows::DISCONNECT,
    &rows::ADD_KEY,
    &rows::REPLACE_KEY,
    &rows::FORGET,
    &rows::RANK,
    &rows::RETRY,
    &rows::AMEND,
    &rows::DECLARE,
    &rows::VERIFY,
    &crate::forges::READ,
    &crate::forges::SET_UP,
    &crate::forges::DEMO_START,
    &crate::forges::CONNECT,
    &crate::forges::REPLACE,
    &crate::forges::INSTALL,
    &crate::forges::REPOSITORIES,
    &rows::EXPORT,
    &rows::IMPORT,
    &rows::SETTINGS,
    &crate::settings::SETTING,
    &rows::REVISION,
    &rows::REVISIONS,
    &rows::CHANGE_SETTINGS,
    &rows::PROPOSE_SETTINGS,
    &rows::PROPOSAL,
    &crate::change::READ,
    &crate::forges::ACCEPT,
    &rows::MOVE_TO_NEWEST,
    &rows::TASK_DECIDE,
    &rows::PROJECT_SHOW,
    &rows::PROJECT_FUND,
    &rows::LIFT,
    &crate::landing::READ,
    &crate::landing::LIST,
    &crate::forges::REMOVE,
    &crate::forges::PLAYGROUND_END,
    &rows::TASK_TEXT,
    &crate::way::args::START,
    &rows::RESTORE,
    &rows::PROJECT_AMEND,
    &crate::making::MAKE,
    &crate::making::COPY,
    &rows::TAKE,
    &rows::HAND_BACK,
    &rows::TASK_NOTES,
    &rows::PROJECT_MAKE,
    &rows::PROJECT_DELETE,
    &ROLE_START,
    &rows::ROLE_LIST,
    &ROLE_SHOW,
    &rows::ROLE_TALK,
    &crate::follow::LIST,
    &crate::follow::SHOW,
    &crate::follow::START,
    &crate::follow::HOLD,
    &crate::follow::SKIP,
    &crate::follow::MERGE,
    &crate::push::LIST,
    &crate::push::ADD,
    &crate::push::REMOVE,
    &rows::PARTY_MAKE,
    &rows::FINDING_LIST,
    &rows::FINDING_SHOW,
    &rows::FINDING_FILE,
    &rows::FINDING_HAND,
    &rows::FINDING_ROUTE,
    &rows::FINDING_BACKLOG,
    &rows::FINDING_DROP,
    &rows::NEED_ASK,
    &crate::landing::history::HISTORY,
    &rows::DEPLOYMENT_CENSUS,
    &crate::tier::HOLD,
    &crate::tier::RELEASE,
    &rows::MILESTONE_WHOLE,
    &rows::MILESTONE_LIST,
    &rows::MILESTONE_SHOW,
    &rows::WORKER_LIST,
    &rows::WORKER_ADD,
    &rows::WORKER_PLACES,
    &rows::WORKER_REMOVE,
    &crate::checkpoint::ROW,
    &rows::USES,
    &rows::LINK,
    &rows::WITHDRAW,
    &rows::WORKER_PAUSE,
    &rows::WORKER_DRAIN,
    &rows::WORKER_RESUME,
    &rows::GOAL_SHOW,
    &rows::FINDING_REPAIR,
    &rows::FINDING_BLAME,
    &rows::PARTY_REISSUE,
    &rows::WAITS,
    &rows::MEASURE,
    &rows::UPGRADE_SETTINGS,
    &crate::charter::CHARTER_COPY,
    &rows::TASK_RUNS,
    &WAY_COPY,
    &crate::way::args::LIST,
    &crate::way::args::UPDATE,
    &crate::change::accept::ROW,
    &crate::documents::SHOW,
    &crate::documents::VERSIONS,
    &crate::documents::CHANGE,
    &rows::FINDING_ESCALATE,
    &rows::PROJECT_ROLE,
    &crate::forges::LINK_CLIENT,
    &crate::forges::LINK,
    &crate::attention::ATTEND,
    &crate::attention::OFFERS,
    &crate::decided::LIST,
    &crate::decided::OVERTURN,
    &rows::SET_BUDGETS,
    &rows::DEPLOYMENT_BUDGETS,
    &crate::dial::SHOW,
    &crate::dial::SET,
    &rows::TASK_OUTPUT,
    &crate::chat_files::FILE,
    &rows::FINDING_PROOF,
    &rows::FINDING_ACCEPT,
    &rows::FINDING_REJECT,
    &MCP,
];

/// Start the stdio server from the command line (temper/docs/design/client/ctl/mcp.md, 2).
pub const MCP: Tool = Tool {
    name: b"mcp",
    line: b"Serve ctl tools over MCP on standard input and output",
    prints: b"Only MCP messages on standard output",
    result: b"",
    forms: &[&[flag(
        b"wait-most",
        b"DURATION",
        Kind::Duration,
        Occurs::Optional,
        b"Limit a wait to 1 through 1500 whole seconds; 240 when absent",
    )]],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: false },
    area: 0,
    notes: b"Requires a private, signed-in DIRECTORY with a loopback address.\nTakes no --json and runs only from command-line arguments.\n",
};

/// The handed-file download row.
pub const TASK_FILE_AT: u8 = 141;

#[cfg(test)]
pub(crate) const DIAL_SHOW_AT: u8 = 138;
#[cfg(test)]
pub(crate) const DIAL_SET_AT: u8 = 139;

/// The work start row in the tools table.
pub const WORK_START_AT: u8 = 62;

/// Local copy command (temper/docs/design/client/ctl/ways.md, 3).
pub const WAY_COPY_AT: u8 = 121;
const WAY_COPY: Tool = Tool {
    name: b"way copy",
    line: b"Copy a way of temper's gallery and its missing charters into a project",
    prints: b"Each path written and its length in bytes",
    result: b"way_files",
    forms: &[&[
        positional(b"name", b"NAME", Kind::Literal, Occurs::Required, b"The way's name in the gallery"),
        flag(b"into", b"DIR", Kind::Path, Occurs::Optional, b"The destination directory; the working directory when absent"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: false },
    area: 1,
    notes: b"Adds the way's name to offer in .temper/ways.toml. The first ways.toml switches the project to its own ways once it lands.
Never writes over a way or a charter already there. Takes its destination from command-line arguments, not --call.
",
};
pub fn parse(words: &[&[u8]]) -> Result<Parsed, Usage> {
    let parsed = argv::parse(TOOLS, words, &crate::limits::tools())?;
    if let Parsed::Call { call, json } = &parsed {
        if *json
            && let Some(row) = TOOLS.get(usize::from(call.tool))
            && row.name == MCP.name
        {
            for (at, word) in words.iter().enumerate() {
                if *word == b"--json" {
                    return Err(Usage::Unknown { at: u16::try_from(at).or(Err(Usage::Tool))? });
                }
            }
        }
        check_application(call)?;
    }
    Ok(parsed)
}

/// The caller supplies argv to render the offending group and verb.
pub fn refusal(why: Usage, words: &[&[u8]], out: &mut skein_lib::Writer) -> Result<(), skein_lib::Overflow> {
    refusal_with_parts(why, words, out, &crate::root::SHELL_PARTS)
}

pub(crate) fn refusal_with_parts(
    why: Usage,
    words: &[&[u8]],
    out: &mut skein_lib::Writer,
    parts: &crate::root::Parts,
) -> Result<(), skein_lib::Overflow> {
    match why {
        Usage::NoGroup { at } => {
            out.put(b"no group ")?;
            out.put(words.get(usize::from(at)).ok_or(skein_lib::Overflow)?)?;
            out.put(b"; ")?;
            out.put(&help_for(parts, b""))?;
            out.put(b" lists them")
        }
        Usage::NeedsVerb { at } => {
            let group = words.get(usize::from(at)).ok_or(skein_lib::Overflow)?;
            out.put(group)?;
            out.put(b" needs a verb; ")?;
            out.put(&help_for(parts, group))?;
            out.put(b" lists them")
        }
        Usage::NoTool { group, verb } => {
            let group = words.get(usize::from(group)).ok_or(skein_lib::Overflow)?;
            out.put(b"no tool ")?;
            out.put(group)?;
            out.put(b" ")?;
            out.put(words.get(usize::from(verb)).ok_or(skein_lib::Overflow)?)?;
            help_suffix(parts, group, out)?;
            out.put(b" lists them")
        }
        Usage::Timeout => {
            out.put(b"--timeout needs --since or --until")?;
            context_help_suffix(parts, words, out)
        }
        Usage::KeyName { tool } => {
            let row = TOOLS.get(usize::from(tool)).ok_or(skein_lib::Overflow)?;
            out.put(row.name)?;
            out.put(b": --key KEY takes 1 to 64 lower-case letters, digits or hyphens")?;
            help_suffix(parts, row.name, out)
        }
        Usage::TerminalPhase { phase } => {
            out.put(b"--until phase:")?;
            out.put(crate::jig::subject::phase_word(phase))?;
            out.put(b" never holds: a task's watch ends with the task; use --until ended")?;
            context_help_suffix(parts, words, out)
        }
        Usage::WaitPart { tool, argument } => {
            let row = TOOLS.get(usize::from(tool)).ok_or(skein_lib::Overflow)?;
            let args = row.forms.first().ok_or(skein_lib::Overflow)?;
            let spec = args.get(usize::from(argument)).ok_or(skein_lib::Overflow)?;
            out.put(row.name)?;
            out.put(b" waits on its subject alone: drop --")?;
            out.put(spec.name)?;
            mcp_help_suffix(parts, row.name, out)
        }
        Usage::Kind { tool, form, argument } | Usage::Rows { tool, form, argument } => {
            argument_refusal(tool, form, argument, ArgumentRule::Value { long: false }, out, parts)
        }
        Usage::Long { tool, form, argument } => {
            argument_refusal(tool, form, argument, ArgumentRule::Value { long: true }, out, parts)
        }
        Usage::Missing { tool, form, argument } => {
            argument_refusal(tool, form, argument, ArgumentRule::Missing, out, parts)
        }
        Usage::Twice { tool, form, argument } => {
            argument_refusal(tool, form, argument, ArgumentRule::Twice, out, parts)
        }
        Usage::Many { tool, form, argument } => argument_refusal(tool, form, argument, ArgumentRule::Many, out, parts),
        Usage::Together { tool, form, first, second } => {
            let row = TOOLS.get(usize::from(tool)).ok_or(skein_lib::Overflow)?;
            let args = row.forms.get(usize::from(form)).ok_or(skein_lib::Overflow)?;
            let first = args.get(usize::from(first)).ok_or(skein_lib::Overflow)?;
            let second = args.get(usize::from(second)).ok_or(skein_lib::Overflow)?;
            if row.name == crate::way::args::START.name && first.name == b"way" && second.name == b"into" {
                out.put(b"work start: --into's way decides; give no --way beside it")?;
                return mcp_help_suffix(parts, row.name, out);
            }
            out.put(row.name)?;
            out.put(b": --")?;
            out.put(first.name)?;
            out.put(b" cannot be used with --")?;
            out.put(second.name)?;
            mcp_help_suffix(parts, row.name, out)
        }
        Usage::AmendmentRevision => {
            out.put(b"task amend needs --rev REV")?;
            mcp_help_suffix(parts, b"task amend", out)
        }
        Usage::Unknown { at } => unknown_flag(words, at, out, parts),
        Usage::Extra { .. } | Usage::Stdin | Usage::Key | Usage::Condition | Usage::Json => {
            if let Some(name) = mcp_known_tool(parts, words) {
                named_usage(parts, name, b": invalid arguments", out)
            } else {
                out.put(USAGE)
            }
        }
        Usage::Retired { tool } => out.put(TOOLS.get(usize::from(tool)).expect("retired tool").prints),
        Usage::Tool => out.put(USAGE),
    }
}
fn help_suffix(
    parts: &crate::root::Parts,
    name: &[u8],
    out: &mut skein_lib::Writer,
) -> Result<(), skein_lib::Overflow> {
    out.put(b"; ")?;
    out.put(&help_for(parts, name))
}
fn mcp_help_suffix(
    parts: &crate::root::Parts,
    name: &[u8],
    out: &mut skein_lib::Writer,
) -> Result<(), skein_lib::Overflow> {
    if parts.is_mcp() { help_suffix(parts, name, out) } else { Ok(()) }
}

fn context_help_suffix(
    parts: &crate::root::Parts,
    words: &[&[u8]],
    out: &mut skein_lib::Writer,
) -> Result<(), skein_lib::Overflow> {
    if let Some(name) = mcp_known_tool(parts, words) { help_suffix(parts, name, out) } else { Ok(()) }
}

// A JSON caller may supply the checked name as one word, rather than argv.
fn mcp_known_tool(parts: &crate::root::Parts, words: &[&[u8]]) -> Option<&'static [u8]> {
    if !parts.is_mcp() {
        return None;
    }
    let command = if let [b"--json", command @ ..] = words { command } else { words };
    let first = command.first()?;
    for row in TOOLS {
        if *first == row.name {
            return Some(row.name);
        }
        let (group, verb) = crate::jig::table::name_words(row.name);
        if group == *first && verb == command.get(1).copied() {
            return Some(row.name);
        }
    }
    None
}

fn named_usage(
    parts: &crate::root::Parts,
    name: &[u8],
    why: &[u8],
    out: &mut skein_lib::Writer,
) -> Result<(), skein_lib::Overflow> {
    out.put(name)?;
    out.put(why)?;
    help_suffix(parts, name, out)
}

fn unknown_flag(
    words: &[&[u8]],
    at: u16,
    out: &mut skein_lib::Writer,
    parts: &crate::root::Parts,
) -> Result<(), skein_lib::Overflow> {
    if let Some(name) = mcp_known_tool(parts, words) {
        return named_usage(parts, name, b": unknown argument", out);
    }
    let command = if let [b"--json", command @ ..] = words { command } else { words };
    if let [group, verb, args @ ..] = command
        && let Some(flag) = args.get(usize::from(at))
    {
        match (*group, *verb, *flag) {
            (b"chat", b"start", b"--way") => {
                return out.put(b"chat start takes no --way: a chat's exits are the project's ways");
            }
            (b"chat", b"start", b"--charter") => {
                return out.put(b"chat start takes no --charter; --template starts Ask temper alone");
            }
            (b"work", b"start", flag) if flag.len() <= 64 && flag_name(flag) => {
                out.put(b"work start: unknown flag ")?;
                return out.put(flag);
            }
            _ => {}
        }
    }
    out.put(USAGE)
}
fn flag_name(flag: &[u8]) -> bool {
    for byte in flag {
        if !byte.is_ascii_alphanumeric() && *byte != b'-' && *byte != b'_' {
            return false;
        }
    }
    true
}
#[derive(Clone, Copy)]
enum ArgumentRule {
    Value { long: bool },
    Missing,
    Twice,
    Many,
}
fn argument_refusal(
    tool: u8,
    form: u8,
    argument: u8,
    rule: ArgumentRule,
    out: &mut skein_lib::Writer,
    parts: &crate::root::Parts,
) -> Result<(), skein_lib::Overflow> {
    let row = TOOLS.get(usize::from(tool)).ok_or(skein_lib::Overflow)?;
    let args = row.forms.get(usize::from(form)).ok_or(skein_lib::Overflow)?;
    let spec = args.get(usize::from(argument)).ok_or(skein_lib::Overflow)?;
    if row.name == crate::way::args::START.name
        && spec.name == b"budget"
        && let ArgumentRule::Missing = rule
    {
        out.put(b"work start needs --budget AMOUNT or --as-allowed")?;
        return help_suffix(parts, row.name, out);
    }
    // The prefix and final newline leave 227 of the error's 240 bytes.
    let mut measured = skein_lib::Writer::measure(227);
    let help_call = help_for(parts, row.name);
    let compact = argument_words(rule, row, spec, false, &help_call, &mut measured).is_err();
    argument_words(rule, row, spec, compact, &help_call, out)
}
fn argument_words(
    rule: ArgumentRule,
    row: &Tool,
    spec: &crate::jig::table::Argument,
    compact: bool,
    help_call: &[u8],
    out: &mut skein_lib::Writer,
) -> Result<(), skein_lib::Overflow> {
    use crate::jig::{
        help,
        table::{Occurs, Place},
    };
    let short_words =
        match rule {
            ArgumentRule::Value { .. } if compact && spec.place != Place::Switch => {
                if let Kind::Word { set } = spec.kind { Some(set.len()) } else { None }
            }
            ArgumentRule::Value { .. } | ArgumentRule::Missing | ArgumentRule::Twice | ArgumentRule::Many => None,
        };
    out.put(row.name)?;
    out.put(b": ")?;
    if spec.place != Place::Positional {
        out.put(b"--")?;
    }
    out.put(spec.name)?;
    // A word flag's inline alternatives would repeat the choices in its value refusal.
    let show_operand = if let ArgumentRule::Value { .. } = rule
        && let Kind::Word { .. } = spec.kind
        && spec.place == Place::Flag
        && spec.shown.contains(&b'|')
    {
        false
    } else {
        !compact || short_words.is_some()
    };
    if show_operand && !spec.shown.is_empty() {
        out.put(b" ")?;
        out.put(spec.shown)?;
    }
    match rule {
        ArgumentRule::Missing => out.put(b" is required")?,
        ArgumentRule::Twice => out.put(b" may be given only once")?,
        ArgumentRule::Many => match spec.occurs {
            Occurs::Repeated { most } => {
                out.put(b" takes at most ")?;
                out.put(skein_lib::Decimal::of(u64::from(most)).as_bytes())?;
                out.put(b" values")?;
            }
            Occurs::Required | Occurs::Optional => out.put(b" takes one value")?,
        },
        ArgumentRule::Value { long } => {
            if spec.place == Place::Switch {
                out.put(b" is a switch: omit it or use true in --call")?;
            } else if let Some(count) = short_words {
                out.put(b" takes one of ")?;
                out.put(skein_lib::Decimal::of(skein_lib::len_u64(count)).as_bytes())?;
                out.put(if spec.name == b"reason" { b" reasons" } else { b" words" })?;
            } else if row.name == b"account declare" && (spec.name == b"adapter" || spec.name == b"name") {
                out.put(if long { b" is too long" } else { b" has an invalid value" })?;
            } else {
                out.put(b" takes ")?;
                help::argument_type(row, spec, out)?;
                help::argument_bound(spec, &crate::limits::tools(), out)?;
            }
        }
    }
    out.put(if short_words.is_some() { b", listed by " } else { b"; " })?;
    out.put(help_call)
}
pub const USAGE: &[u8] = b"usage: temper ctl DIR GROUP VERB [ARGUMENT...]; temper ctl help GROUP VERB prints one tool";

/// Check application argument rules after the generic argv or JSON parser.
/// # Errors
/// Returns the selected tool's usage error before a call is sent.
pub fn check_application(call: &Call) -> Result<(), Usage> {
    let tool = TOOLS.get(usize::from(call.tool)).ok_or(Usage::Tool)?;
    crate::finding::check(call)?;
    crate::way::args::check(call)?;
    crate::documents::check(call)?;
    if tool.name == crate::landing::history::HISTORY.name {
        crate::landing::history::check(call)?;
    }
    if tool.name == MCP.name
        && let Some(crate::jig::call::Value::Duration(most)) = crate::jig::call::value(call, 0)
        && (*most < skein_lib::Duration::from_secs(1) || *most > crate::limits::MCP_WAIT_MOST)
    {
        return Err(Usage::Rows { tool: call.tool, form: call.form, argument: 0 });
    }
    Ok(())
}
