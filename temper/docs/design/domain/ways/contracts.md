# Ways: the goal's contracts

Provisional, 2026-11-28. The shapes the changes of goal W4
(`../../draft/ways.execution.md`, W4) share and no other area reads,
binding as any delivered design section (`../../draft/design-economy.md`,
4.3). No lasting document cites this one; the goal's last change deletes
it. Names are Rust paths; `Name` is `Box<[u8]>` holding a name
(`../../protocol/temper-dir.md`, 4); `Option` is a member left out.

## 1. The reader: `temper-protocol-temper-dir`

From `../../protocol/way-file.md`. Every function below is the one
reader the judgement uses too.

- `read_ways_toml(body: &[u8]) -> Result<WaysToml, Box<[Fault]>>` and
  `read_way(name: &[u8], body: &[u8]) -> Result<Way, Box<[Fault]>>`:
  the values as written, a member left out `None`; the faults those of
  `../../protocol/way-file.md`, 2 to 6 for that text alone. The tree's
  checks (charters' files, settings charters, home) stay the judgement's.
- `WaysToml { offer: Box<[Name]>, default: Box<[(Command, Name)]>,
  defaults: Defaults, tasks: Box<[Recipe]> }`; `Command { Chat, Change,
  Goal, Milestone }`.
- `Defaults { landing_base: Landing, landing_held: Landing, gates_base:
  Option<Box<[Name]>>, gates_held: Option<Box<[Name]>>, reaches:
  Option<temper_protocol_reaches::Classes>, questions: Option<Questions>,
  sets: Box<[DefaultSet]>, rules: Box<[DefaultRule]> }`;
  `DefaultSet { name: Name, patterns: Box<[Box<[u8]>]> }`; `DefaultRule
  { sets: Box<[Name]>, ci: Option<bool>, up_to_date: Option<bool>,
  gates: Option<Box<[Name]>>, approvals: Option<Box<[Approval]>> }`.
- `Landing { ci: Option<bool>, up_to_date: Option<bool>, approvals:
  Option<Box<[Approval]>> }`; `Approval { role: u32, people: u32,
  freshness: Freshness }`, `owner` read as role 0; `Freshness { Exact,
  Clean }`; `Questions { Up, None }`.
- `Way { name: Name, headline: Box<[u8]>, line: Option<Box<[u8]>>,
  start: Name, tasks: Box<[Recipe]>, reaches:
  Option<temper_protocol_reaches::Classes> }`. A way's classes hold no
  path set.
- `Recipe { name: Name, executor: Executor, contract:
  Option<ContractKind>, labels: Option<Box<[Name]>>, holds_branch:
  Option<bool>, conversation: Option<bool>, delegates:
  Option<Box<[Edge]>>, wakes: Option<Box<[Wake]>>, budget: Option<u64>,
  deadline: Option<u32>, priority: Option<u32>, tracked: Option<bool>,
  gathers: Option<Name>, into: Option<Into>, producer: Option<Name>,
  gates: Option<Box<[Name]>>, landing: Landing, questions:
  Option<Questions> }`; `budget` in hundredths of the deployment's unit,
  as `--budget` parses it; `deadline` in seconds.
- `Executor { Change, Gathering, Person, Agent { charter: AgentCharter,
  settings: Option<Name> } }`; `AgentCharter { Named(Name), Composed {
  instructions: Box<[Name]>, parts: Box<[ComposedPart]> } }`;
  `ComposedPart { on: Box<[jig's part reason]>, file: Name }`.
- `ContractKind { Report, Verdict, Change }`; `Edge { recipe: Name,
  at_most: Option<u32> }`; `Wake { Results, Questions, News, Words,
  Timers }`; `Into { Parent, Base }`.
- `stock_ways() -> &'static [StockWay]`, `StockWay { name: &'static
  [u8], text: &'static [u8] }`: Hand it over and Milestone, in that
  order; `stock_defaults() -> (Defaults, Box<[Recipe]>)`, the stock's
  defaults and their `review` recipe.
- **Written forms** (`../../protocol/way-file.md`, 7.1):
  `write_classes(&Classes) -> Box<[u8]>` and `read_classes(text:
  &[u8]) -> Result<Classes, Box<[Fault]>>`; `write_change(&WayChange) ->
  Box<[u8]>` and `read_change(text: &[u8]) -> Result<WayChange,
  Box<[Fault]>>`, each pair reading back to the same value.
- `WayChange { into: Into, producer: Option<GateCharter>, questions:
  Questions, landing: ResolvedLanding, gates: Box<[WayGate]>, rules:
  Box<[WayRule]> }`, the producer `None` for a branch's landing;
  `ResolvedLanding { ci: bool, up_to_date: bool, approvals:
  Box<[Approval]> }`; `WayGate { from: GateFrom, name: Name, charter:
  GateCharter, path_only: bool }`, `path_only` a default's gate only a
  rule adds (`../../protocol/way-file.md`, 7.1); `GateFrom { Way, Defaults }`; `GateCharter { name:
  Name, scope: CharterScope }`; `CharterScope { Project, Deployment,
  Composed }`; `WayRule { patterns: Box<[Box<[u8]>]>, ci: bool,
  up_to_date: bool, approvals: Box<[Approval]>, gates: Box<[Name]> }`.
  The text form names `producer` as a `[producer]` table `{ charter,
  scope }`, beside 7.1's members.

## 2. jig's works: `jig-domain-tasks`

From `jig/docs/design/domain/tasks/recipes.md`.

- `Recipes { name: Name, source: Box<[u8]>, revision: u64, parameters:
  Parameters, recipes: Box<[Recipe]> }` and `Recipe { name: Name,
  template: RecipeTemplate, delegates: Box<[Edge]>, gathers:
  Option<Name>, parameters: Parameters }`, `Edge { recipe: Name,
  at_most: Option<u32> }`, `Parameters` the type a procedure task's
  parameters already have. `RecipeTemplate` holds a template's values
  but its number, `name` and `shown` (its label and grace kept), and a
  wake policy; jig's `Template` may be reused where its members fit, its
  report saying which.
- `RecipeCharter { Deployment(u32), Project(Name), Composed }`, the
  agent executor's charter in a `RecipeTemplate`; `Composed` names the
  set's charter for the work's name and the recipe's.
- `CharterRef { Project(Name), Composed { way: Name, recipe: Name } }`,
  on any creation's member as `charter: Option<CharterRef>`: where set,
  the agent's charter is bound from the member's set by it, not by the
  executor's number (`jig/docs/design/domain/tasks/recipes.md`, 6). A
  recipe's `Project` and `Composed` fill it; the forge's way gates set
  it for a gate of scope `project` or `composed`.
- **On a creation's member** (`tasks::New` and the core's people and
  delegate members): `recipe: Option<Name>` and `recipes:
  Option<Box<Recipes>>`, the latter only on a root and only where the
  application makes it (`jig/docs/design/domain/tasks/recipes.md`, 3).
