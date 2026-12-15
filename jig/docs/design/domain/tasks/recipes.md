# A work's recipes

Provisional, 2026-11-28, from temper's
`temper/docs/design/draft/ways-recipes.md`, section 2 (temper's
`temper/docs/design/draft/ways.execution.md`, W4); revised 2026-12-03
from temper's `temper/docs/design/draft/ways-only.md`, 6.3, for the
recipes' shown name and a work named on its tasks' lines. A root task may be
made with recipes: templates the tasks of its tree are made from, and
the edges along which each may start another. That tree is a **work**.
The application gives the recipes, the core keeps them on the work's
root, records with each task of the work the recipe it was made from,
and admits a creation in the work only along an edge. A template's
values are `../../protocol/configuration-templates.md`, 1; a task's
creation and its batch, `README.md`, 3 and 4; a gathering,
`gatherings.md`; authority, `../authority.md`. What temper puts through
it is temper's `temper/docs/design/domain/ways/README.md`.

## 1. In one page

- **The recipes** (2): a name, a shown name, a source and a revision
  of the application's, its parameters, and at most 8 recipes, each a
  name, a template, its edges and its parameters.
- **Made with the root** (3), by the application alone, and kept on the
  root while any task of the work lives.
- **Admitted along an edge** (4): a creation in a work names the recipe
  its creator's edges reach, within `at_most`, and is made from it; or it
  is a leaf, or a procedure's own child, or the application's own
  delegate.
- **Moved to newer recipes** (5) by the application, refused where a
  live task's recipe is gone.
- **The work's charters** (6): every task of the work binds from the
  project's set the work started with, and a recipe may name a project's
  charter by name or one composed in place.
- **Stored** (7) with defaults; **read** (8) with a task and on its
  line, the root's kept past the work's end.

## 2. The recipes

| Member | Its value |
|---|---|
| `name` | the application's name for them (`../engine/settings.md`, 1, *Names*) |
| `shown` | their shown name, the application's words for a person, as a template's (`../engine/settings.md`, 1, *Names*): at most 120 bytes of UTF-8, empty where the application gives none; jig never reads it |
| `source` | at most 256 bytes of the application's words saying where they were read, as a charter set's (`../engine/project-charters.md`, 2); jig never reads it |
| `revision` | the application's number, from 0 |
| `parameters` | the work's: numbers and texts, as a procedure's parameters (`README.md`, 3), kept for the application and never read by jig |
| `recipes` | 1 to 8, each below |

Each recipe:

- `name`, a name, unique among them;
- `template`, a template's values (`../../protocol/configuration-templates.md`,
  1) but its number, `name` and `shown`: its executor, contract,
  `shallower`, budget, deadline, `tracked`, flags, label, grace, LLM
  choice and resources, and a wake policy, or none for its charter's.
  The label and flags are the shape's identity, which the application's
  lists key on, as a template's are. Its agent executor names its
  charter as 6 says;
- `delegates`, its edges: at most 8, each a recipe of the same work and
  `at_most`, a whole number or none for the task bound alone;
- `gathers`, for a gathering's recipe alone, one recipe of the work;
- `kinds`, for a recipe whose contract is a change's alone: at most 4
  other result kinds on the contract's connector, none by default
  (revised 2026-12-15 from temper's
  `temper/docs/design/domain/forge/change/direct.md`, 2). A creation made
  from the recipe may name one of them in place of the template's kind,
  so that the application can choose a task's result kind when it makes
  the task, as temper chooses whether a change opens a pull request;
- `parameters`, the recipe's, as the work's, kept for the application.

- **Checked at the root's creation,** before authority: names valid and
  unique; the shown name within its bound; every edge and `gathers` naming a recipe of the work; `gathers`
  on a gathering's recipe alone; `kinds` on a change's recipe alone,
  each distinct and none the template's own kind; each template shaped as a template is
  (`../../protocol/configuration-templates.md`, 1); and the root made
  from its own recipe (4). A fault refuses the creation, naming the
  recipe and what fails.

## 3. Made with the root

- **The application's alone:** a creation carries recipes only where the
  application makes it: a party's root through the application's part
  (`../root.md`), a party's `Delegate` through that part starting a work
  beneath a task (below), a delegate the application expands from its own
  tool call, or the batch of a proposal the application makes from its
  own tool call, kept with the proposal and made at its acceptance
  (`proposals.md`, 5), a goal the application makes for a task
  (`../authority.md`, 6.3), or a procedure's step in no work (below). A client's request and jig's own `delegate` and
  `propose` tools carry none, so no party or agent writes the edges it
  is admitted by. temper's standing role proposing a gathering to its
  person is one (temper's `temper/docs/design/domain/ways/README.md`,
  10): accepted as the accepter's, the gathering is a party's root
  (`gatherings.md`, 2), its work's recipes checked as at any root's
  creation.
