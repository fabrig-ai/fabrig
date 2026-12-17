//! Compiled pages, paging and search (protocol/documentation.md, sections 2 and 3).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod reference;
pub mod skill;

use skein_lib::List;

/// The maximum number of compiled pages.
pub const MAX_PAGES: usize = 96;
/// The largest bound of any kind (a reference's).
pub const PAGE_BYTES: usize = 32_768;
/// The maximum bytes in a page name.
pub const NAME_BYTES: usize = 32;
/// The maximum bytes in a title.
pub const TITLE_BYTES: usize = 80;
/// The maximum bytes in a summary.
pub const SUMMARY_BYTES: usize = 200;
/// The maximum bytes in a section heading.
pub const HEADING_BYTES: usize = 80;
/// The maximum bytes in a search hit line.
pub const LINE_BYTES: usize = 120;
/// The maximum number of search words.
pub const WORDS: usize = 8;
/// The maximum bytes in a search word.
pub const WORD_BYTES: usize = 32;

/// A page's template and byte bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Index,
    Concept,
    Walk,
    Recipe,
    Way,
    Reference,
}
impl Kind {
    /// The word of its kind line: "index", "concept", "walk", "recipe", "way", "reference".
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Index => "index",
            Self::Concept => "concept",
            Self::Walk => "walk",
            Self::Recipe => "recipe",
            Self::Way => "way",
            Self::Reference => "reference",
        }
    }

    /// Its bound in bytes: 6,144; 12,288; 12,288; 3,072; 8,192; 32,768.
    #[must_use]
    pub fn bound(self) -> usize {
        match self {
            Self::Index => 6_144,
            Self::Concept | Self::Walk => 12_288,
            Self::Recipe => 3_072,
            Self::Way => 8_192,
            Self::Reference => PAGE_BYTES,
        }
    }
}

/// A compiled page and its head.
#[derive(Debug)]
pub struct Page {
    /// The page's name.
    pub name: &'static str,
    /// The page's template and bound.
    pub kind: Kind,
    /// The title without its Markdown prefix.
    pub title: &'static str,
    /// The summary paragraph joined with spaces.
    pub summary: &'static str,
    /// The whole page, or the selected cut.
    pub text: &'static str,
}

/// The way shown beside Ask temper and read by its runs.
#[expect(clippy::disallowed_macros, reason = "the page compiles its single Markdown source as static data")]
pub const HOW_TEMPER_BUILDS_TEMPER: Page = Page {
    name: "how-temper-builds-temper",
    kind: Kind::Way,
    title: "How temper builds temper",
    summary: "How fabrig builds temper, with temper: one way among many. Start from it, from something smaller, or from your own words.",
    text: include_str!("../help/how-temper-builds-temper.md"),
};

