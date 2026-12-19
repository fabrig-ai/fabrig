Contract: temper's settings kinds as a person or an agent sets them, their names, scopes, numbers, values, defaults and refusals; every settings file, `temper ctl settings`, a run's `settings`, `see` and `propose_settings`, and every deployment's stored settings depend on it.

# temper's settings kinds

temper declares kinds of its own beside jig's, each owned by the
forge's connector, which judges them. A setting is a kind, a scope and a
number; the current settings are the binary's stock defaults with the
stored changes over them; a change is one decision, checked whole and
refused whole. jig's own kinds (charters, templates, policies, rules,
models, providers, workers and `limits`) are jig's. The limits' two
kinds are [`limit-settings.md`](limit-settings.md)'s.

## 1. The kinds

| Kind | Name in a settings file | Scope | Numbers | Value | Decided by |
|---|---|---|---|---|---|
| 1, the deployment's landing rules | `landing-rule` | the deployment | a rule's, from 1; at most `forge.landing_rules` | a landing rule (2) | the deployment's owners |
| 2, a project's landing rules | none | each project | a rule's, from 1 | retired (4) | that project's owners |
| 3, the forge's charters | `forge-charter` | the deployment | 1, the change's; 2, its reviews' | a charter's number | the deployment's owners |
| 4, a project's landing | none | each project | 1 | retired (4) | that project's owners |
| 5, a project's gates | none | each project | 1 | retired (4) | that project's owners |
| 6, a project's questions | none | each project | 1 | retired (4) | that project's owners |
| 7, a project's ways | none | each project | 1 | retired (4) | that project's owners |
| 8, a project's classes | none | each project | 1 | retired (4) | that project's owners |
| 9, a charter's words | `charter-words` | the deployment | a charter's, 1 to 64 | what the charter does, in a line (3) | the deployment's owners |
| 10, a project's words | none | each project | 1 | retired (4) | that project's owners |
| 11, a goal template's work | `template-goal` | the deployment | a template's, 1 to 64 | whether its coordinator designs first and makes a close-out (3) | the deployment's owners |
| 12, a project's follows | `follow` | each project | a follow's, 1 to `forge.follows` | a follow of a branch the project adopts as context, into a repository it owns (3) | that project's owners |
| 13, a project's dependencies | `dependency` | each project | a dependency's, 1 to `forge.dependencies` | another project of the deployment it builds on (3) | that project's owners |
| 14, a project's areas | `project-areas` | each project | 1 | its areas and their owners (3) | that project's owners |
| 15, a project's triager | `project-triager` | each project | 1 | the owner who triages (3) | that project's owners |
| 20, the deployment's welcome | `welcome` | the deployment | 1 | whether the welcome shows (3) | the deployment's owners |
| 21, the agents' figures | `agents` | the deployment | 1 | the agents' profile figures and each endpoint's limits (5), taken at each worker's next start | the deployment's owners |
| 22, temper's limits | `temper-limits` | the deployment | 1 | a list of overrides of temper's limits, each a name, a value and a reason (`limit-settings.md`, 2.3) | the deployment's owners |
| 23, a project's status agent | `project-status-agent` | each project | 1 | whether the status agent writes the project's briefs (3) | that project's owners |
| 24, run confinement | `run-confinement` | the deployment | 1 | the project numbers whose new run assignments require confinement (3) | the deployment's owners |

- **A settings file names an item** by its kind's name, with `"number"`
  where the kind numbers its items and `"project"` where its scope is a
  project: `{"setting": {"kind": "charter-words", "number": 5}, "set":
  "Coordinates the goal"}`, `{"setting": {"kind": "project-triager",
  "project": 1}, "set": {"owner": {"charter": 5}}}`.
- **A template's and a charter's numbers** run 1 to 64: the stock's
  1 to 32, a deployment's own 33 to 64. An item below 33 that the stock
  doesn't have is refused at a set, at a proposal's decision and at a
  start, as `template 9: is among the stock's numbers, 1 to 32; your own
  templates take 33 to 64`, and likewise for charters, policies and
  models; a change or a removal of a stock item at its number is taken.
  Kinds 9 and 11 follow their charter's and template's numbers.