- **The root names its recipe,** one of its recipes, and is made from it
  (4). It is the work's root; a task is in at most one work.
- **A work started beneath a task:** a party's `Delegate` carrying
  recipes, one task, makes that task the root of a work of its own,
  beneath the task it names, whether that task is in a work or not. It
  records its own work, never its parent's; it is admitted along no
  edge of the parent's work and counts in none of its `at_most`, as a
  root is admitted along none; and the tasks it starts are its own
  work's. It is the named task's delegate, requested by it, and funded
  by the party from their pool (`../authority-checks.md`, 1.4;
  `../people/acts.md`, 1), so it is the party's work placed beneath the
  task, whose results and questions reach that task. A batch carrying
  recipes beneath a task holds that one task alone; any other shape, and
  recipes on a run's delegation, a client's request or a procedure's
  step in a work, are refused as the root's recipes' faults are (2). temper's
  person accepting an offer for a delegate exit of their chat is one
  (temper's `temper/docs/design/domain/copies/offers.md`, 3). A goal
  the application makes for a task with recipes (`../authority.md`,
  6.3) is one too, funded by the task rather than a party.
- **Works started by a procedure's step:** a procedure task in no work
  is code of the application's, so its step's batch may carry recipes
  on any of its members, each then the root of a work of its own
  beneath the procedure's task, made from the recipe it names, admitted
  along no edge, and funded as the step's other members are; a member
  carrying none is the procedure's own child, as ever. temper's follow
  task starting each follow change in its follow's way is one (temper's
  `temper/docs/design/domain/forge/follows.md`, 4). Within a work, a
  procedure's step carries none (4).
- **Kept on the root's record** from the decision that makes it, in one
  step with its admission, and held while any task of the work lives:
  dropped in the decision that ends the work's last task.
- **The root keeps their names past the work:** in the decision that
  ends the root, its record keeps the work's recipes' `name`, `shown`,
  `source` and `revision` as they stand then, which every later read of
  it names (8). The work's recipes are live in that decision, since the
  root is a task of its work, so a work an earlier build started keeps
  its names too when its root ends.
- **Every task made in the work** records the work, by its root's
  number, and the recipe it was made from, or none for a leaf and a
  procedure's child (4).