/// `index`, then the concepts, walks, recipes, ways and reference pages, each by name.
#[expect(clippy::disallowed_macros, reason = "pages compile their single Markdown source as static data")]
pub static PAGES: [Page; 86] = [
    Page {
        name: "index",
        kind: Kind::Index,
        title: "temper",
        summary: "temper runs software work for people: agents take tasks on the repositories of a forge and land their changes there, and this page is where an agent starts.",
        text: include_str!("../help/index.md"),
    },
    Page {
        name: "account",
        kind: Kind::Concept,
        title: "Accounts and models",
        summary: "An account is how a deployment pays an LLM provider for its runs, through its sources: a sign-in, a key or a program's login; models are what each provider offers, as settings list them.",
        text: include_str!("../help/account.md"),
    },
    Page {
        name: "budget",
        kind: Kind::Concept,
        title: "Budgets",
        summary: "A budget is what a task may spend, in units its models' prices make of their usage, and by when; each run draws a share of it, and a task without enough is held.",
        text: include_str!("../help/budget.md"),
    },
    Page {
        name: "change",
        kind: Kind::Concept,
        title: "Changes",
        summary: "A change is a task that writes one repository's branch and lands it: its pull request, CI at its head, its gates, the landing queue, its repairs and the merge, each step as change show prints it.",
        text: include_str!("../help/change.md"),
    },
    Page {
        name: "charter",
        kind: Kind::Concept,
        title: "Charter",
        summary: "How an agent's run works: the instructions its agent reads, the models it may use, its tools in the workspace, the hosts that may run it, and its limits.",
        text: include_str!("../help/charter.md"),
    },
    Page {
        name: "chat",
        kind: Kind::Concept,
        title: "Chats",
        summary: "A chat is a conversation between a party and an agent in a project: an untracked task of the label chat, which replies and parks between messages.",
        text: include_str!("../help/chat.md"),
    },
    Page {
        name: "ctl",
        kind: Kind::Concept,
        title: "temper ctl",
        summary: "temper ctl is the command line through which an agent works in a deployment for a person, each call a read, an act or a wait in a process of its own.",
        text: include_str!("../help/ctl.md"),
    },
    Page {
        name: "deployment",
        kind: Kind::Concept,
        title: "Deployments",
        summary: "A deployment is one temper: its engine, the workers that run its agents, the forges it works on, and the three directories that hold its configuration, its data and its cache.",
        text: include_str!("../help/deployment.md"),
    },
    Page {
        name: "forge",
        kind: Kind::Concept,
        title: "Forges",
        summary: "A forge is where repositories live, GitHub or Forgejo, numbered when it is set up or connected; temper connects to one or runs its own, and works only in the repositories adopted from it.",
        text: include_str!("../help/forge.md"),
    },
    Page {
        name: "goal",
        kind: Kind::Concept,
        title: "Goals",
        summary: "A goal is a tracked task: work given a numeric priority, which orders the goals' listing and the work waiting for resources, and whose tree is its plan.",
        text: include_str!("../help/goal.md"),
    },
    Page {
        name: "hold",
        kind: Kind::Concept,
        title: "Hold",
        summary: "A hold keeps a task from running until someone with the right to lift it says so; a placed hold is one a party placed, and only its owner, or a role above theirs, lifts it.",
        text: include_str!("../help/hold.md"),
    },
    Page {
        name: "inbox",
        kind: Kind::Concept,
        title: "The inbox",
        summary: "An inbox read lists what waits on your party, standing offers from unattended chats on the first page, and the results and replies your party has not read.",
        text: include_str!("../help/inbox.md"),
    },
    Page {
        name: "landing",
        kind: Kind::Concept,
        title: "landing",
        summary: "A landing is how a project that lands by turn lands a change: its candidate is proved by each gate's receipt, then its main is fast-forwarded to it.",
        text: include_str!("../help/landing.md"),
    },
    Page {
        name: "landing-rule",
        kind: Kind::Concept,
        title: "Landing rule",
        summary: "What a change must meet before temper merges it into a branch: CI, being up to date, gates and approvals, by rules the configuration holds.",
        text: include_str!("../help/landing-rule.md"),
    },
    Page {
        name: "party",
        kind: Kind::Concept,
        title: "Parties",
        summary: "A party is who acts in a deployment, a person or a service, numbered, with a role in the deployment or in a project; ctl acts as the party its directory signed in as.",
        text: include_str!("../help/party.md"),
    },
    Page {
        name: "playground",
        kind: Kind::Concept,
        title: "The playground",
        summary: "The playground is temper's demo: a repository on a fake forge and a scripted model, started with one call, so that a chat and its change run through real tasks with no account of yours.",
        text: include_str!("../help/playground.md"),
    },
    Page {
        name: "policy",
        kind: Kind::Concept,
        title: "Policy",
        summary: "What work in a project may do and spend: a policy a project is made from, the project's own copy, and the deployment's rules above every project.",
        text: include_str!("../help/policy.md"),
    },
    Page {
        name: "project",
        kind: Kind::Concept,
        title: "Projects",
        summary: "A project is where work happens: the repositories adopted into it, one of them its home, the parties with a role in it, its own policy, and the period its budget comes from.",
        text: include_str!("../help/project.md"),
    },
    Page {
        name: "proposal",
        kind: Kind::Concept,
        title: "Proposal",
        summary: "A request for an act beyond its proposer's authority, which waits for a party or task that may decide it: a batch of tasks, an effect, a widening, an amendment, or a change of settings.",
        text: include_str!("../help/proposal.md"),
    },
    Page {
        name: "repository",
        kind: Kind::Concept,
        title: "Repositories",
        summary: "A repository is a forge's repository adopted into a project: owned, a fork or context, with temper's own branches under a prefix, its CI or its checks, and one of them the project's home.",
        text: include_str!("../help/repository.md"),
    },
    Page {
        name: "revision",
        kind: Kind::Concept,
        title: "Revision",
        summary: "A numbered record of one settings decision, the history of such records, and the revision each agent task's runs read their charter from.",
        text: include_str!("../help/revision.md"),
    },
    Page {
        name: "settings",
        kind: Kind::Concept,
        title: "Settings",
        summary: "How work runs in a deployment: its charters, templates, policies and rules, which its owners change while it runs, one checked decision at a time.",
        text: include_str!("../help/settings.md"),
    },
    Page {
        name: "task",
        kind: Kind::Concept,
        title: "Tasks",
        summary: "A task is one numbered piece of work in a project, done by an agent, a procedure or a person, within an authority, toward a result of a declared kind; tasks make trees of delegates.",
        text: include_str!("../help/task.md"),
    },
    Page {
        name: "template",
        kind: Kind::Concept,
        title: "Template",
        summary: "How a new task of one shape is filled: who runs it, the result it gives, what it may spend, by when it ends, and how it is kept.",
        text: include_str!("../help/template.md"),
    },
    Page {
        name: "tier",
        kind: Kind::Concept,
        title: "Tier",
        summary: "A tier is a slow check of a branch after changes land on it: each run covers every landing since the last, and its verdict clears them or blames the one whose commit broke a test.",
        text: include_str!("../help/tier.md"),
    },
    Page {
        name: "tui",
        kind: Kind::Concept,
        title: "The TUI",
        summary: "The TUI is temper's full-screen terminal client: closing keeps its sign-in, and the line client can end that sign-in.",
        text: include_str!("../help/tui.md"),
    },
    Page {
        name: "box",
        kind: Kind::Walk,
        title: "Run a local box",
        summary: "Run a whole deployment on one machine, on loopback, from its configuration to a change landed on its own Forgejo, then stop it without losing the model's account.",
        text: include_str!("../help/box.md"),
    },
    Page {
        name: "configure",
        kind: Kind::Walk,
        title: "Change how work runs",
        summary: "Change a deployment's settings while it runs: read them, write a settings file, apply or propose it, see that it took, move running work to it, and restore what was there.",
        text: include_str!("../help/configure.md"),
    },
    Page {
        name: "forgejo",
        kind: Kind::Walk,
        title: "Connect a Forgejo",
        summary: "Connect a deployment to a Forgejo it does not run, as its site admin, so that temper makes and keeps its own bot there, then adopt a repository.",
        text: include_str!("../help/forgejo.md"),
    },
    Page {
        name: "github",
        kind: Kind::Walk,
        title: "Connect GitHub",
        summary: "Connect a box to GitHub through a GitHub App, accept or make its installation, and adopt one of its repositories, with no browser when the App and its installation exist already.",
        text: include_str!("../help/github.md"),
    },
    Page {
        name: "open-public-reading",
        kind: Kind::Walk,
        title: "Open public reading",
        summary: "Enable anonymous reading at the deployment's entrance, then make a project public and read what its public pages show.",
        text: include_str!("../help/open-public-reading.md"),
    },
    Page {
        name: "server",
        kind: Kind::Walk,
        title: "Run temper on a server",
        summary: "Run temper long-term: engine behind a TLS proxy with Google sign-in and owned Forgejo, workers on a second host; redeploy keeping model accounts.",
        text: include_str!("../help/server.md"),
    },
    Page {
        name: "review-before-landing",
        kind: Kind::Recipe,
        title: "Review before landing",
        summary: "Require a person's approval on the forge before a project's changes land.",
        text: include_str!("../help/review-before-landing.md"),
    },
    Page {
        name: "tester-that-cannot-land",
        kind: Kind::Recipe,
        title: "A tester that cannot land",
        summary: "Run tests under a tester's own charter and report findings for another task to fix.",
        text: include_str!("../help/tester-that-cannot-land.md"),
    },
    Page {
        name: "weekly-budget",
        kind: Kind::Recipe,
        title: "A weekly budget",
        summary: "A project spends at most AMOUNT units a week, every week.",
        text: include_str!("../help/weekly-budget.md"),
    },
    HOW_TEMPER_BUILDS_TEMPER,
    Page {
        name: "commands",
        kind: Kind::Reference,
        title: "temper's commands",
        summary: "Every command of temper's binaries, a section each: its usage, what it does, its arguments and its notes. A command two binaries share is written under the first and named under the others.",
        text: include_str!("../help/reference/commands.md"),
    },
    Page {
        name: "ctl-sign-in",
        kind: Kind::Reference,
        title: "temper ctl sign-in",
        summary: "Sign in with a person's link, a service link or a service file.",
        text: include_str!("../help/reference/ctl-sign-in.md"),
    },
    Page {
        name: "ctl-sign-out",
        kind: Kind::Reference,
        title: "temper ctl sign-out",
        summary: "End the sign-in and leave the token empty.",
        text: include_str!("../help/reference/ctl-sign-out.md"),
    },
    Page {
        name: "ctl-link",
        kind: Kind::Reference,
        title: "temper ctl link",
        summary: "Write a fresh one-time sign-in link to a private file.",
        text: include_str!("../help/reference/ctl-link.md"),
    },
    Page {
        name: "ctl-pending",
        kind: Kind::Reference,
        title: "temper ctl pending",
        summary: "List the requests DIR keeps, without reaching the engine.",
        text: include_str!("../help/reference/ctl-pending.md"),
    },
    Page {
        name: "ctl-help",
        kind: Kind::Reference,
        title: "temper ctl help",
        summary: "Read the page ctl and the groups, a group's tools, or one tool's record.",
        text: include_str!("../help/reference/ctl-help.md"),
    },
    Page {
        name: "ctl-mcp",
        kind: Kind::Reference,
        title: "temper ctl mcp",
        summary: "Serve ctl tools over MCP on standard input and output.",
        text: include_str!("../help/reference/ctl-mcp.md"),
    },
    Page {
        name: "ctl-me",
        kind: Kind::Reference,
        title: "temper ctl me",
        summary: "Read your party: its projects, what it may start, and what waits on it.",
        text: include_str!("../help/reference/ctl-me.md"),
    },
    Page {
        name: "ctl-inbox",
        kind: Kind::Reference,
        title: "temper ctl inbox",
        summary: "Read what waits on your party, then its updates.",
        text: include_str!("../help/reference/ctl-inbox.md"),
    },
    Page {
        name: "ctl-waits",
        kind: Kind::Reference,
        title: "temper ctl waits",
        summary: "Read a project's live waits, overdue first.",
        text: include_str!("../help/reference/ctl-waits.md"),
    },
    Page {
        name: "ctl-task",
        kind: Kind::Reference,
        title: "temper ctl task",
        summary: "Tasks: read one and its parts, exchange chat files, and act on it.",
        text: include_str!("../help/reference/ctl-task.md"),
    },
    Page {
        name: "ctl-documents",
        kind: Kind::Reference,
        title: "temper ctl documents",
        summary: "Documents: read a task's files, their versions and their changes.",
        text: include_str!("../help/reference/ctl-documents.md"),
    },
    Page {
        name: "ctl-chat",
        kind: Kind::Reference,
        title: "temper ctl chat",
        summary: "Chats: start, read, attend or close one.",
        text: include_str!("../help/reference/ctl-chat.md"),
    },
    Page {
        name: "ctl-offer",
        kind: Kind::Reference,
        title: "temper ctl offer",
        summary: "Offers: read your chats' standing offers.",
        text: include_str!("../help/reference/ctl-offer.md"),
    },
    Page {
        name: "ctl-decided",
        kind: Kind::Reference,
        title: "temper ctl decided",
        summary: "Decided for you: read or overturn a decision.",
        text: include_str!("../help/reference/ctl-decided.md"),
    },
    Page {
        name: "ctl-dial",
        kind: Kind::Reference,
        title: "temper ctl dial",
        summary: "Dials: read or set your position on a project.",
        text: include_str!("../help/reference/ctl-dial.md"),
    },
    Page {
        name: "ctl-work",
        kind: Kind::Reference,
        title: "temper ctl work",
        summary: "Work: start a piece of work in one of the project's ways.",
        text: include_str!("../help/reference/ctl-work.md"),
    },
    Page {
        name: "ctl-milestone",
        kind: Kind::Reference,
        title: "temper ctl milestone",
        summary: "Milestones: say whole, list and show their goals.",
        text: include_str!("../help/reference/ctl-milestone.md"),
    },
    Page {
        name: "ctl-goal",
        kind: Kind::Reference,
        title: "temper ctl goal",
        summary: "Goals: read one and its reds after landing.",
        text: include_str!("../help/reference/ctl-goal.md"),
    },
    Page {
        name: "ctl-role",
        kind: Kind::Reference,
        title: "temper ctl role",
        summary: "Standing roles: list, read their status or report, and talk.",
        text: include_str!("../help/reference/ctl-role.md"),
    },
    Page {
        name: "ctl-proposal",
        kind: Kind::Reference,
        title: "temper ctl proposal",
        summary: "Proposals: read, decide or withdraw one.",
        text: include_str!("../help/reference/ctl-proposal.md"),
    },
    Page {
        name: "ctl-hold",
        kind: Kind::Reference,
        title: "temper ctl hold",
        summary: "Placed holds: lift one you may lift.",
        text: include_str!("../help/reference/ctl-hold.md"),
    },
    Page {
        name: "ctl-change",
        kind: Kind::Reference,
        title: "temper ctl change",
        summary: "Changes: read the way to landing.",
        text: include_str!("../help/reference/ctl-change.md"),
    },
    Page {
        name: "ctl-finding",
        kind: Kind::Reference,
        title: "temper ctl finding",
        summary: "Findings: file, read, hand on and triage them.",
        text: include_str!("../help/reference/ctl-finding.md"),
    },
    Page {
        name: "ctl-need",
        kind: Kind::Reference,
        title: "temper ctl need",
        summary: "Needs: ask a person with choices and why.",
        text: include_str!("../help/reference/ctl-need.md"),
    },
    Page {
        name: "ctl-tier",
        kind: Kind::Reference,
        title: "temper ctl tier",
        summary: "Tiers: hold or release a repository's after-landing tier.",
        text: include_str!("../help/reference/ctl-tier.md"),
    },
    Page {
        name: "ctl-follow",
        kind: Kind::Reference,
        title: "temper ctl follow",
        summary: "Follows: read a project's follows and their lag and parity.",
        text: include_str!("../help/reference/ctl-follow.md"),
    },
    Page {
        name: "ctl-landing",
        kind: Kind::Reference,
        title: "temper ctl landing",
        summary: "Landings: read one or a project's landings.",
        text: include_str!("../help/reference/ctl-landing.md"),
    },
    Page {
        name: "ctl-repository",
        kind: Kind::Reference,
        title: "temper ctl repository",
        summary: "Repositories: make, copy or adopt one into a project.",
        text: include_str!("../help/reference/ctl-repository.md"),
    },
    Page {
        name: "ctl-forge",
        kind: Kind::Reference,
        title: "temper ctl forge",
        summary: "Forges: read them, set one up, connect it, accept an installation, read what it reaches.",
        text: include_str!("../help/reference/ctl-forge.md"),
    },
    Page {
        name: "ctl-account",
        kind: Kind::Reference,
        title: "temper ctl account",
        summary: "LLM accounts: read them, connect one, manage its keys and sources, move one in or out.",
        text: include_str!("../help/reference/ctl-account.md"),
    },
    Page {
        name: "ctl-model",
        kind: Kind::Reference,
        title: "temper ctl model",
        summary: "Models: read those your party may use.",
        text: include_str!("../help/reference/ctl-model.md"),
    },
    Page {
        name: "ctl-settings",
        kind: Kind::Reference,
        title: "temper ctl settings",
        summary: "The settings: read them, change them, or propose a change to their owners.",
        text: include_str!("../help/reference/ctl-settings.md"),
    },
    Page {
        name: "ctl-charter",
        kind: Kind::Reference,
        title: "temper ctl charter",
        summary: "Charters: copy a deployment charter's words into a project file.",
        text: include_str!("../help/reference/ctl-charter.md"),
    },
    Page {
        name: "ctl-way",
        kind: Kind::Reference,
        title: "temper ctl way",
        summary: "Ways: list a project's ways, copy a gallery way, or move work to the newest revision.",
        text: include_str!("../help/reference/ctl-way.md"),
    },
    Page {
        name: "ctl-revision",
        kind: Kind::Reference,
        title: "temper ctl revision",
        summary: "Settings revisions: read one or the history, move running work to the newest.",
        text: include_str!("../help/reference/ctl-revision.md"),
    },
    Page {
        name: "ctl-party",
        kind: Kind::Reference,
        title: "temper ctl party",
        summary: "Parties: make a service and reissue its credential.",
        text: include_str!("../help/reference/ctl-party.md"),
    },
    Page {
        name: "ctl-project",
        kind: Kind::Reference,
        title: "temper ctl project",
        summary: "Projects: make or delete one, read periods and pools, set spend, visibility and roles.",
        text: include_str!("../help/reference/ctl-project.md"),
    },
    Page {
        name: "ctl-push",
        kind: Kind::Reference,
        title: "temper ctl push",
        summary: "Push devices: list, add or remove your subscriptions.",
        text: include_str!("../help/reference/ctl-push.md"),
    },
    Page {
        name: "ctl-playground",
        kind: Kind::Reference,
        title: "temper ctl playground",
        summary: "The playground: start it, or end it and set up temper.",
        text: include_str!("../help/reference/ctl-playground.md"),
    },
    Page {
        name: "ctl-deployment",
        kind: Kind::Reference,
        title: "temper ctl deployment",
        summary: "Read the deployment's store census, take a checkpoint, or turn budgets on or off.",
        text: include_str!("../help/reference/ctl-deployment.md"),
    },
    Page {
        name: "ctl-worker",
        kind: Kind::Reference,
        title: "temper ctl worker",
        summary: "Workers: list, add, change places, remove, pause, drain or resume.",
        text: include_str!("../help/reference/ctl-worker.md"),
    },
    Page {
        name: "configuration",
        kind: Kind::Reference,
        title: "Configuration",
        summary: "The configuration file's keys, their shapes, bounds and defaults.",
        text: include_str!("../help/reference/configuration.md"),
    },
    Page {
        name: "host-tools",
        kind: Kind::Reference,
        title: "Host tools",
        summary: "Temper's host tools: uses, effects, offers, and whole inputs.",
        text: include_str!("../help/reference/host-tools.md"),
    },
    Page {
        name: "limits",
        kind: Kind::Reference,
        title: "Limits",
        summary: "Every row belongs to the temper-limits setting: its name, unit, stock value, when a change applies and what it bounds.",
        text: include_str!("../help/reference/limits.md"),
    },
    Page {
        name: "limits-engine",
        kind: Kind::Reference,
        title: "Engine limits",
        summary: "Every limit engine.limits.overrides and a worker's limits.overrides take: its unit, the stock's value and what it bounds.",
        text: include_str!("../help/reference/limits-engine.md"),
    },
    Page {
        name: "see",
        kind: Kind::Reference,
        title: "Ask temper's addresses",
        summary: "Read temper with see, by address, in your project. Each answer ends with what to read next. When a part shows more: TOKEN, read see more TOKEN for the next part.",
        text: include_str!("../help/reference/see.md"),
    },
    Page {
        name: "settings-fields",
        kind: Kind::Reference,
        title: "Settings fields",
        summary: "Settings files and `settings show`: JSON types, bounds, effects.",
        text: include_str!("../help/reference/settings-fields.md"),
    },
    Page {
        name: "way-file",
        kind: Kind::Reference,
        title: "A way's parts",
        summary: "Read the keys and values for way files, project defaults and standing roles' grants.",
        text: include_str!("../help/reference/way-file.md"),
    },
    Page {
        name: "way-gallery",
        kind: Kind::Reference,
        title: "The gallery of ways",
        summary: "Examples of ways, defaults, the floor's settings and standing roles' grants a project can choose to use.",
        text: include_str!("../help/reference/way-gallery.md"),
    },
];