- **On `TaskRecord`:** `work: u64`, the root's number, 0 for none, and
  `recipe: Option<Name>`; the root's record keeps its `Recipes`.
- **The move:** a core input `Event::MoveRecipes { root: u64, recipes:
  Box<Recipes> }` from the application, answered with the taken
  revision or `MoveRefusal { Stale, Unknown, Missing(Name),
  Invalid(fault) }`, `Invalid` carrying the same named fault the root's
  creation refuses with (`jig/docs/design/domain/tasks/recipes.md`, 2
  and 5).
- **Reads:** `Domain::work(task) -> Option<&Recipes>`, the recipes of the
  work a task belongs to, for the application's root; the task read's
  `work` and `recipe`.

## 3. temper's parameters

- **The work's,** in `Recipes::parameters`: text parameter 1, the
  work's classes, `write_classes`'s text; text parameter 2, the work's
  own landing values as its start set them, a `landing` table in
  `../../protocol/way-file.md`, 4.3's form, which a move to the newest
  resolves with again.
- **A change's recipe, and an agent's holding a branch,** in
  `Recipe::parameters`: text parameter 1, `write_change`'s text.
- **On a change task:** bytes parameter 21, `WAY_CHANGE`, the same text,
  copied by the root from the recipe it is made from; where it is set,
  parameter 14 is not, and parameter 11 only in its form with no
  producer (`;PRODUCER_LLM;REVIEW_LLM`, the `change` tool's `llm` alone);
  the forge reads the producer and the questions route from 21, the
  models from 11. A change with parameter 21 and 14, or 11 naming a
  producer, is refused at its start as malformed. A closer's branch
  stays its parameter 3, beside 21. The constant lives with the change
  procedure's other parameter numbers in
  `temper-engine-domain-forge-vocabulary`.

## 4. Resolution: `temper-engine-domain-ways`

From `README.md`, 3 and 4.

- `resolve(input: &Resolving) -> Result<Resolved, Unresolved>`, pure.
- `Resolving { way: &Way, ways: Option<&WaysToml>, stock: bool, name:
  Name, source: Box<[u8]>, revision: u64, questions: Questions, classes:
  &Classes, values: &WorkValues, charters: &[Name], composed: &[(Name,
  Name)], deployment: &[(Name, u32)], shapes: &[Template], text_bytes:
  u32, requester: PersonAddress, forge: u16 }`: `ways` `None` for the
  stock's defaults; `requester` jig's address of the work's person
  requester, which a recipe of `executor = "person"` takes: the person
  who starts it, or for a standing role's start that role's person
  (`../agent/standing.md`, 3); `forge` the deployment's forge
  connector, whose change procedure a change recipe names
  (`domain.config.forge_connector` at the root); `questions` and
  `classes` the project's kinds 6 and 8 as the forge holds them;
  `charters` the names the project's set holds, `composed` its composed
  keys, both empty for a stock way; `deployment` the deployment's
  named charters with their numbers; `shapes` the deployment's
  templates 1, 2 and 8, whose label, flags, `shallower`, grace and
  resources a recipe of that shape takes (an agent in a conversation
  chat's, any other agent goal's, a gathering milestone's; a change the
  members the `change` tool builds today); `text_bytes` jig's bound on a
  text parameter.
- `WorkValues { budget: Option<Budget>, deadline: Option<Deadline>,
  priority: Option<u32>, llm: Option<LlmChoice>, ci: Option<bool>,
  up_to_date: Option<bool>, approvals: Option<Box<[Approval]>> }`, jig's
  types where jig has them.
- `Resolved { recipes: jig_domain_tasks::Recipes, start: Name,
  approvals: Box<[Approval]> }`: `approvals` every approval a landing
  of the work asks, for the root's signers' check.
- `Unresolved { NoCharter(Name), TooLarge, Approval(Approval) }`, each
  said in the start's refusal.
- **Ignored values** are the root's to find, since the charters'
  models are the core's: `ignored(recipes, start, llm, settings) ->
  Box<[Ignored]>`.

## 5. The engine's start: `temper-engine-domain`

From `README.md`, 2, and `../../client/ctl/ways.md`, 1 and 4.

- **Wire** (`temper-client-wire`, `client-wire-v1.schema`):
  `Request::StartWork { project: u32, command: Command, way:
  option text 32, words: text, repository: option, milestone: option
  u64, budget, deadline, priority, llm, ci: option bool, up_to_date:
  option bool, approvals: option list, after: list 32 u64 = [] }`,
  `WorkDeadline { named, span: { span }, at: { at: u64 }, none }`,
  `at` a wall time as the wire's other walls give one; answered `Started { task:
  u64, way: text, source: text, ignored: list of text }` or a refusal,
  `Unread` among them; `Read::Ways { project }` answered `Ways { state:
  Own { revision, source } | Stock | Unread, refused: option text,
  offered: list of { name, command, headline, line, default: bool } }`;
  `Request::MoveWork { task: u64 }`, answered with the revision moved to
  or a refusal. Each added with its defaults.
- **The start's first task takes** the start's `after`, in order, once
  each, as `TaskRef::Task` dependencies that jig judges at admission
  (`../../client/ctl/milestones.md`, 3), and its deadline: `at` its
  authority's deadline at that time, `none` no deadline, `span` and
  `named` the recipe's as before; an `at` or `none` past what the offer
  or the parent allows is jig's refusal, its words the answer's. No
  other member takes them.
- `route::work::start(domain, env, decision, requester: Requester,
  start: Start)`: the one root function that resolves a start and makes
  its creation, for a person's `StartWork` through the application's
  part, and for a standing role's call as its delegate
  (`README.md`, 10); `Requester { Person(u64), Task(u64) }`.
- `route::work::make(domain, task, recipe: Option<&[u8]>, values) ->
  Result<Member, Refusal>`: a creation filled from the record for a
  task of a work, used by the `goal` and `change` tools and a goal
  added to a way's milestone.
