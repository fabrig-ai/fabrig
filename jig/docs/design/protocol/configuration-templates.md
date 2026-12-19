Contract: the templates of an engine's configuration, their format, checks and meaning; every application that defines its shapes of work, jig's helpers that find the chat and the goal by number, and the documents operators write depend on it.

# Configuration: templates

How the document is read is [`configuration.md`](configuration.md), and
every member's name, type and bound is in
`jig/crates/jig-protocol-config/src/members.rs`.

## Templates

- **A template is the application's recipe for a shape of work:** the
  defaults that turn "a chat with these words" or "a goal for this" into
  a complete `Create`. An application's own shapes (one for an incident,
  say) and jig's defaults are alike.
- **Numbered, never renumbered.** A number, above zero, is the
  template's identity across the configuration, projects' policies and
  clients; a template dropped leaves its number unused.
- **In two ranges,** as charters, policies and models are: the
  application's templates, the defaults, take 1 to 32, and a
  deployment's own, added by a change, 33 to 64; a start refuses anything
  else. The document's charters, templates, policies and `llm` models
  are defaults when the application passes none, so they take 1 to 32
  too.
- **What each carries** (the format is below):
  - its shown name, `shown`, its words for a person, and its name, or
    none, which a person names it by in a client. A document or a
    settings file in the earlier form, a template with no `shown`
    member, reads its `name` member as its shown name and gives it no
    name;
  - the executor: an agent under a charter the template names, by its
    number among the charters member's; or *chosen*, a charter or
    procedure the creator's role may create with, the creator's choice;
  - the result contract: a report, a verdict or a connector's result,
    each with its bounds; never an approval, whose state only a procedure
    gives;
  - the authority: the creator's role narrowed, by as many levels of
    delegation as its `shallower` says;
  - the budget: an amount; `AsAllowed`, with a cap or none; or *given*,
    the creator's, within their allotment;
  - the deadline: none; a span from creation, which the client sends as
    a span and the engine makes a wall when it makes the task; or
    *given*, the creator's, or none;
  - tracked, with a default priority, or untracked;
  - the flags: *conversation*, *listed*, the retention class, *kept* or
    *forgotten once read*, and its ending, `ended_by` (below);
  - the label: an opaque 32-bit number, which jig gives no meaning;
  - the grace its helpers give a close or a deletion, or none;
  - the LLM choice: none, for the first of the charter's models each run
    can use; or a main model with its effort and its speed, and the
    models its run's sub-agents may use, each with an effort and a speed,
    and optionally `later`, the same again for every run after its first
    activation's, each of the four left out to leave that member to the
    task's charter at each run, `"sub_agents": []` naming none. A choice
    leaving every member is none, and a `later` leaving both is no
    `later`. It names no account;
  - its resources, as its connectors' symbols (below);
  - the cadence: none, or, for a template whose `ended_by` is `standing`,
    an anchor and a period, which the client fills into the task it
    makes unless the creator gives another; a cadence on a template of
    any other ending, or a period out of its bounds, is refused as the
    template's check refuses a malformed field. An added member, none
    when a document, a settings file or a stored template leaves it out.

  Its flags are checked against the executor it admits: a named
  charter's, as that charter's agent; a chosen executor's ended by
  `Standing`, or by `Requester` as a conversation, as an agent's; a
  chosen executor's ended by `Requester` and no conversation, as jig's
  gathering's, the only task of that shape, which its creator fills as
  the gathering's executor; any other chosen executor's, as a person
  task's.

  It names no wake policy, parameters, inputs or dependencies, and
  resources only by its connectors' symbols: a task filled from it wakes
  by its charter's default wake policy, as the settings hold it when the
  task is made, and parks as its executor's defaults say, and its helper
  names none of the rest.