/// Find a page by its exact name.
#[must_use]
#[expect(clippy::manual_find, reason = "the programming model uses bounded loops without closures")]
pub fn find(name: &[u8]) -> Option<&'static Page> {
    for entry in &PAGES {
        if entry.name.as_bytes() == name {
            return Some(entry);
        }
    }
    None
}

/// A cut of a page and its continuation offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    /// The whole page, or the selected cut.
    pub text: &'static str,
    /// The next byte offset, absent at the end.
    pub next: Option<u32>,
}

/// Cut a page within a rendered byte budget.
#[must_use]
pub fn page(entry: &Page, from: u32, bytes: u32) -> Cut {
    assert!(bytes >= 2, "a page must fit every rendered byte");
    let mut from = usize::try_from(from).expect("offset fits usize");
    while from < entry.text.len() && !entry.text.is_char_boundary(from) {
        from = from.checked_add(1).expect("entry offset fits usize");
    }
    if from >= entry.text.len() {
        return Cut { text: "", next: None };
    }
    let mut end = from;
    let mut line_end = from;
    let mut rendered = 0_u32;
    for byte in entry.text.as_bytes().get(from..).expect("offset within text") {
        let size = match byte {
            b'"' | b'\\' | b'\n' => 2,
            _ => 1,
        };
        if size > bytes.checked_sub(rendered).expect("page within budget") {
            break;
        }
        rendered = rendered.checked_add(size).expect("page within budget");
        end = end.checked_add(1).expect("entry offset fits usize");
        if *byte == b'\n' {
            line_end = end;
        }
    }
    if end == entry.text.len() {
        return Cut { text: entry.text.get(from..).expect("cut at character boundaries"), next: None };
    }
    if line_end > from {
        end = line_end;
    } else {
        while !entry.text.is_char_boundary(end) {
            end = end.checked_sub(1).expect("cut after start");
        }
    }
    Cut {
        text: entry.text.get(from..end).expect("cut at character boundaries"),
        next: Some(u32::try_from(end).expect("entry offset fits u32")),
    }
}