- **Read** in a scope: the deployment's, by a party with a role in the
  deployment, for any kind but a retired one; or a project's, by a party
  with a role in that project, for a kind of each project's scope, a
  retired kind's read refused. A read names the revision its value was
  set or removed at, and none where it stands at its default.
- **Never pinned.** Every merge is judged by the landing rules the
  forge holds then, whatever revision its change was made in. Only what
  a run is given, its charter, keeps the revision its task was made in.
- **Erased with their project:** a project's deletion erases its kinds of
  each project's scope, their current changes and the items of pending
  proposals among them; the deployment's kinds stay. A project made
  later, its number never the deleted one's, starts from the stock.

## 2. A landing rule, kind 1

- **Its value:** `pattern`, `enforce`, `ci`, `up_to_date`, `gates`,
  `approvals` and `sets`, then `pull_request`, whether a change into the
  rule's branches opens a pull request, true for a value stored before
  it. jig refuses a settings item that takes its scope past
  `forge.landing_rules`.
- **A project's rule may name a branch:** a pattern of a project's rule,
  in its home's `.temper/landing.toml`, may begin at `branch` in place
  of `forge`, the host, the owner and the name, `{"segments":
  ["branch"], "last": "exact", "value": "main"}` for `main`, or `"last":
  "open", "value": ""` for every branch, and covers that branch in each
  repository of the project, those adopted after the rule among them.
  A project's rules are judged for its own merges alone. One of kind 1
  begins at `forge` alone.
- **Refused,** naming the item by kind, scope and number, a rule that
  does not decode; whose pattern's first segment is not `forge`; whose
  pattern passes jig's pattern bounds; with more gates than
  `forge.change_policy.gates`, or a gate's number twice; with an
  approval of no people, or a role twice, or one past `authority.roles`;
  asking no pull request with CI or up to date; or with any set:
  ``a landing rule names no path set: rules by path are written in
  .temper/ways.toml``. A rule stored with sets keeps them, and covers
  every change of its branch, so it errs on the side of asking.
- **Enforcing approvals are checked against who can approve,** at a set
  and at a proposal's acceptance: for each affected project and each
  forge of the repositories the rule covers, too few people eligible on
  that forge refuses the whole change, naming project, forge, role,
  required and eligible counts with the remedy; a rule covering the
  playground's fake forge is refused in its own words. A deployment
  login or display name establishes no forge identity. Later membership
  changes can leave an accepted rule waiting for eligible approvers.
- **The stock gives no kind 1 rule.** Where a project's home names no
  rule, its rules are the stock's rules 1 and 2: a pull request, CI
  passed and up to date on `main`, and none of them on a goal's branch,
  any branch beginning `temper`, with no gate.

## 3. temper's other live kinds

- **The forge's charters, kind 3:** number 1, the charter a change is
  produced under when its `change` call names none, stock charter 2;
  number 2, its reviews', stock charter 4. Refused outside 1 to 64, or
  removed: the forge always has its charters, and an owner who wants the
  stock's back resets it. jig's check of references refuses a change
  that would leave the forge's charter unoffered, naming kind 3. A
  change keeps the numbers it was made with; a newer charter reaches the
  changes made after it. Number 3, the retired foreman's, is refused,
  stored or set, naming its setting.
- **A charter's words, kind 9,** a string: what the charter's runs do,
  in a line of the person's terms ("reviews each change at its head, and
  holds it until it approves"), said beside the role. UTF-8 holding no
  control character, 1 to 120 bytes. A charter with none is said by its
  instructions' first sentence; words of a number the settings offer no
  charter at are kept and said nowhere. Read where none is held, it
  answers "none kept". The engine decides nothing by them.