- **jig's defaults** are two, which an application keeps, changes or
  drops, by writing them in its `templates` member or leaving them out;
  none is implied. jig's helpers find them by number: template 1 is the
  chat they fill, template 2 the goal. What the table leaves unnumbered
  (the chat's charter, a report's bound, the chat's grace) the
  application writes, and the start checks (below).

| Field | chat (template 1) | goal (template 2) |
|---|---|---|
| name | `chat` | `goal` |
| shown name | chat | goal |
| executor | an agent under a charter the template names: the application's charter for chats | chosen: a charter or procedure the role may create with |
| contract | a report | a report |
| authority | the role's, one level shallower in delegation | the role's, one level shallower in delegation |
| budget | `AsAllowed`, with no cap | given: the creator's, within their allotment |
| deadline | none | given: the creator's, or none |
| tracked | no | yes, with a default priority |
| conversation | yes | no |
| listed | no | yes |
| retention | kept | kept |
| label | 1 | 2 |
| grace | a span, which the helpers closing a chat or deleting a project give | none |
| LLM choice | none | none |

- **A project's policy may override,** per template number, the
  executor, the budget and its cap, the deadline and the default
  priority, the template's own standing for each it leaves `null`
  ([`configuration.md`](configuration.md), Formats an operator writes).
  Never another field, and never the flags, the label or tracked: they
  are the shape's identity, which lists and the engine's behaviour key
  on. An override naming a template the configuration does not define,
  or one another override of the same policy names, is refused when the
  policy is changed (as unknown, or as a repeated identity), and a
  seeded policy's refuses the start. The effective executor must name a
  configured charter, or be chosen. A template's retained LLM choice
  must fit that executor: its main and every sub-agent model it names,
  its `later`'s among them, must be allowed by a named charter, each with
  an effort the model declares, or none only when it declares none, and
  a speed the model declares in that charter's resolution, `standard` or
  none, and a `later` only under a charter whose runs don't resume. An
  override that invalidates the retained choice is refused atomically at
  configuration, policy change and restore, before `me` is served.
- **Merged for `me`:** a project's merged templates are the
  configuration's, in its order, each with that project's override
  applied: its executor, budget and deadline where the override gives
  them, and its priority where the template is tracked. An override of
  the default priority of an untracked template is kept, and shown with
  the policy, but has no effect: the merged template stays untracked.
- **A served preview is separate from configuration.** `me` adds
  `resolved_default: Option<LlmChoice>` beside each effective template's
  configured intent, what a run's check would take now for a task
  keeping no account, in the order of the template's charter bound by
  name in the project as a task made from it is, under the effective
  creating authority and current receiving-party payer. Explicit intent
  previews itself; omitted intent with a chosen executor or no usable
  model gives `None`. It is not a configuration member or a reservation,
  and shapes never turn it into explicit intent. A task given none keeps
  none, and each of its runs' checks takes its models.
- **The engine never expands one into work.** The core validates the
  merged defaults above and keeps the templates, and each policy's
  overrides, only to serve each project's merged templates in `me`. The
  client fills a template into an ordinary request, which the core checks
  as it checks one written by hand. A template grants nothing: whatever
  it makes, a `Create` could make within the creator's authority. A
  recurring task repeats a batch of its own, its recurring batch, never a
  template.
- **Permissions stay primitive:** which charters and executors a role
  may create with, its spend and its delegation. No role is given or
  refused a template.
- **A task keeps the values it was made with.** A template changed or
  dropped at a later start touches no task already made; a policy's
  override naming a template the configuration does not define at that
  start serves nothing, and the next change of that policy must leave it
  out, as above.
- **Checked at start:** no more templates than the core's limit on them
  (`core.templates`); numbers unique and above zero; each shown name
  within the documents' bound on a text, and each name in the setting
  name's form; each charter a template's executor names configured; each
  contract within the tasks child's bounds; each grace within the tasks
  child's limit on a grace's span (`tasks.grace_ms`), or the start is
  refused, naming the template; each model an LLM choice names, its
  `later`'s too, configured and one its template's charter allows, and
  each effort one its model takes, `null` only for a model that takes
  none; each speed one its model declares, by its own name, or
  `standard`, or left out; no `later` under a charter whose runs resume;
  each seeded policy's overrides naming configured templates, each at
  most once, and no more of them than the limit on templates.

## The format

A template, in the `templates` member, is one JSON object: `number`;
`shown`, with `name` optional beside it, or, in the earlier form, `name`
alone; `executor`, `{"charter": n}` or `"chosen"`; `contract`,
`{"report": {"words": n}}`, `{"verdict": {"choices": [{"code": c,
"words": n, "followups": n, "fields": [{"name": s, "max": n}]}]}}` (each
choice's code, its words' most bytes, the most follow-up tasks it may
propose, and each field it requires, with its value's most bytes) or
`{"change": {"connector": c, "kind": k, "words": n}}`, a connector's
result (an approval names a state its procedure gives, so no template
makes one); `shallower`, the levels of delegation its authority is below
the creator's role; `budget`, `{"amount": n}`, `{"as_allowed": cap}`,
the cap a number or `null`, or `"given"`; `deadline`, `"none"`,
`{"span_ms": n}` or `"given"`; `tracked`, `null` or `{"priority": n}`;
`conversation` and `listed`, booleans; `retention`, `"kept"` or
`"forgotten_once_read"`; `label`; `grace_ms`, or `null`; and `llm`,
`null` for none, or `{"main": {"model": m, "effort": e, "speed": s},
"sub_agents": [{"model": m, "effort": e, "speed": s}], "later": {"main":
..., "sub_agents": [...]}}`, each `m` a configured model's name, each `e`
an effort it takes, and each `s`, optional, a speed it declares or
`"standard"`, none when left out; `main`, `sub_agents` and `later`, and a
`later`'s, each optional, left out for its charter's. These are
required, `null` where the template has none. Optional, and left out for
none: `ended_by` (below); `resources` (below); and `cadence`, `null` or
`{"anchor_ms": n, "period_ms": n}`, its anchor in Unix milliseconds and
its period from 3,600,000 to 31,622,400,000.

jig's chat: `{"number": 1, "shown": "chat", "name": "chat", "executor":
{"charter": n}, "contract": {"report": {"words": n}}, "shallower": 1,
"budget": {"as_allowed": null}, "deadline": "none", "tracked": null,
"conversation": true, "listed": false, "retention": "kept", "label": 1,
"grace_ms": n, "llm": null}`; jig's goal: `{"number": 2, "shown": "goal",
"name": "goal", "executor": "chosen", "contract": {"report": {"words":
n}}, "shallower": 1, "budget": "given", "deadline": "given", "tracked":
{"priority": 1}, "conversation": false, "listed": true, "retention":
"kept", "label": 2, "grace_ms": null, "llm": null}`, each `n` the
application's. jig's defaults are written, never implied: the
`templates` member holds each template the engine has, jig's among them,
and an application drops one of jig's by leaving it out.

## Ending authority

Templates optionally name `ended_by` as `result` (the default),
`requester`, `standing`, or a closer, `{"closer": {"connector": C,
"code": N}}`, the procedure that ends the task once nothing is left to
await, its connector by number and its code within the connector's
procedures. Requester requires `conversation: true` and an agent, a
named charter or a chosen executor, or else a chosen executor with no
conversation, the gathering's shape (above); a closer requires a named
agent charter and no conversation, and is checked at the start as an
executor is: a connector configured, and a code within `u32`; standing
requires an agent, a named charter or a chosen executor, no conversation
and no tracking. A template that breaks one is refused at its `ended_by`.
Effective executor overrides must preserve each. The delivered client
template carries this flag into the NewTask record, without a template
identity in the request, so that every way of making a task from the
template names its closer. Tool-created and deployment tasks use Result
explicitly; the tools take no `ended_by` key.

## A template's own resources

- **A template names the resources a task filled from it holds** as its
  connectors' symbols: each a connector's number and a symbol that
  connector offers, such as a forge's *its own goal branch*. A symbol
  stands for a resource named after the task, which no creator can name
  before the task has its number.
- **In the format,** `resources` is optional: a list of
  `{"connector": c, "symbol": s}`, each `c` a connector's number and each
  `s` its symbol's, at most the tasks child's limit on holdings
  (`tasks.holdings`), no pair twice; left out, or `[]`, the template
  names none. jig's chat and goal name none.
- **Filled as any default:** the client copies the symbols into the
  batch member it fills, its `symbols`, which a member written by hand
  may name too. Served in `me` with the rest of the template, and kept by
  the settings with it; never overridden by a project's policy, since
  they are part of the shape.
- **A symbol grants nothing.** Its connector resolves it once the task
  has its number, into the name of the resource and the hold the task
  takes on it, or refuses the batch, naming the symbol: a symbol the
  connector does not offer, or one it offers only to tracked tasks named
  for an untracked one. What the task may then do to the resource is its
  authority's, as for any resource.
- **Checked at start:** the list's shape and bound, and no pair twice.
  Whether a connector offers a symbol is the connector's to say, at the
  batch.