/// One matching section of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// The matching page's name.
    pub page: &'static str,
    /// The section's heading.
    pub heading: &'static str,
    /// The section's first byte offset.
    pub offset: u32,
    /// The first line holding the first search word.
    pub line: &'static str,
}
/// Search hits in table order, with whether more matched.
#[derive(Debug)]
pub struct Hits {
    /// The matching sections.
    pub hits: List<Hit>,
    /// Whether another section matched.
    pub more: bool,
}
/// A refusal of invalid search words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    NoWords,
    TooManyWords,
    WordTooLong,
}
impl Refused {
    /// "nothing to search for", "at most 8 words", "a word is at most 32 bytes".
    #[must_use]
    pub fn says(self) -> &'static str {
        match self {
            Self::NoWords => "nothing to search for",
            Self::TooManyWords => "at most 8 words",
            Self::WordTooLong => "a word is at most 32 bytes",
        }
    }
}

// A section begins outside a fence; its opening heading is part of it.
fn section_end(text: &str, from: usize) -> usize {
    let mut at = from;
    let mut fenced = false;
    for line in text.get(from..).expect("section in entry").split_inclusive('\n') {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if at != from && !fenced && line.starts_with("## ") {
            return at;
        }
        at = at.checked_add(line.len()).expect("entry offset fits usize");
    }
    at
}