- **A goal template's work, kind 11,** `{"design": BOOL, "close_out":
  BOOL}`, both members required: whether the coordinator of a goal
  started from the template designs first, delivering the design into
  the goal's branch as a change the goal's other changes start from and
  merge after; and whether it makes a close-out once the goal has
  landed. With none, `{design: false, close_out: false}`, and read where
  none is held it answers "none kept". Refused at a scope other than 0,
  at a number 0 or past 64, or with another value. The engine decides
  nothing by it: the charter's instructions say what its runs do, and
  the setting says it for the pages, so that the two agree is the
  owner's.
- **A project's follows, kind 12,** and **its dependencies, kind 13,**
  `{"project": Q}` for a dependency: judged by the forge's structure
  first, then by the root across domains; a removal or a reset is always
  good, and a follow's cancels its task. The stock gives none.
- **A project's areas, kind 14,** `{"areas": [{"name": NAME, "words":
  TEXT, "owner": OWNER}, ...]}`, at most 16, each name 1 to 32 bytes of
  lowercase ASCII letters, digits and `-`, starting with a letter,
  unique, its words 1 to 480 bytes of UTF-8 holding no control
  character; and **its triager, kind 15,** `{"owner": OWNER}`. OWNER is
  one of `{"task": N}`, `{"party": N}`, `{"role": N}`, `{"charter": N}`
  and `{"charter": "NAME"}`, the text form's `charter N` and `charter
  NAME`, kept as written. Refused for a value that does not decode, a
  name or words outside their bounds, a name twice, or an owner that is
  not of the project: a `task` not a live task of it, a `party` with no
  role in it, a `role` past `authority.roles`, a `charter` 0 or past 64,
  or a `charter` name out of a name's form; the refusal names the area
  and the owner. With none, no areas, and the project's owners triage.
  Two kinds, so that a way sets the triager and leaves the areas as
  they are.
- **The deployment's welcome, kind 20,** `{"shown": BOOL}`: whether the
  welcome shows and the deployment offers the playground. Its default
  comes from how the deployment was made: shown under the box, as a
  deployment `temper-box init --box` made is; not shown otherwise. Read
  at once by the deployment's read; while not shown, starting the
  playground is refused as not offered. Read by any signed-in party.
- **A project's status agent, kind 23,** `{"on": BOOL}`: whether the
  status agent writes the project's briefs. With none, removed or reset,
  off: the stock gives it no value, so every project starts off.
- **Run confinement, kind 24.** The stock value is the empty list. A run
  in a listed project requires the worker's fence; every other run,
  including one in no project, is unconfined. The engine loads the last
  committed policy before assigning work. It uses the task's own project
  when assembling each assignment, not the task's settings revision. An
  assignment already made keeps its mode. This is a deployment trust
  decision: no project file, charter, worker configuration or startup
  flag overrides it.
  - **One whole list.** A set replaces it, a reset takes the empty
    default, and removal is refused. First check that there are at most
    256 project numbers, each a nonzero u32, with no repeats. Compare in
    number order with the effective current list, including the empty
    default. Equality means *same*, regardless of input order, whether a
    value was saved explicitly, or whether a listed project has since
    closed. The ordinary settings judgement makes no change to this
    item: alone it gives the unchanged-set refusal and no revision;
    beside a real edit it leaves no item in the new revision and does
    not change this setting's value, origin or last revision.
  - **A changed list** must name only live projects. The root checks the
    engine's project facts in the decision, not the caller's
    memberships. An unknown number, or one whose deletion has been
    admitted, refuses the whole edit, even if the old list also named
    it. Deletion does not edit this deployment setting: its entry
    becomes inactive, and a new project of the same name never takes its
    number. The current read marks inactive entries from the same
    snapshot as the value; inactivity is not stored in the list.
  - **Proposals and history** use the ordinary settings store, review,
    revision and authority checks. Only deployment owners decide.
    Acceptance judges the kept item against the facts then, not when it
    was proposed. A restore checks shape, effective equality and, for a
    different list, liveness before offering the historical edit. For an
    equal list it still retains the historical item with its ordinary
    size for review, rather than answering *same* to the restore.
    Acceptance judges it again: if still equal, the item contributes no
    change. If every item is unchanged, acceptance is refused as
    unchanged and the proposal stays pending; if another item changes,
    the proposal finishes without a policy edit. A stale or refused
    decision leaves the policy alone. The judgement is shared by all
    settings clients: sending an existing card's value back unchanged
    never edits the policy. There is no new web or TUI control.
- **An item that leaves its setting as it is** (a value equal to the
  stored change's, a removal of a setting already removed, a reset of
  one with no change) is answered as the same, recorded as no change of
  it.

## 4. Retired kinds

Kinds 2, 4, 5, 6, 7, 8 and 10 are retired: a project's ways are its way
files, what reaches a person is its `.temper/ways.toml`'s, a project's
landing rules and how it lands are its home's `.temper/landing.toml`'s,
a repository's gates and tiers are its `.temper/ci.toml`'s, and every
change a task makes relays its agents' questions to its requester. Each
stays declared at its number, scope and bound, so a stored item of it
keeps decoding, read by no one:

- **No default:** the stock gives none of them a value, nothing reads
  any, and a client's read of one is refused.
- **No new value:** an item setting any of them, whatever its value, is
  refused: of kind 2 or 4, ``a project's landing is in
  .temper/landing.toml: change it by a landing``; of kind 5, ``gates and
  tiers are in each repository's .temper/ci.toml``; of kind 6,
  ``questions always go up``; of kind 7, ``kind 7, a project's ways, is
  retired: a project's ways are its .temper/ways files``; of kind 8,
  ``kind 8, a project's classes, is retired: what reaches a person is
  written in .temper/ways.toml``; of kind 10, ``kind 10, a project's
  words, is retired``. A removal or a reset of one is always good, and a
  project's deletion erases them as before.
- **No form names them:** a settings file naming `project-landing`,
  `project-gates`, `project-questions`, `project-ways`,
  `project-classes` or `project-words` is refused at its `project`
  member as unknown, and `landing-rule` takes no `project`.

## 5. The `agents` setting, kind 21

- **It applies at each worker's next start,** since it re-pins the
  worker's agent. A box keeps its value in its data directory,
  `agents.setting`, since it builds its worker before its store opens.
- **Its value,** a record of the client's wire:

  ```
  record AgentFigure { name: text 64 value: u64 }
  enum Oversized { fail, drop }
  record AgentLimits { window: u32 output: u32 reasoning_item: u32 head_ms: u64 idle_ms: u64 oversized: Oversized }
  record AgentEndpointLimits { endpoint: text 64 limits: AgentLimits }
  record AgentFigures { profile: list 128 AgentFigure endpoints: list 64 AgentEndpointLimits fallback: AgentLimits }
  ```

  `profile` is smith's profile figures by name over smith's `standard`.
  `endpoints` is the limits for each endpoint, by its name among the
  providers' endpoints. `fallback` is the limits of an endpoint the value
  doesn't name.
- **Its default is the stock agent:** smith's `standard` profile with
  temper's figures over it, the stock endpoints' limits (`openai`,
  `anthropic`, `anthropic-api` and `demo`), and `openai`'s limits as the
  fallback.
- **Refused,** naming the item: a profile name that isn't one of smith's
  declared or policy figures, or a value past its type; a name given
  twice; an endpoint named twice; a window, output, reasoning item, head
  or idle of 0. It doesn't check the turn the profile derives against
  the engine's carriers: a worker's start refuses figures it can't run,
  naming them.
- **People change it** as any of temper's kinds: `temper ctl settings
  apply` with an item `{"setting": {"kind": "agents"}, "set":
  {"profile": {"declared.memory": N, ...}, "endpoints": {"openai":
  {"window": N, "output": N, "reasoning_item": N, "head_ms": N,
  "idle_ms": N, "oversized": "fail"}, ...}, "fallback": {...}}}`.
  `settings show agents` reads it, or the stock's, marked so, and Ask
  temper proposes it as it does any kind.