- **A task moved** to a party or under another task (`changes.md`, 6)
  stays in its work: it keeps its work and its recipe, and so does each
  task beneath it, whoever its requester now is. The work lives while
  any of its tasks lives, its root ended or not: its recipes and set
  stay on the root's record, read by the work's number, and survive a
  restart as any record does. Admission (4) reads the creator's records,
  never where it sits in a tree: a moved task starts along its recipe's
  edges, and a task of no work moved under a work's task starts as a
  task of no work. A chat closed with its goals moved to its party
  (temper's `temper/docs/design/client/ctl/tools-acts.md`) is one.

## 4. Admitted along an edge

- **A creation beneath a task of a work** names a recipe of that work,
  or none, or carries recipes of its own as a work started beneath the
  task (3), which no edge of the parent's admits or bounds. Outside a
  work, a creation naming a recipe is refused.
- **Naming one:** it is admitted only where its creator's recipe reaches
  it: for a task's own creation, its parent's recipe names it in
  `delegates`; for a party adding to a gathering, the gathering's
  recipe's `gathers` is it. Within `at_most`: the parent's children made
  from that recipe, live and ended, are fewer than `at_most`. And made
  from it: its executor, contract, flags, label, resources and
  `shallower` are the template's, its charter as the template names it (6),
  but a change's kind, which may be the template's or one of the
  recipe's `kinds` (2), its connector, words and choices the template's
  still; what the
  template leaves to the creation (a budget given, a deadline given, its
  LLM choice within the charter's, its words) is the creation's, checked
  as any creation's. Its resources are the template's symbols
  (`../../protocol/configuration-templates.md`, 3): a party's member,
  which carries symbols, names exactly them; a run's delegation, which
  carries none, takes the template's; and the connector resolves them
  into holdings as for any creation, the holdings its own rules add
  included.
- **Naming none:** admitted only as a leaf, one that can start nothing
  and holds nothing: no delegation, no symbol and no holding resolved,
  not tracked. temper's advisor is one (temper's `temper/docs/design/domain/ways/README.md`,
  6).
- **A procedure's own children,** the tasks its steps make
  (`README.md`, 5), are the procedure's: no edge is checked, and they
  record the work and no recipe, so each is a leaf of the work's.
- **The application's own delegate,** a procedure task its root makes
  beneath a task of the work in a decision of its own, with no party as
  its maker and no run asking it (the connector's root-made procedure
  delegate), is admitted as a procedure's own child is: no edge is
  checked, it names no recipe and carries none, it records the work and
  no recipe, and it may delegate within its authority, its own children
  then a procedure's. temper's catch-up by way is one
  (`temper/docs/design/domain/forge/updates.md`, 1). The making tells it
  apart, never its executor: a run's delegation, which has no party as
  maker either, is checked along an edge as ever, a procedure it
  delegates included.
- **Every path:** a party's create and delegate, a run's delegation, an
  accepted proposal at its acceptance, and each member of a batch, which
  is admitted whole or refused whole. A recurring occurrence makes no
  work's task. The check is the tasks child's batch check
  (`README.md`, 4), over what each task records.
- **Its refusal** comes after the charter's offered check and before
  authority, as a charter's binding does
  (`../engine/project-charters.md`, 4), naming the work's name, the
  creator's recipe and the recipe asked, and saying which fails: no
  such edge, `at_most` reached, `lifetime recipe count is full` (5), or
  not made from its recipe. Authority and funds are then checked as for
  any creation: a template grants nothing.

## 5. Moved to newer recipes

- **The application may replace a live work's recipes** with recipes of
  a higher revision, and its charter set with the project's newest (6),
  in one input naming the work's root.
- **Refused** where a live task of the work records a recipe the new
  recipes lack, naming it, or where the root's own recipe is gone; a
  revision not above the work's is refused as stale; new recipes that
  fail 2's checks, the root's own recipe aside, are refused as invalid,
  naming the recipe and what fails, as at the root's creation. None
  changes anything.
- **What moves:** tasks made afterwards take the new recipes and set;
  `at_most` counts the children made from a recipe of the same name
  before and after. Each parent keeps a lifetime count per recipe name
  used, up to `COUNTS` (8192), within `tasks.tree_tasks`. A creation that
  would need a new count past that room is refused; a name it already
  counts needs no new place. Tasks already made keep their records,
  words and settings. The work's origin, if it has one, is kept on
  a move; it speaks of the start, not the new recipes.
- **Marked where a recipe's parameters move:** a move marks the root as
  before, and each live task of the work other than the root whose
  recipe's parameters differ between the old recipes and the new, as a
  changed task is marked (`../engine/views.md`, 2), so a watch of a row
  that shows a parameter (8, *The application reads a recipe's
  parameter*) sees the new one. A task whose recipe's parameters are
  unchanged is not marked.

## 6. The work's charters

- **The work's set:** every task made in a work records the project's
  set the work's root recorded (`../engine/project-charters.md`, 4), not
  the project's newest, so the work reads one revision of its project's
  charters until it moves (5). The set is held while any live agent task
  records it, as today.
- **A recipe's agent charter** is one of:
  - a deployment's charter, by its number, bound by name as any
    creation's (`../engine/project-charters.md`, 4);
  - a project's charter, by its name in the work's set: its charter M
    the one its `settings` names, as a binding by name makes it, though
    no deployment's charter has that name;
  - one composed in place: the work's set's charter composed for the
    work's name and the recipe's (`../engine/project-charters.md`, 2),
    run by its `settings`.
- **Refused** where the work's set lacks the charter a recipe names, or
  its `settings` names no charter the newest settings offer, as not
  offered, before authority (`../engine/project-charters.md`, 4).

## 7. Stored

- **The root's record** keeps the recipes, default none; **every task's
  record** its work, default 0, and its recipe, default none; **a
  creation's member** names its recipe, default none, and a root's
  carries the recipes, default none; each recipe its `kinds`, default
  none, so a work started before them admits its template's kind alone.
  Each is added with its default and
  converted by the plan its fingerprints derive
  (`../../protocol/store/layouts.md`, 2). A store an earlier build wrote
  holds no work: its tasks record none and run as before.
- **Their names:** the recipes' `shown`, default empty; an ended root's
  record its recipes' names (3), default none; and a task's summary its
  work, its recipe and, a root's, its recipes' names, each with its
  default (`../../protocol/store/retention.md`, 3). A root that ended
  before them keeps none: its work reads with no recipes once it has
  ended, as today, and no job fills them in.
- **Origin:** a start may carry an application-supplied snapshot of its
  source task: `task: u64`, `party: u64`, `title: text 256`. The party is
  the one for whom the snapshot is made. Keep it as an optional field
  on the work's recipes, default none at an older layout, using their
  creation's application-only path. It grants no reference or authority
  and does not pin the source task. Drop it with the work.
- **Bounded:** at most 8 recipes of a template's bound each, their
  edges, and parameters within a procedure's parameters' bounds
  (`README.md`, 6), priced in the core's writes bound as a template
  is.

## 8. Reads

- **A task's read and its line** (`../../client/domain/contract/reads.md`,
  1; `../../client/domain/contract/documents.md`, 1) name its work, by
  its root's number, and its recipe, none for a leaf or a procedure's
  child; the root's name its recipes' `name`, `shown`, `source` and
  `revision`, its own recipe being the one it was made from. While the
  work lives, they are its recipes as they stand, moved or not (5);
  once it has ended, those the root kept (3). A line from a summary
  names the same (`../../protocol/store/retention.md`, 7). A task of no
  work names none, ended or live. Whoever may read the task may read
  them. The work's origin is not a recipe name or a client task field.
  The root alone can supply it in-process for an application row part,
  after checking the reading party against the origin's party.