fn contains(text: &str, word: &[u8]) -> bool {
    // Only a byte that folds to the word's first can start a match, so whole windows are compared
    // there alone, not at each byte of the corpus.
    let Some(first) = word.first() else { return false };
    let first = first.to_ascii_lowercase();
    let bytes = text.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        if byte.to_ascii_lowercase() != first {
            continue;
        }
        // A start whose window passes the end has no later start that fits.
        let Some(end) = at.checked_add(word.len()) else { return false };
        let Some(window) = bytes.get(at..end) else { return false };
        if window.eq_ignore_ascii_case(word) {
            return true;
        }
    }
    false
}

fn matching_line(section: &'static str, word: &[u8]) -> &'static str {
    for line in section.split('\n') {
        if contains(line, word) {
            let mut end = line.len().min(LINE_BYTES);
            while !line.is_char_boundary(end) {
                end = end.checked_sub(1).expect("cut after start");
            }
            return line.get(..end).expect("cut at character boundaries");
        }
    }
    unreachable!("matching section has a line holding its first word")
}

fn next_word(words: &[u8], mut at: usize) -> Option<(&[u8], usize)> {
    while let Some(byte) = words.get(at) {
        if !byte.is_ascii_whitespace() {
            break;
        }
        at = at.checked_add(1).expect("word offset fits usize");
    }
    let start = at;
    while let Some(byte) = words.get(at) {
        if byte.is_ascii_whitespace() {
            break;
        }
        at = at.checked_add(1).expect("word offset fits usize");
    }
    if at == start { None } else { Some((words.get(start..at).expect("word in input"), at)) }
}

/// Find sections holding every search word, folded on ASCII.
pub fn search(table: &'static [Page], words: &[u8], limit: u32) -> Result<Hits, Refused> {
    let mut asked = List::with_capacity(u32::try_from(WORDS).expect("word count fits u32"));
    let mut at = 0_usize;
    while let Some((word, next)) = next_word(words, at) {
        at = next;
        if asked.len() == u32::try_from(WORDS).expect("word count fits u32") {
            return Err(Refused::TooManyWords);
        }
        if word.len() > WORD_BYTES {
            return Err(Refused::WordTooLong);
        }
        asked.push(word).expect("word count checked");
    }
    let Some(first) = asked.as_slice().first() else { return Err(Refused::NoWords) };
    let mut hits = List::with_capacity(limit);
    for entry in table {
        let mut from = 0_usize;
        while from < entry.text.len() {
            let end = section_end(entry.text, from);
            let section = entry.text.get(from..end).expect("section within entry");
            let mut matches = true;
            for word in asked.as_slice() {
                if !contains(section, word) {
                    matches = false;
                    break;
                }
            }
            if matches {
                if hits.len() == limit {
                    return Ok(Hits { hits, more: true });
                }
                let heading = if from == 0 {
                    entry.title
                } else {
                    section.lines().next().expect("section heading").strip_prefix("## ").expect("section heading")
                };
                hits.push(Hit {
                    page: entry.name,
                    heading,
                    offset: u32::try_from(from).expect("entry offset fits u32"),
                    line: matching_line(section, first),
                })
                .expect("hit count checked");
            }
            from = end;
        }
    }
    Ok(Hits { hits, more: false })
}

#[cfg(test)]
mod tests;
