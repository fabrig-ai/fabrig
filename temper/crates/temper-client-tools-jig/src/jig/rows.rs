//! The read and host-tool records, in their published order.
use super::table::{
    Keyed, Kind,
    Occurs::{Optional, Repeated, Required},
    Reach, Tool, flag, positional, switch,
};
use jig_client::contract::WaitKind;
/// Worker shorthands (client/ctl/workers.md, 1–3).
pub const WORKER_LIST_AT: u8 = 101;
pub const WORKER_ADD_AT: u8 = 102;
pub const WORKER_PLACES_AT: u8 = 103;
pub const WORKER_REMOVE_AT: u8 = 104;
pub const WORKER_PAUSE_AT: u8 = 109;
pub const WORKER_DRAIN_AT: u8 = 110;
pub const WORKER_RESUME_AT: u8 = 111;
pub const WORKER_LIST: Tool = Tool {
    name: b"worker list",
    line: b"Read the workers not withdrawn, in number order",
    prints: b"A line per worker: WORKER, its places, up since TIME, down since TIME or down, its runs' count, then paused, draining or drained when not taking; and `digest: workers`",
    result: b"workers",
    forms: &[&[
        flag(b"since", b"DIGEST", Kind::Digest, Optional, b"Wait until it differs from the read that printed DIGEST"),
        flag(b"until", b"CONDITION", Kind::Condition, Optional, b"Wait until it holds: drained:WORKER, paused:WORKER, or changed"),
        flag(b"timeout", b"DURATION", Kind::Duration, Optional, b"How long a wait lasts; 300 seconds when absent, at most 3600"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: DEPLOYMENT_CENSUS.area,
    notes: b"Runs are those of the connected host of the worker's name.\nJSON gives each worker not withdrawn, with its runs' count and pause:\ntaking, paused, draining or drained. The digest covers these rows.\nWaits on the deployment's watch. paused:WORKER holds for paused,\ndraining or drained; drained:WORKER holds for drained. An unknown\nlive worker in a condition is a usage error (exit 1) before watching.\n",
};
pub const WORKER_ADD: Tool = Tool {
    name: b"worker add",
    line: b"Add a worker, or bring a withdrawn one back at its number",
    prints: b"`worker WORKER: revision R`, the new revision",
    result: b"change_settings",
    forms: &[&[
        positional(b"worker", b"WORKER", Kind::Worker, Required, b"The worker's name"),
        flag(b"places", b"PLACES", Kind::Places, Required, b"The worker's places"),
        flag(b"digest", b"SHA256", Kind::Sha256, Required, b"The SHA-256 of the worker's secret"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: DEPLOYMENT_CENSUS.area,
    notes: b"Make the secret on the worker's own machine as temper help server says;\nthe digest is its SHA-256. A worker started first redials until added.\nChanges one setting against the newest revision read; running work stays.\n",
};
pub const WORKER_PLACES: Tool = Tool {
    name: b"worker places",
    line: b"Change a worker's places",
    prints: b"`worker WORKER: revision R`, the new revision",
    result: b"change_settings",
    forms: &[&[
        positional(b"worker", b"WORKER", Kind::Worker, Required, b"The live worker's name"),
        positional(b"places", b"PLACES", Kind::Places, Required, b"The worker's new places"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: DEPLOYMENT_CENSUS.area,
    notes: b"A linked worker takes its new places at its next start.\nChanges one setting against the newest revision read; running work stays.\n",
};
pub const WORKER_REMOVE: Tool = Tool {
    name: b"worker remove",
    line: b"Remove a worker, withdrawn at its number",
    prints: b"`worker WORKER: revision R`, the new revision",
    result: b"change_settings",
    forms: &[&[positional(b"worker", b"WORKER", Kind::Worker, Required, b"The live worker's name")]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: DEPLOYMENT_CENSUS.area,
    notes: b"Stop a linked worker first; its runs end interrupted.\nChanges one setting against the newest revision read; running work stays.\n",
};
pub const WORKER_PAUSE: Tool = Tool {
    name: b"worker pause",
    line: b"Ask a linked worker to take no new run or job; its runs go on",
    prints: b"`worker WORKER: asked to pause`",
    result: b"pause_worker",
    forms: WORKER_REMOVE.forms,
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: false },
    area: DEPLOYMENT_CENSUS.area,
    notes: b"A worker's restart ends its pause.\nAn ask is no settings change: no key, no revision, no retry.\n",
};
pub const WORKER_DRAIN: Tool = Tool {
    name: b"worker drain",
    line: b"Ask a linked worker to take no new work and drain",
    prints: b"`worker WORKER: asked to drain`, then `worker list --until drained:WORKER`",
    result: b"pause_worker",
    forms: WORKER_REMOVE.forms,
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: false },
    area: DEPLOYMENT_CENSUS.area,
    notes: b"Each run stops at its turn's end; what is left is cut at the worker's\ndrain bound. A drained worker stays linked and takes nothing until\nworker resume or its stop, which then finds nothing to drain.\nAn older build is kept from new work but not drained.\nAn ask is no settings change: no key, no revision, no retry.\n",
};
pub const WORKER_RESUME: Tool = Tool {
    name: b"worker resume",
    line: b"Ask a linked worker to take work again",
    prints: b"`worker WORKER: asked to take work again`",
    result: b"pause_worker",
    forms: WORKER_REMOVE.forms,
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: false },
    area: DEPLOYMENT_CENSUS.area,
    notes: b"A run already asked to stop still stops at its turn's end.\nAn ask is no settings change: no key, no revision, no retry.\n",
};
/// Deployment census (client/ctl/tools-reads.md, 1; client/ctl/results.md, 1 and 2).
pub const DEPLOYMENT_CENSUS_AT: u8 = 95;
pub const DEPLOYMENT_CENSUS: Tool = Tool {
    name: b"deployment census",
    line: b"Read the store's census in the deployment's document",
    prints: b"`census at commit N, writes since commit S`, then a line per keyspace in prefix order; `no census yet` before the first report",
    result: b"census",
    forms: &[&[]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 3,
    notes: b"Needs a deployment role; jig's refusal exits 2 without one.\nPrefixes print in lower-case hex, - for the empty prefix or no name.\nHeads print H:R,H:R, - for an unnumbered head, heads - for none.\nJSON keeps the census whole, or null before the first report.\n",
};
/// Read the deployment's budgets from the live `me`, or set them with a keyed act.
pub const SET_BUDGETS_AT: u8 = 136;
pub const DEPLOYMENT_BUDGETS_AT: u8 = 137;
pub const DEPLOYMENT_BUDGETS: Tool = Tool {
    name: b"deployment budgets",
    line: b"Read whether the deployment's budgets are on",
    prints: b"`budgets on` or `budgets off`",
    result: b"budgets",
    forms: &[&[]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: DEPLOYMENT_CENSUS.area,
    notes: b"Any signed-in party can read the switch. Other ctl reads still show\nbudgets, pools and spend when it is off.\n",
};
pub const SET_BUDGETS: Tool = Tool {
    line: b"Turn the deployment's budgets on or off",
    forms: &[&[positional(
        b"budgets",
        b"on|off",
        Kind::Word { set: &[b"on", b"off"] },
        Required,
        b"The switch's new state",
    )]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    notes: b"Only an owner of the deployment can set the switch.\n",
    ..DEPLOYMENT_BUDGETS
};
pub const ME: Tool = Tool {
    name: b"me",
    line: b"Read your party: its projects, what it may start, and what waits on it",
    prints: b"`party N`, its login and name, `sign-in expires: U` in UTC, its projects and bounds, what waits on it, the requests' retention, the providers it may use, and `digest: me`",
    result: b"me",
    forms: &[&[
        flag(b"since", b"DIGEST", Kind::Digest, Optional, b"Wait until it differs from the read that printed DIGEST"),
        flag(b"until", b"CONDITION", Kind::Condition, Optional, b"Wait until it holds: waiting, or changed"),
        flag(b"timeout", b"DURATION", Kind::Duration, Optional, b"How long a wait lasts; 300 seconds when absent, at most 3600"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Read it first: it gives the project and provider numbers other\ncalls take, and how long the engine keeps a keyed request.\n",
};
pub const INBOX: Tool = Tool {
    name: b"inbox",
    line: b"Read what waits on your party, then its updates",
    prints: b"A line per item, its task and what waits; a question's words, cut and marked past the line's bound, then `read whole: task activity TASK` when cut and `answer: task answer TASK N TEXT`; a person task's `read: task show TASK`; unattended chats' standing offers with their accepts on the first page; then `read on with: inbox ... --after CURSOR` or `no more`, and, unfiltered, `digest: inbox`",
    result: b"inbox",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Optional, b"Only this project"),
        flag(b"kind", b"questions|proposals|escalations|person-tasks|results|replies|offers", Kind::Group, Optional, b"Only this group"),
        flag(b"root", b"TASK", Kind::Number, Optional, b"Only what waits under this goal, or offers of this chat, by its task number"),
        flag(b"after", b"CURSOR", Kind::Cursor, Optional, b"The cursor a page printed, to read on"),
        flag(b"since", b"DIGEST", Kind::Digest, Optional, b"Wait until it differs from the read that printed DIGEST"),
        flag(b"until", b"CONDITION", Kind::Condition, Optional, b"Wait until it holds: waiting, updates, or changed"),
        flag(b"timeout", b"DURATION", Kind::Duration, Optional, b"How long a wait lasts; 300 seconds when absent, at most 3600"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Questions, proposals, escalations and person tasks come first.\nA chat's card is a person task; under it, `asks about task T's question Q` names the question it asks about.\nUnattended chats' offers follow the needs on the first page only;\n--kind offers prints them alone. Updates (results and replies)\nfollow once needs are read whole. A page holds at most 32 inbox\nrows, apart from offers. A filtered or continued read has no digest:\nwait on the inbox unfiltered.\n",
};
pub const WAITS_AT: u8 = 116;
pub(crate) const WAIT_KINDS: [WaitKind; 12] = [
    WaitKind::Party,
    WaitKind::Question,
    WaitKind::Dependency,
    WaitKind::Resource,
    WaitKind::Account,
    WaitKind::Host,
    WaitKind::Delegate,
    WaitKind::News,
    WaitKind::Step,
    WaitKind::Room,
    WaitKind::Turn,
    WaitKind::SignOff,
];
const WAIT_KIND_WORDS: [&[u8]; 12] = {
    let [party, question, dependency, resource, account, host, delegate, news, step, room, turn, sign_off] = WAIT_KINDS;
    [
        wait_kind_word(party),
        wait_kind_word(question),
        wait_kind_word(dependency),
        wait_kind_word(resource),
        wait_kind_word(account),
        wait_kind_word(host),
        wait_kind_word(delegate),
        wait_kind_word(news),
        wait_kind_word(step),
        wait_kind_word(room),
        wait_kind_word(turn),
        wait_kind_word(sign_off),
    ]
};
pub(crate) const fn wait_kind_word(value: WaitKind) -> &'static [u8] {
    match value {
        WaitKind::Party => b"party",
        WaitKind::Question => b"question",
        WaitKind::Dependency => b"dependency",
        WaitKind::Resource => b"resource",
        WaitKind::Account => b"account",
        WaitKind::Host => b"host",
        WaitKind::Delegate => b"delegate",
        WaitKind::News => b"news",
        WaitKind::Step => b"step",
        WaitKind::Room => b"room",
        WaitKind::Turn => b"turn",
        WaitKind::SignOff => b"sign-off",
    }
}

pub const WAITS: Tool = Tool {
    name: b"waits",
    line: b"Read a project's live waits, overdue first",
    prints: b"The project's waits and the page's time; a line per wait with its task, kind, object, since, bound and who hears, then a continuation if there is another page",
    result: b"waits",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(
            b"kind",
            b"party|question|dependency|resource|account|host|delegate|news|step|room|turn|sign-off",
            Kind::Word { set: &WAIT_KIND_WORDS },
            Optional,
            b"Only waits of this kind",
        ),
        flag(b"party", b"PARTY", Kind::Number, Optional, b"Only waits at or heard by this party or its roles"),
        flag(b"due", b"DURATION", Kind::Duration, Optional, b"Only waits with bounds due within this duration, including those already past; at most 30 days"),
        flag(b"after", b"CURSOR", Kind::Cursor, Optional, b"The cursor a page printed, to read on with the same filters"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Overdue waits come first, then the other bounded waits, then those\nwithout a bound. Within each group, waits are by bound if any,\nthen by task. Continued pages use the first page's time.\n",
};
pub const TASKS: Tool = Tool {
    name: b"task list",
    line: b"Read a project's tasks, a line each",
    prints: b"A line per task, its number, kind and phase, then `read on with: task list ... --after CURSOR` or `no more`. An empty page that goes on prints `none on this page; read on with: task list ... --after CURSOR`. The first page of live tasks also has a digest",
    result: b"tasks",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(b"label", b"chat|goal", Kind::Word { set: &[b"chat", b"goal"] }, Optional, b"Only chats, or only goals"),
        switch(b"tracked", b"Only tracked tasks"),
        switch(b"mine", b"Only the tasks your party asked for"),
        switch(b"ended", b"Ended tasks, not live ones: a project's ended goals; ended chats with --mine, a task's ended delegates with --parent"),
        flag(b"order", b"activity|priority", Kind::Order, Optional, b"By last activity or by priority; by number when absent"),
        flag(b"after", b"CURSOR", Kind::Cursor, Optional, b"The cursor a page printed, to read on"),
        flag(b"parent", b"TASK", Kind::Number, Optional, b"Only this task's delegates"),
        flag(b"since", b"DIGEST", Kind::Digest, Optional, b"Wait until it differs from the read that printed DIGEST"),
        flag(b"until", b"CONDITION", Kind::Condition, Optional, b"Wait until it holds: changed"),
        flag(b"timeout", b"DURATION", Kind::Duration, Optional, b"How long a wait lasts; 300 seconds when absent, at most 3600"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"A page holds at most 32 tasks. Live and ended tasks are read apart.\nOnly the first page of live tasks has a digest to wait on.\n",
};
pub const TASK: Tool = Tool {
    name: b"task show",
    line: b"Read a task: its state, what it waits on, and the acts you may take",
    prints: b"`task N`, its kind, phase, project and tracking, its fields, `acts:` and a digest; each part asked for after it, with its own digest",
    result: b"task",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        switch(b"tree", b"Add its live tree of delegates"),
        flag(b"activity", b"COUNT", Kind::Count, Optional, b"Add its latest COUNT lines of activity"),
        switch(b"run", b"Add its live run"),
        switch(b"output", b"Add its processes and the first page of their kept output"),
        flag(b"since", b"DIGEST", Kind::Digest, Optional, b"Wait until it differs from the read that printed DIGEST"),
        flag(b"until", b"CONDITION", Kind::Condition, Optional, b"Wait until it holds: ended, waiting-on-me, held, replied, offered, phase:PHASE, or changed. PHASE is a live phase in any case: waiting, idle, due, preparing, claimed, running, backing-off (or BackingOff), active, closing or held"),
        flag(b"timeout", b"DURATION", Kind::Duration, Optional, b"How long a wait lasts; 300 seconds when absent, at most 3600"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"`acts:` lists the calls the engine offers your party, ready to copy.\nAn act marked `(no tool)` has no tool here yet; one followed by a\ncolon and a reason is refused as it stands; one marked `proposed\nto` asks another party first. A change task adds `next:` and the\ncall that reads its change. An ended task prints its result.\nA model choice with a named speed ends with `at SPEED`.\nA chat in its own copy lists handed and sent files after its documents.\nText reads and waits fill `asked:` from the specification within their output\nbounds. If words remain, `task text TASK --field specification --from OFFSET`\nreads on from the first undisplayed byte. JSON keeps the bounded overview\nand its digest.\n",
};
pub const CHAT: Tool = Tool {
    name: b"chat show",
    line: b"Read a chat's conversation from its end",
    prints: b"The conversation, oldest line first: each turn's conversation words, each run's start and end, then `read on with: chat show TASK --before CURSOR` or `no more`",
    result: b"chat",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The chat's task number"),
        flag(b"before", b"CURSOR", Kind::Cursor, Optional, b"The cursor a page printed, to read further back"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Each page is older than the one before it. A run still writing\nadds its words so far. Read the brief supplied to the run and its system text with task turn TASK A.T,\nincluding charter document sections and their recorded commits.\nRead task activity TASK to find its attempt and turn as A.T, then\ntask turn TASK A.T for its parts and printed continuations.\nTool inputs, outcomes and result summaries are read with task turn TASK TURN;\nthey consume no conversation words budget. JSON leaves those payload fields null.\n",
};
pub const ACTIVITY: Tool = Tool {
    name: b"task activity",
    line: b"Read a task's activity from its end",
    prints: b"A line per event, oldest first, then `read on with: task activity TASK --before CURSOR` or `no more`",
    result: b"activity",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(b"before", b"CURSOR", Kind::Cursor, Optional, b"The cursor a page printed, to read further back"),
        flag(b"limit", b"COUNT", Kind::Count, Optional, b"At most COUNT lines"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"A turn's conversation prints whole; read its supplied system text with task turn TASK TURN.\nEach part is cut at 64 KB with `read on with:`;\na turn past a page's bytes prints as its size and\n`read with: task turn TASK TURN`.\nWith `--limit`, the page keeps its last COUNT lines, and `read on\nwith:` repeats the read without the limit.\n",
};
pub const TASK_RUNS_AT: u8 = 120;
pub const TASK_RUNS: Tool = Tool {
    name: b"task runs",
    line: b"Read a task's attempts and what their runs were told from",
    prints: b"Each attempt, oldest first: when claimed, started and ended and how, its build, settings revision, project charter set and source or none, and guides or `guides: unreported`; then `read on with: task runs TASK --after CURSOR` or `no more`",
    result: b"runs",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(b"after", b"CURSOR", Kind::Cursor, Optional, b"The cursor a page printed, to read on"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Each guide names its repository, commit, path, bytes, whether whole and its SHA-256.\nPages follow task history; a page can have no attempts and still have a cursor.\n",
};
pub const TURN: Tool = Tool {
    name: b"task turn",
    line: b"Read one turn of a task's run, part by part",
    prints: b"With --part, a cut part first prints `part P page N of M holds B bytes;` and the bytes left with the call that reads on, or `no more`; then a turn's header, then its words including the brief supplied to the run, calls and results in order; a cut part ends with `N bytes left; read on with: task turn TASK TURN --part PART --from OFFSET` or `no more`",
    result: b"turn",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        positional(b"turn", b"TURN", Kind::Turn, Required, b"The attempt and turn, as A.T, as task activity prints them"),
        flag(b"part", b"PART", Kind::Number, Optional, b"Only this part"),
        flag(b"from", b"OFFSET", Kind::Number, Optional, b"From this byte of the part"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Read task activity TASK to find the attempt and turn as A.T, then\ntask turn TASK A.T. Archived turn text includes the brief supplied to the run,\nwith the selected charter-part instructions, charter document sections and\ntheir recorded commits. These are the retained supplied words. Older turns\nthat did not retain system text have that context unavailable; task text\nand current settings cannot recover it.\nA part prints at most 65536 bytes at a time. A turn past ctl's\nbound prints its size and `past the limit; report it`, and one it\ncannot decode `unreadable; report it`, both with exit 0: report\neither as a finding.\n",
};
pub const TASK_OUTPUT_AT: u8 = 140;
pub const TASK_OUTPUT: Tool = Tool {
    name: b"task output",
    line: b"Read a task's processes and a page of their kept output",
    prints:
        b"Process labels, endings and durations, then kept stdout and stderr in order; a call to read on, or `no more`",
    result: b"task-output",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(b"process", b"A.P", Kind::Process, Optional, b"Start with this attempt and process"),
        flag(b"after", b"CURSOR", Kind::Cursor, Optional, b"The output cursor a page printed, to read on"),
        flag(b"from", b"OFFSET", Kind::Number, Optional, b"The byte offset printed by the previous page"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Follow the printed call until no more. Kept output is dropped with the task's turns.\n",
};
pub const RUN: Tool = Tool {
    name: b"task run",
    line: b"Read a task's live run: its attempt, its call in flight, its words so far",
    prints: b"`run: A` or `run: none`, the call in flight, the words so far, and `digest: run`",
    result: b"run",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(b"since", b"DIGEST", Kind::Digest, Optional, b"Wait until it differs from the read that printed DIGEST"),
        flag(b"until", b"CONDITION", Kind::Condition, Optional, b"Wait until it holds: ended, or changed"),
        flag(
            b"timeout",
            b"DURATION",
            Kind::Duration,
            Optional,
            b"How long a wait lasts; 300 seconds when absent, at most 3600",
        ),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"With `--until ended`, it returns when the run ends, or at once when the task has no live run; a watch that ends with no read of it delivered is refused: `gone`, status 2.\n",
};
pub const SIGN_IN: Tool = Tool {
    name: b"sign-in",
    line: b"Sign in with a person's link, a service link or a service file",
    prints: b"Your party, as me prints it",
    result: b"sign_in",
    forms: &[
        &[positional(b"file", b"FILE", Kind::File, Required, b"A file holding a person's or service's link, or - for stdin")],
        &[flag(b"service", b"FILE", Kind::File, Required, b"The private file party make wrote")],
    ],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: true },
    area: 1,
    notes: b"Writes the token, engine's address and party into DIR.\nA person's link signs in once and expires. A held token refuses it\nbefore sending, leaving it unspent: run `temper ctl DIR sign-out`\nfirst, or use another directory. `the sign-in link was refused`\n(exit 1) says whether the link was used, expired, or unknown; other\nrefusals give no reason. For a fresh link, use temper-box serve or\nask with `temper ctl DIRECTORY link --out FILE` when signed in.\nWith all sign-ins in use, it says when the earliest ends and when\nthe link expires. The link's file stays as it was.\nA service link from `party reissue` signs in as the service, even\nin a signed-in DIR. If refused, an owner can replace it with\n`temper ctl DIRECTORY party reissue PARTY --out FILE`.\n`--service FILE` takes party make's owner-only file instead; it\nrefuses any other form or mode before sending.\n",
};
pub const LINK: Tool = Tool {
    name: b"link",
    line: b"Write a fresh one-time sign-in link to a private file",
    prints: b"sign-in link written to FILE; it signs in once, until U; JSON: file and expires",
    result: b"link",
    forms: &[&[flag(b"out", b"FILE", Kind::File, Required, b"A new private file for the sign-in link")]],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: false },
    area: 1,
    notes: b"DIR must be signed in. FILE existing refuses before anything is sent.\nThe host writes the link's URL to FILE at 0o600 and makes it durable\nbefore success prints. The link is never printed or passed in argv.\nIt signs in DIR's party once, until U, in universal time to the second.\nAsking again replaces the previous asked link. The engine gives a\nlink to a person's sign-in alone, where its printed link is enabled.\n",
};
pub const SIGN_OUT: Tool = Tool {
    name: b"sign-out",
    line: b"End the sign-in and leave the token empty",
    prints: b"Nothing",
    result: b"sign_out",
    forms: &[&[]],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: true },
    area: 1,
    notes: b"It sends none of the requests DIR keeps. If the engine answers\nand refuses the token, it still empties token, exits 0 and prints\nnothing: the sign-in is over either way. With no engine answer,\nit keeps token and exits 1, naming the address that did not answer.\nUse sign-out before a link's sign-in into an already signed-in DIR.\n",
};
pub const PENDING: Tool = Tool {
    name: b"pending",
    line: b"List the requests DIR keeps, without reaching the engine",
    prints: b"A line per kept request, `OP, party N, first sent T` or `OP, party N, not sent`; nothing when DIR keeps none",
    result: b"pending",
    forms: &[&[]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"It reads DIR's store alone: it takes no lock, signs in to nothing\nand sends nothing. Records these tools cannot read are counted,\nnever listed: `N kept records these tools cannot read; a call that\nsends drops them`, with exit 0. A store that cannot be read exits\n1.\n",
};
pub const HELP: Tool = Tool {
    name: b"help",
    line: b"Read the page ctl and the groups, a group's tools, or one tool's record",
    prints: b"The page ctl, then a line per group; with GROUP, its tools; with GROUP VERB, the tool's record",
    result: b"help",
    forms: &[&[
        positional(b"group", b"GROUP", Kind::Literal, Optional, b"A group, as help lists them"),
        positional(b"verb", b"VERB", Kind::Literal, Optional, b"One of the group's tools, as help GROUP lists them"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"It takes no DIR. With --json, it prints the groups, a group's records\nor a tool's, as a JSON array, each record whole with every form.\n",
};
// Landing values a start may name (client/ctl/ways.md, 1).
pub const CI: super::table::Argument = flag(
    b"ci",
    b"yes|no",
    Kind::Word { set: &[b"yes", b"no"] },
    Optional,
    b"Require passing CI for the work's landings",
);
pub const UP_TO_DATE: super::table::Argument = flag(
    b"up-to-date",
    b"yes|no",
    Kind::Word { set: &[b"yes", b"no"] },
    Optional,
    b"Require the landing to be up to date",
);
pub const APPROVAL: super::table::Argument = super::table::repeated(
    b"approval",
    b"ROLE:PEOPLE|none",
    Kind::Literal,
    4,
    b"An approval by owner or a numbered role; repeat for different roles, or give none alone",
);
pub const WORK_BUDGET: super::table::Argument =
    flag(b"budget", b"AMOUNT", Kind::Amount, Optional, b"The work's spend, as task show prints it; or --as-allowed");
pub const WORK_ALLOWED: super::table::Argument =
    switch(b"as-allowed", b"Take all your role allows instead of a named budget");
pub const WORK_DEADLINE: super::table::Argument =
    flag(b"deadline", b"TIME", Kind::Literal, Optional, b"UTC to the minute, as 2026-10-24T17:00Z");
pub const WORK_NO_DEADLINE: super::table::Argument =
    switch(b"no-deadline", b"Give the work no deadline; the alternative to --deadline");
pub const WORK_PRIORITY: super::table::Argument = flag(
    b"priority",
    b"PRIORITY",
    Kind::NumberRange { min: 0, max: 4_294_967_295 },
    Optional,
    b"Override the work's priority",
);

pub const CHAT_CREATE: Tool = Tool {
    name: b"chat start",
    line: b"Start a chat with a copy, or a template chat without one",
    prints: b"`done: task N, chat`, then the source and save notice for a chat with a copy; with a template, `proposed: PROPOSAL, to RECIPIENT` when another party must agree",
    result: b"chat_create",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(
            b"template",
            b"TEMPLATE",
            Kind::NameOrNumber { min: 0, max: u64::MAX },
            Optional,
            b"The offered template for a chat without a copy",
        ),
        positional(b"text", b"TEXT", Kind::Text, Required, b"The opening words"),
        super::table::Argument { line: b"A model the chat may use, as model list shows it", ..MODEL },
        super::table::Argument { line: b"An effort that model offers", ..EFFORT },
        super::table::repeated(
            b"sub-agent",
            b"MODEL[:EFFORT]",
            Kind::Text,
            64,
            b"Sub-agent choices: each model once, its effort optional as --model's",
        ),
        SPEED,
        SUBAGENT_SPEED,
        WORK_BUDGET,
        WORK_ALLOWED,
        WORK_DEADLINE,
        WORK_NO_DEADLINE,
        WORK_PRIORITY,
        CI,
        UP_TO_DATE,
        APPROVAL,
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"--effort needs --model; omitted, it takes the model's default effort.
--model wins every run; otherwise keep the recipe or template choice.
--sub-agent replaces first sub-agents; it needs --template and --model.
Two distinct models from model list:
--sub-agent MODEL_A:EFFORT_A --sub-agent MODEL_B:EFFORT_B
Available choices only: they neither start children nor assign by order.
The parent's sub_agent selects optional llm; omitted, main's model/effort.
Each model has one child effort; multiple children may use that choice.
--speed needs --model; --sub-agent-speed needs a model from --sub-agent.
Choose a speed from model list, or standard. Faster costs more.
Omitted: the charter's speed or the model's default.
Omit --template for a chat in its own copy. A start from the asking template
can be proposed. Unknown templates name the chat templates; other refusals
name the project's ways (exit 1).
Then task show TASK --until replied.
",
};
pub const MESSAGE: Tool = Tool {
    name: b"task message",
    line: b"Send words to a task or files to a chat",
    prints: b"Each `sent file K: NAME, SIZE bytes`, then `done: task N, message` if it took words",
    result: b"message",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        positional(b"text", b"WORDS", Kind::Text, Optional, b"The words; required when there is no --file"),
        super::table::repeated(b"file", b"PATH", Kind::Path, 16, b"A regular file to send to a chat in its own copy"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"All paths must be readable regular files, each at most 1048576 bytes locally.
Files are sent in order, then the words, if any. If a file is refused, files
already admitted stay waiting and the words aren't sent.
Words to a change reach its producer when the producer is active or held while active.
An act that is not offered exits 2: task message: task N takes no words; to direct it, amend it: task amend N --spec FILE REASON
",
};
pub const CLOSE: Tool = Tool {
    name: b"chat close",
    line: b"Close a chat: move the delegates you name to your party, cancel the rest",
    prints: b"`done: task N, close`",
    result: b"close",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The chat's task number"),
        super::table::repeated(b"move", b"TASK", Kind::Number, 8, b"A live delegate to move to your party"),
        flag(b"reason", b"TEXT", Kind::Text, Optional, b"Why; empty when absent"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"Every live delegate that `--move` does not name is cancelled with\nthe chat. A `--move` naming no live delegate fails, `move is not a\nlive delegate` (exit 1).\n",
};
/// Numbered questions and revisioned person contracts have distinct answer forms.
pub const ANSWER: Tool = Tool {
    name: b"task answer",
    line: b"Answer a numbered question or a revisioned person task",
    prints: b"`done: task N, answer`",
    result: b"answer",
    forms: &[
        &[
            positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
            positional(
                b"question",
                b"QUESTION",
                Kind::Number,
                Required,
                b"The question's number, as the inbox prints it",
            ),
            positional(b"text", b"TEXT", Kind::Text, Required, b"The answer"),
        ],
        &[
            positional(b"task", b"TASK", Kind::Number, Required, b"The person task's number"),
            flag(b"rev", b"REV", Kind::Number, Required, b"The person-task revision shown by task show"),
            positional(b"choice", b"CHOICE", Kind::Number, Required, b"The contract's choice code"),
            positional(b"text", b"TEXT", Kind::Text, Required, b"The reason for this choice"),
        ],
        &[
            positional(b"task", b"TASK", Kind::Number, Required, b"The person task's number"),
            flag(b"rev", b"REV", Kind::Number, Required, b"The person-task revision shown by task show"),
            positional(b"text", b"TEXT", Kind::Text, Required, b"The answer in words"),
        ],
        &[
            positional(b"task", b"TASK", Kind::Number, Required, b"The person task's number"),
            flag(b"rev", b"REV", Kind::Number, Required, b"The person-task revision shown by task show"),
            flag(
                b"approve",
                b"STATE",
                Kind::Literal,
                Required,
                b"The exact approval state, as lowercase hexadecimal; empty is an empty state",
            ),
            positional(b"text", b"TEXT", Kind::Text, Optional, b"An optional explanation"),
        ],
        &[
            positional(b"task", b"TASK", Kind::Number, Required, b"The person task's number"),
            flag(b"rev", b"REV", Kind::Number, Required, b"The person-task revision shown by task show"),
            flag(b"cannot", b"REASON", Kind::Text, Required, b"Why the task cannot be done"),
        ],
    ],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 1,
    notes: b"Read task show first. A role-addressed person task must be taken
with task take before answering; task hand-back returns it to the role.
Use the printed revision: a changed contract refuses a stale answer.
Choice codes belong to the contract; TEXT explains the choice.
CHOICE answers only a task with choices; a task taking words is answered with TEXT alone.
TEXT's bound is the most any call takes; a person task may ask for less:
task show prints what it asks, and a refusal past it names the bound.
",
};
pub const DECIDE: Tool = Tool {
    name: b"proposal decide",
    line: b"Decide a proposal",
    prints: b"`done: decide`, or `decided first:`, by whom, how and when, if its decision is retained",
    result: b"decide",
    forms: &[
        &[
            positional(b"proposal", b"PROPOSAL", Kind::Proposal, Required, b"The proposal, as the inbox prints it"),
            positional(
                b"outcome",
                b"accept|reject|pass-up",
                Kind::Word { set: &[b"accept", b"reject", b"pass-up"] },
                Required,
                b"The decision",
            ),
            positional(b"reason", b"REASON", Kind::Text, Optional, b"Why; sent with reject alone"),
            flag(
                b"running",
                b"stays|moves",
                Kind::Word { set: &[b"stays", b"moves"] },
                Optional,
                b"For a settings proposal: running work stays on its revision, or moves to the new one; stays when absent",
            ),
        ],
    ],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 1,
    notes: b"A decision asked again under its key prints its first answer.\nA retained decision, by your party or another, answers `decided first:`\nwith exit 0 and changes nothing. An unknown proposal answers exit 2:\nthis proposal isn't waiting; it may have been decided or replaced.\n",
};
/// Appended to the host's table so existing tool positions keep their meanings.
pub const WITHDRAW_AT: u8 = 108;
pub const WITHDRAW: Tool = Tool {
    name: b"proposal withdraw",
    line: b"Withdraw your own pending proposal",
    prints: b"`done: withdraw`, or `decided first:`, by whom, how and when, if its decision is retained",
    result: b"withdraw",
    forms: &[&[
        positional(b"proposal", b"PROPOSAL", Kind::Proposal, Required, b"Your party's proposal, pN/K"),
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project printed with the proposal"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 2,
    notes: b"Sends without reading the proposal. Only the signed-in party's pN/K\nmay be withdrawn; a task's or another party's key is usage, exit 1,\nnothing sent. A withdrawal asked again under its key prints its first\nanswer. A retained decision, including withdrawal, answers `decided first:`\nwith exit 0 and changes nothing. An unknown proposal or one of another\nproject answers exit 2: this proposal isn't waiting; it may have been\ndecided or replaced. A proposal's acts offer withdrawal to its maker alone.\n",
};
pub const RELEASE: Tool = Tool {
    name: b"task release",
    line: b"Lift a task's hold",
    prints: b"`done: task N, release`",
    result: b"release",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(b"hold", b"REV", Kind::Number, Required, b"The hold's revision, as the task prints it"),
        switch(b"again", b"Repeat an uncertain effect: only once you have checked it did not happen"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 1,
    notes: b"A task a party's hold holds is theirs to release, or a role's above\ntheirs: task show says whether you may. Releasing the stopped task\nitself lifts its hold, with every task the hold holds.\n",
};
/// Appended to the host's table so existing tool positions keep their meanings.
pub const MEASURE_AT: u8 = 117;
pub const MEASURE: Tool = Tool {
    name: b"task measure",
    line: b"Ask for one fresh measurement of what a held procedure judged",
    prints: RELEASE.prints,
    result: RELEASE.result,
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(b"hold", b"REV", Kind::Number, Required, b"The hold's revision, as the task prints it"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 1,
    notes: b"Lifts the procedure's own hold and asks it to measure its judgement\nonce more. It cannot lift a placed hold or settle an uncertain effect.\nA measurement asked again under its key prints its first answer.\n",
};
pub const LIFT: Tool = Tool {
    name: b"hold lift",
    line: b"Lift a placed hold you may lift",
    prints: b"`done: hold N lifted, COUNT released`",
    result: b"lift",
    forms: &[&[
        positional(b"hold", b"HOLD", Kind::Number, Required, b"Hold number, as task show prints it"),
        flag(b"rev", b"REV", Kind::Number, Required, b"Hold revision, as task show prints it"),
        switch(b"with-tasks", b"Also release every task it holds that nothing else holds"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 1,
    notes: b"Only the hold's owner, or a party whose role ranks above theirs,\nlifts it. Lifted alone, the tasks it holds stay held, each\nreleased with task release; with --with-tasks, every task it\nholds that nothing else holds runs again. A lift moves the hold's\nrevision.\n",
};
pub const STOP: Tool = Tool {
    name: b"task stop",
    line: b"Hold a task and every task below it, stopping their runs",
    prints: b"`done: task N, stop`",
    result: b"stop",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        positional(b"reason", b"REASON", Kind::Text, Required, b"Why"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 1,
    notes: b"Separate reason words are joined with spaces. Without a reason,\nusage exits 2 before sending anything.\nThe stop is a placed hold of yours over the task's subtree. The\ntasks stay held until task release of the stopped task lifts it,\nhold lift lifts it, or task cancel ends them.\n",
};
pub const CANCEL: Tool = Tool {
    name: b"task cancel",
    line: b"Cancel a task and its tree",
    prints: b"`done: task N, cancel`",
    result: b"cancel",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(
            b"grace",
            b"DURATION",
            Kind::Duration,
            Optional,
            b"How long its run may finish first; the engine's default when absent",
        ),
        positional(b"reason", b"REASON", Kind::Text, Required, b"Why"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 1,
    notes: b"A task that has ended refuses a cancel (exit 2), saying how it\nended. The same call again under its key prints its first answer,\nwhatever the task's state now.\n",
};
pub const TREE: Tool = Tool {
    name: b"task tree",
    line: b"Read a task's live tree: the task and each delegate its window holds, a line each",
    prints: b"`tree:`, the task, then a line per delegate; `cut:` and the call that reads the rest when it folds some; and `digest: tree`",
    result: b"tree",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(b"since", b"DIGEST", Kind::Digest, Optional, b"Wait until it differs from the read that printed DIGEST"),
        flag(b"until", b"CONDITION", Kind::Condition, Optional, b"Wait until it holds: ended, or changed"),
        flag(b"timeout", b"DURATION", Kind::Duration, Optional, b"How long a wait lasts; 300 seconds when absent, at most 3600"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"With `--until ended`, it returns when a delivery shows the tree ended or its watch reports completion. Watch completion prints `tree ended (watch)` and labels the retained rows `last observed snapshot`; their phases and digest describe that snapshot. JSON keeps the tree unchanged and adds `completion: {source: \"watch\", ended: true}` and `snapshot: \"last_observed\"` outside it. A watch that ends with no delivery is refused: `gone`, status 2.\nA large tree folds what does not fit: read the rest with task list\n--parent TASK, a page at a time.\n",
};

/// Area 5 reads append to preserve earlier tool and keyed-call identities.
pub const ACCOUNTS: Tool = Tool {
    name: b"account list",
    line: b"Read the accounts and their sources, never their values",
    prints: b"`current: true`, then each account, its sources, their state and readiness, and `digest: accounts`",
    result: b"accounts",
    forms: &[&[
        flag(b"since", b"DIGEST", Kind::Digest, Optional, b"Wait until it differs from the read that printed DIGEST"),
        flag(b"until", b"CONDITION", Kind::Condition, Optional, b"Wait until it holds: usable, settled, or changed"),
        flag(
            b"timeout",
            b"DURATION",
            Kind::Duration,
            Optional,
            b"How long a wait lasts; 300 seconds when absent, at most 3600",
        ),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 5,
    notes: b"The deployment's own accounts show beside your party's when your\nparty owns the deployment.\nEach readiness row names its payer: a project payer's row is for work\nthe project pays for itself, while your party's pool work uses its\nparty payer's row.\n",
};
pub const MODELS: Tool = Tool {
    name: b"model list",
    line: b"Read the models your projects may use, by provider",
    prints: b"`models:`, each project's providers and models with their windows, efforts, speeds and prices, then the accounts and `digest: models`",
    result: b"models",
    forms: &[&[flag(b"project", b"PROJECT", Kind::Project { empty: false }, Optional, b"Only this project")]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 5,
    notes: b"Use these speed names with --speed SPEED on work start, chat start or task amend.\nChat templates and task amendments also take --sub-agent-speed MODEL:SPEED.\nA faster speed costs more.\nChoose a listed speed or standard; leave it out to use the charter's\nspeed or the model's default.\nIts digest is the models' read, not the accounts'; to wait on the\naccounts, use the digest account list prints.\n",
};

/// Account source shorthand is resolved against the current accounts watch.
const SOURCE: super::table::Argument = flag(
    b"source",
    b"sign_in|key|program",
    Kind::Word { set: &[b"sign_in", b"key", b"program"] },
    Optional,
    b"The source by its kind, when the account has several",
);
pub const CONNECT: Tool = Tool {
    name: b"account connect",
    line: b"Start a sign-in to an LLM provider",
    prints: b"`Open this address in a browser on the engine's machine:`, the address, then `account list --until settled`",
    result: b"connect",
    forms: &[&[positional(b"provider", b"PROVIDER", Kind::Number, Required, b"The provider's number, as me prints it")]],
    keyed: Keyed::Required,
    reach: Reach::Shell { lock: true },
    area: 5,
    notes: b"It returns once the sign-in starts. Open the address in a browser\non the engine's machine, where the provider sends the browser back,\nthen account list --until settled.\n",
};
pub const DISCONNECT: Tool = Tool {
    name: b"account disconnect",
    line: b"Sign an account's source out",
    prints: b"`done: disconnect`; for a program, where it signed out; for a provider that keeps its grant, where to revoke it",
    result: b"disconnect",
    forms: &[&[positional(b"account", b"ACCOUNT", Kind::Number, Required, b"The account's number, as account list prints it"), SOURCE]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 5,
    notes: b"Without `--source`, the account has one source. Where the\nprovider's grant cannot be revoked from here, the answer says where\nto revoke it, in the provider's settings.\n",
};
pub const ADD_KEY: Tool = Tool {
    name: b"account add-key",
    line: b"Add an API key from a private file",
    prints: b"`done: add-key`",
    result: b"add_key",
    forms: &[&[
        positional(b"provider", b"PROVIDER", Kind::Number, Required, b"The provider's number, as me prints it"),
        positional(b"file", b"FILE", Kind::File, Required, b"The private file holding the key"),
        flag(b"account", b"ACCOUNT", Kind::Number, Optional, b"Join this account instead of making one"),
        switch(b"deployment", b"Hold it for the deployment, not your party; an owner's"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Shell { lock: true },
    area: 5,
    notes: b"The file holds 1 to 4096 bytes after one final newline is trimmed.\nctl leaves it in place: remove it once the account is usable. Then\naccount list --until usable.\n",
};
pub const REPLACE_KEY: Tool = Tool {
    name: b"account replace-key",
    line: b"Replace an account's key from a private file",
    prints: b"`done: replace-key`",
    result: b"replace_key",
    forms: &[&[
        positional(b"account", b"ACCOUNT", Kind::Number, Required, b"The account's number, as account list prints it"),
        positional(b"file", b"FILE", Kind::File, Required, b"The private file holding the new key"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Shell { lock: true },
    area: 5,
    notes: b"The account has one key source. The file's bounds are account\nadd-key's.\n",
};
pub const FORGET: Tool = Tool {
    name: b"account forget",
    line: b"Remove an account, or one of its sources",
    prints: b"`done: forget`",
    result: b"forget",
    forms: &[&[positional(b"account", b"ACCOUNT", Kind::Number, Required, b"The account's number, as account list prints it"), SOURCE]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 5,
    notes: b"Without `--source`, the whole account goes. With it, a sign-in or\nprogram source is signed out, and a key source is erased.\n",
};
pub const RANK: Tool = Tool {
    name: b"account rank",
    line: b"Move an account, or one of its sources, to a place in its order",
    prints: b"`done: rank`",
    result: b"rank",
    forms: &[&[
        positional(b"account", b"ACCOUNT", Kind::Number, Required, b"The account's number, as account list prints it"),
        positional(b"position", b"POSITION", Kind::Number, Required, b"The place, from 1"),
        SOURCE,
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 5,
    notes: b"Without `--source`, the account moves among the accounts; with it,\nthe source moves among its account's sources.\n",
};
/// Account uses append after the existing tools to preserve keyed identities.
pub const USES_AT: u8 = 106;
/// The wire's `AccountChangeSetUses` list bound (client/ctl/requests.md, 1).
pub const ACCOUNT_USES: u32 = 16;
pub const USES: Tool = Tool {
    name: b"account uses",
    line: b"Set exactly which parties and projects an account pays for, or restore its defaults",
    prints: b"`done: uses`",
    result: b"uses",
    forms: &[
        &[
            positional(b"account", b"ACCOUNT", Kind::Number, Required, b"The account's number, as account list prints it"),
            flag(b"party", b"N", Kind::NumberRange { min: 0, max: u64::MAX }, Repeated { most: ACCOUNT_USES }, b"A party whose work the account pays for"),
            flag(b"project", b"N", Kind::NumberRange { min: 0, max: 4_294_967_295 }, Repeated { most: ACCOUNT_USES }, b"A project whose work the account pays for"),
        ],
        &[
            positional(b"account", b"ACCOUNT", Kind::Number, Required, b"The account's number, as account list prints it"),
            super::table::Argument { occurs: Required, ..switch(b"default", b"Restore jig's default uses") },
        ],
    ],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 5,
    notes: b"Name at least one party or project, at most 16 uses together.\nEach flag repeats; the named uses replace the whole list.\n--default restores jig's defaults, with no --party or --project.\nA person's plan may pay for its holder's services, and projects\nwhose other members are services. Another person, or a project\nwith another person, is refused by the engine (exit 2).\n",
};
pub const RETRY: Tool = Tool {
    name: b"account retry",
    line: b"Resume a source that reached a limit",
    prints: b"`done: retry`",
    result: b"retry",
    forms: &[&[
        positional(b"account", b"ACCOUNT", Kind::Number, Required, b"The account's number, as account list prints it"),
        SOURCE,
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 5,
    notes: b"",
};

/// Names are checked against the project's current me document before sending.
pub const MODEL: super::table::Argument = flag(b"model", b"MODEL", Kind::Text, Optional, b"Configured model name");
pub const EFFORT: super::table::Argument =
    flag(b"effort", b"EFFORT", Kind::Text, Optional, b"Effort offered by that model");

pub const SPEED: super::table::Argument =
    flag(b"speed", b"SPEED", Kind::Text, Optional, b"The main model's speed; needs --model");
const SUBAGENT_SPEED: super::table::Argument = super::table::repeated(
    b"sub-agent-speed",
    b"MODEL:SPEED",
    Kind::Text,
    64,
    b"A sub-agent's speed; repeatable, each model once",
);

/// Positions of the model-choice flags in each act's form.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChoiceFlags {
    pub model: usize,
    pub effort: usize,
    pub speed: usize,
    pub subagent: Option<usize>,
    pub subagent_speed: usize,
}
pub(crate) const CHAT_CHOICE: ChoiceFlags =
    ChoiceFlags { model: 3, effort: 4, speed: 6, subagent: Some(5), subagent_speed: 7 };
pub(crate) const AMEND_CHOICE: ChoiceFlags =
    ChoiceFlags { model: 10, effort: 11, speed: 17, subagent: None, subagent_speed: 18 };
/// The amendment's title follows the two speed flags.
pub const AMEND_TITLE: usize = 19;
/// The amendment's last control, after its title.
pub const AMEND_CADENCE: u8 = 20;

/// The published whole dependency list fits one client document window.
pub const DEPENDENCIES: u32 = 32;

/// Each named control is replaced whole on the task's supplied document.
pub const AMEND: Tool = Tool {
    name: b"task amend",
    line: b"Amend a task: each control you name is replaced, the rest kept",
    prints: b"`done: task N, amend`, or `proposed: PROPOSAL, to RECIPIENT` when another party must agree",
    result: b"amend",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(b"rev", b"REV", Kind::Number, Optional, b"The spec revision the task prints; not needed for a priority, a title or an address alone"),
        flag(b"priority", b"PRIORITY", Kind::Number, Optional, b"Track it at this priority"),
        switch(b"untracked", b"Stop tracking it"),
        flag(b"deadline", b"TIME", Kind::Literal, Optional, b"Its new deadline, as 2026-10-24T17:00Z"),
        switch(b"no-deadline", b"Remove its deadline"),
        flag(b"instructions", b"FILE", Kind::Content { most: None }, Optional, b"A file of its whole instructions, or -; an empty file removes them"),
        flag(b"spec", b"FILE", Kind::Content { most: None }, Optional, b"A file of its spec's words, or -"),
        super::table::repeated(
            b"dependency",
            b"TASK",
            Kind::Number,
            DEPENDENCIES,
            b"A task it waits on; repeated, the whole list",
        ),
        switch(b"no-dependencies", b"Remove every dependency"),
        super::table::Argument { line: b"A model the task may use, as models lists it", ..MODEL },
        super::table::Argument { line: b"An effort that model offers", ..EFFORT },
        positional(b"reason", b"REASON", Kind::Text, Required, b"Why"),
        flag(b"tasks", b"N", Kind::Number, Optional, b"The tasks its subtree may make over its life; the rest of its authority kept"),
        flag(b"to-party", b"PARTY", Kind::Number, Optional, b"Address the person task to this party"),
        flag(b"to-role", b"ROLE", Kind::NumberRange { min: 0, max: 4_294_967_295 }, Optional, b"Address the person task to this role of its project"),
        flag(b"budget", b"AMOUNT", Kind::Amount, Optional, b"Its budget, as task show prints it; the rest of its authority kept"),
        SPEED,
        SUBAGENT_SPEED,
        flag(b"title", b"WORDS", Kind::Literal, Optional, b"Its requester's alone"),
        flag(b"cadence", b"TIME/PERIOD", Kind::Literal, Optional, b"Set a standing task's cadence, counted from the amendment"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 2,
    notes: b"A task whose spec moved since your read fails with `read again:\ntask show TASK`. Each file is read before anything is sent, one\nfinal newline trimmed, at most 32768 bytes of UTF-8. An amendment\nthat names no change fails (exit 1); one that names a value the task\nalready has is sent, and the engine answers it.\nAn address re-addresses at this read's person revision; a non-person\ntask fails (exit 1).\n--speed needs --model. --sub-agent-speed changes a kept sub-agent's speed;\nthe other sub-agents keep theirs. A faster speed costs more.\nChoose a speed from model list, or standard. A new main with no speed\nuses the charter's speed or the model's default, not the old main's speed.\n",
};

/// Appended so existing keyed tool identities stay stable.
pub const DECLARE: Tool = Tool {
    name: b"account declare",
    line: b"Declare a program's login for a provider",
    prints: b"`Program source S: NAME`, then the command to run on each host",
    result: b"declare",
    forms: &[&[
        positional(b"provider", b"PROVIDER", Kind::Number, Required, b"The provider's number, as me prints it"),
        positional(b"adapter", b"ADAPTER", Kind::Literal, Required, b"A program the provider offers, as me prints it"),
        positional(
            b"name",
            b"NAME",
            Kind::Literal,
            Required,
            b"The login's name: 1 to 32 lower-case letters, digits or hyphens",
        ),
        flag(b"account", b"ACCOUNT", Kind::Number, Optional, b"Join this account instead of making one"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 5,
    notes:
        b"No program runs for you: run the printed command on each host that\nruns the program; skip it where the directory is already signed in.\nThen account verify.\n",
};
pub const VERIFY: Tool = Tool {
    name: b"account verify",
    line: b"Ask the hosts to check a program's login",
    prints: b"`asked`, then `account list --until settled`",
    result: b"verify",
    forms: &[&[
        positional(b"account", b"ACCOUNT", Kind::Number, Required, b"The account's number, as account list prints it"),
        SOURCE,
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 5,
    notes: b"Only a program source has a login to check; a sign-in or key\nsource fails (exit 1).\n",
};

/// Account moves append so existing keyed tool identities stay stable.
pub const EXPORT: Tool = Tool {
    name: b"account export",
    line: b"Move a signed-in account out to a new private file",
    prints: b"`moved out: account N to FILE`",
    result: b"export",
    forms: &[&[
        positional(b"account", b"ACCOUNT", Kind::Number, Required, b"The account's number, as account list prints it"),
        positional(b"file", b"FILE", Kind::File, Required, b"The new file; nothing may be there"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: true },
    area: 5,
    notes: b"It takes no --key. It creates FILE, mode 0600, before sending\nanything, writes and syncs the account's record, and only then\ntells the engine; the account then leaves this deployment. A\nfailure before that removes FILE, and the account stays here.\n`the engine holds its N answers of the last day; room again at\nTIME` (exit 2): the engine has no room to keep this move's\nanswers, and nothing moved: export again after TIME. `unsent`\n(exit 1): the engine was busy, and nothing moved: export again\nlater. Any other failure: the engine cancels the move at its\ndeadline: export again after it.\nOn the deployment it moves to, account import FILE, as it is.\n",
};
pub const IMPORT: Tool = Tool {
    name: b"account import",
    line: b"Move an account in from the file account export wrote, then remove the file",
    prints: b"`moved in: account N`",
    result: b"import",
    forms: &[&[positional(b"file", b"FILE", Kind::File, Required, b"The private file account export wrote")]],
    keyed: Keyed::Required,
    reach: Reach::Shell { lock: true },
    area: 5,
    notes: b"The file holds 1 to 131072 bytes, read whole. It is removed once\nthe engine holds the account, and kept otherwise: the same call\nwith the same key and file gets the first answer. A record of a\nnewer form than this binary reads asks for an upgrade.\n",
};
/// `export`'s and `import`'s places in the host's table, `table::TOOLS`,
/// after every row before them (tests/help.rs checks them).
pub const EXPORT_AT: u8 = 41;
pub const IMPORT_AT: u8 = 42;

/// Settings follow account moves in the tools table.
pub const SETTINGS_AT: u8 = 43;
pub const SETTING_AT: u8 = 44;
pub const REVISION_AT: u8 = 45;
pub const REVISIONS_AT: u8 = 46;
pub const CHANGE_SETTINGS_AT: u8 = 47;
pub const SETTINGS: Tool = Tool {
    name: b"settings show",
    line: b"Read the settings, the revisions running work holds, and pending proposals",
    prints: b"`newest revision R`, each setting and its last revision, the held revisions and their live tasks, and the pending proposals",
    result: b"settings",
    forms: &[&[], &[positional(b"kind", b"provider", Kind::Word { set: &[b"provider"] }, Required, b"Every provider, including withdrawn ones; taken at the engine's next start")]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"settings show KIND NUMBER --json prints one value to edit.\nsettings apply and settings propose take the newest revision this\nprints as `--against`.\n",
};
const SETTING_REVISION: super::table::Argument = flag(
    b"revision",
    b"REVISION",
    Kind::NumberRange { min: 0, max: 4_294_967_295 },
    Optional,
    b"Its value at this revision; the newest when absent",
);
/// The project at slot 3 distinguishes this from application setting forms.
pub const CHARTER_PREVIEW_PROJECT: usize = 3;
pub const CHARTER_PREVIEW_REASON: u8 = 2;
pub const CHARTER_PREVIEW: &[super::table::Argument] = &[
    positional(
        b"kind",
        b"charter",
        Kind::Word { set: &[b"charter"] },
        Required,
        b"A charter as a new project task would run by it",
    ),
    positional(
        b"number",
        b"NUMBER",
        Kind::NameOrNumber { min: 0, max: 4_294_967_295 },
        Required,
        b"The charter's name or number",
    ),
    flag(
        b"reason",
        b"REASON",
        Kind::Word { set: &settings_form::view::REASON_NAMES },
        Optional,
        b"Only parts read on this reason; every part when absent",
    ),
    flag(
        b"project",
        b"PROJECT",
        Kind::Project { empty: false },
        Required,
        b"Preview for this project, at the newest revision",
    ),
];
pub const SETTING: Tool = Tool {
    name: b"settings show",
    line: b"Read one setting's value whole",
    prints: b"`KIND N, revision R`, or `rules, revision R`, then the value as JSON",
    result: b"setting",
    forms: &[
        &[
            positional(
                b"kind",
                b"charter|template|policy",
                Kind::Word { set: &[b"charter", b"template", b"policy"] },
                Required,
                b"The setting's kind",
            ),
            positional(
                b"number",
                b"NUMBER",
                Kind::NameOrNumber { min: 0, max: 4_294_967_295 },
                Required,
                b"The setting's name or number",
            ),
            SETTING_REVISION,
        ],
        &[positional(b"kind", b"rules", Kind::Word { set: &[b"rules"] }, Required, b"The deployment's rules")],
        &[
            positional(
                b"kind",
                b"model|worker|provider",
                Kind::Word { set: &[b"model", b"worker", b"provider"] },
                Required,
                b"The setting's kind",
            ),
            positional(
                b"number",
                b"NUMBER",
                Kind::NumberRange { min: 0, max: 4_294_967_295 },
                Required,
                b"The setting's number",
            ),
            SETTING_REVISION,
        ],
        CHARTER_PREVIEW,
    ],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"The JSON value is what a settings file's `set` takes.\nWith --project, preview a charter's instructions and parts by source.\n--json prints the whole read, regardless of --reason.\n--revision cannot be used with --project on a charter.\n",
};
pub const REVISION: Tool = Tool {
    name: b"revision show",
    line: b"Read one revision of the settings and its items",
    prints: b"`revision R, against revision A`, when, by whom, from which proposal, whether running work moved, then its items",
    result: b"revision",
    forms: &[&[positional(
        b"revision",
        b"REVISION",
        Kind::NumberRange { min: 0, max: 4_294_967_295 },
        Required,
        b"The revision's number",
    )]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"A forgotten revision prints `revision R is forgotten; the oldest\nkept is revision O`, with exit 0. An item too large to print names\nthe settings show call that reads it. For a landing rule or forge\ncharter this call includes --revision REVISION and reads the value\nthat revision set, including after later accepted changes. Text and\n--json print the whole historical value when it fits.\n",
};
pub const REVISIONS: Tool = Tool {
    name: b"revision list",
    line: b"Read the settings' history, newest first, a page at a time",
    prints: b"Each revision's head and its items' edits, then `read on: revision list --before REVISION`, `no older revisions` or `older revisions were forgotten`",
    result: b"revisions",
    forms: &[&[flag(
        b"before",
        b"REVISION",
        Kind::NumberRange { min: 0, max: 4_294_967_295 },
        Optional,
        b"Older than this revision",
    )]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"",
};
pub const CHANGE_SETTINGS: Tool = Tool {
    name: b"settings apply",
    line: b"Change the deployment's settings in one decision",
    prints: b"`revision R`, the new revision",
    result: b"change_settings",
    forms: &[&[
        positional(b"items", b"FILE", Kind::Content { most: None }, Repeated { most: super::settings_file::FILES }, b"The settings files in order, JSON, with - at most once"),
        flag(b"against", b"REVISION", Kind::NumberRange { min: 0, max: 4_294_967_295 }, Required, b"The newest revision you read"),
        flag(
            b"running",
            b"stays|moves",
            Kind::Word { set: &[b"stays", b"moves"] },
            Optional,
            b"Running work stays on its revision, or moves to the new one; stays when absent",
        ),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"The file is `{\"items\": [ITEM, ...]}`, at most 1024 items; an item\nis `{\"setting\": {\"kind\": KIND, \"number\": NUMBER}, \"set\": VALUE}`, or\n`\"edit\": \"removed\"` or `\"reset\"` in place of `set`; rules takes no\nnumber. A file out of form names the item, member and rule (exit\n1). `settings apply: stale; newest revision R; read settings show\nagain` (exit 2): read the settings, then decide again.\n`{\"kind\": \"project-policy\", \"project\": P}` sets project P's own\npolicy, set alone, once a file; it needs an owner of P, and with\nthe deployment's items one owner of both.\n",
};

/// The row's position in the tools table.
pub const PROPOSE_SETTINGS_AT: u8 = 48;
pub const PROPOSAL_AT: u8 = 49;
pub const PROPOSE_SETTINGS: Tool = Tool {
    name: b"settings propose",
    line: b"Propose a change of the settings to the deployment's owners",
    prints: b"`proposed: PROPOSAL, to RECIPIENT`",
    result: b"propose_settings",
    forms: &[&[
        positional(b"items", b"FILE", Kind::Content { most: None }, Required, b"The settings file, JSON, or -"),
        positional(b"reason", b"REASON", Kind::Text, Optional, b"Why; empty when absent"),
        flag(
            b"against",
            b"REVISION",
            Kind::NumberRange { min: 0, max: 4_294_967_295 },
            Required,
            b"The newest revision you read",
        ),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"The file is settings apply's. Read the proposal with proposal show\nPROPOSAL.\n",
};
pub const UPGRADE_SETTINGS_AT: u8 = 118;
pub const UPGRADE_SETTINGS: Tool = Tool {
    name: b"settings upgrade",
    line: b"Print a settings file at the newest format",
    prints: b"The settings file as JSON on stdout and any format notices on stderr",
    result: b"settings_file",
    forms: &[&[positional(b"items", b"FILE", Kind::Content { most: None }, Required, b"The settings file, JSON, or -")]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Reads no charter directory named in the file, writes no file, and\nneeds no sign-in. A refused file names what it could not read (exit 1).\n",
};
pub const PROPOSAL: Tool = Tool {
    name: b"proposal show",
    line: b"Read a proposal; for settings, what each item would change",
    prints:
        b"`proposal P/K` and its action, its reason, and, for settings, each item's value now and as it would be, whole",
    result: b"proposal",
    forms: &[&[positional(
        b"proposal",
        b"PROPOSAL",
        Kind::Proposal,
        Required,
        b"The proposal, tN/K or pN/K, as a read prints it",
    )]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 2,
    notes: b"A settings proposal includes landing rules and the forge's charters,\neach set whole, removed or reset.\nA decided proposal prints how it was decided. Decide a live one\nwith proposal decide.\n",
};

/// The row's position in the tools table.
pub const MOVE_TO_NEWEST_AT: u8 = 52;
pub const MOVE_TO_NEWEST: Tool = Tool {
    name: b"revision advance",
    line: b"Move the live tasks on held REVISION to the newest revision",
    prints: b"`moved N tasks to revision R`, then how many could not, which finish on their revision",
    result: b"move_to_newest",
    forms: &[&[positional(
        b"revision",
        b"REVISION",
        Kind::NumberRange { min: 0, max: 4_294_967_295 },
        Required,
        b"The held revision",
    )]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"",
};

/// The held-task decision's position in the tools table.
pub const TASK_DECIDE_AT: u8 = 53;
pub const TASK_DECIDE: Tool = Tool {
    name: b"task decide",
    line: b"Decide the escalation of a held task",
    prints: DECIDE.prints,
    result: b"decide",
    forms: &[
        &[
            positional(b"task", b"TASK", Kind::Number, Required, b"The held task's number"),
            flag(b"hold", b"REV", Kind::Number, Required, b"The hold's revision, as the task prints it"),
            positional(
                b"outcome",
                b"release|leave|pass-up",
                Kind::Word { set: &[b"release", b"leave", b"pass-up"] },
                Required,
                b"The decision",
            ),
            positional(b"reason", b"REASON", Kind::Text, Optional, b"Why; sent with leave alone"),
        ],
    ],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 1,
    notes: b"A decision made already, by your party or another, answers\n`decided first:` with exit 0 and changes nothing.\n",
};

/// Durable positions in the host table; new records append.
pub const ME_AT: u8 = 0;
pub const INBOX_AT: u8 = 1;
pub const TASKS_AT: u8 = 2;
pub const TASK_AT: u8 = 3;
pub const CHAT_AT: u8 = 4;
pub const ACTIVITY_AT: u8 = 5;
pub const TURN_AT: u8 = 6;
pub const RUN_AT: u8 = 7;
pub const CHAT_CREATE_AT: u8 = 8;
pub const MESSAGE_AT: u8 = 9;
pub const CLOSE_AT: u8 = 10;
pub const ANSWER_AT: u8 = 11;
pub const DECIDE_AT: u8 = 12;
pub const RELEASE_AT: u8 = 13;
pub const STOP_AT: u8 = 14;
pub const CANCEL_AT: u8 = 15;
pub const SIGN_IN_AT: u8 = 18;
pub const SIGN_OUT_AT: u8 = 19;
pub const PENDING_AT: u8 = 20;
pub const HELP_AT: u8 = 21;
pub const ACCOUNTS_AT: u8 = 22;
pub const MODELS_AT: u8 = 23;
pub const CONNECT_AT: u8 = 24;
pub const DISCONNECT_AT: u8 = 25;
pub const ADD_KEY_AT: u8 = 26;
pub const REPLACE_KEY_AT: u8 = 27;
pub const FORGET_AT: u8 = 28;
pub const RANK_AT: u8 = 29;
pub const RETRY_AT: u8 = 30;
pub const AMEND_AT: u8 = 31;
pub const DECLARE_AT: u8 = 32;
pub const VERIFY_AT: u8 = 33;

/// The tree-only read's durable position.
pub const TREE_AT: u8 = 16;

/// The generic watched reads, at their published positions.
pub(crate) fn watched(tool: u8) -> Option<&'static Tool> {
    Some(match tool {
        ME_AT => &ME,
        INBOX_AT => &INBOX,
        TASKS_AT => &TASKS,
        TASK_AT => &TASK,
        TREE_AT => &TREE,
        RUN_AT => &RUN,
        ACCOUNTS_AT => &ACCOUNTS,
        WORKER_LIST_AT => &WORKER_LIST,
        _ => return None,
    })
}

pub const PROJECT_SHOW_AT: u8 = 54;
pub const PROJECT_FUND_AT: u8 = 55;
pub const PROJECT_SHOW: Tool = Tool {
    name: b"project show",
    line: b"Read a project, its public page, roles and spends, its open period and each party's pool",
    prints: b"The project, whether it is public and its public page's path, its homes and spend per period, each role, its open period and each pool",
    result: b"project",
    forms: &[&[positional(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project")]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Amounts are as task show prints budgets. Spent includes what ended tasks spent. A missing next start or open period says so. A deleted project prints project N was deleted on stderr, exit 2; an unknown one prints unknown.\n",
};
pub const PROJECT_FUND: Tool = Tool {
    name: b"project fund",
    line: b"Set a project's spend per period, or a role's, resizing the open period at once",
    prints: b"The spend edit as answered; then now: the open period's budget and what is left, with --role its pools too",
    result: b"project_fund",
    forms: &[&[
        positional(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        positional(b"amount", b"AMOUNT", Kind::Amount, Required, b"The spend per period, as task show prints budgets"),
        flag(b"role", b"ROLE", Kind::NumberRange { min: 0, max: 4_294_967_295 }, Optional, b"Set this role's spend per period"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"An owner's chats are funded from their pool, and pools reserve from the project's period. Raise both with two calls: project fund PROJECT AMOUNT first, then project fund PROJECT AMOUNT --role ROLE. A role's raise past the period's room is refused, exit 2, naming what the period has left. A cut keeps each budget at what it has used. A key replay prints the original edit, then today's balances marked now:. JSON has answer (project, optional role, period_spend) and now (the project read).\n",
};
pub const LIFT_AT: u8 = 56;

/// The bounded source-text read's position in the tools table.
pub const TASK_TEXT_AT: u8 = 61;
/// Retrieve stored task words without the overview's text truncation.
pub const TASK_TEXT: Tool = Tool {
    name: b"task text",
    line: b"Read a chunk of a task's specification, effective instructions or kept report",
    prints: b"A cut page first prints `FIELD page N of M holds B bytes;` and the bytes left with the call that reads on, or `no more`; then the source words, byte offsets and total size; then a continuation call or `no more`",
    result: b"task-text",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(
            b"field",
            b"specification|instructions|result",
            Kind::Word { set: &[b"specification", b"instructions", b"result"] },
            Optional,
            b"Which source to read; specification when absent",
        ),
        flag(
            b"from",
            b"OFFSET",
            Kind::Number,
            Optional,
            b"Byte offset printed by the previous chunk; zero when absent",
        ),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Each chunk keeps UTF-8 characters whole. Follow the printed call\nuntil no more. Instructions use the task's override, or its charter\nat the task's recorded settings revision. Result reads the kept terminal\nreport; unavailable reports are unknown.\n",
};

/// Whole notes of a task's scope (client/ctl/tools-reads.md, 1).
pub const TASK_NOTES_AT: u8 = 69;
pub const TASK_NOTES: Tool = Tool {
    name: b"task notes",
    line: b"Read a task's notes, each body whole",
    prints: b"Each note's number, revision, description and whole body; `body cut; report it` when supplied cut, `read on with: task notes TASK --project PROJECT --after CURSOR` for a further page, or `no notes`",
    result: b"notes",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The task's number"),
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The task's project"),
        flag(b"after", b"CURSOR", Kind::Cursor, Optional, b"The cursor a page printed, to read on"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Reads the task's own note scope, as a chat's document pane does.\nBodies print whole, including those longer than a turn's part.\nAn unknown task or an empty scope answers `no notes`.\n",
};

/// The goal creation tool's durable position.
pub const ROLE_START_AT: u8 = 72;
pub const ROLE_LIST_AT: u8 = 73;
pub const ROLE_SHOW_AT: u8 = 74;
pub const ROLE_TALK_AT: u8 = 75;
pub(crate) const ROLE_START_CADENCE: u8 = 8;
/// Named topics per role (domain/forge/topics.md, 1.4).
const HEARS_LIMIT: u32 = 4;
/// Standing roles (client/ctl/tools-reads.md, 1, and client/ctl/tools-acts.md, 1).
pub const ROLE_START: Tool = Tool {
    name: b"role start",
    line: b"Start a standing role from template 7",
    prints: b"`done: task N, role`, or `proposed: PROPOSAL, to RECIPIENT` when another party must agree",
    result: b"role_create",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(b"budget", b"AMOUNT", Kind::Amount, Required, b"The budget each period, as task show prints budgets"),
        positional(b"text", b"TEXT", Kind::Text, Required, b"What the role owns and how"),
        flag(b"charter", b"CHARTER", Kind::NameOrNumber { min: 1, max: 4_294_967_295 }, Optional, b"The role's charter by name or number; 13 when absent"),
        super::table::repeated(b"way", b"NAME", Kind::Literal, 16, b"A way the role may start; one name per flag"),
        super::table::repeated(b"may-set", b"VALUE", Kind::Literal, 8, b"A value the role may set; requires --way"),
        super::table::repeated(b"may-tighten", b"VALUE", Kind::Literal, 8, b"A value the role may only tighten; requires --way"),
        super::table::repeated(b"hears", b"TOPIC", Kind::Literal, HEARS_LIMIT, b"One forge topic the role hears; at most four"),
        flag(b"cadence", b"TIME/PERIOD", Kind::Literal, Optional, b"First turn and period, as 2026-12-07T06:00Z/7d; whole m, h or d from 1h to 366d. Defaults to template 7's cadence"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Template 7 supplies the standing flags, label, contract and models.\nWithin your bounds the role is created; beyond them it is proposed\nwhen your role allows a proposal. It has no deadline.\n\nGive the grant with flags or with Ways:, May set: and May tighten:\nlines in TEXT, not both. May set names ci, up_to_date, approvals,\nllm, producer, priority or deadline. May tighten names\nonly ci, up_to_date or approvals. A value can be named only once.\n\nGive topics with --hears or Hears: lines in TEXT, not both.\nQuote each TOPIC as one argument: landings REPOSITORY BRANCH [PATH]...,\nci REPOSITORY HEAD, pull REPOSITORY NUMBER, or participation REPOSITORY\nNUMBER. REPOSITORY is an adopted owner/name.\n",
};
pub const ROLE_LIST: Tool = Tool {
    name: b"role list",
    line: b"List a project's live standing roles and their status lines",
    prints: b"A line per role: its number, charter, state, budget left and the first line of its status, or `no status yet`; then a continuation or `no more`",
    result: b"roles",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(b"after", b"CURSOR", Kind::Cursor, Optional, b"The cursor a page printed, to read on"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Reads live tasks labelled 3 and the note described `now` in each\nrole's own scope. The lowest-numbered matching note is its status.\n",
};
pub const ROLE_SHOW: Tool = Tool {
    name: b"role show",
    line: b"Read a standing role's task document and its status or weekly report whole",
    prints: b"The task document, its open talk, then its whole status or report with note number, revision and time, or `no status yet` / `no report yet`",
    result: b"role",
    forms: &[&[
        positional(b"task", b"TASK", Kind::Number, Required, b"The role's task number"),
        switch(b"report", b"Read its weekly report instead of its status"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"The status or report is the lowest-numbered note described `now` or\n`report` in the role's own task scope. A supplied cut body is marked.\n",
};

pub const ROLE_TALK: Tool = Tool {
    name: b"role talk",
    line: b"Talk with a standing role, or leave your talk",
    prints: b"The role's reply, or `left: task N`; refusals exit 2; a timeout, hold or end before its reply exits 3 with what came",
    result: b"role_reply",
    forms: &[
        &[
            positional(b"task", b"TASK", Kind::Number, Required, b"The role's task number"),
            positional(b"text", b"TEXT", Kind::Text, Required, b"Words for the role"),
            flag(b"timeout", b"DURATION", Kind::Duration, Optional, b"How long to wait; 300 seconds when absent, at most 3600"),
        ],
        &[
            positional(b"task", b"TASK", Kind::Number, Required, b"The role's task number"),
            super::table::Argument { occurs: Required, ..switch(b"leave", b"End your talk and its session") },
        ],
    ],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Your first words open a talk; later words continue it. Waits as\ntask show TASK --until replied, then reads the role's turns after\nthese words. Refusals: not a standing role; talking with PARTY;\nno talk to leave. TEXT and --leave cannot be used together.\n",
};

pub const GOAL_SHOW_AT: u8 = 112;
/// A read-once join, not a watched task read (client/ctl/findings.md, 4).
pub const GOAL_SHOW: Tool = Tool {
    name: b"goal show",
    line: b"Read a goal and its reds after landing",
    prints: b"The task's document, then reds after landing, uncleared first, and where each stands",
    result: b"goal_show",
    forms: &[&[positional(b"task", b"TASK", Kind::Number, Required, b"The goal's task number")]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 2,
    notes: b"Reads the task, then its project's findings blamed on it, once.\nA task that is not a goal has no reds. A cut is marked.\n--since and --until are not taken. --json prints task, reds with stands, and cut.\n",
};
/// The restore's position in the tools table; positions are durable (tests/help.rs).
pub const RESTORE_AT: u8 = 63;
pub const RESTORE: Tool = Tool {
    name: b"revision restore",
    line: b"Propose the settings as REVISION left them, to the owners of its items",
    prints: b"`proposed restoring revision R as proposal P to role K`, then each item left out",
    result: b"restore",
    forms: &[&[
        positional(b"revision", b"REVISION", Kind::NumberRange { min: 0, max: 4_294_967_295 }, Required, b"The revision to restore"),
        positional(b"reason", b"REASON", Kind::Text, Optional, b"Why; restores revision R when absent"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"A forgotten revision exits 2, naming the oldest kept. A revision\ntoo large to restore exits 2; restore a later revision instead.\nRead the proposal with proposal show PROPOSAL, then decide it\nwith proposal decide PROPOSAL accept --key KEY.\n",
};

/// Visibility's position in the tools table (client/ctl/tools-acts.md, 1).
pub const PROJECT_AMEND_AT: u8 = 64;
pub const PROJECT_AMEND: Tool = Tool {
    name: b"project amend",
    line: b"Make a project readable by anyone without signing in, or private again",
    prints: b"`project 1: public` and, made public, `page: /public/projects/3f2a9c01d4e5b6a7`, then what may show on stderr; made private, `project 1: private`",
    result: b"project_amend",
    forms: &[&[
        positional(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(b"visibility", b"public|private", Kind::Word { set: &[b"public", b"private"] }, Required, b"Public reading, or private again"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"Anything said in this project's chats may show on its public pages, in the titles of its goals and tasks. On a public repository, a change's pull request shows what its agent wrote too. Nothing asks first; made public, it prints these words on stderr. Only an owner changes visibility. A member and project 0 are refused, exit 2. The public page is a path under the deployment's address, from me's public identifier. A key replay prints the first answer.\n",
};

/// Appended position for deleting an owned project (client/ctl/tools-acts.md, 1).
pub const PROJECT_DELETE_AT: u8 = 71;
pub const PROJECT_DELETE: Tool = Tool {
    name: b"project delete",
    line: b"Delete your own project, closing it at once and deleting it whole after",
    prints: b"`deleted: project 3, fabrig`, the answer's number and the name me gave at the call; the number alone with no name",
    result: b"project_removed",
    forms: &[&[positional(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project")]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"Only an owner deletes a project, a fresh store's default project among them. Live tasks refuse it in jig's words, naming the live roots: end them first, then use a new key. No confirmation. A number is sent as given, in me or not; a name is resolved through me, and one not there sends nothing, exit 2, unknown project. The ask has no grace and uses no chat template. A member who is not its owner, an unknown project, or one already being deleted under another key is refused, exit 2. A key replay prints the same deletion after it ends as while it lasts, within the engine's retention. A restored request prints kept: remove-project, deleted: project N, with no name. project show PROJECT then says project N was deleted, exit 2.\n",
};

/// Appended position for setting one holding in a project's roster (client/ctl/tools-acts.md, 1).
pub const PROJECT_ROLE_AT: u8 = 129;
pub const PROJECT_ROLE: Tool = Tool {
    name: b"project role",
    line: b"Give a person a role in a project, or take a party off its roster with none",
    prints: b"`party N: ROLE in project P`, even if the party held that role already; with none, `party N: removed from project P`",
    result: b"roles_set",
    forms: &[&[
        positional(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project, by name or number"),
        positional(b"party", b"PARTY", Kind::Number, Required, b"The party's number as project show prints it"),
        positional(b"role", b"owner|maintainer|member|observer|none", Kind::Word { set: &[b"owner", b"maintainer", b"member", b"observer", b"none"] }, Required, b"The role to give, or none to remove the party"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"Only a project's owner gives or removes a role. Reads the roster as project show does and sends it whole with that one holding set, or without the party for none. With none, a party that holds no role or is the project's only owner is refused without sending a roster, exit 2. An unknown role sends nothing, exit 1. A service or the forge's writer account is refused in jig's words, as are a member who isn't the owner and an unknown party or project, exit 2. A cut roster or a result past 32 holdings is refused without sending a roster, exit 2.\n",
};

/// Appended host position for claiming role-addressed person work.
pub const TAKE_AT: u8 = 67;
/// Appended host position for returning person work to its role.
pub const HAND_BACK_AT: u8 = 68;
/// Claim a role-addressed person task before answering its contract.
pub const TAKE: Tool = Tool {
    name: b"task take",
    line: b"Take a person task addressed to your role",
    prints: b"`done: task N, take`",
    result: b"take",
    forms: &[&[positional(b"task", b"TASK", Kind::Number, Required, b"The person task's number")]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 3,
    notes: b"Read task show for the current holder and offered acts.\n",
};
/// Give a claimed person task back to its role.
pub const HAND_BACK: Tool = Tool {
    name: b"task hand-back",
    line: b"Return your person task to its role",
    prints: b"`done: task N, hand-back`",
    result: b"hand-back",
    forms: TAKE.forms,
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 3,
    notes: b"Only the current holder may hand it back.\n",
};

/// Appended position for creating a project without setting up a forge.
pub const PARTY_MAKE_AT: u8 = 85;
pub const PARTY_MAKE: Tool = Tool {
    name: b"party make",
    line: b"Make a service party in a project with a role",
    prints: b"`made: party N`; writes the address and one-time credential to FILE, never to output",
    result: b"party_make",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project, by name or number"),
        flag(b"role", b"ROLE", Kind::NumberRange { min: 0, max: 4_294_967_295 }, Required, b"The role's number"),
        flag(b"out", b"FILE", Kind::File, Required, b"A new private file for sign-in --service"),
        positional(b"text", b"TEXT", Kind::Text, Required, b"The service's name"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Shell { lock: true },
    area: 3,
    notes: b"The project's owner makes a party with no person, holding ROLE.\nFILE existing refuses the call before anything is sent, exit 1.\nThe host writes FILE at 0o600, with this engine's address and\nthe credential answered once. The credential is never printed\nor passed in argv. A key replay prints the party and writes nothing.\n",
};
pub const PARTY_REISSUE_AT: u8 = 115;
pub const PARTY_REISSUE: Tool = Tool {
    name: b"party reissue",
    line: b"Reissue a service's credential and write its service link",
    prints: b"`reissued: party N; its sign-ins have ended`, then how to sign its directory in again",
    result: b"reissue-service",
    forms: &[&[
        positional(b"party", b"PARTY", Kind::Number, Required, b"The service's party number"),
        flag(b"out", b"FILE", Kind::File, Required, b"A new private file for sign-in, or - for stdout"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Shell { lock: true },
    area: 3,
    notes: b"An owner of the deployment or of every project the service holds\na role in reissues it, not the service itself. Its sign-ins end at once.\nFILE must not exist; the service link is written at 0o600.\nWith --out -, stdout holds only the service link and the answer goes\nto stderr. Sign the service directory in again with sign-in FILE.\n",
};
pub const PROJECT_MAKE_AT: u8 = 70;
/// Create a project from policy 1 and return its number under a kept key.
pub const PROJECT_MAKE: Tool = Tool {
    name: b"project make",
    line: b"Make a project from policy 1",
    prints: b"The new project's number",
    result: b"make-project",
    forms: &[&[positional(b"name", b"NAME", Kind::Literal, Required, b"The new project's name")]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"Copies policy 1 as it is now. A key replay returns the first project's number. Add a repository with repository make --project PROJECT --forge FORGE ORG/NAME --until adopted --key KEY.\n",
};

// Findings and needs (client/ctl/tools-reads.md, 1, and client/ctl/tools-acts.md, 1).
pub const FINDING_LIST_AT: u8 = 86;
pub const FINDING_SHOW_AT: u8 = 87;
pub const FINDING_FILE_AT: u8 = 88;
pub const FINDING_HAND_AT: u8 = 89;
pub const FINDING_ROUTE_AT: u8 = 90;
pub const FINDING_BACKLOG_AT: u8 = 91;
pub const FINDING_DROP_AT: u8 = 92;
pub const FINDING_REPAIR_AT: u8 = 113;
pub const FINDING_BLAME_AT: u8 = 114;
pub const FINDING_ESCALATE_AT: u8 = 128;
pub const FINDING_PROOF_AT: u8 = 142;
pub const FINDING_ACCEPT_AT: u8 = 143;
pub const FINDING_REJECT_AT: u8 = 144;
pub const NEED_ASK_AT: u8 = 93;
const FINDING: super::table::Argument = positional(
    b"finding",
    b"FINDING",
    Kind::Finding,
    Required,
    b"P/N: the project's name or number and its finding number",
);
const FINDING_PROOFS: Kind = Kind::Word { set: &[b"runs", b"test", b"person"] };
const FINDING_GROUP: super::table::Argument = positional(
    b"findings",
    b"FINDING",
    Kind::Finding,
    Repeated { most: 16 },
    b"One to sixteen findings of one project, each named once",
);
const AREA: super::table::Argument = flag(b"area", b"AREA", Kind::Literal, Required, b"The area's name in the project");
pub const FINDING_LIST: Tool = Tool {
    name: b"finding list",
    line: b"Read a project's areas, triager and findings, newest first",
    prints: b"Each area's NAME owner OWNER, held by HOLDER: WORDS, the triager, then P/N, state, kind, severity, area or -, holder, delivery or -, and title per finding; cleared rows end with cleared by TIER run N",
    result: b"findings",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(b"state", b"new|routed|backlog|dropped|claimed", Kind::Word { set: &[b"new", b"routed", b"backlog", b"dropped", b"claimed"] }, Optional, b"Only this state"),
        switch(b"mine", b"Findings held by you or a role you hold, and acceptances asked of you"),
        flag(b"goal", b"TASK", Kind::Number, Optional, b"Blamed on this goal; not with --milestone, --state or --mine"),
        flag(b"milestone", b"TASK", Kind::Number, Optional, b"Blamed on this milestone's goals; not with --goal, --state or --mine"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 2,
    notes: b"Reads the findings subject once. At most 128 findings; a cut is marked.\n--goal and --milestone take neither each other nor --state or --mine.\n--json rows carry proof, proof_why, delivery, goal, reason and cleared, null where absent.\n",
};
pub const FINDING_SHOW: Tool = Tool {
    name: b"finding show",
    line: b"Read one finding whole",
    prints: b"Its line, proof and why, claim, acceptance and evidence, filer, filing time, holding if held by a task, last hand-off's why, goal and drop reason, blame and its landings, clearing, body and any repair outlook",
    result: b"finding",
    forms: &[&[FINDING]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 2,
    notes: b"FINDING is P/N, P the project's name or number.\n",
};
pub const FINDING_FILE: Tool = Tool {
    name: b"finding file",
    line: b"File a finding, held by its area's owner or the triager",
    prints: b"filed: P/N, held by HOLDER",
    result: b"finding_filed",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(
            b"kind",
            b"qa|flake|red|review|feedback",
            Kind::Word { set: &[b"qa", b"flake", b"red", b"review", b"feedback"] },
            Required,
            b"What kind of finding",
        ),
        flag(
            b"severity",
            b"low|medium|high",
            Kind::Word { set: &[b"low", b"medium", b"high"] },
            Optional,
            b"medium when absent",
        ),
        flag(b"area", b"AREA", Kind::Literal, Optional, b"The area's name; the triager's when absent"),
        positional(b"title", b"TEXT", Kind::Text, Required, b"Its title, 1 to 200 bytes"),
        positional(
            b"body",
            b"FILE",
            Kind::Content { most: Some(4096) },
            Required,
            b"Its body, at most 4096 bytes; - reads stdin",
        ),
        flag(b"proof", b"runs|test|person", FINDING_PROOFS, Optional, b"The kind's default when absent"),
        flag(b"why", b"WHY", Kind::Text, Optional, b"Why depart from the default, one line of 1 to 200 bytes"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"An unknown area exits 2 naming the project's areas.\n",
};
pub const FINDING_PROOF: Tool = Tool {
    name: b"finding proof",
    line: b"Change a finding's proof, with why",
    prints: b"proof changed: P/N",
    result: b"finding_proof_changed",
    forms: &[&[
        FINDING,
        positional(b"proof", b"PROOF", FINDING_PROOFS, Required, b"runs, test or person"),
        positional(b"why", b"WHY", Kind::Text, Required, b"Why, one line of 1 to 200 bytes"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Only its holder or a project owner changes the proof, and not once claimed or closed.\n",
};
pub const FINDING_ACCEPT: Tool = Tool {
    name: b"finding accept",
    line: b"Accept a claimed finding's fix and close the finding",
    prints: b"accepted: P/N",
    result: b"finding_accepted",
    forms: &[&[FINDING]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Only the party asked or a project owner may answer an acceptance.\n",
};
pub const FINDING_REJECT: Tool = Tool {
    name: b"finding reject",
    line: b"Reject a claimed finding's fix and send it back to its owner",
    prints: b"rejected: P/N, back to HOLDER",
    result: b"finding_rejected",
    forms: &[&[FINDING, positional(b"why", b"TEXT", Kind::Text, Required, b"Why, one line of 1 to 200 bytes")]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Only the party asked or a project owner may answer an acceptance.\n",
};
pub const FINDING_HAND: Tool = Tool {
    name: b"finding hand",
    line: b"Hand a finding on to an area's owner, with why",
    prints: b"handed: P/N, held by HOLDER",
    result: b"finding_handed",
    forms: &[&[FINDING, AREA, positional(b"why", b"TEXT", Kind::Text, Required, b"Why, 1 to 200 bytes")]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Only its holder or a project owner hands it on. Its new owner hears why.\n",
};
pub const FINDING_ROUTE: Tool = Tool {
    name: b"finding route",
    line: b"Route a finding to a live goal of its project",
    prints: b"routed: P/N",
    result: b"finding_routed",
    forms: &[&[FINDING, flag(b"goal", b"TASK", Kind::Number, Required, b"The live goal's task number")]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"The goal hears it. Only the holder or a project owner may triage.\n",
};
pub const FINDING_BACKLOG: Tool = Tool {
    name: b"finding backlog",
    line: b"Put a finding in the backlog",
    prints: b"backlog: P/N",
    result: b"finding_backlog",
    forms: &[&[FINDING]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Only its holder or a project owner may triage.\n",
};
pub const FINDING_DROP: Tool = Tool {
    name: b"finding drop",
    line: b"Drop a finding and keep the reason",
    prints: b"dropped: P/N",
    result: b"finding_dropped",
    forms: &[&[FINDING, positional(b"reason", b"REASON", Kind::Text, Required, b"Why, 1 to 400 bytes")]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Only its holder or a project owner may triage. Its issue, if any, closes with the reason.\n",
};
pub const FINDING_REPAIR: Tool = Tool {
    name: b"finding repair",
    line: b"Start a repair for findings of one project",
    prints: b"repair started for P/N, P/M: task G",
    result: b"finding_repaired",
    forms: &[&[
        FINDING_GROUP,
        positional(b"words", b"TEXT", Kind::Text, Required, b"The repair's words, 1 to 4096 bytes"),
        flag(b"answered", b"ESCALATION", Kind::Number, Optional, b"The escalation whose answer chose this repair"),
        flag(b"way", b"NAME", Kind::Text, Optional, b"The way to start; otherwise the triager's default"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Only the holder or a project owner may triage. A refusal prints its words, exit 2.\n",
};
pub const FINDING_BLAME: Tool = Tool {
    name: b"finding blame",
    line: b"Move a finding's blame to a landing or to no landing",
    prints: b"blamed: P/N on landing COMMIT (its first twelve digits), or blamed: P/N on no landing",
    result: b"finding_blamed",
    forms: &[
        &[FINDING, flag(b"landing", b"COMMIT", Kind::Literal, Required, b"The landing's full commit, 40 or 64 hex digits"), positional(b"why", b"TEXT", Kind::Text, Required, b"Why, 1 to 200 bytes")],
        &[FINDING, super::table::Argument { occurs: Required, ..switch(b"none", b"Blame no landing") }, positional(b"why", b"TEXT", Kind::Text, Required, b"Why, 1 to 200 bytes")],
    ],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Name exactly one of --landing and --none. Only the holder or a project owner may triage. A refusal prints its words, exit 2.\n",
};
pub const FINDING_ESCALATE: Tool = Tool {
    name: b"finding escalate",
    line: b"Ask a person to decide what to do with findings of one project",
    prints: b"escalation E made for P/N, P/M",
    result: b"finding_escalated",
    forms: &[&[
        FINDING_GROUP,
        flag(b"question", b"TEXT", Kind::Literal, Required, b"The question, one line of 1 to 400 bytes"),
        super::table::repeated(b"choice", b"TEXT", Kind::Literal, 6, b"Two to six choices, recommended first; each one line of 1 to 120 bytes"),
        flag(b"context", b"TEXT", Kind::Literal, Optional, b"Context, 1 to 4096 bytes"),
        flag(b"noun", b"TEXT", Kind::Literal, Required, b"The group's noun, one line of 1 to 64 bytes"),
        flag(b"phrase", b"TEXT", Kind::Literal, Optional, b"The group's phrase, one line of 1 to 180 bytes"),
        flag(b"repair", b"N", Kind::NumberRange { min: 1, max: 6 }, Optional, b"The choice that starts a repair, numbered from 1"),
        flag(b"because", b"class|decision", Kind::Word { set: &[b"class", b"decision"] }, Required, b"Class after a class refusal, decision when you choose to ask"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 2,
    notes: b"Only the holder can escalate. Context lines must not start with \"Saw: \", \"Choice: \", \"Findings: \" or \"Group: \". A refusal prints its words, exit 2.\n",
};
pub const NEED_ASK: Tool = Tool {
    name: b"need ask", line: b"Ask a person a question with choices and why", prints: b"done: task N, need", result: b"need",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(b"party", b"PARTY", Kind::Number, Optional, b"The person party to address; an alternative to --role"),
        flag(b"role", b"ROLE", Kind::NumberRange { min: 0, max: 4_294_967_295 }, Optional, b"The role to address; role 0, the owners, when neither is named"),
        super::table::repeated(b"choice", b"TEXT", Kind::Literal, 6, b"An answer choice; two to six, in code order from 1"),
        flag(b"why", b"TEXT", Kind::Text, Required, b"Why the answer is needed"),
        positional(b"text", b"TEXT", Kind::Text, Required, b"The question"),
    ]], keyed: Keyed::Required,
    reach: Reach::Act,
    area: 3,
    notes: b"Makes a person task without a template. The spec is the question,\na blank line, then Why: and the why. Choices are numbered from 1;\nthe specification's byte parameters keep their words under those codes.\nRead its answer with task show TASK. Jig's refusal prints in its words, exit 2.\n",
};

// client/ctl/milestones.md, 1: appended durable table positions.
pub const MILESTONE_WHOLE_AT: u8 = 98;
pub const MILESTONE_LIST_AT: u8 = 99;
pub const MILESTONE_SHOW_AT: u8 = 100;
pub const MILESTONE_WHOLE: Tool = Tool {
    name: b"milestone whole",
    line: b"Say every goal is in the milestone",
    prints: b"`done: task N, whole`",
    result: b"milestone_whole",
    forms: &[&[positional(b"task", b"TASK", Kind::Number, Required, b"The milestone's task number")]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 8,
    notes: b"Whole cannot be undone. A second call keeps the first conclusion.
A task that is not a gathering, or has ended, is refused (exit 2).
Pause, resume and close are task's, as for any task.
",
};
pub const MILESTONE_LIST: Tool = Tool {
    name: b"milestone list",
    line: b"Read one group of the project's milestones",
    prints: b"Each milestone's number, name, D / N done and state; then read on with: or no more",
    result: b"milestone_list",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        switch(b"ended", b"Read the ended group instead of the live"),
        flag(b"after", b"CURSOR", Kind::Cursor, Optional, b"Read on from the printed cursor"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 8,
    notes: b"Reads tracked tasks by template 8's label. State is live, or
complete, ended when some goal failed, or closed when cancelled.
Cancelled goals are left out of both counts.
",
};
pub const MILESTONE_SHOW: Tool = Tool {
    name: b"milestone show",
    line: b"Read a milestone's facts, totals and goals",
    prints: b"Its name, whole time, words, maker, counts, spend and last landing or end; then its goals in task order",
    result: b"milestone_show",
    forms: MILESTONE_WHOLE.forms,
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 8,
    notes: b"Goals merge live and ended delegates, each with its number, title
and state: live, done, failed or closed. A list past one page prints
read on with: task list. Where forge totals are gone, totals: none.
",
};