- **The application reads a recipe's parameter** in-process, beside its
  other facts (a task's context among them), by project, work root,
  recipe name and parameter number: the bytes parameter of that number
  in that recipe of the work's recipes as they stand, moved or not (5),
  while jig keeps the work's record, ended members and all, and none
  before the start opens, for a root of another project or no work, a
  recipe the work lacks or a parameter it doesn't hold. Nothing is
  cached; each read is answered afresh. temper reads a recipe's running
  word this way (`temper/docs/design/domain/ways/doing.md`, 4).
- **Why the root keeps them:** a work's recipes are dropped with its
  last task (3), but a list of ended work still names each by its
  application's words; the names are a few hundred bytes, where the
  recipes are up to 8 templates.

## 9. Testing

Focused, in the tasks child's and the core's tests; fuzzy where it
says.

- **Made:** a root with recipes kept, every task beneath it recording
  the work and its recipe; recipes refused from a client's request; each
  fault of 2 refused, naming the recipe; a proposed gathering carrying
  recipes, accepted as its accepter's, made a work with them, across a
  restart between its proposal and its acceptance, its root funded from
  its recipe's budget, else as allowed from the accepter's pool
  (`../authority-budgets.md`, 1), and refused as lacking budget where
  that pool has nothing left.
- **Admitted:** along `delegates` and `gathers`; past `at_most`, counting
  ended children; along no edge; not made from its recipe; a leaf with
  none; a procedure's child with none; each path of 4, a batch refused
  whole.
- **A work started beneath a task:** a party's `Delegate` carrying
  recipes beneath a task of another work, and beneath one of none, each
  making a work of its own, its root the party's delegate funded from
  their pool, its tasks starting along its own edges; the parent's
  `at_most` not counting it; a task that may start nothing still having
  one made beneath it; refused carrying recipes from a client's request,
  a run's delegation and a procedure's step, and with two tasks in the
  batch.
- **Moved:** a move taken; one refused for a live task's missing recipe,
  one stale, and one invalid (an edge to a recipe it lacks; more than 8
  recipes).
- **Names:** a shown name past its bound refused at the root's creation,
  naming the recipes; the root's read and line naming the recipes'
  names, a move's after it; the root ended while its work lives, then
  the work's last task ended, a restart between: the root's read, its
  line from its record and its line from its summary naming the names
  it kept; each task's line naming its work and recipe, a leaf's none;
  a store an earlier build wrote reading with none.
- **A member moved:** one moved to a party, its work's root then ended:
  it keeps its work and recipe, starts along its recipe's edges, and the
  recipes and set are dropped when it ends, a restart between.
- **Charters:** a work's tasks binding from its starting set after the
  project's newest moved; a project's charter by a name no deployment
  charter has; a composed charter.
- **Fuzzy:** creations, moves and ends in any order: every task of a
  work recording a recipe of its work or none; no creation admitted
  along no edge but a leaf's or a procedure's; the recipes held while
  any task of the work lives.

## 10. Open questions

None.
